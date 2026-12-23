//! Tests of the engine, the journal, profiles, the score and revert
//! detection, against a small hand-made catalog and an in-memory PC.

use crate::apply;
use crate::backend::{self, MemorySystem, System};
use crate::engine::{self, Change, ElevatedRequest, ElevatedResponse, Side, State};
use crate::journal::{self, Journal, Pending};
use crate::model::{Category, Hive, Level, Op, RegValue, Snap, StartType, Target, Tweak, Val};
use crate::profile::{self, Profile};

const ADS: &[Op] = &[Op::Reg {
    hive: Hive::CurrentUser,
    path: "Software\\Test\\AdvertisingInfo",
    name: "Enabled",
    private: Val::Dword(0),
    default: Val::Dword(1),
}];
const TELEMETRY: &[Op] = &[
    Op::Reg {
        hive: Hive::LocalMachine,
        path: "SOFTWARE\\Policies\\Test\\DataCollection",
        name: "AllowTelemetry",
        private: Val::Dword(0),
        default: Val::Absent,
    },
    Op::Service {
        name: "DiagTest",
        private: StartType::Disabled,
        default: StartType::Automatic,
    },
    Op::Task {
        path: "\\Test\\Appraiser",
        private_enabled: false,
    },
];
const CAMERA: &[Op] = &[Op::Reg {
    hive: Hive::CurrentUser,
    path: "Software\\Test\\ConsentStore\\webcam",
    name: "Value",
    private: Val::Str("Deny"),
    default: Val::Str("Allow"),
}];
const RECALL: &[Op] = &[Op::Reg {
    hive: Hive::CurrentUser,
    path: "Software\\Policies\\Test\\WindowsAI",
    name: "DisableAIDataAnalysis",
    private: Val::Dword(1),
    default: Val::Absent,
}];
const GONE: &[Op] = &[Op::Service {
    name: "NotInstalled",
    private: StartType::Disabled,
    default: StartType::Manual,
}];

const fn tweak(id: &'static str, level: Level, ops: &'static [Op], min_build: u32) -> Tweak {
    Tweak {
        id,
        category: Category::Telemetry,
        title: id,
        explain: "Test.",
        level,
        caveat: "",
        ops,
        min_build,
    }
}

static CAT: &[Tweak] = &[
    tweak("ads", Level::Recommended, ADS, 0),
    tweak("telemetry", Level::Recommended, TELEMETRY, 0),
    tweak("camera", Level::NotRecommended, CAMERA, 0),
    tweak("recall", Level::Limited, RECALL, 26100),
    tweak("gone", Level::Recommended, GONE, 0),
];

fn pc() -> MemorySystem {
    let mut sys = MemorySystem::new();
    backend::install_catalog_defaults(&mut sys, CAT);
    sys.services.remove("notinstalled");
    sys.reg_set(
        Hive::CurrentUser,
        "Software\\Test\\AdvertisingInfo",
        "Enabled",
        &RegValue::Dword(1),
    )
    .unwrap();
    sys.add_app("Microsoft.BingNews", false, false, "Store");
    sys
}

fn state(sys: &MemorySystem, id: &str) -> State {
    engine::status(sys, CAT.iter().find(|t| t.id == id).unwrap()).state
}

#[test]
fn state_detection() {
    let mut sys = pc();
    assert_eq!(state(&sys, "ads"), State::NotPrivate);
    assert_eq!(state(&sys, "telemetry"), State::NotPrivate);
    // Missing service: the setting does not apply.
    assert_eq!(state(&sys, "gone"), State::NotApplicable);
    // Too old a build.
    sys.build = 22631;
    assert_eq!(state(&sys, "recall"), State::NotApplicable);
    sys.build = 26100;
    assert_eq!(state(&sys, "recall"), State::NotPrivate);
    // One of three parts private: partly private.
    sys.set_service_start("DiagTest", StartType::Disabled)
        .unwrap();
    assert_eq!(state(&sys, "telemetry"), State::Partial);
    // String values compare without case.
    sys.reg_set(
        Hive::CurrentUser,
        "Software\\Test\\ConsentStore\\webcam",
        "Value",
        &RegValue::String("deny".into()),
    )
    .unwrap();
    assert_eq!(state(&sys, "camera"), State::Private);
    // A wrong type is not private.
    sys.reg_set(
        Hive::CurrentUser,
        "Software\\Test\\AdvertisingInfo",
        "Enabled",
        &RegValue::String("0".into()),
    )
    .unwrap();
    assert_eq!(state(&sys, "ads"), State::NotPrivate);
}

#[test]
fn service_manual_counts_disabled_as_private() {
    let op = Op::Service {
        name: "x",
        private: StartType::Manual,
        default: StartType::Automatic,
    };
    assert!(op.is_private(&Snap::Service(Some(StartType::Disabled))));
    assert!(op.is_private(&Snap::Service(Some(StartType::Manual))));
    assert!(!op.is_private(&Snap::Service(Some(StartType::Automatic))));
    assert!(!op.is_private(&Snap::Service(None)));
}

#[test]
fn plan_skips_what_is_already_private_and_missing_parts() {
    let mut sys = pc();
    sys.set_task_enabled("\\Test\\Appraiser", false).unwrap();
    let t = &CAT[1];
    let plan = engine::plan_tweak(&sys, t, Side::Private).unwrap();
    assert_eq!(plan.len(), 2);
    assert!(plan
        .iter()
        .all(|c| !matches!(c.target, Target::Task { .. })));
    assert!(engine::plan_tweak(&sys, &CAT[4], Side::Private)
        .unwrap()
        .is_empty());
    // Recommended plan: ads + telemetry only (not camera, not recall).
    let rec = engine::plan_recommended(&sys, CAT).unwrap();
    assert!(rec
        .iter()
        .all(|c| c.tweak == "ads" || c.tweak == "telemetry"));
    assert_eq!(rec.len(), 3);
}

#[test]
fn apply_then_default_round_trip() {
    let mut sys = pc();
    let plan = engine::plan_tweak(&sys, &CAT[1], Side::Private).unwrap();
    let out = engine::execute(&mut sys, &plan);
    assert!(out.iter().all(|o| o.error.is_none()));
    assert_eq!(state(&sys, "telemetry"), State::Private);
    let back = engine::plan_tweak(&sys, &CAT[1], Side::Default).unwrap();
    assert_eq!(back.len(), 3);
    engine::execute(&mut sys, &back);
    assert_eq!(state(&sys, "telemetry"), State::NotPrivate);
    // The policy value is deleted again, not set to something.
    assert_eq!(
        sys.reg_get(
            Hive::LocalMachine,
            "SOFTWARE\\Policies\\Test\\DataCollection",
            "AllowTelemetry"
        )
        .unwrap(),
        None
    );
}

#[test]
fn journal_records_previous_values_and_undoes_them() {
    let mut sys = pc();
    let mut j = Journal::default();
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    let out = engine::execute(&mut sys, &plan);
    let b = j.record("Apply recommended", &out, false, 100).unwrap();
    assert_eq!(j.entries.len(), 4);
    let e = j
        .entries
        .iter()
        .find(|e| matches!(&e.target, Target::Reg { name, .. } if name == "Enabled"))
        .unwrap();
    assert_eq!(e.before, Snap::Reg(Some(RegValue::Dword(1))));
    assert_eq!(e.after, Snap::Reg(Some(RegValue::Dword(0))));
    assert!(j.is_changed("ads"));

    let steps = j.undo_plan(&j.ids_of_batch(b));
    let out = engine::execute(&mut sys, &journal::changes_of(&steps));
    assert!(out.iter().all(|o| o.error.is_none()));
    let closed = j.commit_undo(&steps, |_| true);
    assert_eq!(closed, 4);
    assert!(!j.is_changed("ads"));
    assert_eq!(state(&sys, "ads"), State::NotPrivate);
    assert_eq!(state(&sys, "telemetry"), State::NotPrivate);
}

#[test]
fn nothing_recorded_when_nothing_changed_or_everything_failed() {
    let mut sys = pc();
    sys.fail.insert("enabled".into());
    let mut j = Journal::default();
    let plan = engine::plan_tweak(&sys, &CAT[0], Side::Private).unwrap();
    let out = engine::execute(&mut sys, &plan);
    assert!(out[0].error.is_some());
    assert_eq!(j.record("x", &out, false, 1), None);
    assert!(j.batches.is_empty());
}

#[test]
fn undo_single_entry_in_the_middle_of_a_chain() {
    // Three changes to one value: A -> B -> C -> D. Undo B->C only: the value
    // stays D, and undoing the last change later goes back to B.
    let mut sys = pc();
    let target = Target::Reg {
        hive: Hive::CurrentUser,
        path: "Software\\Test\\AdvertisingInfo".into(),
        name: "Enabled".into(),
    };
    let mut j = Journal::default();
    for (i, v) in [5u32, 6, 7].iter().enumerate() {
        let c = Change {
            tweak: "ads".into(),
            title: "ads".into(),
            target: target.clone(),
            before: Snap::Reg(None),
            after: Snap::Reg(Some(RegValue::Dword(*v))),
        };
        let out = engine::execute(&mut sys, &[c]);
        j.record(&format!("step {i}"), &out, false, i as i64);
    }
    let ids: Vec<u64> = j.entries.iter().map(|e| e.id).collect();
    let steps = j.undo_plan(&[ids[1]]);
    assert!(
        journal::changes_of(&steps).is_empty(),
        "middle entry needs no write"
    );
    j.commit_undo(&steps, |_| true);
    assert_eq!(
        backend::read(&sys, &target).unwrap(),
        Snap::Reg(Some(RegValue::Dword(7)))
    );
    // Undo the last one: back to 5 (the value before the undone middle change).
    let steps = j.undo_plan(&[ids[2]]);
    let out = engine::execute(&mut sys, &journal::changes_of(&steps));
    j.commit_undo(&steps, |c| {
        out.iter()
            .any(|o| o.change.target == c.target && o.error.is_none())
    });
    assert_eq!(
        backend::read(&sys, &target).unwrap(),
        Snap::Reg(Some(RegValue::Dword(5)))
    );
    // Undo all: back to the original 1.
    let steps = j.undo_plan(&j.ids_all());
    engine::execute(&mut sys, &journal::changes_of(&steps));
    j.commit_undo(&steps, |_| true);
    assert_eq!(
        backend::read(&sys, &target).unwrap(),
        Snap::Reg(Some(RegValue::Dword(1)))
    );
    assert!(j.ids_all().is_empty());
}

#[test]
fn undo_all_after_two_batches_restores_the_original() {
    let mut sys = pc();
    let mut j = Journal::default();
    let p1 = engine::plan_tweak(&sys, &CAT[0], Side::Private).unwrap();
    let o1 = engine::execute(&mut sys, &p1);
    j.record("private", &o1, false, 1);
    let p2 = engine::plan_tweak(&sys, &CAT[0], Side::Default).unwrap();
    let o2 = engine::execute(&mut sys, &p2);
    j.record("default", &o2, false, 2);
    // Back at the default: not reported as reverted (the latest entry wins).
    assert!(engine::reverted(&sys, &j).is_empty());
    let steps = j.undo_plan(&j.ids_all());
    assert_eq!(journal::changes_of(&steps).len(), 1);
    engine::execute(&mut sys, &journal::changes_of(&steps));
    j.commit_undo(&steps, |_| true);
    assert_eq!(state(&sys, "ads"), State::NotPrivate);
}

#[test]
fn failed_undo_keeps_the_entry_open() {
    let mut sys = pc();
    let mut j = Journal::default();
    let plan = engine::plan_tweak(&sys, &CAT[0], Side::Private).unwrap();
    let out = engine::execute(&mut sys, &plan);
    j.record("x", &out, false, 1);
    sys.fail.insert("enabled".into());
    let steps = j.undo_plan(&j.ids_all());
    let out = engine::execute(&mut sys, &journal::changes_of(&steps));
    j.commit_undo(&steps, |c| {
        out.iter()
            .any(|o| o.change.target == c.target && o.error.is_none())
    });
    assert!(j.is_changed("ads"));
}

#[test]
fn journal_save_and_load() {
    let dir = std::env::temp_dir().join(format!("pf-journal-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(Journal::load(&dir).unwrap(), Journal::default());
    let mut sys = pc();
    let mut j = Journal::default();
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    let out = engine::execute(&mut sys, &plan);
    j.record("Apply recommended", &out, true, 42);
    j.save(&dir).unwrap();
    assert_eq!(Journal::load(&dir).unwrap(), j);
    // Without anything readable, and without a backup: empty, but the file
    // is kept and there is a message.
    let _ = std::fs::remove_file(dir.join("journal.json.bak"));
    std::fs::write(Journal::path(&dir), "{not json").unwrap();
    let (empty, note) = Journal::open(&dir).unwrap();
    assert_eq!(empty, Journal::default());
    let copy = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .find(|n| n.starts_with("journal.damaged-"))
        .unwrap();
    assert!(note.unwrap().contains(&copy));
    assert_eq!(std::fs::read(dir.join(copy)).unwrap(), b"{not json");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn revert_detection_and_reapply() {
    let mut sys = pc();
    let mut j = Journal::default();
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    let out = engine::execute(&mut sys, &plan);
    j.record("Apply recommended", &out, false, 1);
    assert!(engine::reverted(&sys, &j).is_empty());
    // "Windows update" turns the service back on and re-enables the ad ID.
    sys.set_service_start("DiagTest", StartType::Automatic)
        .unwrap();
    sys.reg_set(
        Hive::CurrentUser,
        "Software\\Test\\AdvertisingInfo",
        "Enabled",
        &RegValue::Dword(1),
    )
    .unwrap();
    let rev = engine::reverted(&sys, &j);
    assert_eq!(rev.len(), 2);
    assert!(rev
        .iter()
        .any(|r| r.found == Snap::Service(Some(StartType::Automatic))));
    let fix = engine::plan_reapply(&rev);
    let out = engine::execute(&mut sys, &fix);
    j.record("Re-apply", &out, false, 2);
    assert!(engine::reverted(&sys, &j).is_empty());
    // Undone entries are never reported as reverted.
    let steps = j.undo_plan(&j.ids_all());
    engine::execute(&mut sys, &journal::changes_of(&steps));
    j.commit_undo(&steps, |_| true);
    assert!(engine::reverted(&sys, &j).is_empty());
}

#[test]
fn reinstalled_app_counts_as_reverted() {
    let mut sys = pc();
    let mut j = Journal::default();
    let c = Change {
        tweak: "app".into(),
        title: "News".into(),
        target: Target::App {
            name: "Microsoft.BingNews".into(),
        },
        before: Snap::App(true),
        after: Snap::App(false),
    };
    let out = engine::execute(&mut sys, &[c]);
    j.record("Remove", &out, false, 1);
    assert!(engine::reverted(&sys, &j).is_empty());
    sys.reinstall_app("Microsoft.BingNews").unwrap();
    assert_eq!(engine::reverted(&sys, &j).len(), 1);
}

#[test]
fn score_and_levels() {
    let mut sys = pc();
    sys.build = 26100;
    let st = engine::statuses(&sys, CAT);
    let s = engine::summary(CAT, &st);
    assert_eq!(s.score, 0);
    assert_eq!(s.not_applicable, 1);
    assert_eq!(s.recommended_open, 2);
    // Not recommended settings do not count towards the score.
    let plan = engine::plan_tweak(&sys, &CAT[2], Side::Private).unwrap();
    engine::execute(&mut sys, &plan);
    assert_eq!(engine::summary(CAT, &engine::statuses(&sys, CAT)).score, 0);
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    engine::execute(&mut sys, &plan);
    let s = engine::summary(CAT, &engine::statuses(&sys, CAT));
    // Recommended (3+3) of Recommended + Limited (3+3+1).
    assert_eq!(s.score, 86);
    assert_eq!(s.recommended_open, 0);
    let plan = engine::plan_tweak(&sys, &CAT[3], Side::Private).unwrap();
    engine::execute(&mut sys, &plan);
    assert_eq!(
        engine::summary(CAT, &engine::statuses(&sys, CAT)).score,
        100
    );
    assert!(Level::Recommended.weight() > Level::Limited.weight());
    assert_eq!(Level::NotRecommended.weight(), 0);
}

#[test]
fn profile_round_trip_and_plan() {
    let mut sys = pc();
    let rec = Profile::recommended(CAT);
    assert_eq!(rec.settings.len(), 3);
    let text = rec.to_json();
    let back = Profile::from_json(&format!("\u{feff}{text}")).unwrap();
    assert_eq!(back, rec);
    let plan = profile::plan(&sys, CAT, &back).unwrap();
    assert_eq!(plan.changes.len(), 4);
    engine::execute(&mut sys, &plan.changes);
    let now = Profile::from_current("now", CAT, &engine::statuses(&sys, CAT));
    assert_eq!(now.settings.get("ads"), Some(&Side::Private));
    assert_eq!(now.settings.get("camera"), Some(&Side::Default));
    assert!(!now.settings.contains_key("gone"));
    assert!(profile::plan(&sys, CAT, &now).unwrap().changes.is_empty());
}

#[test]
fn profile_validation_and_notes() {
    assert!(Profile::from_json("{}").is_err());
    assert!(Profile::from_json(r#"{"app":"Other","format":1}"#).is_err());
    assert!(Profile::from_json(r#"{"app":"PrivacyForge","format":99}"#).is_err());
    assert!(Profile::from_json(
        r#"{"app":"PrivacyForge","format":1,"remove_apps":["x'; Remove-Item C:\\"]}"#
    )
    .is_err());
    let mut sys = pc();
    sys.build = 19045;
    let mut p = Profile::new("t");
    p.settings.insert("nope".into(), Side::Private);
    p.settings.insert("recall".into(), Side::Private);
    p.remove_apps = vec![
        "Microsoft.BingNews".into(),
        "Microsoft.NotHere".into(),
        "Microsoft.VCLibs.140.00".into(),
    ];
    sys.add_app("Microsoft.VCLibs.140.00", true, false, "Store");
    let plan = profile::plan(&sys, CAT, &p).unwrap();
    assert_eq!(plan.changes.len(), 1, "only the news app is removed");
    assert_eq!(plan.notes.len(), 4);
}

#[test]
fn split_execution_sends_machine_changes_to_the_helper() {
    fn helper(req: &ElevatedRequest) -> Result<ElevatedResponse, String> {
        let mut admin = pc();
        Ok(engine::serve(&mut admin, req))
    }
    fn refused(_: &ElevatedRequest) -> Result<ElevatedResponse, String> {
        Err("Administrator permission was not given".into())
    }
    let mut sys = pc();
    sys.admin = false;
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    let res = engine::execute_split(&mut sys, &plan, None, Some(helper));
    assert_eq!(res.outcomes.len(), plan.len());
    assert!(res.outcomes.iter().all(|o| o.error.is_none()));
    // The user change was made here; the machine ones went to the helper.
    assert_eq!(state(&sys, "ads"), State::Private);
    assert_eq!(state(&sys, "telemetry"), State::NotPrivate);
    // Order is the plan order.
    for (o, c) in res.outcomes.iter().zip(&plan) {
        assert_eq!(o.change.target, c.target);
    }

    let mut sys = pc();
    sys.admin = false;
    let res = engine::execute_split(&mut sys, &plan, None, Some(refused));
    let failed = res.outcomes.iter().filter(|o| o.error.is_some()).count();
    assert_eq!(failed, 3);
    assert_eq!(state(&sys, "ads"), State::Private);

    // A restore point that cannot be made stops everything.
    let mut sys = pc();
    sys.admin = false;
    let res = engine::execute_split(&mut sys, &plan, Some("rp".into()), Some(refused));
    assert!(matches!(res.restore_point, Some(Err(_))));
    assert!(res.outcomes.iter().all(|o| o.error.is_some()));
    assert_eq!(state(&sys, "ads"), State::NotPrivate);

    // As administrator, everything runs here and the restore point is made.
    let mut sys = pc();
    let res = engine::execute_split(&mut sys, &plan, Some("rp".into()), Some(refused));
    assert_eq!(res.restore_point, Some(Ok(())));
    assert_eq!(sys.restore_points, vec!["rp".to_string()]);
    assert_eq!(state(&sys, "telemetry"), State::Private);
}

#[test]
fn report_lists_states_changes_and_reverts() {
    let mut sys = pc();
    let mut j = Journal::default();
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    let out = engine::execute(&mut sys, &plan);
    j.record("Apply recommended", &out, true, 1_795_516_200);
    sys.reg_set(
        Hive::CurrentUser,
        "Software\\Test\\AdvertisingInfo",
        "Enabled",
        &RegValue::Dword(1),
    )
    .unwrap();
    let statuses = engine::statuses(&sys, CAT);
    let rev = engine::reverted(&sys, &j);
    let text = crate::report::text(&crate::report::Input {
        catalog: CAT,
        statuses: &statuses,
        journal: &j,
        reverted: &rev,
        build: 26100,
        admin: false,
        now: 1_795_516_200,
    });
    assert!(text.contains("Privacy score:"));
    assert!(text.contains("restore point made first"));
    assert!(text.contains("HKCU\\Software\\Test\\AdvertisingInfo"));
    assert!(text.contains("is 1, PrivacyForge set 0"));
    assert!(text.contains("[x] telemetry (whole PC)"));
}

#[test]
fn memory_backend_basics() {
    let mut sys = pc();
    assert!(sys.set_service_start("nope", StartType::Disabled).is_err());
    assert!(sys.set_task_enabled("\\nope", false).is_err());
    assert!(sys.reinstall_app("Microsoft.Never").is_err());
    sys.reg_delete(Hive::CurrentUser, "Software\\None", "x")
        .unwrap();
    // Writing "not installed" to a service is refused.
    let t = Target::Service {
        name: "DiagTest".into(),
    };
    assert!(backend::write(&mut sys, &t, &Snap::Service(None)).is_err());
    assert!(backend::write(&mut sys, &t, &Snap::Task(Some(true))).is_err());
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn work(changes: Vec<Change>) -> Pending {
    Pending {
        label: "Apply recommended".into(),
        time: 100,
        changes,
        undo: None,
    }
}

/// Files written by the published version 1.0.1.
#[test]
fn files_of_version_1_0_1_open_unchanged() {
    let from = std::path::Path::new("tests/fixtures/v1.0.1");
    let dir = temp("compat");
    for f in ["journal.json", "settings.json", "profile.json"] {
        std::fs::copy(from.join(f), dir.join(f)).unwrap();
    }
    let (j, note) = Journal::open(&dir).unwrap();
    assert_eq!(note, None);
    assert_eq!((j.entries.len(), j.batches.len(), j.next_id), (108, 4, 112));
    assert_eq!(j.entries.iter().filter(|e| e.undone).count(), 1);
    assert_eq!(j.batches[3].time, 1_766_000_000);
    // Saving writes the same values again.
    j.save(&dir).unwrap();
    let read = |p: std::path::PathBuf| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
    };
    assert_eq!(
        read(dir.join("journal.json")),
        read(from.join("journal.json"))
    );
    // Everything in it can still be undone.
    let catalog = crate::catalog::catalog();
    let mut sys = crate::demo::system();
    let steps = j.undo_plan(&j.ids_all());
    assert!(!steps.is_empty());
    let undo = Pending {
        label: "Undo everything".into(),
        time: 200,
        changes: journal::changes_of(&steps),
        undo: Some(steps),
    };
    let ran = apply::run(&mut sys, None, &dir, undo.clone(), None).unwrap();
    assert!(ran.result.outcomes.iter().all(|o| o.error.is_none()));
    assert!(ran.journal.ids_all().is_empty());
    for c in &undo.changes {
        assert_eq!(backend::read(&sys, &c.target).unwrap(), c.after);
    }

    let s = crate::settings::Settings::load(&dir);
    assert_eq!(s.theme, crate::settings::ThemeChoice::Light);
    assert!(!s.restore_point);
    let text = std::fs::read_to_string(dir.join("profile.json")).unwrap();
    let p = Profile::from_json(&text).unwrap();
    let plan = profile::plan(&crate::demo::system(), catalog, &p).unwrap();
    assert!(!plan.changes.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_damaged_journal_keeps_every_readable_change() {
    let dir = temp("damaged");
    let from = std::path::Path::new("tests/fixtures/v1.0.1/journal.json");
    let good = std::fs::read(from).unwrap();
    let whole: Journal = serde_json::from_slice(&good).unwrap();

    // Cut off in the middle, without a backup.
    std::fs::write(Journal::path(&dir), &good[..good.len() / 2]).unwrap();
    let (j, note) = Journal::open(&dir).unwrap();
    assert!(note.is_some());
    assert_eq!(j.batches, whole.batches);
    assert!(j.entries.len() > 40 && j.entries.len() < 60);
    assert_eq!(j.entries[..], whole.entries[..j.entries.len()]);
    assert!(j.next_id >= j.entries.last().unwrap().id);

    // The same with a backup: nothing is missing.
    whole.save(&dir).unwrap();
    whole.save(&dir).unwrap();
    std::fs::write(Journal::path(&dir), &good[..good.len() / 2]).unwrap();
    let (j, notes) = apply::recover(&pc(), &dir).unwrap();
    assert_eq!(j, whole);
    assert_eq!(notes.len(), 1);
    // Repaired on the disk, too, so it is told only once.
    assert_eq!(apply::recover(&pc(), &dir).unwrap(), (whole, Vec::new()));

    // A file full of zeros, as a power cut can leave it.
    std::fs::write(Journal::path(&dir), vec![0u8; good.len()]).unwrap();
    assert_eq!(Journal::open(&dir).unwrap().0.entries, j.entries);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unreadable_journal_stops_the_changes() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp("locked");
    let mut sys = pc();
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    apply::run(&mut sys, None, &dir, work(plan.clone()), None).unwrap();
    let saved = Journal::load(&dir).unwrap();
    let mut sys = pc();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(Journal::path(&dir))
        .unwrap();
    assert!(apply::run(&mut sys, None, &dir, work(plan.clone()), None).is_err());
    assert_eq!(state(&sys, "ads"), State::NotPrivate);
    drop(held);
    assert_eq!(Journal::load(&dir).unwrap(), saved);

    // Nor does anything happen while another PrivacyForge is at work.
    let other = apply::lock(&dir).unwrap();
    let e = apply::run(&mut sys, None, &dir, work(plan.clone()), None).unwrap_err();
    assert!(e.contains("Another PrivacyForge"), "{e}");
    assert_eq!(state(&sys, "ads"), State::NotPrivate);
    drop(other);
    apply::run(&mut sys, None, &dir, work(plan), None).unwrap();
    assert_eq!(Journal::load(&dir).unwrap().batches.len(), 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An in-memory PC on which PrivacyForge is killed before the n-th write.
struct Dying(MemorySystem, usize);

impl Dying {
    fn step(&mut self) {
        assert!(self.1 > 0, "killed");
        self.1 -= 1;
    }
}

impl System for Dying {
    fn reg_get(&self, h: Hive, p: &str, n: &str) -> backend::Res<Option<RegValue>> {
        self.0.reg_get(h, p, n)
    }
    fn reg_set(&mut self, h: Hive, p: &str, n: &str, v: &RegValue) -> backend::Res<()> {
        self.step();
        self.0.reg_set(h, p, n, v)
    }
    fn reg_delete(&mut self, h: Hive, p: &str, n: &str) -> backend::Res<()> {
        self.step();
        self.0.reg_delete(h, p, n)
    }
    fn service_start(&self, n: &str) -> backend::Res<Option<StartType>> {
        self.0.service_start(n)
    }
    fn set_service_start(&mut self, n: &str, s: StartType) -> backend::Res<()> {
        self.step();
        self.0.set_service_start(n, s)
    }
    fn task_enabled(&self, p: &str) -> backend::Res<Option<bool>> {
        self.0.task_enabled(p)
    }
    fn set_task_enabled(&mut self, p: &str, on: bool) -> backend::Res<()> {
        self.step();
        self.0.set_task_enabled(p, on)
    }
    fn apps(&self) -> backend::Res<Vec<crate::model::InstalledApp>> {
        self.0.apps()
    }
    fn remove_app(&mut self, n: &str) -> backend::Res<()> {
        self.step();
        self.0.remove_app(n)
    }
    fn reinstall_app(&mut self, n: &str) -> backend::Res<()> {
        self.step();
        self.0.reinstall_app(n)
    }
    fn windows_build(&self) -> u32 {
        self.0.windows_build()
    }
    fn is_admin(&self) -> bool {
        true
    }
    fn create_restore_point(&mut self, d: &str) -> backend::Res<()> {
        self.0.create_restore_point(d)
    }
}

#[test]
fn changes_made_before_a_crash_can_be_undone() {
    let plan = engine::plan_recommended(&pc(), CAT).unwrap();
    for made in 0..plan.len() {
        let dir = temp(&format!("crash-{made}"));
        let mut sys = Dying(pc(), made);
        let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = apply::run(&mut sys, None, &dir, work(plan.clone()), None);
        }));
        assert!(died.is_err());
        let mut sys = sys.0;
        let (j, notes) = apply::recover(&sys, &dir).unwrap();
        assert_eq!(j.ids_all().len(), made);
        assert!(
            notes[0].contains(&format!("{made} of {} changes", plan.len())),
            "{notes:?}"
        );
        // Told and entered once only.
        assert_eq!(apply::recover(&sys, &dir).unwrap(), (j.clone(), Vec::new()));

        // An undo that is killed half way leaves the rest to be undone.
        let steps = j.undo_plan(&j.ids_all());
        let undo = Pending {
            label: "Undo".into(),
            time: 200,
            changes: journal::changes_of(&steps),
            undo: Some(steps),
        };
        if made > 1 {
            let mut dying = Dying(sys, 1);
            let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = apply::run(&mut dying, None, &dir, undo.clone(), None);
            }));
            assert!(died.is_err());
            sys = dying.0;
            let (j, _) = apply::recover(&sys, &dir).unwrap();
            assert_eq!(j.ids_all().len(), made - 1);
        }
        let j = Journal::load(&dir).unwrap();
        let steps = j.undo_plan(&j.ids_all());
        let undo = Pending {
            changes: journal::changes_of(&steps),
            undo: Some(steps),
            ..undo
        };
        apply::run(&mut sys, None, &dir, undo, None).unwrap();
        let fresh = pc();
        assert_eq!(sys.reg, fresh.reg);
        assert_eq!(sys.services, fresh.services);
        assert_eq!(sys.tasks, fresh.tasks);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_helper_that_stops_half_way_loses_nothing() {
    // Does not answer, but the first machine-wide change was made.
    fn silent(_: &ElevatedRequest) -> Result<ElevatedResponse, String> {
        Err("no answer".into())
    }
    let mut sys = pc();
    sys.admin = false;
    let plan = engine::plan_recommended(&sys, CAT).unwrap();
    let first = plan.iter().find(|c| c.needs_admin()).unwrap();
    backend::write(&mut sys, &first.target, &first.after).unwrap();
    let res = engine::execute_split(&mut sys, &plan, None, Some(silent));
    let done: Vec<_> = res.outcomes.iter().filter(|o| o.error.is_none()).collect();
    assert_eq!(done.len(), 2);
    let kept = done
        .iter()
        .find(|o| o.change.target == first.target)
        .unwrap();
    assert_eq!(kept.change.before, first.before);
}

/// A PC on which one value cannot be read.
#[test]
fn one_unreadable_setting_does_not_stop_the_others() {
    struct Odd(MemorySystem);
    impl System for Odd {
        fn reg_get(&self, h: Hive, p: &str, n: &str) -> backend::Res<Option<RegValue>> {
            if n == "AllowTelemetry" {
                return Err("Windows denied access".into());
            }
            self.0.reg_get(h, p, n)
        }
        fn reg_set(&mut self, h: Hive, p: &str, n: &str, v: &RegValue) -> backend::Res<()> {
            self.0.reg_set(h, p, n, v)
        }
        fn reg_delete(&mut self, h: Hive, p: &str, n: &str) -> backend::Res<()> {
            self.0.reg_delete(h, p, n)
        }
        fn service_start(&self, n: &str) -> backend::Res<Option<StartType>> {
            self.0.service_start(n)
        }
        fn set_service_start(&mut self, n: &str, s: StartType) -> backend::Res<()> {
            self.0.set_service_start(n, s)
        }
        fn task_enabled(&self, p: &str) -> backend::Res<Option<bool>> {
            self.0.task_enabled(p)
        }
        fn set_task_enabled(&mut self, p: &str, on: bool) -> backend::Res<()> {
            self.0.set_task_enabled(p, on)
        }
        fn apps(&self) -> backend::Res<Vec<crate::model::InstalledApp>> {
            Err("no list".into())
        }
        fn remove_app(&mut self, n: &str) -> backend::Res<()> {
            self.0.remove_app(n)
        }
        fn reinstall_app(&mut self, n: &str) -> backend::Res<()> {
            self.0.reinstall_app(n)
        }
        fn windows_build(&self) -> u32 {
            self.0.windows_build()
        }
        fn is_admin(&self) -> bool {
            true
        }
        fn create_restore_point(&mut self, d: &str) -> backend::Res<()> {
            self.0.create_restore_point(d)
        }
    }
    let mut mem = pc();
    mem.set_service_start("DiagTest", StartType::Disabled)
        .unwrap();
    mem.set_task_enabled("\\Test\\Appraiser", false).unwrap();
    let sys = Odd(mem);
    let (changes, notes) = engine::plan_many(&sys, CAT.iter().map(|t| (t, Side::Private)));
    assert!(changes.iter().any(|c| c.tweak == "ads"));
    assert!(changes.iter().all(|c| c.tweak != "telemetry"));
    assert_eq!(notes.len(), 1);
    // The readable parts are private, but it must not count as private.
    let t = CAT.iter().find(|t| t.id == "telemetry").unwrap();
    let s = engine::status(&sys, t);
    assert_eq!(s.state, State::Partial);
    assert!(s.error.is_some());
    // The same for a profile; apps that cannot be listed are only noted.
    let mut p = Profile::from_current("x", CAT, &engine::statuses(&pc(), CAT));
    p.settings.insert("ads".into(), Side::Private);
    p.settings.insert("telemetry".into(), Side::Private);
    p.remove_apps = vec!["Microsoft.BingNews".into()];
    let plan = profile::plan(&sys, CAT, &p).unwrap();
    assert!(plan.changes.iter().any(|c| c.tweak == "ads"));
    assert!(plan.notes.iter().any(|n| n.contains("telemetry")));
    assert!(plan.notes.iter().any(|n| n.contains("no list")));
}

#[test]
fn damaged_settings_keep_what_is_readable() {
    use crate::settings::{Settings, ThemeChoice};
    let dir = temp("settings");
    let path = dir.join("settings.json");
    std::fs::write(&path, r#"{"theme": 7, "restore_point": false}"#).unwrap();
    let s = Settings::load(&dir);
    assert!(!s.restore_point);
    assert_eq!(s.theme, Settings::default().theme);
    assert!(dir.join("settings.json.damaged").exists());
    std::fs::write(&path, "\u{feff}{\"theme\": \"light\"}").unwrap();
    assert_eq!(Settings::load(&dir).theme, ThemeChoice::Light);
    std::fs::write(&path, "garbage").unwrap();
    assert_eq!(Settings::load(&dir), Settings::default());
    std::fs::remove_dir_all(&dir).unwrap();
}
