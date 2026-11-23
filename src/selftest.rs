//! `--selftest`: runs the whole apply / revert / undo cycle against a scratch
//! registry key (`HKCU\Software\PrivacyForgeTest\<pid>-<n>`, deleted afterwards)
//! with services, tasks and apps kept in memory. The real settings of this PC
//! are only read, and only counts are printed.

use crate::backend::{self, System};
use crate::engine::{self, State};
use crate::journal::{self, Journal};
use crate::live::{LiveSystem, TestKeySystem};
use crate::model::{Level, Snap, Target};
use crate::profile::{self, Profile};

fn check(ok: bool, what: &str, log: &mut Vec<String>) -> Result<(), String> {
    if ok {
        log.push(format!("ok   {what}"));
        Ok(())
    } else {
        Err(format!("FAIL {what}"))
    }
}

pub fn run() -> Result<Vec<String>, String> {
    let mut log = Vec::new();
    let catalog = crate::catalog::catalog();
    check(
        !catalog.is_empty(),
        &format!("catalog has {} settings", catalog.len()),
        &mut log,
    )?;

    // Read-only pass over the real PC: counts only.
    let live = LiveSystem::new();
    let real = engine::statuses(&live, catalog);
    let unreadable = real.iter().filter(|s| s.error.is_some()).count();
    log.push(format!(
        "info read {} settings from this PC ({} could not be read); values are not shown",
        real.len(),
        unreadable
    ));

    let tmp = std::env::temp_dir().join(format!("PrivacyForge-selftest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = cycle(&mut log, &tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    let root = result?;

    // The scratch key must be gone.
    let gone = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(root.trim_start_matches("HKCU\\"))
        .is_err();
    check(gone, "scratch registry key removed", &mut log)?;
    check(!tmp.exists(), "temporary folder removed", &mut log)?;
    Ok(log)
}

fn cycle(log: &mut Vec<String>, dir: &std::path::Path) -> Result<String, String> {
    let catalog = crate::catalog::catalog();
    let mut sys = TestKeySystem::new()?;
    let root = sys.root();
    log.push(format!("info scratch key {root}"));
    sys.memory.admin = true;
    sys.memory.build = 26100;
    backend::install_catalog_defaults(&mut sys.memory, catalog);
    for name in [
        "Microsoft.BingNews",
        "Microsoft.GetHelp",
        "Microsoft.WindowsStore",
    ] {
        sys.memory.add_app(name, false, false, "Store");
    }

    let before = engine::statuses(&sys, catalog);
    let start = engine::summary(catalog, &before);
    check(
        before.iter().all(|s| s.error.is_none()),
        "every setting readable on the scratch key",
        log,
    )?;

    // Apply recommended.
    let plan = engine::plan_recommended(&sys, catalog)?;
    check(
        !plan.is_empty(),
        &format!("recommended plan has {} changes", plan.len()),
        log,
    )?;
    let done = engine::execute_split(&mut sys, &plan, Some("selftest".into()), None);
    check(
        done.outcomes.iter().all(|o| o.error.is_none()),
        "every recommended change applied",
        log,
    )?;
    let mut journal = Journal::default();
    journal.record("Apply recommended", &done.outcomes, true, crate::sys::now());
    journal.save(dir)?;
    let loaded = Journal::load(dir)?;
    check(
        loaded == journal,
        "journal saved and loaded back unchanged",
        log,
    )?;
    let after = engine::statuses(&sys, catalog);
    let rec_private = catalog
        .iter()
        .zip(&after)
        .filter(|(t, s)| t.level == Level::Recommended && s.state != State::NotApplicable)
        .all(|(_, s)| s.state == State::Private);
    check(rec_private, "every recommended setting is now private", log)?;
    let end = engine::summary(catalog, &after);
    check(
        end.score > start.score,
        &format!("score rose from {} to {}", start.score, end.score),
        log,
    )?;

    // Windows "puts one back".
    let entry = journal
        .entries
        .iter()
        .find(|e| matches!(e.target, Target::Reg { .. }))
        .cloned()
        .ok_or("no registry change in the journal")?;
    backend::write(&mut sys, &entry.target, &entry.before)?;
    let rev = engine::reverted(&sys, &journal);
    check(rev.len() == 1, "a reverted setting is detected", log)?;
    let fix = engine::plan_reapply(&rev);
    let out = engine::execute(&mut sys, &fix);
    journal.record("Re-apply", &out, false, crate::sys::now());
    check(
        engine::reverted(&sys, &journal).is_empty(),
        "re-apply puts it back",
        log,
    )?;

    // Remove an app, and put it back by undoing.
    let remove = vec![engine::Change {
        tweak: "app".into(),
        title: "News".into(),
        target: Target::App {
            name: "Microsoft.BingNews".into(),
        },
        before: Snap::App(true),
        after: Snap::App(false),
    }];
    let out = engine::execute(&mut sys, &remove);
    let batch = journal
        .record("Remove 1 app", &out, false, crate::sys::now())
        .ok_or("app removal not journaled")?;
    check(
        !sys.apps()?.iter().any(|a| a.name == "Microsoft.BingNews"),
        "app removed",
        log,
    )?;
    let steps = journal.undo_plan(&journal.ids_of_batch(batch));
    let out = engine::execute(&mut sys, &journal::changes_of(&steps));
    journal.commit_undo(&steps, |c| {
        out.iter()
            .any(|o| o.change.target == c.target && o.error.is_none())
    });
    check(
        sys.apps()?.iter().any(|a| a.name == "Microsoft.BingNews"),
        "app reinstalled by undo",
        log,
    )?;

    // Profiles.
    let current = Profile::from_current("selftest", catalog, &engine::statuses(&sys, catalog));
    let parsed = Profile::from_json(&current.to_json())?;
    check(
        parsed == current,
        "profile exported and imported unchanged",
        log,
    )?;
    let p = profile::plan(&sys, catalog, &parsed)?;
    check(
        p.changes.is_empty(),
        "applying the current profile changes nothing",
        log,
    )?;

    // Report.
    let text = crate::report::text(&crate::report::Input {
        catalog,
        statuses: &engine::statuses(&sys, catalog),
        journal: &journal,
        reverted: &[],
        build: 26100,
        admin: true,
        now: crate::sys::now(),
    });
    check(
        text.contains("Changes made by PrivacyForge") && text.contains("Apply recommended"),
        "report lists the changes",
        log,
    )?;

    // Undo everything.
    let steps = journal.undo_plan(&journal.ids_all());
    let out = engine::execute(&mut sys, &journal::changes_of(&steps));
    check(
        out.iter().all(|o| o.error.is_none()),
        "undo everything ran",
        log,
    )?;
    journal.commit_undo(&steps, |c| {
        out.iter()
            .any(|o| o.change.target == c.target && o.error.is_none())
    });
    let back = engine::statuses(&sys, catalog);
    let same = before.iter().zip(&back).all(|(a, b)| a.state == b.state);
    check(
        same,
        "after undo everything, every setting is as it was",
        log,
    )?;
    check(
        journal.ids_all().is_empty(),
        "journal has nothing left to undo",
        log,
    )?;
    drop(sys);
    Ok(root)
}
