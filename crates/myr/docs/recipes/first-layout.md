# Add an embedded layout

[Documentation](../guide.md) / Recipes / First layout

**Move your pane title and screen arrangement into `.myr`.** Start with the
`hello-myr` application from [Your first Myr app](../getting-started.md).

<details>
<summary>Table of contents</summary>

- [Enable configuration](#enable-configuration)
- [Define the pane and screen](#define-the-pane-and-screen)
- [Connect the layout to your widget](#connect-the-layout-to-your-widget)
- [Run and change the layout](#run-and-change-the-layout)

</details>

## Enable configuration

Add `features` to your existing dependency, keeping its Git URL and revision:

```toml
[dependencies.myr]
git = "ssh://git@github.com/erikkrieg/myr.git"
rev = "5423b25273a187a0717c38236673341749156523"
features = ["layout-config"]
```

## Define the pane and screen

Create `src/app.myr` beside `src/main.rs`:

```text
pane greeting { title: 'welcome' }
screen home [greeting]
```

| Name | Meaning |
| --- | --- |
| `greeting` | Stable pane name shared by Rust and the layout file |
| `welcome` | Visible title; changing it does not change pane identity |
| `home` | Screen containing a one-cell grid with that pane |

## Connect the layout to your widget

Replace `src/main.rs` with the program below. It registers the pane, resolves the
embedded file, and renders a retained `Greeting` widget into the resulting layout.

<details>
<summary><strong>Complete src/main.rs</strong></summary>

```rust
use myr::{
    Widget,
    crossterm::event::{Event, KeyCode, KeyEventKind},
    focus::{Kind, PaneId},
    layout::{self, Overrides, PaneCatalog, PanePatch, PaneSpec, WidgetSettings},
    pane::Presentation,
    ratatui::{Frame, layout::Size, widgets::Paragraph},
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::View,
};

const GREETING: PaneId = PaneId("greeting");
struct Greeting(String);
impl Widget for Greeting {
    type Settings = ();
    type Message = std::convert::Infallible;
    fn render(&mut self, frame: &mut Frame, view: View) {
        frame.render_widget(
            Paragraph::new(view.theme.line(&self.0, Role::Text)),
            view.area,
        );
    }
    fn configure(&mut self, _: &()) {}
}
struct App {
    layout: layout::Layout,
    settings: layout::PaneSettings,
    greeting: Greeting,
    finished: bool,
}
impl App {
    fn definition() -> Result<layout::ApplicationDefinition, Box<dyn std::error::Error>> {
        let catalog = PaneCatalog::new(vec![PaneSpec {
            name: "greeting".to_owned().into(),
            id: GREETING,
            kind: Kind::Display,
            minimum: Size::new(20, 5),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        }])?;
        Ok(layout::parse("app.myr", include_str!("app.myr"))?.application(&catalog)?)
    }
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let config = Self::definition()?.resolve(&Overrides::default())?;
        let screen = config.screen("home").ok_or("Missing home screen")?;
        Ok(Self {
            layout: screen.layout().clone(),
            settings: screen
                .pane(GREETING)
                .ok_or("Missing greeting pane")?
                .clone(),
            greeting: Greeting("Hello from Myr".into()),
            finished: false,
        })
    }
}
impl Application for App {
    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let theme = Theme::new(true);
        let targets = match self.layout.select(area.as_size()).targets(area) {
            Ok(targets) => targets,
            Err(_) => {
                frame.render_widget(Paragraph::new("Resize to at least 20 × 5"), area);
                return;
            }
        };
        for target in targets {
            Presentation {
                area: target.area,
                screen: area,
                focused: true,
                active: true,
                theme,
            }
            .pane(&self.settings)
            .with_widget(&mut self.greeting)
            .draw(frame, target.area, theme);
        }
    }
    fn event(&mut self, event: Event) -> bool {
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
            && matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
        {
            self.finished = true;
        }
        false
    }
    fn finished(&self) -> bool {
        self.finished
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    terminal::run(&mut App::new()?)?;
    Ok(())
}
```

</details>

The catalog is the connection between the file and your application. It declares
the pane's identity, capabilities, minimum size, and settings contract. The file
chooses its presentation and placement; it does not instantiate arbitrary Rust types.

`Greeting` has no widget-specific settings or messages. Its text remains in Rust.
The pane's title and border are separate from the widget's settings.

## Run and change the layout

```sh
cargo run
```

You should see **welcome** on the border and **Hello from Myr** inside. A terminal
smaller than 20 × 5 shows a resize message. Press <kbd>q</kbd> or <kbd>Esc</kbd> to exit.

Change the title in `src/app.myr` to `hello`, save, and run `cargo run` again. The
border changes while the widget content stays the same.

> [!NOTE]
> `include_str!` embeds this file at compile time. These app defaults ship in your
> binary; changing them requires a rebuild. User overrides are separate files
> loaded at runtime.

Next, [add user configuration and live reload](configuration.md), or learn
[grid syntax and precedence](../layout.md). For completion and diagnostics in
`.myr` files, set up [Neovim](../../../../docs/neovim.md).
