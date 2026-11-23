//! Tests of the engine, the journal, profiles, the score and revert
//! detection, against a small hand-made catalog and an in-memory PC.

use crate::backend::{self, MemorySystem, System};
use crate::engine::{self, Change, ElevatedRequest, ElevatedResponse, Side, State};
use crate::journal::{self, Journal};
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
    std::fs::write(Journal::path(&dir), "{not json").unwrap();
    assert!(Journal::load(&dir).is_err());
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
