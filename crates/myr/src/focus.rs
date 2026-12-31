pub use myr_layout::NavigationKeys;
use ratatui::layout::{Position, Rect};

/// Stable identifier for a pane. Use the same ID when its title or placement changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PaneId(pub &'static str);

/// How Myr interprets keys in the current input context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Navigate and invoke actions in the focused pane.
    Normal,
    /// Move focus between panes at the screen level.
    Pane,
    /// Edit a field or traverse a form while editing.
    Insert,
    /// Extend a row selection as the cursor moves.
    Visual,
    /// Edit a filter or a text search query.
    Filter,
    /// Type a command.
    Command,
}
impl Mode {
    /// Returns the uppercase status label, such as `VISUAL ROW` for `Mode::Visual`.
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
    /// Returns `true` for the text entry modes `Insert`, `Filter`, and `Command`.
    pub fn is_text(self) -> bool {
        matches!(self, Self::Insert | Self::Filter | Self::Command)
    }
}

/// Classifies a focus target for key bindings and mode changes.
/// Every kind supports `Mode::Normal` and `Mode::Pane`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Rows that support `Mode::Visual` and `Mode::Filter`.
    Rows,
    /// A list that supports `Mode::Filter`.
    List,
    /// A text field that supports `Mode::Insert` and `Mode::Command`.
    Input,
    /// A control that the user can activate. Can retain Insert during form traversal.
    Button,
    /// A preview that supports the standard `Action::Accept` binding.
    Preview,
    /// Content such as a chart that can take focus without standard row actions.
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

/// Snapshot of the pane, kind, and mode used to match key bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// ID used to match bindings specific to one pane.
    pub pane: PaneId,
    /// Target category used to match bindings shared by similar widgets.
    pub kind: Kind,
    /// Input mode in which to look up actions.
    pub mode: Mode,
}
impl Context {
    pub(crate) fn is_text_search(self) -> bool {
        self.kind == Kind::Display && self.mode == Mode::Filter
    }
}

/// A pane's identity, input capabilities, and bounds within a focus scope.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// Stable ID that must be unique within this scope.
    pub id: PaneId,
    /// Determines which modes the target accepts.
    pub kind: Kind,
    /// Outer bounds in terminal cells, including borders. An empty area marks a hidden pane.
    pub area: Rect,
    /// Pane focus policy, independent of the widget kind.
    pub focusable: bool,
}
impl Target {
    /// Creates a focusable target with an empty area until the host supplies its bounds.
    pub fn new(id: PaneId, kind: Kind) -> Self {
        Self {
            id,
            kind,
            area: Rect::default(),
            focusable: true,
        }
    }
    /// Sets whether the pane can receive focus. Pass `false` for a passive pane.
    pub fn with_focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }
}

/// Screen direction for choosing the next pane with `Focus::move_to`.
#[derive(Clone, Copy, Debug)]
pub enum Direction {
    /// Look beyond the current pane's left edge.
    Left,
    /// Look beyond the current pane's right edge.
    Right,
    /// Look above the current pane's top edge.
    Up,
    /// Look below the current pane's bottom edge.
    Down,
}

#[derive(Clone, Debug)]
struct Scope {
    targets: Vec<Target>,
    unavailable: Vec<PaneId>,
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
            unavailable: Vec::new(),
            active: index,
            mode,
        })
    }
}

/// Floating tasks push a scope; passive overlays never take focus.
#[derive(Clone, Debug)]
pub struct Focus {
    scopes: Vec<Scope>,
    temporary: std::collections::BTreeMap<PaneId, Option<PaneId>>,
    #[cfg(feature = "layout-config")]
    pub(crate) resume_pane: Option<PaneId>,
    navigation_keys: Option<NavigationKeys>,
}
impl Focus {
    /// Creates the root scope in `Mode::Normal`, using the target order for cycling.
    /// If `active` names a passive pane, the first focusable pane takes focus.
    ///
    /// Returns an error for duplicate IDs, a missing `active` ID, or no focusable panes.
    pub fn new(targets: Vec<Target>, active: PaneId) -> Result<Self, &'static str> {
        Ok(Self {
            scopes: vec![Scope::new(targets, active, Mode::Normal)?],
            temporary: Default::default(),
            #[cfg(feature = "layout-config")]
            resume_pane: None,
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
    /// Returns the current input context of the topmost scope.
    pub fn context(&self) -> Context {
        let scope = self.scope();
        let target = scope.targets[scope.active];
        Context {
            pane: target.id,
            kind: target.kind,
            mode: scope.mode,
        }
    }
    /// Returns whether `id` has focus in the topmost scope, even if its area is empty.
    pub fn is_focused(&self, id: PaneId) -> bool {
        self.context().pane == id
    }
    /// Allow or withhold a pane in the current scope, for example until a draft exists.
    /// This applies to direct focus, keyboard navigation, clicks and the configured
    /// pane chooser. It survives target replacement. Keep a usable pane available
    /// and arrange the screen again after changing availability.
    pub fn set_available(&mut self, id: PaneId, available: bool) {
        let scope = self.scope_mut();
        if available {
            scope.unavailable.retain(|pane| *pane != id);
        } else if !scope.unavailable.contains(&id) {
            scope.unavailable.push(id);
            if self.is_focused(id) {
                self.ensure_visible();
            }
        }
    }
    /// Whether the app allows this ID. Layout membership and visibility are separate.
    pub fn is_available(&self, id: PaneId) -> bool {
        !self.scope().unavailable.contains(&id)
    }
    /// Sets `mode` and returns `true` if the focused target supports it.
    /// Otherwise returns `false` and keeps the current mode.
    pub fn set_mode(&mut self, mode: Mode) -> bool {
        if !self.context().kind.supports(mode) {
            return false;
        }
        self.scope_mut().mode = mode;
        true
    }
    /// Track the opener of each temporary pane, such as a draft or a confirmation.
    /// A temporary pane can open another one. Only the visible pane needs a float.
    pub fn set_temporary_panes(&mut self, panes: impl IntoIterator<Item = PaneId>) {
        self.temporary = panes.into_iter().map(|id| (id, self.origin(id))).collect();
    }

    /// The pane to return to after dismissing `id`, independent of its placement.
    pub fn origin(&self, id: PaneId) -> Option<PaneId> {
        self.temporary.get(&id).copied().flatten()
    }

    pub(crate) fn remember_origin(&mut self, id: PaneId, from: Option<PaneId>) {
        let Some(from) = from.filter(|&from| from != id) else {
            return;
        };
        if !self.temporary.contains_key(&id) {
            return;
        }
        let mut source = from;
        for _ in 0..self.temporary.len() {
            let Some(parent) = self.origin(source) else {
                break;
            };
            if parent == id {
                return;
            }
            source = parent;
        }
        self.temporary.insert(id, Some(from));
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn inherit_temporary_panes(&mut self, previous: &Self) {
        self.temporary.clone_from(&previous.temporary);
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn take_origin(&mut self, id: PaneId) -> Option<PaneId> {
        self.temporary.get_mut(&id)?.take()
    }

    /// Focuses `id` even if the pane is hidden. Returns `false` for absent or passive
    /// targets and `true` for a pane that already has focus. Switching panes keeps
    /// `Mode::Pane` and resets other modes to `Mode::Normal`. Unavailable targets
    /// return `false` even if they are still in the layout.
    pub fn focus(&mut self, id: PaneId) -> bool {
        self.focus_from(id, Some(self.context().pane))
    }
    pub(crate) fn tab_to_control(&mut self, id: PaneId) -> bool {
        let editing = self.context().mode == Mode::Insert;
        if !self.focus(id) {
            return false;
        }
        // A button can carry Insert through a form, but can't start editing.
        if editing && matches!(self.context().kind, Kind::Input | Kind::Button) {
            self.scope_mut().mode = Mode::Insert;
        }
        true
    }
    pub(crate) fn focus_from(&mut self, id: PaneId, from: Option<PaneId>) -> bool {
        if !self.is_available(id) {
            return false;
        }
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
        self.remember_origin(id, from);
        true
    }
    /// Focuses `id` only if it has a nonempty area in the current scope.
    /// Returns `true` on success, including when the pane already has focus.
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
            .find(|p| p.id == context.pane && self.is_available(p.id))
            .or_else(|| targets.iter().find(|p| self.is_available(p.id)))
            .ok_or("Focus scope needs at least one available target")?;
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
        let mut next = Scope::new(targets, active, mode)?;
        next.unavailable = std::mem::take(&mut self.scope_mut().unavailable);
        *self.scope_mut() = next;
        Ok(())
    }
    /// Moves to the next visible pane in target order, wrapping at the ends.
    /// Pass `true` to move backwards. Focus stays put if no other pane is visible.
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
            (!target.area.is_empty() && self.is_available(target.id)).then_some(target.id)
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
            .find(|target| target.area.contains(position) && self.is_available(target.id))
            .map(|target| target.id)
    }
    /// Visible geometry in the active focus scope; excludes panes covered by a modal scope.
    pub fn areas(&self) -> impl Iterator<Item = (PaneId, Rect)> + '_ {
        self.scope()
            .targets
            .iter()
            .filter(|t| !t.area.is_empty() && self.is_available(t.id))
            .map(|t| (t.id, t.area))
    }
    /// Hosts register only panes rendered in this frame, so hidden targets cannot receive focus.
    pub fn clear_areas(&mut self) {
        for target in &mut self.scope_mut().targets {
            target.area = Rect::default();
        }
    }
    /// Registers outer bounds in terminal cells for navigation and hit testing.
    /// Use an empty `area` to mark a pane as hidden. Unknown IDs are ignored.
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
        let active = scope.targets[scope.active];
        if (active.area.is_empty() || !self.is_available(active.id))
            && let Some(id) = scope
                .targets
                .iter()
                .find(|target| !target.area.is_empty() && self.is_available(target.id))
                .map(|target| target.id)
        {
            self.focus_from(id, None);
        }
    }
    /// Moves focus in `direction`, preferring panes that overlap on the perpendicular axis.
    /// Focus stays put if the current pane is hidden or there is no visible candidate.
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
            .filter(|p| !p.area.is_empty() && self.is_available(p.id))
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
    /// Pushes a scope using the target order and fallback rules of `Focus::new`.
    /// Returns an error if the targets are invalid or the chosen pane cannot enter
    /// `mode`. On failure the current scope stays active.
    pub fn push(
        &mut self,
        targets: Vec<Target>,
        active: PaneId,
        mode: Mode,
    ) -> Result<(), &'static str> {
        self.scopes.push(Scope::new(targets, active, mode)?);
        Ok(())
    }
    /// Restores the previous scope, including its focused pane and mode.
    /// Returns `false` if only the root scope remains.
    pub fn pop(&mut self) -> bool {
        if self.scopes.len() == 1 {
            return false;
        }
        self.scopes.pop();
        true
    }
}
