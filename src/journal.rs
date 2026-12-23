//! The undo journal: every change PrivacyForge made, with the value it
//! replaced, grouped into batches (one batch per "Apply").

use crate::engine::{Change, Outcome};
use crate::model::{Snap, Target};
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Pending>,
}

/// Work that was started and not yet entered: written before the first
/// change, so that nothing is lost when PrivacyForge or Windows stops half
/// way. See [`crate::apply`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub label: String,
    pub time: i64,
    pub changes: Vec<Change>,
    /// The steps of an undo; `None` for an apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<Vec<UndoStep>>,
}

/// One step of an undo: the change to make (if any) and the entries it closes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoStep {
    /// `None` when the entries were overwritten later and need no write.
    pub change: Option<Change>,
    pub entries: Vec<u64>,
}

impl Journal {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("journal.json")
    }

    /// The state before the last save.
    fn backup_path(dir: &Path) -> PathBuf {
        dir.join("journal.json.bak")
    }

    /// Loads the journal; a missing file is an empty journal. From a damaged
    /// one everything readable is taken, completed from the backup.
    /// `Err` means the file is there but Windows does not let us read it: the
    /// journal must not be replaced then.
    pub fn load(dir: &Path) -> Result<Journal, String> {
        Self::open(dir).map(|(j, _)| j)
    }

    /// Like [`Journal::load`]; also says what happened to a damaged journal.
    pub fn open(dir: &Path) -> Result<(Journal, Option<String>), String> {
        let path = Self::path(dir);
        let bytes = match crate::settings::read_patiently(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok((Journal::default(), None))
            }
            Err(e) => return Err(format!("the undo journal could not be read: {e}")),
        };
        if let Ok(j) = serde_json::from_slice(&bytes) {
            return Ok((j, None));
        }
        // Keep the damaged file for whoever can make more of it.
        let copy = dir.join(format!("journal.damaged-{}.json", crate::sys::now()));
        std::fs::write(&copy, &bytes)
            .map_err(|e| format!("the undo journal is damaged and could not be set aside: {e}"))?;
        let mut j = Self::salvage(&bytes);
        let saved = std::fs::read(Self::backup_path(dir)).unwrap_or_default();
        let backup: Journal =
            serde_json::from_slice(&saved).unwrap_or_else(|_| Self::salvage(&saved));
        for b in backup.batches {
            if !j.batches.iter().any(|x| x.id == b.id) {
                j.batches.push(b);
            }
        }
        for e in backup.entries {
            if !j.entries.iter().any(|x| x.id == e.id) {
                j.entries.push(e);
            }
        }
        // Work of the last run that is not among the batches: look again at
        // what became of it.
        j.pending = backup.pending.filter(|p| {
            !j.batches
                .iter()
                .any(|b| b.time == p.time && b.label == p.label)
        });
        j.batches.sort_by_key(|b| b.id);
        j.entries.sort_by_key(|e| e.id);
        let last = j.entries.iter().map(|e| e.id);
        let last = last.chain(j.batches.iter().map(|b| b.id)).max();
        j.next_id = j.next_id.max(backup.next_id).max(last.unwrap_or(0));
        let note = format!(
            "The undo journal was damaged. {} recorded change{} could be read again; the damaged file was kept as {}.",
            j.entries.len(),
            if j.entries.len() == 1 { "" } else { "s" },
            copy.file_name().unwrap_or_default().to_string_lossy()
        );
        Ok((j, Some(note)))
    }

    /// Takes every readable piece out of a damaged journal: entries and
    /// batches are looked for one by one, wherever the text breaks off.
    fn salvage(bytes: &[u8]) -> Journal {
        let text = String::from_utf8_lossy(bytes);
        let mut j = Journal::default();
        for (at, _) in text.match_indices('{') {
            let mut one = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Value>();
            let Some(Ok(value)) = one.next() else {
                continue;
            };
            if let Ok(e) = serde_json::from_value::<Entry>(value.clone()) {
                if !j.entries.iter().any(|x| x.id == e.id) {
                    j.entries.push(e);
                }
            } else if value.get("label").is_some() && value.get("id").is_some() {
                if let Ok(b) = serde_json::from_value::<Batch>(value) {
                    if !j.batches.iter().any(|x| x.id == b.id) {
                        j.batches.push(b);
                    }
                }
            }
        }
        j
    }

    /// Saves atomically (write a temporary file, then rename it over).
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let path = Self::path(dir);
        // Only a good journal may become the backup.
        let old = std::fs::read(&path).unwrap_or_default();
        if serde_json::from_slice::<Journal>(&old).is_ok() {
            let _ = crate::settings::write_atomic(&Self::backup_path(dir), &old);
        }
        crate::settings::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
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
