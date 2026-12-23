//! Profiles: a JSON file that says which side each setting should be on and
//! which built-in apps to remove. Used to save a setup and apply it again on
//! this or another PC (`--apply-profile <file>`).

use crate::backend::{Res, System};
use crate::engine::{self, Change, Side, State, Status};
use crate::model::{Snap, Target, Tweak};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The `app` field every profile carries.
pub const APP: &str = "PrivacyForge";
/// The current profile format.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub app: String,
    pub format: u32,
    #[serde(default)]
    pub name: String,
    /// Setting id -> side.
    #[serde(default)]
    pub settings: BTreeMap<String, Side>,
    /// Package names of apps to remove for the current user.
    #[serde(default)]
    pub remove_apps: Vec<String>,
}

impl Profile {
    pub fn new(name: &str) -> Profile {
        Profile {
            app: APP.into(),
            format: FORMAT,
            name: name.into(),
            settings: BTreeMap::new(),
            remove_apps: Vec::new(),
        }
    }

    /// The settings as they are now: private ones as "private", the others
    /// as "default". Settings that do not apply to this PC are left out.
    pub fn from_current(name: &str, catalog: &[Tweak], statuses: &[Status]) -> Profile {
        let mut p = Profile::new(name);
        for (t, s) in catalog.iter().zip(statuses) {
            match s.state {
                State::Private => {
                    p.settings.insert(t.id.into(), Side::Private);
                }
                State::NotPrivate | State::Partial => {
                    p.settings.insert(t.id.into(), Side::Default);
                }
                State::NotApplicable => {}
            }
        }
        p
    }

    /// Every Recommended setting on the private side.
    pub fn recommended(catalog: &[Tweak]) -> Profile {
        let mut p = Profile::new("Recommended");
        for t in catalog
            .iter()
            .filter(|t| t.level == crate::model::Level::Recommended)
        {
            p.settings.insert(t.id.into(), Side::Private);
        }
        p
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Parses and checks a profile.
    pub fn from_json(text: &str) -> Res<Profile> {
        let text = text.trim_start_matches('\u{feff}');
        let p: Profile =
            serde_json::from_str(text).map_err(|e| format!("this is not a valid profile: {e}"))?;
        if p.app != APP {
            return Err("this file is not a PrivacyForge profile".into());
        }
        if p.format > FORMAT {
            return Err(format!(
                "this profile was made by a newer PrivacyForge (format {})",
                p.format
            ));
        }
        for name in &p.remove_apps {
            if !valid_package_name(name) {
                return Err(format!("the app name \"{name}\" is not valid"));
            }
        }
        Ok(p)
    }
}

/// Package names are letters, digits, dots, dashes and underscores.
pub fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// What applying a profile would do.
#[derive(Clone, Debug, Default)]
pub struct ProfilePlan {
    pub changes: Vec<Change>,
    /// Things that were skipped, in plain words.
    pub notes: Vec<String>,
}

/// Works out the changes a profile makes on this PC.
pub fn plan(sys: &dyn System, catalog: &[Tweak], profile: &Profile) -> Res<ProfilePlan> {
    let mut out = ProfilePlan::default();
    for (id, side) in &profile.settings {
        let Some(t) = catalog.iter().find(|t| t.id == id.as_str()) else {
            out.notes.push(format!(
                "Unknown setting \"{id}\" (made by another version?): skipped."
            ));
            continue;
        };
        if t.min_build > 0 && sys.windows_build() < t.min_build {
            out.notes.push(format!(
                "\"{}\" does not apply to this version of Windows: skipped.",
                t.title
            ));
            continue;
        }
        let (changes, notes) = engine::plan_many(sys, [(t, *side)]);
        out.changes.extend(changes);
        out.notes.extend(notes);
    }
    if !profile.remove_apps.is_empty() {
        let installed = match sys.apps() {
            Ok(list) => list,
            Err(e) => {
                out.notes.push(format!(
                    "The apps could not be listed, so none is removed: {e}"
                ));
                return Ok(out);
            }
        };
        for name in &profile.remove_apps {
            match installed.iter().find(|a| a.name.eq_ignore_ascii_case(name)) {
                None => out
                    .notes
                    .push(format!("{name} is not installed: nothing to remove.")),
                Some(app) if crate::apps::is_protected(app) => out
                    .notes
                    .push(format!("{name} is a protected part of Windows: skipped.")),
                Some(app) => out.changes.push(Change {
                    tweak: "app".into(),
                    title: crate::apps::friendly_name(app),
                    target: Target::App {
                        name: app.name.clone(),
                    },
                    before: Snap::App(true),
                    after: Snap::App(false),
                }),
            }
        }
    }
    Ok(out)
}
