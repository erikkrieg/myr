//! Domain-independent terminal interaction and presentation components.
//!
//! Applications own data, routes, validation and persistence. This crate owns
//! pane focus, input modes, selection, key discovery and terminal rendering.
//!
//! Start with a custom [`Widget`] inside a [`pane::Pane`]. Keep its presentation
//! state in your host and let [`terminal::run`] restore the terminal on exit.
//!
//! ```
//! use myr::{Widget, ratatui::{Frame, widgets::Paragraph}, widget::View};
//! struct Greeting(String);
//! impl Widget for Greeting {
//!     type Settings = ();
//!     type Message = std::convert::Infallible;
//!     fn render(&mut self, frame: &mut Frame, view: View) {
//!         frame.render_widget(Paragraph::new(self.0.as_str()), view.area);
//!     }
//!     fn configure(&mut self, _: &()) {}
//! }
//! let widget = Greeting("Hello".into());
//! let pane = myr::pane::Pane::new("greeting").with_widget(widget);
//! ```
//!
//! The `layout-config` feature adds parsed configuration and scoped editing;
//! `derive` forwards a widget implementation; `json5` adds syntax highlighting;
//! `period-picker` adds a date-range form. All are optional.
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
