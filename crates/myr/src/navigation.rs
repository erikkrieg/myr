use std::num::NonZeroUsize;

/// Identifies a visit within one history. Each new visit gets a fresh ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HistoryEntryId(usize);

/// A borrowed view of one retained visit in `History::entries`.
pub struct HistoryEntry<'a, Screen> {
    /// Stable ID for restoring this visit, even if its position changes.
    pub id: HistoryEntryId,
    /// Screen state retained for this visit.
    pub screen: &'a Screen,
    /// Whether this visit is current.
    pub is_current: bool,
}

#[derive(Debug)]
struct Entry<Screen> {
    id: HistoryEntryId,
    screen: Screen,
}

/// Browser-style history of application-owned screen states.
///
/// Visiting after Back discards the forward branch. Back/Forward retain each
/// entry's cursor, focus and other view state without cloning it. Floating tasks
/// belong above this history: the host closes or guards them before navigating.
#[derive(Debug)]
pub struct History<Screen> {
    entries: Vec<Entry<Screen>>,
    next_id: usize,
    current: usize,
}
impl<Screen> History<Screen> {
    /// Starts a history with `root` as its only visit.
    pub fn new(root: Screen) -> Self {
        Self {
            entries: vec![Entry {
                id: HistoryEntryId(0),
                screen: root,
            }],
            next_id: 1,
            current: 0,
        }
    }
    pub(crate) fn map<T>(self, mut f: impl FnMut(Screen) -> T) -> History<T> {
        History {
            entries: self
                .entries
                .into_iter()
                .map(|entry| Entry {
                    id: entry.id,
                    screen: f(entry.screen),
                })
                .collect(),
            next_id: self.next_id,
            current: self.current,
        }
    }

    // IDs increase even across branches and pruning. Positions can change.
    fn index(&self, id: HistoryEntryId) -> Option<usize> {
        self.entries
            .binary_search_by_key(&id, |entry| entry.id)
            .ok()
    }

    pub(crate) fn adjacent(&self, forward: bool) -> Option<HistoryEntryId> {
        let index = if forward {
            self.current + 1
        } else {
            self.current.checked_sub(1)?
        };
        self.entries.get(index).map(|entry| entry.id)
    }
    /// Returns the ID to keep when a later result belongs to this visit.
    pub fn current_id(&self) -> HistoryEntryId {
        self.entries[self.current].id
    }
    /// Borrows the screen without navigating, or returns `None` if the visit is gone.
    pub fn get_mut(&mut self, id: HistoryEntryId) -> Option<&mut Screen> {
        let index = self.index(id)?;
        Some(&mut self.entries[index].screen)
    }
    /// Yields the screens a new visit would discard, starting with the next one.
    pub fn forward_entries(&self) -> impl Iterator<Item = &Screen> {
        self.entries[self.current + 1..].iter().map(|e| &e.screen)
    }
    /// Borrows the screen at the current history position.
    pub fn current(&self) -> &Screen {
        &self.entries[self.current].screen
    }
    /// Borrows the current screen for changes that persist across Back and Forward.
    pub fn current_mut(&mut self) -> &mut Screen {
        &mut self.entries[self.current].screen
    }
    /// Refresh shared-data projections without replacing each entry's navigation state.
    pub fn screens_mut(&mut self) -> impl Iterator<Item = &mut Screen> {
        self.entries.iter_mut().map(|entry| &mut entry.screen)
    }
    /// Yields all retained visits from oldest to newest, including the forward branch.
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = HistoryEntry<'_, Screen>> {
        self.entries
            .iter()
            .enumerate()
            .map(|(index, entry)| HistoryEntry {
                id: entry.id,
                screen: &entry.screen,
                is_current: index == self.current,
            })
    }
    /// Restore a retained visit without loading it, adding an entry or discarding Forward.
    pub fn jump(&mut self, id: HistoryEntryId) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        if index == self.current {
            return false;
        }
        self.current = index;
        true
    }
    /// Returns `true` if an earlier visit can be restored.
    pub fn can_go_back(&self) -> bool {
        self.current > 0
    }
    /// Returns `true` if a later visit can be restored.
    pub fn can_go_forward(&self) -> bool {
        self.current + 1 < self.entries.len()
    }
    /// Makes `screen` current under a fresh ID and discards all forward visits.
    /// Panics if the history runs out of visit IDs.
    pub fn visit(&mut self, screen: Screen) {
        let id = HistoryEntryId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("History identity exhausted");
        self.entries.truncate(self.current + 1);
        self.entries.push(Entry { id, screen });
        self.current += 1;
    }
    pub(crate) fn retain_recent(
        &mut self,
        limit: NonZeroUsize,
        protected: impl Fn(&Screen) -> bool,
    ) {
        let older = (self.current + 1).saturating_sub(limit.get());
        if older == 0 {
            return;
        }
        let first_recent = self.entries[older].id;
        let before = self.entries.len();
        self.entries
            .retain(|entry| entry.id >= first_recent || protected(&entry.screen));
        self.current -= before - self.entries.len();
    }
    /// Restores the preceding visit. Returns `false` at the oldest retained visit.
    pub fn back(&mut self) -> bool {
        if !self.can_go_back() {
            return false;
        }
        self.current -= 1;
        true
    }
    /// Restores the following visit. Returns `false` at the newest visit.
    pub fn forward(&mut self) -> bool {
        if !self.can_go_forward() {
            return false;
        }
        self.current += 1;
        true
    }
}
