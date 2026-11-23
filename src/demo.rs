//! Invented data for `--demo` and the screenshots: an in-memory PC that has
//! had a few changes made by PrivacyForge, one of which "Windows put back".
//! Nothing here reads or changes the real PC.

use crate::backend::{self, MemorySystem};
use crate::engine::{self, Side};
use crate::journal::Journal;
use crate::model::{Category, Level, Snap, Target};

/// The invented "now": 2026-11-24 10:30 UTC.
pub const NOW: i64 = 1_795_516_200;
const DAY: i64 = 86_400;

/// Invented installed apps: (package name, framework, non-removable, signature).
const APPS: &[(&str, bool, bool, &str)] = &[
    ("Microsoft.BingNews", false, false, "Store"),
    ("Microsoft.BingSearch", false, false, "Store"),
    ("Microsoft.GetHelp", false, false, "Store"),
    ("Microsoft.MicrosoftOfficeHub", false, false, "Store"),
    (
        "Microsoft.MicrosoftSolitaireCollection",
        false,
        false,
        "Store",
    ),
    ("Microsoft.WindowsFeedbackHub", false, false, "Store"),
    ("Clipchamp.Clipchamp", false, false, "Store"),
    ("Microsoft.Copilot", false, false, "Store"),
    ("Microsoft.PowerAutomateDesktop", false, false, "Store"),
    ("Microsoft.Todos", false, false, "Store"),
    ("Microsoft.YourPhone", false, false, "Store"),
    ("Microsoft.XboxGamingOverlay", false, false, "Store"),
    ("Microsoft.GamingApp", false, false, "Store"),
    ("Microsoft.ZuneMusic", false, false, "Store"),
    ("Microsoft.OutlookForWindows", false, false, "Store"),
    ("MSTeams", false, false, "Store"),
    ("Microsoft.WindowsAlarms", false, false, "Store"),
    ("Microsoft.WindowsCamera", false, false, "Store"),
    ("Microsoft.WindowsCalculator", false, false, "Store"),
    ("Microsoft.Windows.Photos", false, false, "Store"),
    ("Microsoft.WindowsNotepad", false, false, "Store"),
    ("Microsoft.ScreenSketch", false, false, "Store"),
    ("Microsoft.Paint", false, false, "Store"),
    ("Microsoft.WindowsTerminal", false, false, "Store"),
    ("Microsoft.WindowsStore", false, false, "Store"),
    ("Microsoft.DesktopAppInstaller", false, false, "Store"),
    ("Microsoft.VCLibs.140.00", true, false, "Store"),
    ("Microsoft.UI.Xaml.2.8", true, false, "Store"),
    ("Microsoft.SecHealthUI", false, true, "System"),
    (
        "Microsoft.Windows.ShellExperienceHost",
        false,
        true,
        "System",
    ),
];

/// Apps the demo journal removed earlier.
const REMOVED: &[&str] = &["Microsoft.BingWeather", "Microsoft.Getstarted"];

fn build() -> (MemorySystem, Journal) {
    let catalog = crate::catalog::catalog();
    let mut sys = MemorySystem::new();
    sys.admin = false;
    sys.build = 26100;
    backend::install_catalog_defaults(&mut sys, catalog);
    for (name, fw, nr, sig) in APPS {
        sys.add_app(name, *fw, *nr, sig);
    }
    for name in REMOVED {
        sys.add_app(name, false, false, "Store");
    }
    // Things the user had already set in Windows Settings before.
    for t in catalog
        .iter()
        .filter(|t| t.category == Category::Permissions && t.level != Level::Recommended)
        .take(2)
    {
        if let Ok(c) = engine::plan_tweak(&sys, t, Side::Private) {
            engine::execute(&mut sys, &c);
        }
    }

    let mut journal = Journal::default();
    // 1. Five days ago: the recommended diagnostics, ads and search settings.
    let mut changes = Vec::new();
    for t in catalog.iter().filter(|t| {
        t.level == Level::Recommended
            && matches!(
                t.category,
                Category::Telemetry | Category::Ads | Category::Search
            )
    }) {
        changes.extend(engine::plan_tweak(&sys, t, Side::Private).unwrap_or_default());
    }
    let out = engine::execute(&mut sys, &changes);
    journal.record("Apply recommended", &out, true, NOW - 5 * DAY - 3600 * 3);

    // 2. Two days ago: two apps removed.
    let changes: Vec<_> = REMOVED
        .iter()
        .map(|name| engine::Change {
            tweak: "app".into(),
            title: crate::apps::friendly_name(
                &sys.apps
                    .iter()
                    .find(|a| a.name == *name)
                    .cloned()
                    .unwrap_or_default_app(name),
            ),
            target: Target::App {
                name: name.to_string(),
            },
            before: Snap::App(true),
            after: Snap::App(false),
        })
        .collect();
    let out = engine::execute(&mut sys, &changes);
    journal.record("Remove 2 apps", &out, false, NOW - 2 * DAY - 3600 * 5);

    // 3. Yesterday: Copilot and AI settings.
    let mut changes = Vec::new();
    for t in catalog
        .iter()
        .filter(|t| t.category == Category::Ai && t.level == Level::Recommended)
        .take(3)
    {
        changes.extend(engine::plan_tweak(&sys, t, Side::Private).unwrap_or_default());
    }
    let n = changes
        .iter()
        .map(|c| c.tweak.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let out = engine::execute(&mut sys, &changes);
    journal.record(
        &format!("Apply {n} setting{}", if n == 1 { "" } else { "s" }),
        &out,
        false,
        NOW - DAY - 3600 * 2,
    );

    // A Windows update put one of the first changes back.
    if let Some(e) = journal
        .entries
        .iter()
        .find(|e| e.batch == 1 && matches!(e.target, Target::Reg { .. }))
        .cloned()
    {
        let _ = backend::write(&mut sys, &e.target, &e.before);
    }
    sys.writes = 0;
    (sys, journal)
}

trait OrDefaultApp {
    fn unwrap_or_default_app(self, name: &str) -> crate::model::InstalledApp;
}

impl OrDefaultApp for Option<crate::model::InstalledApp> {
    fn unwrap_or_default_app(self, name: &str) -> crate::model::InstalledApp {
        self.unwrap_or(crate::model::InstalledApp {
            name: name.to_string(),
            full_name: name.to_string(),
            version: String::new(),
            family: String::new(),
            is_framework: false,
            non_removable: false,
            signature: String::new(),
        })
    }
}

/// The invented PC.
pub fn system() -> MemorySystem {
    build().0
}

/// The invented undo journal that goes with [`system`].
pub fn journal() -> Journal {
    build().1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_is_consistent() {
        let (sys, journal) = build();
        // Apps listed as removed are not installed, and can be reinstalled.
        for name in REMOVED {
            assert!(!sys.apps.iter().any(|a| a.name == *name));
            assert!(sys.removed.iter().any(|a| a.name == *name));
        }
        if !crate::catalog::catalog().is_empty() {
            assert!(journal.batches.len() >= 2);
            // Exactly one change was put back.
            let reverted = engine::reverted(&sys, &journal);
            assert_eq!(reverted.len(), 1, "{reverted:?}");
        }
    }
}
