//! Domain-independent terminal interaction and presentation components.
//!
//! Applications own data, routes, validation and persistence. This crate owns
//! pane focus, input modes, selection, key discovery and terminal rendering.
//!
//! # Default features
//!
//! No optional features are enabled. Rust layouts, [`layout::SettingsContract::new`],
//! [`pane::PaneHost`], [`interaction::InputDispatcher`] and [`terminal::run`] are
//! available directly. Use the re-exported [`ratatui`] and [`crossterm`] types
//! at these boundaries.
//!
//! This host retains a [`widget::Widget`] and builds its [`pane::Pane`] each frame.
//! The in-memory backend exercises one draw without taking over a terminal.
//!
//! ```
//! use myr::{Widget, crossterm::event::{Event, KeyCode}, pane::Pane,
//!     ratatui::{Frame, Terminal, backend::TestBackend, widgets::Paragraph},
//!     terminal::{self, Application}, theme::Theme, widget::View};
//! struct Greeting(String);
//! impl Widget for Greeting {
//!     type Settings = ();
//!     type Message = std::convert::Infallible;
//!     fn render(&mut self, frame: &mut Frame, view: View) {
//!         frame.render_widget(Paragraph::new(self.0.as_str()), view.area);
//!     }
//!     fn configure(&mut self, _: &()) {}
//! }
//! struct Host { greeting: Greeting, done: bool }
//! impl Application for Host {
//!     fn draw(&mut self, frame: &mut Frame) {
//!         let theme = self.theme();
//!         Pane::new("Greeting").with_widget(&mut self.greeting)
//!             .draw(frame, frame.area(), theme);
//!     }
//!     fn event(&mut self, event: Event) -> bool {
//!         self.done |= matches!(event, Event::Key(key) if key.code == KeyCode::Esc);
//!         self.done
//!     }
//!     fn finished(&self) -> bool { self.done }
//!     fn theme(&self) -> Theme { Theme::new(false) }
//! }
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let mut host = Host { greeting: Greeting("Hello".into()), done: false };
//!     let mut terminal = Terminal::new(TestBackend::new(32, 5))?;
//!     terminal.draw(|frame| terminal::draw(&mut host, frame))?;
//!     let content = terminal.backend().buffer().content();
//!     let text: String = content.iter().map(|cell| cell.symbol()).collect();
//!     assert!(text.contains("Hello"));
//!     assert!(terminal::dispatch(&mut host, Event::Key(KeyCode::Esc.into())));
//!     assert!(host.finished());
//!     Ok(())
//! }
//! ```
//!
//! # Optional features
//!
//! - `layout-config` adds `layout::parse`, Serde settings, `layout::ConfigSession`,
//!   `Application::configuration`, live reload and scoped editing.
//! - `derive` adds `#[derive(myr::Widget)]` for a struct with one `#[widget]` field.
//! - `json5` adds `myr::json5` highlighting independently of layout parsing.
//! - `period-picker` adds `period::PeriodPicker` and its calendar types.
pub mod actions;
/// Schedule a delayed action that the event loop can replace or cancel before it fires.
pub mod activation;
#[cfg(feature = "layout-config")]
mod animation;
/// Add a focusable button to a form or a row of action buttons to a widget.
pub mod button;
/// Draw horizontal bars at eighth-cell precision with Unicode block characters.
pub mod chart;
pub mod choice;
pub mod clipboard;
/// Define named actions and aliases, complete command input and extract arguments.
pub mod commands;
/// Keep a temporary text draft across external editor launches and retries.
pub mod editor;
pub mod file_browser;
pub mod flow;
/// Track the active pane and input mode across directional moves and floating panes.
pub mod focus;
/// Edit field drafts and pass submissions to the host for validation and saving.
pub mod form;
/// Build searchable, scrollable help from the current key bindings and commands.
pub mod help;
pub mod history;
/// Edit single-line and multiline text with cursor movement by Unicode grapheme.
pub mod input;
/// Place command prompts, filters and completion lists within a pane or screen.
pub mod input_area;
pub mod interaction;
#[cfg(feature = "json5")]
pub mod json5;
/// Map key sequences and optional repeat counts to actions in the active input context.
pub mod keys;
pub mod layout;
/// Show loading, refresh and failure status for a resource.
pub mod loading;
pub mod logs;
/// Keep each screen visit's state when moving back and forward through history.
pub mod navigation;
/// Frame widgets with titles and footers. Retain panes as their placement changes.
pub mod pane;
pub mod pane_hotkeys;
/// Rank items by fuzzy matches on labels and search terms while preserving item IDs.
pub mod picker;
/// Render picker results, optional previews and single-choice lists.
pub mod picker_view;
/// Track pending requests and reject stale results while the host performs I/O.
pub mod request;
/// Define typed routes, resolve destinations and navigate between screens.
pub mod screen;
/// Render screen links with hotkeys and mouse targets for specific routes.
pub mod screen_navigation;
/// Track the visible rows of scrollable content and draw a scrollbar when needed.
pub mod scroll;
/// Move the row cursor and select ranges. Marks follow row IDs through filters and sorts.
pub mod selection;
/// Build interactive tables with typed sort keys, filters and row selection.
pub mod table;
/// Run the terminal event loop, draw frames and hand off to external commands.
pub mod terminal;
/// Display scrollable text using lines and scroll state borrowed from the application.
pub mod text;
pub mod theme;

pub use crossterm;
pub use ratatui;

#[cfg(feature = "period-picker")]
pub mod period;

pub mod widget;
#[cfg(feature = "derive")]
pub use myr_macros::Widget;
pub use widget::Widget;

pub mod confirmation;
