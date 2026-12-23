//! State detection, change plans, execution and the privacy score.
//!
//! Nothing here knows whether it talks to the real PC or to memory: it all
//! goes through [`System`].

use crate::backend::{self, Res, System};
use crate::journal::Journal;
use crate::model::{Level, Snap, Target, Tweak};
use serde::{Deserialize, Serialize};

/// Where a setting stands on this PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum State {
    /// Every part is on the private side.
    Private,
    /// Some parts are private, some are not.
    Partial,
    /// Nothing is private yet (usually the Windows default).
    NotPrivate,
    /// Not on this version of Windows, or nothing of it is installed.
    NotApplicable,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Private => "Private",
            State::Partial => "Partly private",
            State::NotPrivate => "Not private",
            State::NotApplicable => "Not on this PC",
        }
    }
}

/// One part of a setting, as read now.
#[derive(Clone, Debug)]
pub struct OpStatus {
    pub target: Target,
    pub current: Snap,
    pub private: bool,
    /// A service or task that is not installed: ignored.
    pub missing: bool,
}

/// A setting as read now.
#[derive(Clone, Debug)]
pub struct Status {
    pub id: &'static str,
    pub state: State,
    pub ops: Vec<OpStatus>,
    /// A read error, if any part could not be read.
    pub error: Option<String>,
}

/// Reads one setting.
pub fn status(sys: &dyn System, tweak: &Tweak) -> Status {
    let mut ops = Vec::new();
    let mut error = None;
    for op in tweak.ops {
        let target = op.target();
        match backend::read(sys, &target) {
            Ok(current) => {
                let missing = current.missing();
                let private = !missing && op.is_private(&current);
                ops.push(OpStatus {
                    target,
                    current,
                    private,
                    missing,
                });
            }
            Err(e) => {
                error.get_or_insert(e);
            }
        }
    }
    let present: Vec<&OpStatus> = ops.iter().filter(|o| !o.missing).collect();
    let old_build = tweak.min_build > 0 && sys.windows_build() < tweak.min_build;
    let state = if old_build || (present.is_empty() && error.is_none()) {
        State::NotApplicable
    } else if error.is_some() {
        // A part that cannot be read must not be taken for private.
        if present.iter().any(|o| o.private) {
            State::Partial
        } else {
            State::NotPrivate
        }
    } else if present.iter().all(|o| o.private) {
        State::Private
    } else if present.iter().any(|o| o.private) {
        State::Partial
    } else {
        State::NotPrivate
    };
    Status {
        id: tweak.id,
        state,
        ops,
        error,
    }
}

/// Reads every setting of a catalog.
pub fn statuses(sys: &dyn System, catalog: &[Tweak]) -> Vec<Status> {
    catalog.iter().map(|t| status(sys, t)).collect()
}

/// Which side of a setting to move to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The private value.
    Private,
    /// The Windows default.
    Default,
}

/// One change to make: a target, what it is now and what it becomes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The setting id, or `app` for app removal.
    pub tweak: String,
    /// The setting title or the app's friendly name (for the journal and report).
    pub title: String,
    pub target: Target,
    pub before: Snap,
    pub after: Snap,
}

impl Change {
    pub fn needs_admin(&self) -> bool {
        self.target.needs_admin()
    }
}

/// The changes that move a setting to one side. Parts already there, and
/// services or tasks that are not installed, are left out.
pub fn plan_tweak(sys: &dyn System, tweak: &Tweak, side: Side) -> Res<Vec<Change>> {
    if tweak.min_build > 0 && sys.windows_build() < tweak.min_build {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for op in tweak.ops {
        let target = op.target();
        let current = backend::read(sys, &target)?;
        if current.missing() {
            continue;
        }
        let after = match side {
            Side::Private => {
                if op.is_private(&current) {
                    continue;
                }
                op.private_snap()
            }
            Side::Default => {
                // Only private parts go back; parts that are already not
                // private (for example a value that is simply not set) stay.
                let d = op.default_snap();
                if same(&current, &d) || !op.is_private(&current) {
                    continue;
                }
                d
            }
        };
        out.push(Change {
            tweak: tweak.id.to_string(),
            title: tweak.title.to_string(),
            target,
            before: current,
            after,
        });
    }
    Ok(out)
}

/// Whether two states are the same (registry strings compare without case).
pub fn same(a: &Snap, b: &Snap) -> bool {
    match (a, b) {
        (
            Snap::Reg(Some(crate::model::RegValue::String(x))),
            Snap::Reg(Some(crate::model::RegValue::String(y))),
        ) => x.eq_ignore_ascii_case(y),
        _ => a == b,
    }
}

/// The changes of "Apply recommended": every Recommended setting that applies
/// to this PC and is not private yet.
pub fn plan_recommended(sys: &dyn System, catalog: &[Tweak]) -> Res<Vec<Change>> {
    let mut out = Vec::new();
    for t in catalog.iter().filter(|t| t.level == Level::Recommended) {
        out.extend(plan_tweak(sys, t, Side::Private)?);
    }
    Ok(out)
}

/// The changes that move several settings to a side, in one list, and what
/// was left out because it could not be read.
pub fn plan_many<'a>(
    sys: &dyn System,
    tweaks: impl IntoIterator<Item = (&'a Tweak, Side)>,
) -> (Vec<Change>, Vec<String>) {
    let (mut changes, mut notes) = (Vec::new(), Vec::new());
    for (t, side) in tweaks {
        match plan_tweak(sys, t, side) {
            Ok(c) => changes.extend(c),
            Err(e) => notes.push(format!(
                "\"{}\" could not be read and is left as it is: {e}",
                t.title
            )),
        }
    }
    (changes, notes)
}

/// Looks at the PC to see which changes were made; the others get `why`.
pub fn made(sys: &dyn System, changes: &[Change], why: &str) -> Vec<Outcome> {
    changes
        .iter()
        .map(|c| {
            let there = backend::read(sys, &c.target).is_ok_and(|now| same(&now, &c.after));
            Outcome {
                change: c.clone(),
                error: (!there || same(&c.before, &c.after)).then(|| why.to_string()),
            }
        })
        .collect()
}

/// What happened to one change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub change: Change,
    /// `None` when it worked.
    pub error: Option<String>,
}

/// Makes the changes, one by one. The `before` of each change is read again
/// just before it is written, so the journal holds the true previous value.
pub fn execute(sys: &mut dyn System, changes: &[Change]) -> Vec<Outcome> {
    changes
        .iter()
        .map(|c| {
            let mut change = c.clone();
            if let Ok(now) = backend::read(sys, &c.target) {
                change.before = now;
            }
            if same(&change.before, &change.after) {
                return Outcome {
                    change,
                    error: None,
                };
            }
            let error = backend::write(sys, &c.target, &c.after).err();
            Outcome { change, error }
        })
        .collect()
}

/// What a non-administrator process asks its elevated helper to do.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ElevatedRequest {
    /// Create a restore point with this description first.
    pub restore_point: Option<String>,
    pub changes: Vec<Change>,
}

/// The helper's answer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ElevatedResponse {
    /// `Some(Ok)` when a restore point was made, `Some(Err)` when it failed.
    pub restore_point: Option<Result<(), String>>,
    pub outcomes: Vec<Outcome>,
}

/// Runs an [`ElevatedRequest`] in this (elevated) process.
pub fn serve(sys: &mut dyn System, req: &ElevatedRequest) -> ElevatedResponse {
    let restore_point = req
        .restore_point
        .as_ref()
        .map(|d| sys.create_restore_point(d));
    // A failed restore point stops everything: the user asked for one first.
    if let Some(Err(e)) = &restore_point {
        let outcomes = req
            .changes
            .iter()
            .map(|c| Outcome {
                change: c.clone(),
                error: Some(format!(
                    "not changed, because the restore point failed: {e}"
                )),
            })
            .collect();
        return ElevatedResponse {
            restore_point,
            outcomes,
        };
    }
    ElevatedResponse {
        restore_point,
        outcomes: execute(sys, &req.changes),
    }
}

/// Runs a request in an elevated helper process (asks for permission).
pub type Elevator = fn(&ElevatedRequest) -> Res<ElevatedResponse>;

/// The result of [`execute_split`].
#[derive(Clone, Debug, Default)]
pub struct Executed {
    pub outcomes: Vec<Outcome>,
    pub restore_point: Option<Result<(), String>>,
}

/// Makes changes, sending those that need administrator rights (and the
/// restore point) to an elevated helper when this process is not elevated.
/// Without an elevator everything runs here (tests and the demo).
pub fn execute_split(
    sys: &mut dyn System,
    changes: &[Change],
    restore_point: Option<String>,
    elevator: Option<Elevator>,
) -> Executed {
    let elevate = !sys.is_admin() && elevator.is_some();
    let (admin, user): (Vec<Change>, Vec<Change>) = if elevate {
        changes.iter().cloned().partition(|c| c.needs_admin())
    } else {
        (Vec::new(), changes.to_vec())
    };
    let mut result = Executed::default();
    let mut order: Vec<Outcome> = Vec::new();
    if elevate && (restore_point.is_some() || !admin.is_empty()) {
        let req = ElevatedRequest {
            restore_point: restore_point.clone(),
            changes: admin.clone(),
        };
        match (elevator.expect("checked"))(&req) {
            Ok(resp) => {
                result.restore_point = resp.restore_point;
                order.extend(resp.outcomes);
            }
            Err(e) => {
                result.restore_point = restore_point.as_ref().map(|_| Err(e.clone()));
                // The helper may have stopped half way: see what it did.
                order.extend(made(sys, &admin, &e));
            }
        }
    } else if let Some(d) = &restore_point {
        result.restore_point = Some(sys.create_restore_point(d));
    }
    if let Some(Err(e)) = &result.restore_point {
        // The user asked for a restore point first: without it, change nothing.
        order.extend(user.iter().map(|c| Outcome {
            change: c.clone(),
            error: Some(format!(
                "not changed, because the restore point failed: {e}"
            )),
        }));
    } else {
        order.extend(execute(sys, &user));
    }
    // Report in the order the changes were planned.
    for c in changes {
        if let Some(i) = order
            .iter()
            .position(|o| o.change.target == c.target && o.change.after == c.after)
        {
            result.outcomes.push(order.remove(i));
        }
    }
    result.outcomes.extend(order);
    result
}

/// A setting PrivacyForge changed that is no longer the way it left it:
/// typically a Windows update put the old value back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reverted {
    pub tweak: String,
    pub title: String,
    pub target: Target,
    /// What PrivacyForge set.
    pub expected: Snap,
    /// What it is now.
    pub found: Snap,
}

/// Compares what the journal says PrivacyForge set with what is there now.
pub fn reverted(sys: &dyn System, journal: &Journal) -> Vec<Reverted> {
    let mut out = Vec::new();
    // Listing the apps takes seconds, so it is done once for all of them.
    let mut apps = None;
    for e in journal.latest_active() {
        let now = match &e.target {
            Target::App { name } => apps
                .get_or_insert_with(|| sys.apps())
                .as_ref()
                .map(|list| Snap::App(list.iter().any(|a| a.name.eq_ignore_ascii_case(name))))
                .map_err(|e| e.clone()),
            target => backend::read(sys, target),
        };
        let Ok(now) = now else {
            continue;
        };
        if now.missing() {
            continue;
        }
        if !same(&now, &e.after) {
            out.push(Reverted {
                tweak: e.tweak.clone(),
                title: e.title.clone(),
                target: e.target.clone(),
                expected: e.after.clone(),
                found: now,
            });
        }
    }
    out
}

/// The changes that put reverted settings back.
pub fn plan_reapply(items: &[Reverted]) -> Vec<Change> {
    items
        .iter()
        .map(|r| Change {
            tweak: r.tweak.clone(),
            title: r.title.clone(),
            target: r.target.clone(),
            before: r.found.clone(),
            after: r.expected.clone(),
        })
        .collect()
}

/// Counts for the overview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// 0..=100.
    pub score: u32,
    pub private: usize,
    pub partial: usize,
    pub not_private: usize,
    pub not_applicable: usize,
    /// Recommended settings that are not private yet.
    pub recommended_open: usize,
}

/// The privacy score: the weighted share of Recommended (weight 3) and
/// Limited (weight 1) settings that are private. Partly private counts half.
/// Not recommended settings do not count, so the score can reach 100 without them.
pub fn summary(catalog: &[Tweak], statuses: &[Status]) -> Summary {
    let mut s = Summary::default();
    let (mut got, mut total) = (0u32, 0u32);
    for (t, st) in catalog.iter().zip(statuses) {
        let w = t.level.weight() * 2;
        match st.state {
            State::Private => {
                s.private += 1;
                got += w;
                total += w;
            }
            State::Partial => {
                s.partial += 1;
                got += w / 2;
                total += w;
            }
            State::NotPrivate => {
                s.not_private += 1;
                total += w;
            }
            State::NotApplicable => s.not_applicable += 1,
        }
        if t.level == Level::Recommended && matches!(st.state, State::NotPrivate | State::Partial) {
            s.recommended_open += 1;
        }
    }
    s.score = if total == 0 {
        100
    } else {
        ((got as f64 / total as f64) * 100.0).round() as u32
    };
    s
}

/// How many of these changes that need administrator rights.
pub fn admin_count(changes: &[Change]) -> usize {
    changes.iter().filter(|c| c.needs_admin()).count()
}
