use super::{AppSession, ConfiguredApplication, ScreenFrame};
use crate::{
    actions::{ActionCatalog, ActionDefinition},
    event::{MouseButton, MouseEvent, MouseEventKind},
    focus::{Context, Focus, Mode, PaneId, Target},
    interaction::UtilityPanes,
    keys::{Action, CommandScope, sequence_label},
    layout::PaneControls,
    pane::{Pane, Placement, clear_overlay},
    render::{Frame, Line, Position, Rect},
    request::RefreshTarget,
    scroll::ScrollState,
    theme::{Role, Theme},
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Inspector {
    area: std::cell::Cell<Rect>,
    pressed: Option<MouseButton>,
    prepared: Option<(Rect, Vec<Target>)>,
    bindings: Option<Bindings>,
}

struct Bindings {
    context: Context,
    command: Option<String>,
    lines: Vec<Line<'static>>,
}

impl Bindings {
    fn new(
        context: Context,
        actions: &ActionCatalog,
        command: Option<Action>,
        theme: Theme,
    ) -> Self {
        let prompt = actions.hint_key(Action::Commands);
        let mut lines =
            vec![theme.line(format!("Actions · {}", actions.entries.len()), Role::Strong)];
        lines.extend(
            actions
                .entries
                .iter()
                .map(|entry| action_line(entry, prompt.as_deref(), theme)),
        );
        Self {
            context,
            command: command.and_then(|id| actions.hint_key(id)),
            lines,
        }
    }
}

pub(super) fn configured(
    utilities: &mut UtilityPanes,
    value: Option<&str>,
) -> Option<Box<Inspector>> {
    let enabled = value == Some("1");
    utilities.enable_inspector(enabled);
    enabled.then(Box::default)
}

pub(super) fn observe(ui: &mut AppSession, context: Context, actions: &ActionCatalog) {
    if let Some(inspector) = &mut ui.inspector
        && inspector.prepared.is_some()
        && let Some(command) = &ui.utilities.inspector
    {
        inspector.bindings = Some(Bindings::new(
            context,
            actions,
            command.action,
            ui.runtime.session().theme(),
        ));
    }
}

pub(super) fn mouse(ui: &mut AppSession, mouse: MouseEvent) -> bool {
    let Some(inspector) = &mut ui.inspector else {
        return false;
    };
    let area = inspector.area.get();
    let inside = area.contains(Position::new(mouse.column, mouse.row));
    match mouse.kind {
        MouseEventKind::Down(button) => {
            inspector.pressed = inside.then_some(button);
            if inside
                && button == MouseButton::Left
                && mouse.row == area.y
                && mouse.column < area.x + 4
                && let Some(command) = &mut ui.utilities.inspector
            {
                command.page = None;
            }
            inside
        }
        // Follow the owner of the press across the overlay boundary in either direction.
        MouseEventKind::Drag(button) => inspector.pressed == Some(button),
        MouseEventKind::Up(button) if inspector.pressed == Some(button) => {
            inspector.pressed = None;
            true
        }
        MouseEventKind::Up(_) => false,
        _ => inside,
    }
}

impl Inspector {
    pub(super) fn prepare(&mut self, screen: &ScreenFrame) {
        // Focus omits passive panes. Keep their actual rectangles for this draw only.
        self.prepared = Some((screen.body, screen.panes.fixed_targets().to_vec()));
        self.bindings = None;
    }
}

pub(super) fn draw(app: &mut impl ConfiguredApplication, frame: &mut Frame) {
    let area = draw_prepared(app, frame).unwrap_or_default();
    if let Some(inspector) = &app.session().inspector {
        inspector.area.set(area);
    }
}

fn draw_prepared(app: &mut impl ConfiguredApplication, frame: &mut Frame) -> Option<Rect> {
    let (ui, screens) = app.state();
    let inspector = ui.inspector.as_mut()?;
    let prepared = inspector.prepared.take()?;
    let page = ui.utilities.inspector.as_ref()?.page?;
    if let Some(bindings) = inspector.bindings.take() {
        let controls = ui.screen_controls(screens, "Screen", ());
        return render(frame, &controls, page, prepared, bindings);
    }
    // Some apps reuse their utility catalog across frames.
    let mut controls = app.controls();
    let theme = controls.runtime.session().theme();
    let bindings = match controls.effective_actions(controls.active()) {
        Ok((active, mut actions)) => {
            let command = controls
                .utilities
                .inspector
                .as_ref()?
                .register(&mut actions);
            Bindings::new(active.context, &actions, command, theme)
        }
        Err(_) => Bindings {
            context: controls.context(),
            command: None,
            lines: vec![theme.line("Actions unavailable", Role::Warning)],
        },
    };
    render(frame, &controls, page, prepared, bindings)
}

fn render<W>(
    frame: &mut Frame,
    controls: &PaneControls<'_, W>,
    page: usize,
    (body, fixed): (Rect, Vec<Target>),
    bindings: Bindings,
) -> Option<Rect> {
    let theme = controls.runtime.session().theme();
    let context = bindings.context;
    let focus = controls.host.focus(controls.focus);
    let area = panel_area(
        body.intersection(frame.area()),
        bounds(focus, context.pane),
        context.mode,
    );
    if area.width < 12 || area.height < 4 {
        return None;
    }
    let mut rows = layout_rows(controls, context, &fixed, theme);
    rows.extend(bindings.lines);
    let mut pane = Pane::new("× Inspector");
    if let Some(command) = bindings.command {
        pane = pane.title_right(theme.hint_line(&[(&command, "[N]")]));
    }
    let heading = theme.line(
        format!(
            "{} · {:?} · {}",
            identifier(context.pane.0),
            context.kind,
            controls.input.mode_label(context)
        ),
        Role::Accent,
    );
    clear_overlay(frame, area, Placement::Fill);
    let body = pane.controls(heading).render(frame, area, theme);
    let mut scroll = ScrollState::default();
    scroll.restore_offset(page.saturating_mul(usize::from(body.height)));
    scroll.render_text(frame, body, rows, theme);
    let metrics = scroll.metrics();
    if metrics.overflows() && context.mode != Mode::Command {
        let pages = metrics.total.div_ceil(metrics.visible);
        let current = page.saturating_add(1).min(pages);
        let label = theme.line(format!(" {current}/{pages} "), Role::Muted);
        frame.render_widget(
            label.right_aligned(),
            Rect::new(body.x, body.bottom(), body.width, 1),
        );
    }
    Some(area)
}

fn bounds(focus: &Focus, id: PaneId) -> Option<Rect> {
    focus
        .areas()
        .find_map(|(pane, area)| (pane == id).then_some(area))
}

fn panel_area(mut body: Rect, focused: Option<Rect>, mode: Mode) -> Rect {
    let mut width = (body.width / 2).clamp(44, 64).min(body.width);
    let area = focused.unwrap_or(body);
    let left = area.x.saturating_sub(body.x);
    let right = body.right().saturating_sub(area.right());
    let space = left.max(right);
    // Keep the mode and close command readable if both sides are too narrow.
    if space >= 36 {
        width = width.min(space);
    }
    if left <= right {
        body.x = body.right() - width;
    }
    body.width = width;
    body.height = body.height.saturating_sub(1);
    if mode == Mode::Command {
        body.height = body.height.min(4);
    }
    body
}

fn layout_rows<W>(
    controls: &PaneControls<'_, W>,
    context: Context,
    fixed: &[Target],
    theme: Theme,
) -> Vec<Line<'static>> {
    let size = controls.terminal;
    let screen = controls.screen;
    let layout = screen.layout();
    let source = screen.layout_source();
    let mut rows = vec![theme.line(
        format!(
            "{} · {}×{} · default grid {}:{}",
            identifier(screen.name()),
            size.width,
            size.height,
            source.line,
            source.column
        ),
        Role::Text,
    )];
    if let Some(settings) = screen.pane(context.pane) {
        rows.push(theme.line(
            format!(
                "border {:?} · focus {:?}",
                settings.border.layer, settings.focusable.layer
            ),
            Role::Muted,
        ));
    }
    for pane in layout.availability(size) {
        let id = pane.target.id;
        let floating = controls.host.floating() == Some(id);
        let area = if floating {
            bounds(controls.host.focus(controls.focus), id)
        } else {
            fixed.iter().find(|t| t.id == id).map(|t| t.area)
        };
        let status = if let Some(area) = area.filter(|rect| !rect.is_empty()) {
            let placement = if floating { "float" } else { "grid" };
            let passive = if pane.target.focusable {
                ""
            } else {
                " · passive"
            };
            format!(
                "{placement} {}×{} @ {},{}{passive}",
                area.width, area.height, area.x, area.y
            )
        } else if !controls.focus.is_available(id) {
            "hidden · unavailable".into()
        } else if layout.floating().any(|target| target.id == id) {
            "hidden · closed float".into()
        } else if !pane.in_grid {
            "hidden · other grid".into()
        } else {
            "hidden · no area".into()
        };
        let (marker, role) = if id == context.pane {
            ("*", Role::Accent)
        } else {
            (" ", Role::Text)
        };
        rows.push(Line::from(vec![
            theme.span(format!("{marker} {}  ", identifier(id.0)), role),
            theme.span(status, Role::Muted),
        ]));
    }
    rows
}

// Labels, titles, source names and settings can all contain application data.
fn identifier(name: &str) -> &str {
    if name
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
    {
        name
    } else {
        "<id>"
    }
}

fn action_line(entry: &ActionDefinition, prompt: Option<&str>, theme: Theme) -> Line<'static> {
    let name = match entry.action {
        Action::Custom(name) => identifier(name).to_owned(),
        Action::FocusPane(PaneId(id)) => format!("FocusPane {}", identifier(id)),
        Action::Refresh(RefreshTarget::Pane(PaneId(id))) => format!("Refresh {}", identifier(id)),
        action => format!("{action:?}"),
    };
    let mut line = theme.line(name, Role::Text);
    for shortcut in &entry.shortcuts {
        line.spans.push(theme.span(
            format!("  {}", sequence_label(&shortcut.keys)),
            Role::Keybind,
        ));
    }
    if let (Some(command), Some(prompt)) = (&entry.command, prompt) {
        line.spans.push(theme.span(
            format!("  {prompt}{}", identifier(command.name)),
            Role::Keybind,
        ));
    }
    let scope = match entry.scope {
        CommandScope::Application => "  App",
        CommandScope::Screen => "  Screen",
        CommandScope::Pane => "  Pane",
    };
    line.spans.push(theme.span(scope, Role::Muted));
    line
}
