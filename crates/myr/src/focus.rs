pub use myr_layout::NavigationKeys;
use ratatui::layout::{Position, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PaneId(pub &'static str);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Pane,
    Insert,
    Visual,
    Filter,
    Command,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Pane => "PANE",
            Self::Insert => "INSERT",
            Self::Visual => "VISUAL ROW",
            Self::Filter => "FILTER",
            Self::Command => "COMMAND",
        }
    }
    pub fn is_text(self) -> bool {
        matches!(self, Self::Insert | Self::Filter | Self::Command)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rows,
    List,
    Input,
    Button,
    Preview,
    Display,
}
impl Kind {
    fn supports(self, mode: Mode) -> bool {
        matches!(mode, Mode::Normal | Mode::Pane)
            || match self {
                Self::Rows => matches!(mode, Mode::Visual | Mode::Filter),
                Self::List => mode == Mode::Filter,
                Self::Input => matches!(mode, Mode::Insert | Mode::Command),
                Self::Button | Self::Preview | Self::Display => false,
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    pub pane: PaneId,
    pub kind: Kind,
    pub mode: Mode,
}

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub id: PaneId,
    pub kind: Kind,
    pub area: Rect,
    /// Pane focus policy, independent of the widget kind.
    pub focusable: bool,
}
impl Target {
    pub fn new(id: PaneId, kind: Kind) -> Self {
        Self {
            id,
            kind,
            area: Rect::default(),
            focusable: true,
        }
    }
    pub fn with_focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug)]
struct Scope {
    targets: Vec<Target>,
    active: usize,
    mode: Mode,
}
impl Scope {
    fn new(mut targets: Vec<Target>, active: PaneId, mode: Mode) -> Result<Self, &'static str> {
        if targets
            .iter()
            .enumerate()
            .any(|(i, p)| targets[..i].iter().any(|q| p.id == q.id))
        {
            return Err("Duplicate pane identity in focus scope");
        }
        let requested = targets
            .iter()
            .find(|target| target.id == active)
            .ok_or("Focus target is missing")?;
        let active = if requested.focusable {
            active
        } else {
            targets
                .iter()
                .find(|target| target.focusable)
                .ok_or("Focus scope needs at least one focusable target")?
                .id
        };
        targets.retain(|target| target.focusable);
        let index = targets
            .iter()
            .position(|p| p.id == active)
            .ok_or("Focus target is missing")?;
        if !targets[index].kind.supports(mode) {
            return Err("Pane does not support this mode");
        }
        Ok(Self {
            targets,
            active: index,
            mode,
        })
    }
}

/// Floating tasks push a scope; passive overlays never take focus.
#[derive(Clone, Debug)]
pub struct Focus {
    scopes: Vec<Scope>,
    navigation_keys: Option<NavigationKeys>,
}
impl Focus {
    pub fn new(targets: Vec<Target>, active: PaneId) -> Result<Self, &'static str> {
        Ok(Self {
            scopes: vec![Scope::new(targets, active, Mode::Normal)?],
            navigation_keys: None,
        })
    }
    pub(crate) fn navigation_keys(&self) -> Option<NavigationKeys> {
        self.navigation_keys
    }
    pub(crate) fn apply_navigation_keys(&mut self, keys: NavigationKeys) {
        if self.navigation_keys != Some(keys) {
            let initial = self.navigation_keys.is_none();
            self.navigation_keys = Some(keys);
            if !initial || keys == NavigationKeys::EscapeEnter {
                self.set_mode(if keys == NavigationKeys::EscapeEnter {
                    Mode::Pane
                } else {
                    Mode::Normal
                });
            }
        }
    }
    fn scope(&self) -> &Scope {
        self.scopes.last().expect("Root focus scope")
    }
    fn scope_mut(&mut self) -> &mut Scope {
        self.scopes.last_mut().expect("Root focus scope")
    }
    pub fn context(&self) -> Context {
        let scope = self.scope();
        let target = scope.targets[scope.active];
        Context {
            pane: target.id,
            kind: target.kind,
            mode: scope.mode,
        }
    }
    pub fn is_focused(&self, id: PaneId) -> bool {
        self.context().pane == id
    }
    pub fn set_mode(&mut self, mode: Mode) -> bool {
        if !self.context().kind.supports(mode) {
            return false;
        }
        self.scope_mut().mode = mode;
        true
    }
    pub fn focus(&mut self, id: PaneId) -> bool {
        let scope = self.scope_mut();
        let Some(index) = scope.targets.iter().position(|p| p.id == id) else {
            return false;
        };
        if scope.active != index {
            scope.active = index;
            if scope.mode != Mode::Pane {
                scope.mode = Mode::Normal;
            }
        }
        true
    }
    pub fn focus_visible(&mut self, id: PaneId) -> bool {
        if !self
            .scope()
            .targets
            .iter()
            .any(|target| target.id == id && !target.area.is_empty())
        {
            return false;
        }
        self.focus(id)
    }
    /// Replace the active scope's targets without discarding retained pane state.
    /// Keep focus/mode when supported. Screen navigation remains active if its target disappears.
    pub fn replace_targets(&mut self, mut targets: Vec<Target>) -> Result<(), &'static str> {
        targets.retain(|target| target.focusable);
        let context = self.context();
        let active = targets
            .iter()
            .find(|p| p.id == context.pane)
            .or_else(|| targets.first())
            .ok_or("Focus scope needs at least one target")?;
        let screen_navigation = context.mode == Mode::Pane
            && matches!(
                self.navigation_keys,
                Some(NavigationKeys::EscapeEnter | NavigationKeys::ShiftHjkl)
            );
        let mode = if screen_navigation
            || (active.id == context.pane && active.kind.supports(context.mode))
        {
            context.mode
        } else {
            Mode::Normal
        };
        let active = active.id;
        let next = Scope::new(targets, active, mode)?;
        *self.scope_mut() = next;
        Ok(())
    }
    pub fn cycle(&mut self, backwards: bool) {
        let scope = self.scope();
        let len = scope.targets.len();
        let next = (1..len).find_map(|step| {
            let index = if backwards {
                (scope.active + len - step) % len
            } else {
                (scope.active + step) % len
            };
            let target = scope.targets[index];
            (!target.area.is_empty()).then_some(target.id)
        });
        if let Some(id) = next {
            self.focus(id);
        }
    }
    /// Hit testing is limited to the top floating scope, including pane borders.
    pub fn target_at(&self, position: Position) -> Option<PaneId> {
        self.scope()
            .targets
            .iter()
            .rev()
            .find(|target| target.area.contains(position))
            .map(|target| target.id)
    }
    /// Visible geometry in the active focus scope; excludes panes covered by a modal scope.
    pub fn areas(&self) -> impl Iterator<Item = (PaneId, Rect)> + '_ {
        self.scope()
            .targets
            .iter()
            .filter(|t| !t.area.is_empty())
            .map(|t| (t.id, t.area))
    }
    /// Hosts register only panes rendered in this frame, so hidden targets cannot receive focus.
    pub fn clear_areas(&mut self) {
        for target in &mut self.scope_mut().targets {
            target.area = Rect::default();
        }
    }
    pub fn set_area(&mut self, id: PaneId, area: Rect) {
        if let Some(target) = self.scope_mut().targets.iter_mut().find(|p| p.id == id) {
            target.area = area;
            #[cfg(feature = "layout-config")]
            crate::clipboard::frame::register_area(id, area);
        }
    }
    /// Call after registering all visible panes to recover from a hidden focused pane.
    pub fn ensure_visible(&mut self) {
        let scope = self.scope();
        if scope.targets[scope.active].area.is_empty()
            && let Some(id) = scope
                .targets
                .iter()
                .find(|target| !target.area.is_empty())
                .map(|target| target.id)
        {
            self.focus(id);
        }
    }
    pub fn move_to(&mut self, direction: Direction) {
        let scope = self.scope();
        let rect = scope.targets[scope.active].area;
        if rect.is_empty() {
            return;
        }
        let horizontal = matches!(direction, Direction::Left | Direction::Right);
        let intervals = |r: Rect| {
            if horizontal {
                (r.x, r.right(), r.y, r.bottom())
            } else {
                (r.y, r.bottom(), r.x, r.right())
            }
        };
        let (start, end, cross_start, cross_end) = intervals(rect);
        let next = scope
            .targets
            .iter()
            .filter(|p| !p.area.is_empty())
            .filter_map(|p| {
                let (other_start, other_end, other_cross_start, other_cross_end) =
                    intervals(p.area);
                let gap = match direction {
                    Direction::Right | Direction::Down => other_start.checked_sub(end),
                    Direction::Left | Direction::Up => start.checked_sub(other_end),
                }?;
                let overlaps = cross_start < other_cross_end && other_cross_start < cross_end;
                let cross_gap = cross_start
                    .saturating_sub(other_cross_end)
                    .max(other_cross_start.saturating_sub(cross_end));
                let center_distance = (u32::from(cross_start) + u32::from(cross_end))
                    .abs_diff(u32::from(other_cross_start) + u32::from(other_cross_end));
                Some((
                    (
                        !overlaps,
                        u32::from(gap) + u32::from(cross_gap),
                        cross_start.abs_diff(other_cross_start),
                        center_distance,
                    ),
                    p.id,
                ))
            })
            .min_by_key(|(distance, _)| *distance);
        if let Some((_, id)) = next {
            self.focus(id);
        }
    }
    pub fn push(
        &mut self,
        targets: Vec<Target>,
        active: PaneId,
        mode: Mode,
    ) -> Result<(), &'static str> {
        self.scopes.push(Scope::new(targets, active, mode)?);
        Ok(())
    }
    pub fn pop(&mut self) -> bool {
        if self.scopes.len() == 1 {
            return false;
        }
        self.scopes.pop();
        true
    }
}
