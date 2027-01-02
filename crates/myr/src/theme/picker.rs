use super::{BuiltinTheme, Role, Theme, palette_preview::PalettePreview};
use crate::{
    Widget,
    actions::ActionDefinition,
    choice::{ChoiceDialog, ChoiceResult},
    focus::{Context, PaneId},
    keys::{Action, Binding, BindingGroup, Key},
    layout::Error,
    pane::{self, Pane, Placement},
    picker::{Item, Picker},
    table::{Column, Table},
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Paragraph, Wrap},
};
use std::{path::Path, time::Instant};
use unicode_width::UnicodeWidthStr;

/// Define the application command `:theme` for opening the picker, with no default shortcut.
pub fn theme_action() -> ActionDefinition {
    ActionDefinition::new(Action::Custom("theme"), "Preview and choose a theme")
        .group(BindingGroup::Display)
        .command("theme")
}

/// File-backed choices are loaded by the host before opening the widget.
#[derive(Clone, Debug)]
pub struct ThemeChoice {
    /// Unique name used to match the current theme and identify the choice on acceptance.
    pub name: String,
    /// Text shown beside the name when the theme is available.
    pub description: String,
    /// The loaded theme or the error to show when the user focuses this unavailable choice.
    pub theme: Result<Theme, Error>,
}
impl ThemeChoice {
    /// List all built-in palettes in picker order, using `color` for every theme.
    pub fn builtins(color: bool) -> Vec<Self> {
        BuiltinTheme::ALL
            .into_iter()
            .map(|builtin| Self {
                name: builtin.name().into(),
                description: match builtin {
                    BuiltinTheme::Terminal => "Terminal colors",
                    BuiltinTheme::Lavender => "Dark · pink and lavender",
                    BuiltinTheme::Slate => "Dark · blue and cyan",
                    BuiltinTheme::Paper => "Light · warm paper and purple",
                    BuiltinTheme::CatppuccinMocha => "Dark · Catppuccin pastels",
                    BuiltinTheme::CatppuccinLatte => "Light · Catppuccin, darker text accents",
                    BuiltinTheme::Dracula => "Dark · vivid purple, cyan, pink and orange",
                }
                .into(),
                theme: Ok(Theme::builtin(builtin, color)),
            })
            .collect()
    }
}

/// A theme paired with the name the application can save and restore.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeSelection {
    /// Choice name used to restore the selection when the picker reopens.
    pub name: String,
    /// Resolved palette and display settings to apply to the interface.
    pub theme: Theme,
}

/// A request for the host to update the active theme during or after a picker session.
#[derive(Clone, Debug, PartialEq)]
pub enum ThemePickerResult {
    /// Apply the focused choice temporarily while the picker stays open.
    Preview(ThemeSelection),
    /// Keep the chosen theme and save its name if the application persists preferences.
    Accept(ThemeSelection),
    /// Restore the exact selection supplied when the picker opened.
    Cancel(ThemeSelection),
}
impl ThemePickerResult {
    /// Borrow the selection to apply, including the original selection on cancellation.
    pub fn selection(&self) -> &ThemeSelection {
        match self {
            Self::Preview(s) | Self::Accept(s) | Self::Cancel(s) => s,
        }
    }
    /// Return `true` for acceptance or cancellation. A preview keeps the session open.
    pub fn finished(&self) -> bool {
        !matches!(self, Self::Preview(_))
    }
}

struct PickerError {
    details: String,
    summary: Option<String>,
}

impl PickerError {
    fn for_width(&self, width: u16) -> &str {
        if self.details.width() > usize::from(width) {
            return self.summary.as_deref().unwrap_or(&self.details);
        }
        &self.details
    }
}

/// Choice focus previews a palette; cancellation restores the exact opening snapshot.
/// The host applies messages to its theme and refreshes any cached styled content.
pub struct ThemePicker {
    dialog: ChoiceDialog<String>,
    choices: Vec<ThemeChoice>,
    original: ThemeSelection,
    error: Option<PickerError>,
    palette: Option<PalettePreview>,
}
/// Pane ID used by the theme picker for layout and focus.
pub const THEMES: PaneId = PaneId("themes");

impl ThemePicker {
    /// Describe the `themes` list pane with a minimum size of 20 columns by 6 rows
    /// and a default floating size of 104 columns by 24 rows.
    pub fn spec() -> crate::layout::PaneSpec {
        use crate::layout::*;
        PaneSpec {
            name: "themes".to_owned().into(),
            id: THEMES,
            kind: crate::focus::Kind::List,
            minimum: ratatui::layout::Size::new(20, 6),
            widget: WidgetSettings::default(),
            defaults: PanePatch {
                title: Some("Themes".to_owned().into()),
                floating: FloatingPatch {
                    width: Some(104.into()),
                    height: Some(24.into()),
                    ..Default::default()
                },
                ..Default::default()
            },
        }
    }
    /// Draw the configured pane using the area, focus state and theme in `presentation`.
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        settings: &crate::layout::PaneSettings,
        presentation: crate::pane::Presentation,
    ) {
        let mut pane = presentation.pane(settings);
        let theme = presentation
            .theme
            .with_interface_style(super::InterfaceStyle::Classic);
        let title = self.dialog.title.clone();
        if self.is_session_picker() {
            pane = pane.with_title(&title);
            if presentation.area.width >= 36 {
                pane = pane.title_right(theme.line("j/k preview", Role::Muted));
            }
        }
        pane.with_widget(self).draw(frame, presentation.area, theme);
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn original(&self) -> ThemeSelection {
        self.original.clone()
    }

    /// Focus `current.name` and keep `current` for cancellation. Return an error
    /// if choice names repeat or the current name is absent.
    pub fn new(choices: Vec<ThemeChoice>, current: ThemeSelection) -> Result<Self, &'static str> {
        Self::build(choices, current, "Themes", None)
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn styles(current: ThemeSelection) -> Self {
        let choices = super::InterfaceStyle::ALL
            .into_iter()
            .map(|style| ThemeChoice {
                name: style.name().to_owned(),
                description: style.description().to_owned(),
                theme: Ok(current.theme.with_interface_style(style)),
            })
            .collect();
        let selected = current.theme.interface_style().name();
        Self::build(choices, current, "Interface style", Some(selected))
            .expect("Every interface style has a unique choice")
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn backgrounds(
        current: ThemeSelection,
        image: Option<crate::graphics::Mode>,
    ) -> Self {
        use super::Background::*;
        use crate::graphics::Mode;
        let hint = match image {
            Some(Mode::Text) => "Enable the image with :graphics kitty",
            Some(Mode::Unavailable) => "Requires a Kitty-compatible terminal",
            _ => "Show your PNG with Kitty graphics",
        };
        let choices = [
            (Default, "Use the style's own background"),
            (Gradient, "Shade the space between panes"),
            (Image, hint),
        ]
        .into_iter()
        .filter(|(kind, _)| *kind != Image || image.is_some())
        .map(|(kind, description)| ThemeChoice {
            name: kind.name().into(),
            description: description.into(),
            theme: Ok(current.theme.with_background(kind)),
        })
        .collect();
        let selected = current.theme.background_style().name();
        Self::build(choices, current, "Background", Some(selected))
            .expect("The current backdrop is available")
    }

    pub(crate) fn is_session_picker(&self) -> bool {
        self.palette.is_none()
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn session_size(&self) -> crate::render::Size {
        let names = self
            .choices
            .iter()
            .map(|choice| choice.name.width())
            .max()
            .unwrap_or(0);
        let descriptions = self
            .choices
            .iter()
            .map(|choice| choice.description.width())
            .max()
            .unwrap_or(0);
        // Include the frame, horizontal insets and gap between columns.
        crate::render::Size::new(
            (names + descriptions + 6) as u16,
            self.choices.len() as u16 + 2,
        )
    }

    fn build(
        choices: Vec<ThemeChoice>,
        current: ThemeSelection,
        title: &'static str,
        preview: Option<&str>,
    ) -> Result<Self, &'static str> {
        let mut picker = Picker::new(
            choices
                .iter()
                .map(|c| Item::new(c.name.clone(), &c.name, &c.description))
                .collect(),
        )?;
        let selected = preview.unwrap_or(&current.name).to_owned();
        if !picker.rows.select(&selected) {
            return Err("Current theme must be present in the theme choices");
        }
        let table = choices_table(&choices);
        Ok(Self {
            dialog: ChoiceDialog::new(THEMES, title, picker, table),
            choices,
            original: current,
            error: None,
            palette: preview.is_none().then(PalettePreview::default),
        })
    }
    /// Borrow the focused name, even for an unavailable theme, or `None` if no rows match.
    pub fn selected(&self) -> Option<&str> {
        self.dialog.picker.rows.current().map(String::as_str)
    }
    /// Borrow the full load or save error, if any, even when the pane shows a shorter message.
    pub fn error(&self) -> Option<&str> {
        self.error.as_ref().map(|error| error.details.as_str())
    }
    /// The lowest measurable accent contrast in the selected theme; never blocks acceptance.
    pub fn warning(&self) -> Option<String> {
        self.palette.as_ref()?;
        let choice = self
            .choices
            .iter()
            .find(|c| Some(c.name.as_str()) == self.selected())?;
        let theme = choice.theme.as_ref().ok()?;
        let warning = theme
            .palette()
            .contrast_warnings()
            .into_iter()
            .min_by(|a, b| a.ratio.total_cmp(&b.ratio))?;
        Some(format!(
            "Low contrast: {} on {} ({:.2}:1; recommended {}:1). You can still select this theme.",
            warning.accent,
            warning.surface,
            warning.ratio,
            super::Palette::ACCENT_CONTRAST
        ))
    }
    /// Keep the picker open when the host cannot save an accepted choice.
    pub fn set_error(&mut self, error: impl Into<String>) {
        self.error = Some(PickerError {
            details: error.into(),
            summary: None,
        });
    }
    /// Clear and draw a focused, centered picker up to 104 columns wide and 24 rows high.
    pub fn render_floating(&mut self, frame: &mut Frame, theme: Theme) {
        let area = pane::clear_overlay(
            frame,
            frame.area(),
            Placement::Center {
                width: 104,
                height: 24,
            },
        );
        Pane::new("Themes")
            .focused(true)
            .with_widget(self)
            .draw(frame, area, theme);
    }
    pub(crate) fn selection(&mut self) -> Option<ThemeSelection> {
        self.error = None;
        let name = self.dialog.picker.rows.current()?;
        let choice = self.choices.iter().find(|choice| &choice.name == name)?;
        match &choice.theme {
            Ok(theme) if self.is_session_picker() => Some(ThemeSelection {
                name: self.original.name.clone(),
                theme: *theme,
            }),
            Ok(theme) => Some(ThemeSelection {
                name: name.clone(),
                theme: theme
                    .with_interface_style(self.original.theme.interface_style())
                    .with_background(self.original.theme.background_style()),
            }),
            Err(error) => {
                let source = &error.source;
                let summary = Path::new(&source.name).file_name().map(|name| {
                    format!(
                        "{}:{}:{}\n{}",
                        name.to_string_lossy(),
                        source.line,
                        source.column,
                        error.message
                    )
                });
                self.error = Some(PickerError {
                    details: error.to_string(),
                    summary,
                });
                None
            }
        }
    }
}
impl Widget for ThemePicker {
    type Settings = ();
    type Message = ThemePickerResult;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        Widget::context(&self.dialog, pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = self.dialog.bindings(pane);
        let (next, previous) = if self.is_session_picker() {
            ("Preview next choice", "Preview previous choice")
        } else {
            ("Preview next theme", "Preview previous theme")
        };
        bindings.extend(
            [
                Binding::new(vec![Key::ctrl('j')], Action::Down, next),
                Binding::new(vec![Key::ctrl('k')], Action::Up, previous),
            ]
            .map(|b| {
                b.pane(pane)
                    .command_scope(crate::keys::CommandScope::Pane)
                    .modes(&[crate::focus::Mode::Normal, crate::focus::Mode::Filter])
            }),
        );
        if self.is_session_picker() {
            return bindings;
        }
        bindings.extend(
            [
                Binding::new(
                    vec![Key::code(KeyCode::PageDown)],
                    Action::Custom("themePaletteDown"),
                    "Scroll palette down",
                ),
                Binding::new(
                    vec![Key::code(KeyCode::PageUp)],
                    Action::Custom("themePaletteUp"),
                    "Scroll palette up",
                ),
            ]
            .map(|b| {
                b.pane(pane)
                    .command_scope(crate::keys::CommandScope::Pane)
                    .modes(&[crate::focus::Mode::Normal, crate::focus::Mode::Filter])
            }),
        );
        bindings
    }
    fn render(&mut self, frame: &mut Frame, mut view: View) {
        let notice = self
            .error
            .as_ref()
            .map(|error| (error.for_width(view.area.width).to_owned(), Role::Negative))
            .or_else(|| self.warning().map(|text| (text, Role::Warning)));
        if let Some((text, role)) = notice {
            let height = view.area.height.min(3);
            let area = Rect::new(
                view.area.x,
                view.area.bottom() - height,
                view.area.width,
                height,
            );
            view.area.height -= height;
            frame.render_widget(
                Paragraph::new(text)
                    .style(view.theme.style(role))
                    .wrap(Wrap { trim: false }),
                area,
            );
        }
        let Some(palette) = &mut self.palette else {
            return Widget::render(&mut self.dialog, frame, view);
        };
        let area = if view.area.width >= 96 {
            let width = view.area.width / 3;
            let area = Rect::new(
                view.area.right() - width,
                view.area.y,
                width,
                view.area.height,
            );
            view.area.width = view.area.width.saturating_sub(width + 1);
            area
        } else {
            let height = palette
                .preferred_height(view.area.width)
                .min(view.area.height.saturating_sub(5));
            let area = Rect::new(
                view.area.x,
                view.area.bottom() - height,
                view.area.width,
                height,
            );
            view.area.height -= height;
            area
        };
        let selected = self
            .choices
            .iter()
            .find(|c| Some(&c.name) == self.dialog.picker.rows.current());
        palette.render(frame, area, selected, view.theme);
        Widget::render(&mut self.dialog, frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        if self
            .palette
            .as_mut()
            .is_some_and(|palette| palette.event(&event))
        {
            return Outcome::Handled;
        }
        let before = self.selected().map(str::to_owned);
        let event = match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => return Outcome::Ignored,
            Event::Key(key) if key.modifiers == KeyModifiers::CONTROL => match key.code {
                KeyCode::Char('j') => Event::Action(Action::Down, 1),
                KeyCode::Char('k') => Event::Action(Action::Up, 1),
                _ => Event::Key(key),
            },
            event => event,
        };
        match self.dialog.event(event, now) {
            Outcome::Message(ChoiceResult::Close) => {
                Outcome::Message(ThemePickerResult::Cancel(self.original.clone()))
            }
            Outcome::Message(ChoiceResult::Accept(_)) => {
                self.selection().map_or(Outcome::Handled, |s| {
                    Outcome::Message(ThemePickerResult::Accept(s))
                })
            }
            Outcome::Ignored => Outcome::Ignored,
            _ if before.as_deref() != self.selected() => {
                self.selection().map_or(Outcome::Handled, |s| {
                    Outcome::Message(ThemePickerResult::Preview(s))
                })
            }
            _ => Outcome::Handled,
        }
    }
}
fn choices_table(choices: &[ThemeChoice]) -> Table<String> {
    Table::new(
        vec![
            Column::content("Theme", |c: &ThemeChoice| c.name.clone().into())
                .role(Role::Text)
                .unsortable(),
            Column::cell("Description", |c: &ThemeChoice| {
                if c.theme.is_err() {
                    crate::table::Cell::new("Unavailable", Role::Negative)
                } else {
                    crate::table::Cell::new(c.description.clone(), Role::Muted)
                }
            })
            .unsortable(),
        ],
        choices
            .iter()
            .map(|c| (c.name.clone(), c.clone()))
            .collect(),
        None,
    )
    .expect("Theme picker validates unique names")
    .without_header()
}

#[cfg(all(test, feature = "layout-config"))]
#[test]
fn style_picker_fits_every_builtin_name_and_description() {
    let theme = Theme::new(true);
    let mut picker = ThemePicker::styles(ThemeSelection {
        name: "terminal".into(),
        theme,
    });
    let size = picker.session_size();
    let mut surface = crate::render::Surface::new(size.width, size.height);
    surface.draw(|frame| {
        Pane::new("Interface style")
            .focused(true)
            .with_widget(&mut picker)
            .draw(frame, frame.area(), theme);
    });
    let text = surface.text();
    for style in super::InterfaceStyle::ALL {
        assert!(
            text.lines()
                .any(|row| row.contains(style.name()) && row.contains(style.description())),
            "{text}"
        );
    }
}
