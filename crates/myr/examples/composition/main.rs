mod geometry;
#[cfg(test)]
mod tests;

use geometry::{ACTIVITY, ComparisonLayouts, DETAILS, PANES, RECORDS, SUMMARY, Strategy};
use myr::{
    Widget,
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind},
    focus::Focus,
    keys::Action,
    pane::{self, Pane, Placement},
    ratatui::{
        Frame,
        layout::{Constraint, Layout},
        text::Line,
        widgets::{Paragraph, Wrap},
    },
    scroll::ScrollState,
    selection::Rows,
    table::{Column, Table},
    terminal::{self, Application},
    text::TextView,
    theme::{Role, Theme},
    widget::Event as WidgetEvent,
};
use std::{error::Error, time::Instant};

const RECORD_NAMES: [&str; 6] = ["Aster", "Birch", "Cedar", "Dogwood", "Elm", "Fir"];
struct App {
    layouts: [ComparisonLayouts; 2],
    wide_sidebar: bool,
    strategy: Strategy,
    focus: Focus,
    table: Table<usize>,
    rows: Rows<usize>,
    scroll: [ScrollState; 3],
    theme: Theme,
    help: bool,
    quit: bool,
}
impl App {
    fn new() -> Self {
        let theme = Theme::new(std::env::var_os("NO_COLOR").is_none());
        let table = Table::new(
            vec![Column::text("Project", |name: &&str| theme.line(*name, Role::Text)).unsortable()],
            RECORD_NAMES.into_iter().enumerate().collect(),
            None,
        )
        .unwrap();
        Self {
            layouts: [ComparisonLayouts::new(28), ComparisonLayouts::new(40)],
            wide_sidebar: false,
            strategy: Strategy::Nested,
            focus: Focus::new(PANES.into_iter().map(geometry::target).collect(), RECORDS).unwrap(),
            table,
            rows: Rows::new((0..RECORD_NAMES.len()).collect()).unwrap(),
            scroll: Default::default(),
            theme,
            help: false,
            quit: false,
        }
    }
    fn selected(&self) -> &'static str {
        RECORD_NAMES[self.rows.current().copied().unwrap_or(0)]
    }
    fn lines(&self, index: usize) -> Vec<Line<'static>> {
        let theme = self.theme;
        match index {
            0 => vec![
                theme.line(format!("{} / design review", self.selected()), Role::Strong),
                theme.line("Draft ready for review", Role::Positive),
                Line::default(),
                theme.line("Owner: synthetic team", Role::Text),
                theme.line(
                    "The detail pane gets the space below the fixed eight-row project list.",
                    Role::Text,
                ),
                Line::default(),
                theme.line(
                    "Selection and scroll survive changes to geometry.",
                    Role::Muted,
                ),
            ],
            1 => vec![
                theme.line("6 projects", Role::Strong),
                theme.line("4 ready · 2 in review", Role::Positive),
                Line::default(),
                theme.line("Summary expands above activity.", Role::Text),
                theme.line(
                    "Its horizontal boundary is independent of the project list.",
                    Role::Muted,
                ),
            ],
            _ => vec![
                theme.line("Review queued", Role::Text),
                theme.line("Draft saved locally", Role::Positive),
                theme.line("All records are synthetic", Role::Muted),
            ],
        }
    }
    fn motion(&mut self, action: Action) {
        let event = WidgetEvent::Action(action, 1);
        if self.focus.is_focused(RECORDS) {
            self.table.view(&mut self.rows).event(event, Instant::now());
        } else {
            let index = PANES
                .iter()
                .position(|id| self.focus.is_focused(*id))
                .unwrap()
                - 1;
            TextView::new(&self.lines(index), &mut self.scroll[index]).event(event, Instant::now());
        }
    }
    fn draw_help(&self, frame: &mut Frame) {
        let area = pane::clear_overlay(
            frame,
            frame.area(),
            Placement::Center {
                width: 68,
                height: 13,
            },
        );
        let inner = Pane::new("comparison help")
            .focused(true)
            .render(frame, area, self.theme);
        frame.render_widget(
            Paragraph::new(vec![
                self.theme
                    .hint_line(&[("1/2/3", "simple flat / refined flat / nested")]),
                self.theme
                    .hint_line(&[("w", "switch sidebar width: 28 or 40 cells")]),
                self.theme
                    .hint_line(&[("Tab", "next pane"), ("Shift-Tab", "previous pane")]),
                self.theme
                    .hint_line(&[("j/k", "select or scroll"), ("q", "quit")]),
                Line::default(),
                self.theme
                    .line("Resize the terminal to 16, 17, 18 and 19 rows.", Role::Text),
                self.theme.line(
                    "Three rows are chrome; the rest is the comparison area.",
                    Role::Muted,
                ),
                self.theme.line(
                    "The simple flat grid fails below 16 content rows.",
                    Role::Text,
                ),
                self.theme.line(
                    "Refined flat and nested fit down to 13 content rows.",
                    Role::Text,
                ),
                self.theme.hint_line(&[("Esc / ?", "close help")]),
            ])
            .wrap(Wrap { trim: false }),
            inner,
        );
    }
}
impl Application for App {
    fn draw(&mut self, frame: &mut Frame) {
        let theme = self.theme;
        let [header, content, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        frame.render_widget(
            Paragraph::new(vec![
                theme.line(
                    format!("Layout comparison / {}", self.strategy.label()),
                    Role::Strong,
                ),
                theme.hint_line(&[
                    ("1", "Flat"),
                    ("2", "Refined"),
                    ("3", "Nested"),
                    (
                        "w",
                        if self.wide_sidebar {
                            "Sidebar: 40"
                        } else {
                            "Sidebar: 28"
                        },
                    ),
                    ("?", "Help"),
                ]),
            ]),
            header,
        );
        frame.render_widget(
            Paragraph::new(theme.line(
                format!(
                    "content {}x{} · selected {} · focus {}",
                    content.width,
                    content.height,
                    self.selected(),
                    self.focus.context().pane.0
                ),
                Role::Muted,
            )),
            footer,
        );
        self.rows.clear_row_areas();
        self.focus.clear_areas();
        match self.layouts[usize::from(self.wide_sidebar)].targets(
            self.strategy,
            frame.area().as_size(),
            content,
        ) {
            Ok(mut targets) => {
                // Keep traversal independent of the flat fixture's incidental cell order.
                targets.sort_by_key(|t| PANES.iter().position(|id| *id == t.id).unwrap());
                self.focus.replace_targets(targets.clone()).unwrap();
                for target in targets {
                    let pane = Pane::new(target.id.0)
                        .focused(self.focus.is_focused(target.id))
                        .title_right(theme.line(
                            format!("{}x{}", target.area.width, target.area.height),
                            Role::Muted,
                        ));
                    if target.id == RECORDS {
                        pane.with_widget(self.table.view(&mut self.rows)).draw(
                            frame,
                            target.area,
                            theme,
                        );
                    } else {
                        let index = [DETAILS, SUMMARY, ACTIVITY]
                            .iter()
                            .position(|id| *id == target.id)
                            .unwrap();
                        pane.with_widget(TextView::new(
                            &self.lines(index),
                            &mut self.scroll[index],
                        ))
                        .draw(frame, target.area, theme);
                    }
                }
            }
            Err(error) => {
                let inner = Pane::new("layout does not fit").render(frame, content, theme);
                frame.render_widget(
                    Paragraph::new(vec![
                        theme.line(error, Role::Negative),
                        Line::default(),
                        theme.line(
                            "Choose another strategy or enlarge the terminal.",
                            Role::Text,
                        ),
                    ])
                    .wrap(Wrap { trim: false }),
                    inner,
                );
            }
        }
        if self.help {
            self.draw_help(frame);
        }
    }
    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.quit = true;
                } else if self.help {
                    if matches!(key.code, KeyCode::Esc | KeyCode::Char('?')) {
                        self.help = false;
                    }
                } else {
                    match key.code {
                        KeyCode::Char('1') => self.strategy = Strategy::Flat,
                        KeyCode::Char('2') => self.strategy = Strategy::Refined,
                        KeyCode::Char('3') => self.strategy = Strategy::Nested,
                        KeyCode::Char('w') => self.wide_sidebar = !self.wide_sidebar,
                        KeyCode::Char('?') => self.help = true,
                        KeyCode::Char('q') => self.quit = true,
                        KeyCode::Tab => self.focus.cycle(false),
                        KeyCode::BackTab => self.focus.cycle(true),
                        KeyCode::Char('j') | KeyCode::Down => self.motion(Action::Down),
                        KeyCode::Char('k') | KeyCode::Up => self.motion(Action::Up),
                        _ => return false,
                    }
                }
            }
            Event::Mouse(mouse)
                if !self.help && mouse.kind == MouseEventKind::Down(MouseButton::Left) =>
            {
                if let Some(id) = self.focus.target_at((mouse.column, mouse.row).into()) {
                    self.focus.focus_visible(id);
                }
            }
            Event::Resize(_, _) => {}
            _ => return false,
        }
        true
    }
    fn capture_mouse(&self) -> bool {
        true
    }
    fn finished(&self) -> bool {
        self.quit
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => terminal::run(&mut App::new())?,
        [flag] if flag == "--report" => geometry::report(),
        _ => return Err("Usage: composition [--report]".into()),
    }
    Ok(())
}
