use crate::focus::{Context, Kind, Mode, PaneId};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Refresh(crate::request::RefreshTarget),
    Save,
    SaveClose,
    Yank,
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
    HalfUp,
    HalfDown,
    Toggle,
    Visual,
    Filter,
    Sort,
    Insert,
    Accept,
    Escape,
    Help,
    Commands,
    Parent,
    Back,
    Forward,
    PaneMode,
    NormalMode,
    NextField,
    PreviousField,
    FocusPane(PaneId),
    FocusNext,
    FocusPrevious,
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    Custom(&'static str),
}

impl Action {
    fn command_name(self) -> Option<&'static str> {
        Some(match self {
            Self::Refresh(_) => "refresh",
            Self::Save => "w",
            Self::SaveClose => "wq",
            Self::Yank => "yank",
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "previousRow",
            Self::Down => "nextRow",
            Self::First => "firstRow",
            Self::Last => "lastRow",
            Self::HalfUp => "pageUp",
            Self::HalfDown => "pageDown",
            Self::Toggle => "toggleMark",
            Self::Visual => "selectRange",
            Self::Filter => "filter",
            Self::Sort => "sort",
            Self::Insert => "editInput",
            Self::Accept => "open",
            Self::Escape => "cancel",
            Self::Help => "help",
            Self::Commands => "commands",
            Self::Parent => "parent",
            Self::Back => "back",
            Self::Forward => "forward",
            Self::PaneMode => "paneMode",
            Self::NormalMode => "normalMode",
            Self::NextField => "nextField",
            Self::PreviousField => "previousField",
            Self::FocusNext => "focusNext",
            Self::FocusPrevious => "focusPrevious",
            Self::FocusLeft => "focusLeft",
            Self::FocusRight => "focusRight",
            Self::FocusUp => "focusUp",
            Self::FocusDown => "focusDown",
            Self::FocusPane(_) | Self::Custom(_) => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}
impl Key {
    pub fn char(c: char) -> Self {
        Self {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::NONE,
        }
    }
    pub fn code(code: KeyCode) -> Self {
        Self {
            code,
            modifiers: KeyModifiers::NONE,
        }
    }
    pub fn ctrl(c: char) -> Self {
        Self {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::CONTROL,
        }
    }
    fn from_event(event: KeyEvent) -> Self {
        let mut modifiers = event.modifiers;
        // Character case already incorporates Shift on terminal backends.
        if matches!(event.code, KeyCode::Char(_)) {
            modifiers.remove(KeyModifiers::SHIFT);
        }
        Self {
            code: event.code,
            modifiers,
        }
    }
    pub fn label(self) -> String {
        let label = match self.code {
            KeyCode::Char(' ') => "Space".into(),
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Esc => "Esc".into(),
            KeyCode::BackTab => "Shift-Tab".into(),
            key => format!("{key:?}"),
        };
        if self.modifiers.contains(KeyModifiers::CONTROL) {
            format!("Ctrl-{label}")
        } else {
            label
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandScope {
    Application,
    Screen,
    Pane,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BindingGroup {
    Movement,
    Selection,
    Search,
    Display,
    Editing,
    PaneNavigation,
    ScreenNavigation,
    Application,
    Other,
    Custom(&'static str),
}
impl BindingGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Movement => "Movement",
            Self::Selection => "Selection",
            Self::Search => "Search & commands",
            Self::Display => "Display",
            Self::Editing => "Editing",
            Self::PaneNavigation => "Pane navigation",
            Self::ScreenNavigation => "Screen navigation",
            Self::Application => "Application controls",
            Self::Other => "Other actions",
            Self::Custom(label) => label,
        }
    }
    pub(crate) fn for_action(action: Action) -> Self {
        match action {
            Action::Up
            | Action::Left
            | Action::Right
            | Action::Down
            | Action::First
            | Action::Last
            | Action::HalfUp
            | Action::HalfDown => Self::Movement,
            Action::Toggle | Action::Visual | Action::Yank => Self::Selection,
            Action::Filter | Action::Commands => Self::Search,
            Action::Sort | Action::Refresh(_) => Self::Display,
            Action::Save
            | Action::SaveClose
            | Action::Insert
            | Action::NextField
            | Action::PreviousField => Self::Editing,
            Action::PaneMode
            | Action::NormalMode
            | Action::FocusPane(_)
            | Action::FocusNext
            | Action::FocusPrevious
            | Action::FocusLeft
            | Action::FocusRight
            | Action::FocusUp
            | Action::FocusDown => Self::PaneNavigation,
            Action::Parent | Action::Back | Action::Forward | Action::Accept => {
                Self::ScreenNavigation
            }
            Action::Escape | Action::Help => Self::Application,
            Action::Custom(_) => Self::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub keys: Vec<Key>,
    pub action: Action,
    pub label: std::borrow::Cow<'static, str>,
    pub command_name: Option<&'static str>,
    pub modes: Vec<Mode>,
    pub pane: Option<PaneId>,
    pub kind: Option<Kind>,
    pub command_scope: CommandScope,
    pub group: BindingGroup,
}
impl Binding {
    pub fn new(
        keys: Vec<Key>,
        action: Action,
        label: impl Into<std::borrow::Cow<'static, str>>,
    ) -> Self {
        Self {
            keys,
            action,
            label: label.into(),
            command_name: action.command_name(),
            modes: vec![Mode::Normal],
            pane: None,
            kind: None,
            command_scope: CommandScope::Application,
            group: BindingGroup::for_action(action),
        }
    }
    pub fn command(mut self, name: &'static str) -> Self {
        self.command_name = Some(name);
        self
    }
    pub fn command_scope(mut self, scope: CommandScope) -> Self {
        self.command_scope = scope;
        self
    }
    pub fn group(mut self, group: BindingGroup) -> Self {
        self.group = group;
        self
    }
    pub fn modes(mut self, modes: &[Mode]) -> Self {
        self.modes = modes.to_vec();
        self
    }
    pub fn pane(mut self, pane: PaneId) -> Self {
        self.pane = Some(pane);
        self
    }
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = Some(kind);
        self
    }
    pub fn matches(&self, context: Context) -> bool {
        self.modes.contains(&context.mode)
            && self.pane.is_none_or(|p| p == context.pane)
            && self.kind.is_none_or(|k| k == context.kind)
    }
    pub fn key_label(&self) -> String {
        self.keys
            .iter()
            .map(|k| k.label())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

struct StandardCharacterBinding {
    keys: &'static [char],
    action: Action,
    label: &'static str,
    kind: Option<Kind>,
    visual: bool,
}
const OPEN_KEY: char = 'l';
pub(crate) const SORT_KEY: char = 's';
const NORMAL_CHARACTER_BINDINGS: &[StandardCharacterBinding] = &[
    StandardCharacterBinding {
        keys: &['p'],
        action: Action::PaneMode,
        label: "Navigate panes",
        kind: None,
        visual: false,
    },
    StandardCharacterBinding {
        keys: &['j'],
        action: Action::Down,
        label: "Next row",
        kind: Some(Kind::Rows),
        visual: true,
    },
    StandardCharacterBinding {
        keys: &['k'],
        action: Action::Up,
        label: "Previous row",
        kind: Some(Kind::Rows),
        visual: true,
    },
    StandardCharacterBinding {
        keys: &['G'],
        action: Action::Last,
        label: "Last row",
        kind: Some(Kind::Rows),
        visual: true,
    },
    StandardCharacterBinding {
        keys: &['g', 'g'],
        action: Action::First,
        label: "First row",
        kind: Some(Kind::Rows),
        visual: true,
    },
    StandardCharacterBinding {
        keys: &[' '],
        action: Action::Toggle,
        label: "Toggle mark / commit visual range",
        kind: Some(Kind::Rows),
        visual: true,
    },
    StandardCharacterBinding {
        keys: &['V'],
        action: Action::Visual,
        label: "Select a range of rows",
        kind: Some(Kind::Rows),
        visual: false,
    },
    StandardCharacterBinding {
        keys: &['/'],
        action: Action::Filter,
        label: "Filter rows",
        kind: Some(Kind::Rows),
        visual: false,
    },
    StandardCharacterBinding {
        keys: &['i'],
        action: Action::Insert,
        label: "Edit input",
        kind: Some(Kind::Input),
        visual: false,
    },
    StandardCharacterBinding {
        keys: &[':'],
        action: Action::Commands,
        label: "Commands",
        kind: None,
        visual: false,
    },
    StandardCharacterBinding {
        keys: &['?'],
        action: Action::Help,
        label: "Contextual help",
        kind: None,
        visual: false,
    },
    StandardCharacterBinding {
        keys: &['h'],
        action: Action::Parent,
        label: "Parent screen / close floating pane",
        kind: None,
        visual: false,
    },
];

pub(crate) const fn reserved_normal_key(key: char) -> bool {
    if key == OPEN_KEY || key == SORT_KEY {
        return true;
    }
    let mut index = 0;
    while index < NORMAL_CHARACTER_BINDINGS.len() {
        if NORMAL_CHARACTER_BINDINGS[index].keys[0] == key {
            return true;
        }
        index += 1;
    }
    false
}

/// Opt-in subsets of [`Keymap::standard`]. Retained widgets supply their own
/// bindings; select widget-kind sets only when the host handles those actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultBindings {
    /// Commands, contextual help (including Pane mode), and Escape.
    Common,
    /// Enter/leave Pane mode, directional focus, and Tab/Shift-Tab cycling.
    PaneNavigation,
    /// `h` opens the parent screen or closes a floating pane.
    ScreenNavigation,
    /// Row movement, filtering, marking, visual selection, and activation.
    Rows,
    /// Single-selection movement, filtering, and activation.
    List,
    /// Input editing and acceptance.
    Input,
    /// Preview activation.
    Preview,
    /// Button activation.
    Button,
}

impl DefaultBindings {
    fn includes(self, binding: &Binding) -> bool {
        match self {
            Self::Common => {
                binding.kind.is_none()
                    && matches!(
                        binding.action,
                        Action::Commands | Action::Help | Action::Escape
                    )
            }
            Self::PaneNavigation => {
                binding.kind.is_none()
                    && matches!(
                        binding.action,
                        Action::PaneMode
                            | Action::NormalMode
                            | Action::FocusNext
                            | Action::FocusPrevious
                            | Action::FocusLeft
                            | Action::FocusRight
                            | Action::FocusUp
                            | Action::FocusDown
                    )
            }
            Self::ScreenNavigation => binding.kind.is_none() && binding.action == Action::Parent,
            Self::Rows => binding.kind == Some(Kind::Rows),
            Self::List => binding.kind == Some(Kind::List),
            Self::Input => binding.kind == Some(Kind::Input),
            Self::Preview => binding.kind == Some(Kind::Preview),
            Self::Button => binding.kind == Some(Kind::Button),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KeymapOptions {
    pub counted_motions: bool,
}

#[derive(Debug)]
pub struct Keymap {
    bindings: Vec<Binding>,
    defaults: Vec<Binding>,
    options: KeymapOptions,
}
impl Keymap {
    pub fn new(bindings: Vec<Binding>) -> Result<Self, String> {
        Self::with_options(bindings, KeymapOptions::default())
    }
    pub fn with_options(bindings: Vec<Binding>, options: KeymapOptions) -> Result<Self, String> {
        Self::validate(&bindings, options, 0)?;
        Ok(Self {
            bindings,
            defaults: vec![],
            options,
        })
    }
    /// Add standard defaults beneath the explicit bindings in this map.
    /// A matching explicit binding hides a default with the same keys or a shared
    /// prefix only in its pane, kind and mode scope. Widget bindings still take
    /// precedence. Conflicts between explicit bindings remain errors.
    /// Calling this again replaces the selected default sets.
    ///
    /// ```
    /// use myr::{focus::{Mode, PaneId}, keys::{Action, Binding, DefaultBindings, Key, Keymap}};
    /// let map = Keymap::new(vec![
    ///     Binding::new(vec![Key::char('h')], Action::Custom("previousPage"), "Previous page")
    ///         .pane(PaneId("page")).modes(&[Mode::Pane]),
    /// ])?.with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])?;
    /// # Ok::<(), String>(())
    /// ```
    pub fn with_defaults(
        self,
        sets: impl IntoIterator<Item = DefaultBindings>,
    ) -> Result<Self, String> {
        let mut defaults = Self::defaults(sets);
        let default_count = defaults.len();
        defaults.extend(self.bindings);
        Self::validate(&defaults, self.options, default_count)?;
        let bindings = defaults.split_off(default_count);
        Ok(Self {
            bindings,
            defaults,
            options: self.options,
        })
    }
    fn validate(
        bindings: &[Binding],
        options: KeymapOptions,
        default_count: usize,
    ) -> Result<(), String> {
        for (i, binding) in bindings.iter().enumerate() {
            if binding.keys.is_empty() || binding.modes.is_empty() {
                return Err("A binding needs keys and modes".into());
            }
            if options.counted_motions
                && binding
                    .modes
                    .iter()
                    .any(|mode| matches!(mode, Mode::Normal | Mode::Visual))
                && binding.keys[0].modifiers.is_empty()
                && matches!(binding.keys[0].code, KeyCode::Char(c) if c.is_ascii_digit())
            {
                return Err(format!(
                    "Numeric hotkey {} ({}) conflicts with enabled counted motions",
                    binding.key_label(),
                    binding.label
                ));
            }
            if let Some(name) = binding.command_name {
                crate::commands::validate_name(name)?;
            }
            for (j, other) in bindings[..i].iter().enumerate() {
                let shared_prefix =
                    binding.keys.starts_with(&other.keys) || other.keys.starts_with(&binding.keys);
                // Explicit bindings shadow defaults only where both scopes match.
                if i >= default_count && j < default_count && shared_prefix {
                    continue;
                }
                let scope_overlap =
                    binding.pane.is_none() || other.pane.is_none() || binding.pane == other.pane;
                let kind_overlap =
                    binding.kind.is_none() || other.kind.is_none() || binding.kind == other.kind;
                let mode_overlap = binding.modes.iter().any(|m| other.modes.contains(m));
                if scope_overlap
                    && kind_overlap
                    && mode_overlap
                    && binding.command_scope == other.command_scope
                    && let (Some(name), Some(other_name)) =
                        (binding.command_name, other.command_name)
                    && name.eq_ignore_ascii_case(other_name)
                    && (name != other_name || binding.action != other.action)
                {
                    return Err(format!(
                        "Conflicting command names: {name} and {other_name}"
                    ));
                }
                if scope_overlap && kind_overlap && mode_overlap && shared_prefix {
                    return Err(format!(
                        "Conflicting keys: {} ({}) and {} ({})",
                        binding.key_label(),
                        binding.label,
                        other.key_label(),
                        other.label
                    ));
                }
            }
        }
        Ok(())
    }
    pub fn active(&self, context: Context) -> impl Iterator<Item = &Binding> {
        self.defaults
            .iter()
            .filter(move |default| {
                default.matches(context)
                    && !self.bindings.iter().any(|binding| {
                        binding.matches(context)
                            && (binding.keys.starts_with(&default.keys)
                                || default.keys.starts_with(&binding.keys))
                    })
            })
            .chain(
                self.bindings
                    .iter()
                    .filter(move |binding| binding.matches(context)),
            )
    }
    pub(crate) fn with_active_bindings(
        &self,
        context: Context,
        widget: Vec<Binding>,
    ) -> Result<Self, String> {
        let mut widget: Vec<_> = widget.into_iter().filter(|b| b.matches(context)).collect();
        if context.mode == Mode::Pane {
            widget.clear();
        }
        if context.mode.is_text()
            && !widget
                .iter()
                .chain(self.active(context))
                .any(|b| b.keys == [Key::code(KeyCode::Enter)])
        {
            widget.push(
                Binding::new(
                    vec![Key::code(KeyCode::Enter)],
                    Action::Accept,
                    "Accept input",
                )
                .modes(&[context.mode])
                .pane(context.pane)
                .command_scope(CommandScope::Pane),
            );
        }
        let mut bindings: Vec<_> = self
            .active(context)
            .filter(|host| {
                !widget
                    .iter()
                    .any(|b| b.keys.starts_with(&host.keys) || host.keys.starts_with(&b.keys))
            })
            .cloned()
            .collect();
        bindings.extend(widget);
        Self::with_options(bindings, self.options)
    }
    pub(crate) fn scoped_navigation(
        self,
        profile: crate::focus::NavigationKeys,
        context: Context,
        back_to_parent: bool,
    ) -> Result<Self, String> {
        if context.mode.is_text() {
            return Ok(self);
        }
        let mut bindings: Vec<_> = self.active(context).cloned().collect();
        bindings.retain(|binding| {
            !(matches!(binding.action, Action::Parent | Action::Accept)
                && matches!(binding.keys.as_slice(), [key] if *key == Key::char('h') || *key == Key::char('l')))
        });
        let replacements = if context.mode == Mode::Pane {
            vec![
                (Key::char(':'), Action::Commands, "Commands"),
                (Key::char('h'), Action::FocusLeft, "Focus pane to the left"),
                (Key::char('j'), Action::FocusDown, "Focus pane below"),
                (Key::char('k'), Action::FocusUp, "Focus pane above"),
                (
                    Key::char('l'),
                    Action::FocusRight,
                    "Focus pane to the right",
                ),
                (
                    Key::code(KeyCode::Left),
                    Action::FocusLeft,
                    "Focus pane to the left",
                ),
                (
                    Key::code(KeyCode::Down),
                    Action::FocusDown,
                    "Focus pane below",
                ),
                (Key::code(KeyCode::Up), Action::FocusUp, "Focus pane above"),
                (
                    Key::code(KeyCode::Right),
                    Action::FocusRight,
                    "Focus pane to the right",
                ),
                (
                    Key::code(KeyCode::Enter),
                    Action::NormalMode,
                    "Enter focused pane",
                ),
                (Key::char(' '), Action::NormalMode, "Enter focused pane"),
                (Key::code(KeyCode::Esc), Action::Parent, "Parent screen"),
            ]
        } else {
            vec![]
        };
        for (key, action, label) in replacements {
            let fallback = key == Key::char(' ')
                || matches!(
                    action,
                    Action::FocusLeft | Action::FocusRight | Action::FocusUp | Action::FocusDown
                );
            if fallback
                && bindings.iter().any(|b| {
                    b.keys.first() == Some(&key) && (b.keys.len() > 1 || b.action != action)
                })
            {
                continue;
            }
            bindings.retain(|b| b.keys.first() != Some(&key));
            if key != Key::code(KeyCode::Esc) || back_to_parent {
                bindings.push(
                    Binding::new(vec![key], action, label)
                        .modes(&[context.mode])
                        .command_scope(CommandScope::Screen),
                );
            }
        }
        let shifted = profile == crate::focus::NavigationKeys::ShiftHjkl;
        if shifted && context.mode == Mode::Normal {
            let escape = Key::code(KeyCode::Esc);
            if !bindings.iter().any(|b| b.keys.first() == Some(&escape)) {
                bindings.push(
                    Binding::new(vec![escape], Action::Escape, "Cancel / go back")
                        .modes(&[Mode::Normal]),
                );
            }
        }
        if shifted && matches!(context.mode, Mode::Normal | Mode::Pane) {
            for (ch, action, label) in [
                ('H', Action::FocusLeft, "Focus pane to the left"),
                ('J', Action::FocusDown, "Focus pane below"),
                ('K', Action::FocusUp, "Focus pane above"),
                ('L', Action::FocusRight, "Focus pane to the right"),
            ] {
                let key = Key::char(ch);
                bindings.retain(|b| b.keys.first() != Some(&key));
                bindings.push(
                    Binding::new(vec![key], action, label)
                        .modes(&[context.mode])
                        .command_scope(CommandScope::Screen),
                );
            }
        }
        if matches!(context.mode, Mode::Normal | Mode::Visual) {
            for (key, action, label) in [
                ('h', Action::Left, "Move left"),
                ('l', Action::Right, "Move right"),
            ] {
                let key = Key::char(key);
                if !bindings.iter().any(|b| b.keys.first() == Some(&key)) {
                    bindings.push(
                        Binding::new(vec![key], action, label)
                            .modes(&[context.mode])
                            .command_scope(CommandScope::Pane),
                    );
                }
            }
            if context.mode == Mode::Normal {
                for b in &mut bindings {
                    if b.action == Action::Escape {
                        b.label = if shifted {
                            "Cancel / go back"
                        } else {
                            "Leave pane / close dialog"
                        }
                        .into();
                    }
                }
            }
        }
        Self::with_options(bindings, self.options)
    }
    pub fn commands(
        &self,
        context: Context,
        scope: CommandScope,
    ) -> impl Iterator<Item = &Binding> {
        self.active(context)
            .filter(move |binding| binding.command_scope == scope)
    }
    pub fn command_catalog(
        &self,
        context: Context,
        scope: CommandScope,
    ) -> crate::commands::Commands {
        crate::commands::Commands::new(
            self.commands(context, scope)
                .filter_map(|binding| {
                    binding.command_name.map(|name| {
                        if let Action::Refresh(target) = binding.action {
                            crate::commands::Command::refresh(target)
                        } else {
                            crate::commands::Command::new(
                                name,
                                binding.label.clone(),
                                binding.action,
                            )
                        }
                    })
                })
                .collect(),
        )
        .expect("Command names validated by Keymap")
    }
    /// Select default sets without importing unsupported host actions.
    ///
    /// Set order and repeated sets do not change the result. Append application
    /// bindings, then validate with [`Self::new`] or [`Self::with_options`].
    /// Widgets still contribute their bindings through `InputDispatcher`.
    ///
    /// ```
    /// use myr::keys::{Action, Binding, DefaultBindings, Key, Keymap};
    /// let mut bindings = Keymap::defaults([
    ///     DefaultBindings::Common,
    ///     DefaultBindings::PaneNavigation,
    /// ]);
    /// bindings.push(Binding::new(vec![Key::char('q')], Action::Custom("quit"), "Quit"));
    /// let map = Keymap::new(bindings)?;
    /// # Ok::<(), String>(())
    /// ```
    pub fn defaults(sets: impl IntoIterator<Item = DefaultBindings>) -> Vec<Binding> {
        let sets: Vec<_> = sets.into_iter().collect();
        Self::standard()
            .into_iter()
            .filter(|binding| sets.iter().any(|set| set.includes(binding)))
            .collect()
    }

    /// All host and widget-kind defaults. For retained widgets, prefer selecting
    /// host sets with [`Self::defaults`] and letting widgets supply their actions.
    pub fn standard() -> Vec<Binding> {
        use Action::*;
        use KeyCode::{BackTab, Enter, Esc, Tab};
        let mut bindings = vec![];
        for definition in NORMAL_CHARACTER_BINDINGS {
            let mut binding = Binding::new(
                definition.keys.iter().copied().map(Key::char).collect(),
                definition.action,
                definition.label,
            );
            binding.kind = definition.kind;
            if definition.kind.is_some() {
                binding.command_scope = CommandScope::Pane;
            }
            if definition.visual {
                binding.modes.push(Mode::Visual);
            }
            bindings.push(binding);
        }
        for (key, action, label) in [
            ('d', HalfDown, "Half-page down"),
            ('u', HalfUp, "Half-page up"),
        ] {
            bindings.push(
                Binding::new(vec![Key::ctrl(key)], action, label)
                    .modes(&[Mode::Normal, Mode::Visual])
                    .kind(Kind::Rows)
                    .command_scope(CommandScope::Pane),
            );
        }
        for (key, action, label) in [
            (KeyCode::Down, Down, "Next row"),
            (KeyCode::Up, Up, "Previous row"),
        ] {
            bindings.push(
                Binding::new(vec![Key::code(key)], action, label)
                    .modes(&[Mode::Normal, Mode::Visual])
                    .kind(Kind::Rows)
                    .command_scope(CommandScope::Pane),
            );
        }
        for kind in [Kind::Rows, Kind::Input, Kind::Preview, Kind::Button] {
            for (key, modes) in [
                (
                    Key::code(Enter),
                    &[Mode::Normal, Mode::Insert, Mode::Filter, Mode::Command][..],
                ),
                (Key::char(OPEN_KEY), &[Mode::Normal][..]),
            ] {
                bindings.push(
                    Binding::new(
                        vec![key],
                        Accept,
                        if kind == Kind::Button {
                            "Activate button"
                        } else {
                            "Open / accept"
                        },
                    )
                    .kind(kind)
                    .command(if kind == Kind::Button {
                        "activate"
                    } else {
                        "open"
                    })
                    .group(if matches!(kind, Kind::Input | Kind::Button) {
                        BindingGroup::Editing
                    } else {
                        BindingGroup::ScreenNavigation
                    })
                    .command_scope(CommandScope::Pane)
                    .modes(modes),
                );
            }
        }
        bindings.push(
            Binding::new(
                vec![Key::code(Esc)],
                Escape,
                "Cancel input / clear marks; stay on page",
            )
            .modes(&[
                Mode::Normal,
                Mode::Insert,
                Mode::Visual,
                Mode::Filter,
                Mode::Command,
            ]),
        );
        for (key, action, label) in [
            ('h', FocusLeft, "Focus left pane"),
            ('j', FocusDown, "Focus lower pane"),
            ('k', FocusUp, "Focus upper pane"),
            ('l', FocusRight, "Focus right pane"),
            ('w', FocusNext, "Next pane"),
            ('?', Help, "Pane navigation help"),
        ] {
            bindings.push(Binding::new(vec![Key::char(key)], action, label).modes(&[Mode::Pane]));
        }
        for key in [Key::code(Enter), Key::code(Esc), Key::char('p')] {
            bindings.push(
                Binding::new(vec![key], NormalMode, "Finish pane navigation").modes(&[Mode::Pane]),
            );
        }
        for (key, action, label) in [
            (KeyCode::Left, FocusLeft, "Focus left pane"),
            (KeyCode::Down, FocusDown, "Focus lower pane"),
            (KeyCode::Up, FocusUp, "Focus upper pane"),
            (KeyCode::Right, FocusRight, "Focus right pane"),
        ] {
            bindings.push(Binding::new(vec![Key::code(key)], action, label).modes(&[Mode::Pane]));
        }
        bindings.push(
            Binding::new(vec![Key::code(Tab)], FocusNext, "Next pane").modes(&[
                Mode::Normal,
                Mode::Pane,
                Mode::Insert,
                Mode::Command,
            ]),
        );
        bindings.push(
            Binding::new(
                vec![Key {
                    code: BackTab,
                    modifiers: KeyModifiers::SHIFT,
                }],
                FocusPrevious,
                "Previous pane",
            )
            .modes(&[Mode::Normal, Mode::Pane, Mode::Insert, Mode::Command]),
        );
        let single_select = bindings
            .iter()
            .filter(|b| b.kind == Some(Kind::Rows) && !matches!(b.action, Toggle | Visual))
            .cloned()
            .map(|mut b| {
                b.kind = Some(Kind::List);
                b.modes.retain(|m| *m != Mode::Visual);
                b
            })
            .collect::<Vec<_>>();
        bindings.extend(single_select);
        bindings
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Dispatch {
    Action(Action, Option<usize>),
    Text(KeyEvent),
    Pending,
    Ignored,
}

#[derive(Default, Debug)]
pub struct Keys {
    context: Option<Context>,
    pending: Vec<Key>,
    count: Option<usize>,
    started: Option<Instant>,
}
impl Keys {
    pub fn reset(&mut self) {
        self.pending.clear();
        self.count = None;
        self.started = None;
    }
    pub fn pending_label(&self) -> String {
        format!(
            "{}{}",
            self.count.map(|n| n.to_string()).unwrap_or_default(),
            self.pending
                .iter()
                .map(|k| k.label())
                .collect::<Vec<_>>()
                .join(" ")
        )
    }
    pub fn hints<'a>(&self, map: &'a Keymap, context: Context, now: Instant) -> Vec<&'a Binding> {
        if self.context != Some(context)
            || self.pending.is_empty()
            || self
                .started
                .is_none_or(|t| now.saturating_duration_since(t) < Duration::from_millis(400))
        {
            return vec![];
        }
        map.active(context)
            .filter(|b| b.keys.starts_with(&self.pending))
            .collect()
    }
    pub fn feed(
        &mut self,
        map: &Keymap,
        context: Context,
        event: KeyEvent,
        now: Instant,
    ) -> Dispatch {
        if event.kind == KeyEventKind::Release {
            return Dispatch::Ignored;
        }
        if self.context != Some(context) {
            self.reset();
            self.context = Some(context);
        }
        let key = Key::from_event(event);
        if key.code == KeyCode::Esc {
            let pending = !self.pending.is_empty() || self.count.is_some();
            self.reset();
            if pending {
                return Dispatch::Pending;
            }
        }
        if map.options.counted_motions
            && self.pending.is_empty()
            && matches!(context.mode, Mode::Normal | Mode::Visual)
            && matches!(context.kind, Kind::Rows | Kind::List | Kind::Display)
            && key.modifiers.is_empty()
            && let KeyCode::Char(c) = key.code
            && let Some(n) = c.to_digit(10)
            && (n != 0 || self.count.is_some())
        {
            self.count = Some(
                self.count
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(n as usize)
                    .min(999_999),
            );
            return Dispatch::Pending;
        }
        self.pending.push(key);
        let mut matches = map
            .active(context)
            .filter(|b| b.keys.starts_with(&self.pending));
        if let Some(binding) = matches.next() {
            if binding.keys.len() == self.pending.len() {
                let count = self.count;
                let action = binding.action;
                self.reset();
                return Dispatch::Action(action, count);
            }
            self.started.get_or_insert(now);
            return Dispatch::Pending;
        }
        let was_prefix = self.pending.len() > 1;
        let had_count = self.count.is_some();
        self.reset();
        if context.mode.is_text() && !was_prefix {
            Dispatch::Text(event)
        } else if was_prefix || had_count {
            Dispatch::Pending
        } else {
            Dispatch::Ignored
        }
    }
}
