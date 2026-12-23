#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use privacyforge::backend::System;
use privacyforge::engine;
use privacyforge::journal::{Journal, Pending};
use privacyforge::live::LiveSystem;
use privacyforge::profile::{self, Profile};
use privacyforge::ui::{self, Options};
use std::path::{Path, PathBuf};

const USAGE: &str = "PrivacyForge: Windows privacy settings and built-in app cleanup

  PrivacyForge.exe                      open the window
  PrivacyForge.exe --report [--out <file>]
                                        print (or save) where every setting stands,
                                        what PrivacyForge changed and what Windows put back
  PrivacyForge.exe --apply-profile <file> [--dry-run]
                                        apply a saved profile; --dry-run only lists
                                        the changes. Machine-wide changes ask for
                                        administrator permission once.
  PrivacyForge.exe --demo               show invented data; nothing is read or changed
  PrivacyForge.exe --screenshot <png> [--view <name>] [--light]
                                        render a page of the demo to a PNG and exit
                                        (views: overview, settings, settings-ai,
                                        settings-search, pending, preview, apps,
                                        history, interrupted, profiles, about)
  PrivacyForge.exe --selftest           run apply, revert detection and undo against a
                                        scratch registry key that is deleted afterwards
  --data <folder>                       keep the undo journal here instead of
                                        %LOCALAPPDATA%\\PrivacyForge (also: PRIVACYFORGE_DATA)

PrivacyForge makes no network requests.";

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    // The elevated helper: started by PrivacyForge itself, never by hand.
    if let Some(i) = args.iter().position(|a| a == "--elevated-apply") {
        let (Some(req), Some(resp)) = (args.get(i + 1), args.get(i + 2)) else {
            std::process::exit(2);
        };
        std::process::exit(privacyforge::elevate::serve_files(
            Path::new(req),
            Path::new(resp),
        ));
    }
    if has("--help") || has("-h") || has("/?") {
        privacyforge::sys::attach_parent_console();
        println!("{USAGE}");
        return Ok(());
    }
    if has("--selftest") {
        privacyforge::sys::attach_parent_console();
        match privacyforge::selftest::run() {
            Ok(log) => {
                for line in log {
                    println!("{line}");
                }
                println!("SELFTEST PASSED");
                std::process::exit(0);
            }
            Err(e) => {
                println!("{e}");
                println!("SELFTEST FAILED");
                std::process::exit(1);
            }
        }
    }
    let data_dir = value("--data")
        .map(PathBuf::from)
        .unwrap_or_else(privacyforge::sys::default_data_dir);

    if has("--report") {
        privacyforge::sys::attach_parent_console();
        let code = match report_command(&data_dir, value("--out").map(PathBuf::from)) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("PrivacyForge: {e}");
                2
            }
        };
        std::process::exit(code);
    }
    if let Some(file) = value("--apply-profile") {
        privacyforge::sys::attach_parent_console();
        let code = match apply_profile_command(&data_dir, Path::new(&file), has("--dry-run")) {
            Ok(true) => 0,
            Ok(false) => 1,
            Err(e) => {
                eprintln!("PrivacyForge: {e}");
                2
            }
        };
        std::process::exit(code);
    }

    let demo = has("--demo") || has("--screenshot");
    let options = Options {
        demo,
        screenshot: value("--screenshot").map(PathBuf::from),
        view: value("--view"),
        light: has("--light"),
        data_dir,
    };
    ui::run(options, window_icon())
}

/// `--report`: reads the PC and the journal, prints or saves the report.
fn report_command(dir: &Path, out: Option<PathBuf>) -> Result<(), String> {
    let catalog = privacyforge::catalog::catalog();
    let sys = LiveSystem::new();
    let journal = Journal::load(dir)?;
    let statuses = engine::statuses(&sys, catalog);
    let reverted = engine::reverted(&sys, &journal);
    let text = privacyforge::report::text(&privacyforge::report::Input {
        catalog,
        statuses: &statuses,
        journal: &journal,
        reverted: &reverted,
        build: sys.windows_build(),
        admin: sys.is_admin(),
        now: privacyforge::sys::now(),
    });
    match out {
        Some(path) => std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display())),
        None => {
            use std::io::Write;
            std::io::stdout()
                .write_all(text.as_bytes())
                .map_err(|e| e.to_string())
        }
    }
}

/// `--apply-profile`: lists the changes, then (unless `dry_run`) makes them
/// and records them in the journal. Returns whether everything worked.
fn apply_profile_command(dir: &Path, file: &Path, dry_run: bool) -> Result<bool, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let p = Profile::from_json(&text)?;
    let catalog = privacyforge::catalog::catalog();
    let mut sys = LiveSystem::new();
    let plan = profile::plan(&sys, catalog, &p)?;
    for n in &plan.notes {
        println!("note: {n}");
    }
    if plan.changes.is_empty() {
        println!("Nothing to change: this PC already matches the profile.");
        return Ok(true);
    }
    println!("{} change(s):", plan.changes.len());
    for c in &plan.changes {
        println!(
            "  {}: {}  {} -> {}{}",
            c.title,
            c.target.describe(),
            c.before.describe(),
            c.after.describe(),
            if c.needs_admin() { "  (whole PC)" } else { "" }
        );
    }
    if dry_run {
        println!("Dry run: nothing was changed.");
        return Ok(true);
    }
    let label = if p.name.is_empty() {
        "Apply profile".to_string()
    } else {
        format!("Apply profile \u{201c}{}\u{201d}", p.name)
    };
    let ran = privacyforge::apply::run(
        &mut sys,
        Some(privacyforge::elevate::run_elevated),
        dir,
        Pending {
            label,
            time: privacyforge::sys::now(),
            changes: plan.changes,
            undo: None,
        },
        None,
    )?;
    for n in &ran.notes {
        println!("note: {n}");
    }
    let result = ran.result;
    let failed: Vec<_> = result
        .outcomes
        .iter()
        .filter(|o| o.error.is_some())
        .collect();
    for o in &failed {
        println!(
            "not changed: {} ({}): {}",
            o.change.title,
            o.change.target.describe(),
            o.error.as_deref().unwrap_or_default()
        );
    }
    println!(
        "{} change(s) made, {} not made. Undo them in the PrivacyForge window under Undo & history.",
        result.outcomes.len() - failed.len(),
        failed.len()
    );
    if let Err(e) = &ran.saved {
        return Err(format!(
            "the undo journal could not be saved ({e}). The changes are noted and will be entered the next time PrivacyForge starts."
        ));
    }
    Ok(failed.is_empty())
}

fn window_icon() -> egui::IconData {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/icon-256.png"));
    match image::load_from_memory(bytes) {
        Ok(img) => {
            let rgba = img.into_rgba8();
            let (width, height) = rgba.dimensions();
            egui::IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            }
        }
        Err(_) => egui::IconData::default(),
    }
}
