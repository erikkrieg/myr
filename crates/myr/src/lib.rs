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
pub mod activation;
#[cfg(feature = "layout-config")]
mod animation;
pub mod button;
pub mod chart;
pub mod choice;
pub mod clipboard;
pub mod commands;
pub mod editor;
pub mod file_browser;
pub mod flow;
pub mod focus;
pub mod form;
pub mod help;
pub mod history;
pub mod input;
pub mod input_area;
pub mod interaction;
#[cfg(feature = "json5")]
pub mod json5;
pub mod keys;
pub mod layout;
pub mod loading;
pub mod logs;
pub mod navigation;
pub mod pane;
pub mod pane_hotkeys;
pub mod picker;
pub mod picker_view;
pub mod request;
pub mod screen;
pub mod screen_navigation;
pub mod scroll;
pub mod selection;
pub mod table;
pub mod terminal;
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
