//! Text search actions for shortcuts and contextual hints.
use super::TextLine;
use crate::{
    event::KeyCode,
    focus::{Mode, PaneId},
    input::TextInput,
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    scroll::ScrollState,
    widget::Event,
};
use ratatui::text::Line;
use std::{borrow::Cow, fmt, mem, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

mod paint;
#[cfg(test)]
mod tests;

/// Open a forward search, normally with `/`.
pub const FORWARD: Action = Action::Custom("findForward");
/// Open a backward search, normally with `?`.
pub const BACKWARD: Action = Action::Custom("findBackward");
/// Jump in the accepted search direction, normally with `n`.
pub const NEXT: Action = Action::Custom("nextMatch");
/// Jump against the accepted search direction, normally with `N`.
pub const PREVIOUS: Action = Action::Custom("previousMatch");

pub(super) fn bindings(pane: PaneId, active: bool) -> impl Iterator<Item = Binding> {
    [
        Binding::new(vec![Key::char('/')], FORWARD, "Search forward"),
        Binding::new(vec![Key::char('?')], BACKWARD, "Search backward"),
        Binding::new(vec![Key::char('n')], NEXT, "Next match in search direction"),
        Binding::new(
            vec![Key::char('N')],
            PREVIOUS,
            "Previous match in search direction",
        ),
        Binding::new(vec![Key::code(KeyCode::F(1))], Action::Help, "Show help"),
        Binding::new(
            vec![Key::code(KeyCode::Enter)],
            Action::Accept,
            "Keep search",
        )
        .modes(&[Mode::Filter]),
        Binding::new(
            vec![Key::code(KeyCode::Esc)],
            Action::Escape,
            "Cancel search",
        )
        .modes(&[Mode::Filter]),
    ]
    .into_iter()
    .chain(active.then(|| {
        Binding::new(
            vec![Key::code(KeyCode::Esc)],
            Action::Escape,
            "Clear search",
        )
    }))
    .map(move |b| {
        b.pane(pane)
            .group(BindingGroup::Search)
            .command_scope(CommandScope::Pane)
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Hit {
    line: usize,
    bytes: Range<usize>,
}

type Position = (usize, usize);

#[derive(Clone, Default)]
struct Query {
    input: TextInput,
    backward: bool,
    hits: Vec<Hit>,
    current: usize,
}

impl Query {
    fn prefix(&self) -> &'static str {
        if self.backward { "?" } else { "/" }
    }

    fn selected(&self) -> Option<&Hit> {
        self.hits.get(self.current)
    }

    fn position(&self) -> Position {
        self.selected().map_or((0, 0), |hit| {
            (hit.line, hit.bytes.start + usize::from(self.backward))
        })
    }

    fn find(&mut self, source: &[SourceLine], anchor: Position) {
        self.hits.clear();
        let needle = self.input.value();
        if needle.is_empty() {
            return;
        }
        let exact = needle.chars().any(char::is_uppercase);
        for (line, value) in source.iter().enumerate() {
            if value.searchable {
                matches(&value.text, needle, exact, |bytes| {
                    self.hits.push(Hit { line, bytes })
                });
            }
        }
        if !self.hits.is_empty() {
            let next = self
                .hits
                .partition_point(|hit| (hit.line, hit.bytes.start) < anchor);
            self.current = if self.backward {
                next.checked_sub(1).unwrap_or(self.hits.len() - 1)
            } else {
                next % self.hits.len()
            };
        }
    }

    fn jump(&mut self, reverse: bool, count: usize) {
        let len = self.hits.len();
        if len > 0 {
            let step = count % len;
            let delta = if self.backward ^ reverse {
                len - step
            } else {
                step
            };
            self.current = (self.current + delta) % len;
        }
    }
}

fn matches(line: &str, needle: &str, exact: bool, mut emit: impl FnMut(Range<usize>)) {
    let ascii = line.is_ascii();
    let text = if exact || (ascii && !line.bytes().any(|b| b.is_ascii_uppercase())) {
        Cow::Borrowed(line)
    } else if ascii {
        Cow::Owned(line.to_ascii_lowercase())
    } else {
        let mut folded = String::with_capacity(line.len());
        for ch in line.chars() {
            if ch.is_ascii() {
                folded.push(ch.to_ascii_lowercase());
            } else {
                folded.extend(ch.to_lowercase());
            }
        }
        Cow::Owned(folded)
    };
    let mut found = text.match_indices(needle);
    if ascii {
        for (start, text) in found {
            emit(start..start + text.len());
        }
        return;
    }

    // Folded byte offsets can differ from source offsets. Walk only as far
    // as the last hit and emit each terminal grapheme at most once.
    let Some(mut hit) = found.next() else {
        return;
    };
    let mut start = None;
    let mut folded_end = 0;
    for (byte, glyph) in line.grapheme_indices(true) {
        folded_end += if exact || glyph.is_ascii() {
            glyph.len()
        } else {
            glyph
                .chars()
                .flat_map(char::to_lowercase)
                .map(char::len_utf8)
                .sum()
        };
        if hit.0 >= folded_end {
            continue;
        }
        let from = *start.get_or_insert(byte);
        if hit.0 + hit.1.len() <= folded_end {
            emit(from..byte + glyph.len());
            let Some(next) = found.find(|(at, _)| *at >= folded_end) else {
                break;
            };
            hit = next;
            start = None;
        }
    }
}

#[derive(Clone)]
struct SourceLine {
    text: String,
    searchable: bool,
}

impl SourceLine {
    fn matches(&self, line: &Line<'_>, searchable: bool) -> bool {
        self.searchable == searchable
            && line
                .spans
                .iter()
                .try_fold(self.text.as_str(), |rest, span| {
                    rest.strip_prefix(span.content.as_ref())
                })
                == Some("")
    }
}

#[derive(Clone)]
struct Origin {
    prior: Query,
    offset: usize,
    anchor: Position,
}

#[derive(Clone)]
pub(crate) struct Search {
    source: Vec<SourceLine>,
    query: Query,
    origin: Option<Origin>,
    center: bool,
}

impl fmt::Debug for Search {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Search")
            .field("editing", &self.editing())
            .field("matches", &self.query.hits.len())
            .finish_non_exhaustive()
    }
}

impl Search {
    fn new(lines: &[impl TextLine]) -> Self {
        Self {
            source: lines
                .iter()
                .map(|line| SourceLine {
                    text: line.to_string(),
                    searchable: line.searchable(),
                })
                .collect(),
            query: Query::default(),
            origin: None,
            center: false,
        }
    }

    pub(super) fn editing(&self) -> bool {
        self.origin.is_some()
    }

    fn active(&self) -> bool {
        self.editing() || !self.query.input.value().is_empty()
    }

    fn refresh(&mut self, lines: &[impl TextLine], theme: crate::theme::Theme) {
        let unchanged = self.source.len() == lines.len()
            && self
                .source
                .iter()
                .zip(lines)
                .all(|(old, line)| old.matches(&line.layout_line(theme), line.searchable()));
        if unchanged {
            return;
        }
        self.source = lines
            .iter()
            .map(|input| SourceLine {
                text: input.layout_line(theme).to_string(),
                searchable: input.searchable(),
            })
            .collect();
        if let Some(origin) = &mut self.origin {
            origin.prior.find(&self.source, origin.prior.position());
        }
        self.query.find(&self.source, self.query.position());
        self.center = self.query.selected().is_some();
    }

    fn handle(&mut self, event: &Event, scroll: &mut ScrollState) -> bool {
        match event {
            Event::Action(action @ (FORWARD | BACKWARD), _) => {
                let anchor = self.query.selected().map_or_else(
                    || self.first_visible(scroll),
                    |hit| (hit.line, hit.bytes.start + usize::from(*action == FORWARD)),
                );
                self.origin = Some(Origin {
                    prior: mem::take(&mut self.query),
                    offset: scroll.offset(),
                    anchor,
                });
                self.query.backward = *action == BACKWARD;
                self.center = false;
            }
            Event::Action(Action::Escape, _) => {
                self.query = if let Some(origin) = self.origin.take() {
                    scroll.restore_offset(origin.offset);
                    origin.prior
                } else {
                    Query::default()
                };
                self.center = false;
            }
            Event::Action(Action::Accept, _) if self.editing() => {
                let origin = self.origin.take().unwrap();
                if self.query.input.value().is_empty() {
                    self.query.input = origin.prior.input;
                    self.query.find(&self.source, origin.anchor);
                }
                self.center = self.query.selected().is_some();
            }
            Event::Action(action @ (NEXT | PREVIOUS), count) => {
                self.query.jump(*action == PREVIOUS, *count);
                self.center = self.query.selected().is_some();
            }
            _ if self.editing() => {
                let origin = self.origin.as_ref().unwrap();
                match event {
                    Event::Key(key) => {
                        if !self.query.input.edit(*key) {
                            return true;
                        }
                    }
                    Event::Paste(text) => self.query.input.insert(text),
                    _ => return false,
                }
                self.query.find(&self.source, origin.anchor);
                self.center = self.query.selected().is_some();
                if !self.center {
                    scroll.restore_offset(origin.offset);
                }
            }
            _ => return false,
        }
        true
    }
}

pub(super) fn handle(event: &Event, lines: &[impl TextLine], scroll: &mut ScrollState) -> bool {
    if !lines.iter().any(TextLine::searchable) {
        scroll.search = None;
        return false;
    }
    if scroll.search.is_none() && !matches!(event, Event::Action(FORWARD | BACKWARD, _)) {
        return matches!(event, Event::Action(NEXT | PREVIOUS, _));
    }
    let mut search = scroll
        .search
        .take()
        .unwrap_or_else(|| Box::new(Search::new(lines)));
    let handled = search.handle(event, scroll);
    if search.active() {
        scroll.search = Some(search);
    }
    handled
}
