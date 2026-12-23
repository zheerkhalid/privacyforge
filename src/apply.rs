//! Making changes so that none of them can get lost.
//!
//! What is about to be changed is written to the undo journal first, with the
//! values that are there now ([`Pending`]). When the work is done it becomes
//! an ordinary batch. If PrivacyForge or Windows stopped in between, the next
//! start (or the next command) looks at the PC to see which of the changes
//! were made and enters those, so they can be undone like any other.
//!
//! The journal is read again from the disk each time, and a lock file keeps
//! two windows (or a window and `--apply-profile`) from working at once.

use crate::backend::System;
use crate::engine::{self, Change, Elevator, Executed, Outcome};
use crate::journal::{Journal, Pending};
use crate::model::{Snap, Target};
use std::path::Path;

/// Held while changes are being made.
#[derive(Debug)]
pub struct Lock(#[allow(dead_code)] std::fs::File);

/// Takes the lock.
pub fn lock(dir: &Path) -> Result<Lock, String> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(DELETE_ON_CLOSE)
        .open(dir.join("apply.lock"))
        .map(Lock)
        .map_err(|e| {
            if e.raw_os_error() == Some(32) {
                "Another PrivacyForge is changing settings right now. Try again when it is done."
                    .to_string()
            } else {
                format!("Nothing was changed, because the undo journal cannot be written: {e}")
            }
        })
}

/// Loads the journal; repairs a damaged one and enters unfinished work of an
/// earlier run. Also returns what there is to tell the user.
/// While another PrivacyForge is at work the journal is only read.
pub fn recover(sys: &dyn System, dir: &Path) -> Result<(Journal, Vec<String>), String> {
    if !Journal::path(dir).exists() {
        return Ok((Journal::default(), Vec::new()));
    }
    match lock(dir) {
        Ok(lock) => recover_locked(&lock, sys, dir),
        Err(_) => Journal::load(dir).map(|j| (j, Vec::new())),
    }
}

fn recover_locked(
    _lock: &Lock,
    sys: &dyn System,
    dir: &Path,
) -> Result<(Journal, Vec<String>), String> {
    let (mut j, damage) = Journal::open(dir)?;
    let mut notes: Vec<String> = damage.into_iter().collect();
    if let Some(work) = j.pending.take() {
        let settled = settle(sys, work);
        enter(&mut j, &settled.work, &settled.outcomes, false);
        notes.push(settled.describe());
    }
    if !notes.is_empty() {
        if let Err(e) = j.save(dir) {
            notes.push(format!("The undo journal could not be saved: {e}"));
        }
    }
    Ok((j, notes))
}

/// What [`run`] did.
#[derive(Clone, Debug)]
pub struct Ran {
    pub result: Executed,
    /// The journal with the changes in it.
    pub journal: Journal,
    /// Whether the journal could be saved. If not, the changes are entered
    /// at the next start.
    pub saved: Result<(), String>,
    /// About damage or unfinished work that was found first.
    pub notes: Vec<String>,
}

/// Makes the changes of `work`. `Err` means that nothing was changed.
pub fn run(
    sys: &mut dyn System,
    elevator: Option<Elevator>,
    dir: &Path,
    work: Pending,
    restore_point: Option<String>,
) -> Result<Ran, String> {
    let lock = lock(dir)?;
    let (mut journal, notes) = recover_locked(&lock, sys, dir)?;
    journal.pending = Some(work.clone());
    journal.save(dir).map_err(|e| {
        format!("Nothing was changed, because the undo journal cannot be written: {e}")
    })?;
    let result = engine::execute_split(sys, &work.changes, restore_point, elevator);
    journal.pending = None;
    let restored = matches!(result.restore_point, Some(Ok(())));
    enter(&mut journal, &work, &result.outcomes, restored);
    let saved = journal.save(dir);
    Ok(Ran {
        result,
        journal,
        saved,
        notes,
    })
}

/// Puts the outcomes of some work into the journal.
pub fn enter(j: &mut Journal, work: &Pending, outcomes: &[Outcome], restore_point: bool) {
    match &work.undo {
        Some(steps) => {
            j.commit_undo(steps, |c| {
                outcomes
                    .iter()
                    .any(|o| o.change.target == c.target && o.error.is_none())
            });
        }
        None => {
            j.record(&work.label, outcomes, restore_point, work.time);
        }
    }
}

/// The unfinished work of an earlier run, with what became of it.
#[derive(Clone, Debug)]
pub struct Settled {
    pub work: Pending,
    pub outcomes: Vec<Outcome>,
}

impl Settled {
    /// Invented, for the screenshot of the message.
    pub fn example() -> Settled {
        let change = Change {
            tweak: String::new(),
            title: String::new(),
            target: Target::Task {
                path: String::new(),
            },
            before: Snap::Task(Some(true)),
            after: Snap::Task(Some(false)),
        };
        let one = |n: usize| Outcome {
            change: change.clone(),
            error: (n >= 31).then(String::new),
        };
        Settled {
            work: Pending {
                label: "Apply recommended (interrupted)".into(),
                time: 0,
                changes: Vec::new(),
                undo: None,
            },
            outcomes: (0..46).map(one).collect(),
        }
    }

    /// In plain words, for the user.
    pub fn describe(&self) -> String {
        let made = self.outcomes.iter().filter(|o| o.error.is_none()).count();
        format!(
            "PrivacyForge was stopped in the middle of \u{201c}{}\u{201d}. {made} of {} changes had been made{}.",
            self.work.label.trim_end_matches(" (interrupted)"),
            self.outcomes.len(),
            if self.work.undo.is_some() {
                "; the others can be undone again"
            } else if made > 0 {
                " and can be undone from Undo & history"
            } else {
                ""
            }
        )
    }
}

/// Looks at the PC to see which of the changes were made.
pub fn settle(sys: &dyn System, mut work: Pending) -> Settled {
    let outcomes = engine::made(
        sys,
        &work.changes,
        "PrivacyForge was stopped before this change",
    );
    if work.undo.is_none() {
        work.label.push_str(" (interrupted)");
    }
    Settled { work, outcomes }
}
