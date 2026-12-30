//! Domain-independent terminal interaction and presentation components.
//!
//! Applications own data, routes, validation and persistence. This crate owns
//! pane focus, input modes, selection, key discovery and terminal rendering.
//!
//! # Choose an application interface
//!
//! - `App` with `layout-config` for a screen of widgets with built-in Help,
//!   commands and live settings. Register a widget and call `App::run`.
//! - [`terminal::Program`] for a small keyboard app or display. Start with
//!   `draw` and add `mode` and `update` as needed.
//! - `terminal::ConfiguredApplication` with `layout-config` for routing or custom
//!   drawing. Implement `session`, `state`, `controls`, `render` and `message`.
//!   `terminal::run` binds configured widgets and handles live settings.
//! - [`terminal::Application`] for raw events or a custom input protocol.
//!   Configured applications already implement this trait.
//!
//! # Default features
//!
//! No optional features are enabled. Rust layouts, [`layout::SettingsContract::new`],
//! [`pane::PaneHost`], [`interaction::InputDispatcher`] and [`terminal::run`] are
//! available directly. Use [`render`] for drawing and [`event`] for input.
//!
//! This host retains a [`widget::Widget`] and builds its [`pane::Pane`] each frame.
//! The in-memory backend exercises one draw without taking over a terminal.
//!
//! ```
//! use myr::{Widget, pane::Pane,
//!     render::{Frame, Surface, Paragraph},
//!     terminal::Program, widget::View};
//! struct Greeting(String);
//! impl Widget for Greeting {
//!     type Settings = ();
//!     type Message = std::convert::Infallible;
//!     fn render(&mut self, frame: &mut Frame, view: View) {
//!         frame.render_widget(Paragraph::new(self.0.as_str()), view.area);
//!     }
//!     fn configure(&mut self, _: &()) {}
//! }
//! struct Host { greeting: Greeting }
//! impl Program for Host {
//!     fn draw(&mut self, frame: &mut Frame) {
//!         let theme = self.theme();
//!         Pane::new("Greeting").with_widget(&mut self.greeting)
//!             .draw(frame, frame.area(), theme);
//!     }
//! }
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let mut host = Host { greeting: Greeting("Hello".into()) };
//!     let mut terminal = Surface::new(32, 5);
//!     terminal.draw(|frame| host.draw(frame));
//!     assert!(terminal.text().contains("Hello"));
//!     // Use host.run()? for an interactive terminal.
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
//! - `kitty` lets the terminal runner display images from [`graphics::Graphic`].
//! - `kitty-zlib` adaptively compresses large Kitty uploads.
//! - `draw-2d` adds an RGB canvas for drawing into an image.
//! - `draw-3d` adds an orthographic camera and depth-tested geometry to that canvas.
//! - `period-picker` adds `period::PeriodPicker` and its calendar types.
pub mod actions;
/// Schedule a delayed action that the event loop can replace or cancel before it fires.
pub mod activation;
#[cfg(feature = "layout-config")]
mod app;
#[cfg(feature = "layout-config")]
pub use app::App;
#[cfg(feature = "layout-config")]
mod animation;
/// Add a focusable button to a form or a row of action buttons to a widget.
pub mod button;
pub mod chart;
pub mod choice;
pub mod clipboard;
/// Define named actions and aliases, complete command input and extract arguments.
pub mod commands;
/// Keep a temporary text draft across external editor launches and retries.
pub mod editor;
pub mod event;
pub mod file_browser;
pub mod flow;
/// Track the active pane and input mode across directional moves and floating panes.
pub mod focus;
/// Edit field drafts and pass submissions to the host for validation and saving.
pub mod form;
pub mod graphics;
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
pub mod perf;
pub mod persistence;
/// Rank items by fuzzy matches on labels and search terms while preserving item IDs.
pub mod picker;
/// Render picker results, optional previews and single-choice lists.
pub mod picker_view;
pub mod render;
/// Track requests, reject stale results and run replaceable reads off the UI thread.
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
/// Display and search text using lines and scroll state borrowed from the application.
pub mod text;
pub mod theme;

/// Direct terminal access for applications that need backend-specific commands.
/// See [`event`] for the input types shared across Myr’s APIs.
pub use crossterm;
/// Direct access for applications that also use Ratatui widgets. See [`render`]
/// for the types shared across Myr’s drawing APIs.
pub use ratatui;

#[cfg(feature = "period-picker")]
pub mod period;

pub mod widget;
#[cfg(feature = "derive")]
pub use myr_macros::Widget;
pub use widget::Widget;

pub mod confirmation;
