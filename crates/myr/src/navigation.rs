use std::num::NonZeroUsize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HistoryEntryId(usize);

pub struct HistoryEntry<'a, Screen> {
    pub id: HistoryEntryId,
    pub screen: &'a Screen,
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
    pub fn current_id(&self) -> HistoryEntryId {
        self.entries[self.current].id
    }
    pub fn get_mut(&mut self, id: HistoryEntryId) -> Option<&mut Screen> {
        self.entries
            .iter_mut()
            .find(|e| e.id == id)
            .map(|e| &mut e.screen)
    }
    pub fn forward_entries(&self) -> impl Iterator<Item = &Screen> {
        self.entries[self.current + 1..].iter().map(|e| &e.screen)
    }
    pub fn current(&self) -> &Screen {
        &self.entries[self.current].screen
    }
    pub fn current_mut(&mut self) -> &mut Screen {
        &mut self.entries[self.current].screen
    }
    /// Refresh shared-data projections without replacing each entry's navigation state.
    pub fn screens_mut(&mut self) -> impl Iterator<Item = &mut Screen> {
        self.entries.iter_mut().map(|entry| &mut entry.screen)
    }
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
        let Some(index) = self.entries.iter().position(|entry| entry.id == id) else {
            return false;
        };
        if index == self.current {
            return false;
        }
        self.current = index;
        true
    }
    pub fn can_go_back(&self) -> bool {
        self.current > 0
    }
    pub fn can_go_forward(&self) -> bool {
        self.current + 1 < self.entries.len()
    }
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
    pub fn back(&mut self) -> bool {
        if !self.can_go_back() {
            return false;
        }
        self.current -= 1;
        true
    }
    pub fn forward(&mut self) -> bool {
        if !self.can_go_forward() {
            return false;
        }
        self.current += 1;
        true
    }
}
