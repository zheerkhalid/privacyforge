//! The undo journal: every change PrivacyForge made, with the value it
//! replaced, grouped into batches (one batch per "Apply").

use crate::engine::{Change, Outcome};
use crate::model::{Snap, Target};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub batch: u64,
    /// Unix seconds.
    pub time: i64,
    pub tweak: String,
    pub title: String,
    pub target: Target,
    pub before: Snap,
    pub after: Snap,
    #[serde(default)]
    pub undone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    pub id: u64,
    pub time: i64,
    pub label: String,
    /// Whether a restore point was made before it.
    #[serde(default)]
    pub restore_point: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub next_id: u64,
    pub batches: Vec<Batch>,
    pub entries: Vec<Entry>,
}

/// One step of an undo: the change to make (if any) and the entries it closes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoStep {
    /// `None` when the entries were overwritten later and need no write.
    pub change: Option<Change>,
    pub entries: Vec<u64>,
}

impl Journal {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("journal.json")
    }

    /// Loads the journal; a missing file is an empty journal.
    pub fn load(dir: &Path) -> Result<Journal, String> {
        match std::fs::read_to_string(Self::path(dir)) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("the journal could not be read: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Journal::default()),
            Err(e) => Err(format!("the journal could not be read: {e}")),
        }
    }

    /// Saves atomically (write a temporary file, then rename it over).
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = dir.join("journal.json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, Self::path(dir)).map_err(|e| e.to_string())
    }

    fn next(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Records the changes that worked as a new batch. Returns the batch id,
    /// or `None` when nothing changed.
    pub fn record(
        &mut self,
        label: &str,
        outcomes: &[Outcome],
        restore_point: bool,
        now: i64,
    ) -> Option<u64> {
        let done: Vec<&Outcome> = outcomes
            .iter()
            .filter(|o| {
                o.error.is_none() && !crate::engine::same(&o.change.before, &o.change.after)
            })
            .collect();
        if done.is_empty() {
            return None;
        }
        let batch = self.next();
        self.batches.push(Batch {
            id: batch,
            time: now,
            label: label.to_string(),
            restore_point,
        });
        for o in done {
            let id = self.next();
            self.entries.push(Entry {
                id,
                batch,
                time: now,
                tweak: o.change.tweak.clone(),
                title: o.change.title.clone(),
                target: o.change.target.clone(),
                before: o.change.before.clone(),
                after: o.change.after.clone(),
                undone: false,
            });
        }
        Some(batch)
    }

    pub fn active(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.undone)
    }

    /// For each target, the most recent entry that is not undone.
    pub fn latest_active(&self) -> Vec<&Entry> {
        let mut seen = BTreeSet::new();
        let mut out: Vec<&Entry> = Vec::new();
        for e in self.entries.iter().rev().filter(|e| !e.undone) {
            if seen.insert(&e.target) {
                out.push(e);
            }
        }
        out.reverse();
        out
    }

    /// Whether PrivacyForge has changed this setting (and not undone it).
    pub fn is_changed(&self, tweak: &str) -> bool {
        self.active().any(|e| e.tweak == tweak)
    }

    pub fn entries_of_batch(&self, batch: u64) -> Vec<&Entry> {
        self.entries.iter().filter(|e| e.batch == batch).collect()
    }

    pub fn ids_of_tweak(&self, tweak: &str) -> Vec<u64> {
        self.active()
            .filter(|e| e.tweak == tweak)
            .map(|e| e.id)
            .collect()
    }

    pub fn ids_of_batch(&self, batch: u64) -> Vec<u64> {
        self.active()
            .filter(|e| e.batch == batch)
            .map(|e| e.id)
            .collect()
    }

    pub fn ids_all(&self) -> Vec<u64> {
        self.active().map(|e| e.id).collect()
    }

    /// Plans undoing some entries. For each target the value is put back to
    /// what it was before the earliest selected entry of the unbroken run of
    /// selected entries at the end of its history. Entries that later,
    /// unselected entries overwrote need no write.
    pub fn undo_plan(&self, ids: &[u64]) -> Vec<UndoStep> {
        let selected: BTreeSet<u64> = ids.iter().copied().collect();
        let mut targets: Vec<&Target> = Vec::new();
        for e in self.active().filter(|e| selected.contains(&e.id)) {
            if !targets.contains(&&e.target) {
                targets.push(&e.target);
            }
        }
        let mut steps = Vec::new();
        // Undo in reverse order of the original changes.
        targets.reverse();
        for target in targets {
            let chain: Vec<&Entry> = self.active().filter(|e| &e.target == target).collect();
            let mut suffix = Vec::new();
            for e in chain.iter().rev() {
                if selected.contains(&e.id) {
                    suffix.push(*e);
                } else {
                    break;
                }
            }
            let superseded: Vec<u64> = chain
                .iter()
                .filter(|e| selected.contains(&e.id) && !suffix.iter().any(|s| s.id == e.id))
                .map(|e| e.id)
                .collect();
            if let Some(first) = suffix.last() {
                let last = suffix[0];
                steps.push(UndoStep {
                    change: Some(Change {
                        tweak: first.tweak.clone(),
                        title: first.title.clone(),
                        target: target.clone(),
                        before: last.after.clone(),
                        after: first.before.clone(),
                    }),
                    entries: suffix.iter().map(|e| e.id).collect(),
                });
            }
            if !superseded.is_empty() {
                steps.push(UndoStep {
                    change: None,
                    entries: superseded,
                });
            }
        }
        steps
    }

    /// Marks entries undone after their undo was carried out. `ok(step)` says
    /// whether the step's change worked (steps without a change always count).
    pub fn commit_undo(&mut self, steps: &[UndoStep], worked: impl Fn(&Change) -> bool) -> usize {
        let mut close: BTreeSet<u64> = BTreeSet::new();
        for s in steps {
            if s.change.as_ref().is_none_or(&worked) {
                close.extend(s.entries.iter().copied());
            }
        }
        // An overwritten entry that is undone hands its "before" to the next
        // entry on the same target that stays, so undoing that one later goes
        // all the way back.
        let ids: Vec<u64> = close.iter().copied().collect();
        for id in ids {
            let Some(pos) = self.entries.iter().position(|e| e.id == id) else {
                continue;
            };
            let target = self.entries[pos].target.clone();
            let before = self.entries[pos].before.clone();
            if let Some(next) = self
                .entries
                .iter_mut()
                .find(|e| e.id > id && !e.undone && !close.contains(&e.id) && e.target == target)
            {
                next.before = before;
            }
        }
        let mut n = 0;
        for e in self.entries.iter_mut() {
            if close.contains(&e.id) && !e.undone {
                e.undone = true;
                n += 1;
            }
        }
        n
    }
}

/// The changes of an undo plan that need writing.
pub fn changes_of(steps: &[UndoStep]) -> Vec<Change> {
    steps.iter().filter_map(|s| s.change.clone()).collect()
}
