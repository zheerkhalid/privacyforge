//! A plain-text report: where every setting stands, what PrivacyForge
//! changed (with the previous values), and what was put back since.

use crate::engine::{self, Reverted, State, Status};
use crate::journal::Journal;
use crate::model::{Category, Tweak};
use crate::sys::format_time;
use std::fmt::Write;

pub struct Input<'a> {
    pub catalog: &'a [Tweak],
    pub statuses: &'a [Status],
    pub journal: &'a Journal,
    pub reverted: &'a [Reverted],
    pub build: u32,
    pub admin: bool,
    pub now: i64,
}

fn mark(state: State) -> &'static str {
    match state {
        State::Private => "[x]",
        State::Partial => "[~]",
        State::NotPrivate => "[ ]",
        State::NotApplicable => " - ",
    }
}

/// The report as Markdown-flavoured plain text.
pub fn text(input: &Input) -> String {
    let mut o = String::new();
    let s = engine::summary(input.catalog, input.statuses);
    let _ = writeln!(o, "# PrivacyForge report");
    let _ = writeln!(o);
    let _ = writeln!(
        o,
        "Made {} · PrivacyForge {} · Windows build {} · {}",
        format_time(input.now),
        env!("CARGO_PKG_VERSION"),
        input.build,
        if input.admin {
            "run as administrator"
        } else {
            "run without administrator rights"
        }
    );
    let _ = writeln!(o);
    let _ = writeln!(o, "Privacy score: {}/100", s.score);
    let _ = writeln!(
        o,
        "Private: {} · Partly private: {} · Not private: {} · Not on this PC: {}",
        s.private, s.partial, s.not_private, s.not_applicable
    );
    let _ = writeln!(o, "Recommended settings still open: {}", s.recommended_open);
    let _ = writeln!(o);
    let _ = writeln!(
        o,
        "Legend: [x] private  [~] partly private  [ ] not private  - not on this PC"
    );

    for cat in Category::ALL {
        let rows: Vec<(&Tweak, &Status)> = input
            .catalog
            .iter()
            .zip(input.statuses)
            .filter(|(t, _)| t.category == cat)
            .collect();
        if rows.is_empty() {
            continue;
        }
        let _ = writeln!(o);
        let _ = writeln!(o, "## {}", cat.title());
        for (t, st) in rows {
            let scope = if t.needs_admin() { " (whole PC)" } else { "" };
            let changed = if input.journal.is_changed(t.id) {
                " · changed by PrivacyForge"
            } else {
                ""
            };
            let _ = writeln!(
                o,
                "{} {}{} · {}{}",
                mark(st.state),
                t.title,
                scope,
                t.level.label(),
                changed
            );
        }
    }

    let _ = writeln!(o);
    let _ = writeln!(o, "## Changes made by PrivacyForge");
    if input.journal.batches.is_empty() {
        let _ = writeln!(o, "None yet.");
    }
    for b in input.journal.batches.iter().rev() {
        let _ = writeln!(o);
        let _ = writeln!(
            o,
            "### {} · {}{}",
            format_time(b.time),
            b.label,
            if b.restore_point {
                " · restore point made first"
            } else {
                ""
            }
        );
        for e in input.journal.entries_of_batch(b.id) {
            let _ = writeln!(
                o,
                "- {}: {}  {} -> {}{}",
                e.title,
                e.target.describe(),
                e.before.describe(),
                e.after.describe(),
                if e.undone { "  (undone)" } else { "" }
            );
        }
    }

    let _ = writeln!(o);
    let _ = writeln!(o, "## Put back since (for example by a Windows update)");
    if input.reverted.is_empty() {
        let _ = writeln!(o, "Nothing: every change is still in place.");
    }
    for r in input.reverted {
        let _ = writeln!(
            o,
            "- {}: {}  is {}, PrivacyForge set {}",
            r.title,
            r.target.describe(),
            r.found.describe(),
            r.expected.describe()
        );
    }
    o
}
