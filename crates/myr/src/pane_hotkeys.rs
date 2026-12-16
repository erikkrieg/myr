//! Optional, statically checked pane mnemonics. Declare one set per focus scope.
//!
//! ```
//! use myr::{focus::PaneId, pane::Pane, pane_set};
//! let panes = pane_set![
//!     (PaneId("records"), "Records", 'R'),
//!     (PaneId("preview"), "Preview", 'w'),
//!     (PaneId("notes"), "Notes"),
//! ];
//! let pane = Pane::from_definition(panes.get(PaneId("records")));
//! let bindings = panes.bindings();
//! ```
//!
//! Framework keys and sequence prefixes are unavailable, even in a runtime `let`.
//! ```compile_fail
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("history"), "History", 'h')];
//! ```
//! ```compile_fail
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("graphs"), "Graphs", 'g')];
//! ```
//! A shortcut must occur in its own title with exactly the same case.
//! ```compile_fail
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("records"), "Records", 'z')];
//! ```
//! Each shortcut and pane identity must be unique within a scope.
//! ```compile_fail
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("records"), "Records", 'r'), (PaneId("preview"), "Preview", 'r')];
//! ```
//! ```compile_fail
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("same"), "Records", 'r'), (PaneId("same"), "Notes")];
//! ```
//! Case mismatches and reserved uppercase keys are also rejected.
//! ```compile_fail
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("table"), "Table", 't')];
//! ```
//! ```compile_fail
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("graphs"), "Graphs", 'G')];
//! ```
//! Numeric mnemonics are available when counted motions are disabled.
//! Enabling counts in `KeymapOptions` rejects these bindings.
//! ```
//! use myr::{focus::PaneId, pane_set};
//! let panes = pane_set![(PaneId("report"), "Report 5", '5')];
//! ```

use crate::{
    focus::PaneId,
    keys::{Action, Binding, CommandScope, Key, reserved_normal_key},
};

/// A static pane title and optional focus shortcut declared together with `pane_set!`.
#[derive(Clone, Copy, Debug)]
pub struct PaneDefinition {
    id: PaneId,
    title: &'static str,
    shortcut: Option<char>,
    shortcut_index: Option<usize>,
    label: &'static str,
}
impl PaneDefinition {
    #[doc(hidden)]
    pub const fn checked(
        id: PaneId,
        title: &'static str,
        shortcut: Option<char>,
        label: &'static str,
    ) -> Self {
        let mut shortcut_index = None;
        if let Some(key) = shortcut {
            assert!(
                key.is_ascii_alphanumeric(),
                "Pane hotkeys must be ASCII letters or digits"
            );
            assert!(
                !reserved_normal_key(key),
                "Pane hotkey conflicts with a framework Normal-mode key or sequence prefix"
            );
            let mut index = 0;
            while index < title.len() {
                if title.as_bytes()[index] == key as u8 {
                    shortcut_index = Some(index);
                    break;
                }
                index += 1;
            }
            assert!(
                shortcut_index.is_some(),
                "Pane hotkey must exactly match a character in its title, including case"
            );
        }
        Self {
            id,
            title,
            shortcut,
            shortcut_index,
            label,
        }
    }
    /// Returns the target ID used by the pane's focus binding.
    pub const fn id(self) -> PaneId {
        self.id
    }
    /// Returns the declared title without shortcut styling.
    pub const fn title(self) -> &'static str {
        self.title
    }
    /// Returns the case-sensitive focus key, or `None` if the pane has no shortcut.
    pub const fn shortcut(self) -> Option<char> {
        self.shortcut
    }
    pub(crate) const fn shortcut_index(self) -> Option<usize> {
        self.shortcut_index
    }
}

/// A set of `N` pane definitions for one focus scope. `pane_set!` checks that pane IDs
/// and assigned shortcuts are unique within the set.
#[derive(Clone, Copy, Debug)]
pub struct PaneSet<const N: usize> {
    panes: [PaneDefinition; N],
}
impl<const N: usize> PaneSet<N> {
    #[doc(hidden)]
    pub const fn checked(panes: [PaneDefinition; N]) -> Self {
        let mut index = 0;
        while index < N {
            let mut other = 0;
            while other < index {
                assert!(
                    !same_text(panes[index].id.0, panes[other].id.0),
                    "Duplicate pane identity in pane set"
                );
                if let (Some(a), Some(b)) = (panes[index].shortcut, panes[other].shortcut) {
                    assert!(a != b, "Duplicate pane hotkey in pane set");
                }
                other += 1;
            }
            index += 1;
        }
        Self { panes }
    }
    /// Returns a copy of the definition for `id`. Panics if the set has no such pane.
    pub const fn get(&self, id: PaneId) -> PaneDefinition {
        let mut index = 0;
        while index < N {
            if same_text(self.panes[index].id.0, id.0) {
                return self.panes[index];
            }
            index += 1;
        }
        panic!("Pane is not declared in this pane set");
    }
    /// Borrows all definitions in declaration order, including panes without shortcuts.
    pub const fn definitions(&self) -> &[PaneDefinition] {
        &self.panes
    }
    /// Returns bindings that let every pane use the set's shortcuts in `Mode::Normal`,
    /// including panes with no shortcut of their own.
    pub fn bindings(&self) -> Vec<Binding> {
        bindings(&self.panes)
    }
}

/// Builds `Action::FocusPane` bindings for `Mode::Normal`. Each pane can use every
/// shortcut in the slice, including its own. Supply one scope with unique pane IDs
/// and shortcuts.
pub fn bindings(panes: &[PaneDefinition]) -> Vec<Binding> {
    panes
        .iter()
        .flat_map(|source| {
            panes.iter().filter_map(move |target| {
                target.shortcut.map(|key| {
                    Binding::new(
                        vec![Key::char(key)],
                        Action::FocusPane(target.id),
                        target.label,
                    )
                    .pane(source.id)
                    .command_scope(CommandScope::Screen)
                })
            })
        })
        .collect()
}

/// Validated runtime title and focus-help label for a stable application pane ID.
#[derive(Clone, Debug)]
pub struct PaneMetadata<'a> {
    id: PaneId,
    title: std::borrow::Cow<'a, str>,
    shortcut: Option<char>,
    shortcut_index: Option<usize>,
    label: std::borrow::Cow<'a, str>,
}
impl<'a> PaneMetadata<'a> {
    /// Accepts a borrowed or owned title and defaults the help label to `Focus <title>`.
    /// Returns an error for an empty title or an invalid shortcut. A shortcut must be
    /// an unreserved ASCII letter or digit that occurs in the title with matching case.
    /// Use `runtime_bindings` to check for conflicts across the scope.
    pub fn new(
        id: PaneId,
        title: impl Into<std::borrow::Cow<'a, str>>,
        shortcut: Option<char>,
    ) -> Result<Self, &'static str> {
        let title = title.into();
        if title.is_empty() {
            return Err("Pane titles must not be empty");
        }
        let shortcut_index = shortcut
            .map(|key| {
                if !key.is_ascii_alphanumeric() {
                    return Err("Pane hotkeys must be ASCII letters or digits");
                }
                if reserved_normal_key(key) {
                    return Err(
                        "Pane hotkey conflicts with a framework Normal-mode key or sequence prefix",
                    );
                }
                title.find(key).ok_or(
                    "Pane hotkey must exactly match a character in its title, including case",
                )
            })
            .transpose()?;
        let label = format!("Focus {title}").into();
        Ok(Self {
            id,
            title,
            shortcut,
            shortcut_index,
            label,
        })
    }
    /// Replaces the focus binding's help label while keeping the title and shortcut.
    pub fn with_label(mut self, label: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        self.label = label.into();
        self
    }
    /// Returns the stable ID used to target this pane across title changes.
    pub fn id(&self) -> PaneId {
        self.id
    }
    /// Borrows the title displayed in the pane frame.
    pub fn title(&self) -> &str {
        &self.title
    }
    /// Returns the case-sensitive focus key, or `None` if no shortcut was supplied.
    pub fn shortcut(&self) -> Option<char> {
        self.shortcut
    }
    /// Borrows the description shown in help for the focus binding.
    pub fn label(&self) -> &str {
        &self.label
    }
    pub(crate) fn shortcut_index(&self) -> Option<usize> {
        self.shortcut_index
    }
}
impl From<PaneDefinition> for PaneMetadata<'static> {
    fn from(definition: PaneDefinition) -> Self {
        Self {
            id: definition.id,
            title: definition.title.into(),
            shortcut: definition.shortcut,
            shortcut_index: definition.shortcut_index,
            label: definition.label.into(),
        }
    }
}

/// Validate the entire focus scope before publishing its bindings or layout.
pub fn runtime_bindings(panes: &[PaneMetadata<'_>]) -> Result<Vec<Binding>, &'static str> {
    let mut ids = std::collections::BTreeSet::new();
    let mut shortcuts = std::collections::BTreeSet::new();
    for pane in panes {
        if !ids.insert(pane.id) {
            return Err("Duplicate pane identity in pane set");
        }
        if pane.shortcut.is_some_and(|key| !shortcuts.insert(key)) {
            return Err("Duplicate pane hotkey in pane set");
        }
    }
    Ok(panes
        .iter()
        .flat_map(|source| {
            panes.iter().filter_map(move |target| {
                target.shortcut.map(|key| {
                    Binding::new(
                        vec![Key::char(key)],
                        Action::FocusPane(target.id),
                        target.label.to_string(),
                    )
                    .pane(source.id)
                    .command_scope(CommandScope::Screen)
                })
            })
        })
        .collect())
}

const fn same_text(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a.as_bytes()[index] != b.as_bytes()[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// Declare optional pane shortcuts with compile-time title, reservation and uniqueness checks.
#[macro_export]
macro_rules! pane_set {
    ($(($id:expr, $title:literal $(, $shortcut:literal)?)),* $(,)?) => {
        const {
            $crate::pane_hotkeys::PaneSet::checked([
                $($crate::pane_hotkeys::PaneDefinition::checked(
                    $id, $title, $crate::pane_set!(@shortcut $($shortcut)?), ::core::concat!("Focus ", $title)
                )),*
            ])
        }
    };
    (@shortcut $shortcut:literal) => { ::core::option::Option::Some($shortcut) };
    (@shortcut) => { ::core::option::Option::None };
}
