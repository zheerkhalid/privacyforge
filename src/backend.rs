//! The one place PrivacyForge reads and changes the PC, behind a trait.
//!
//! [`crate::live::LiveSystem`] talks to the real registry, services, scheduled
//! tasks and app packages. [`MemorySystem`] keeps everything in memory: the
//! tests, `--selftest` and `--demo` use it, so they never touch the PC.

use crate::model::{Hive, InstalledApp, RegValue, Snap, StartType, Target};
use std::collections::{BTreeMap, BTreeSet};

pub type Res<T> = Result<T, String>;

pub trait System {
    /// A registry value; `Ok(None)` when the value (or its key) does not exist.
    fn reg_get(&self, hive: Hive, path: &str, name: &str) -> Res<Option<RegValue>>;
    /// Writes a value, creating the key when needed.
    fn reg_set(&mut self, hive: Hive, path: &str, name: &str, value: &RegValue) -> Res<()>;
    /// Deletes a value. Deleting a value that is not there is not an error.
    fn reg_delete(&mut self, hive: Hive, path: &str, name: &str) -> Res<()>;

    /// How a service starts; `Ok(None)` when it is not installed.
    fn service_start(&self, name: &str) -> Res<Option<StartType>>;
    fn set_service_start(&mut self, name: &str, start: StartType) -> Res<()>;

    /// Whether a scheduled task is enabled; `Ok(None)` when it does not exist.
    fn task_enabled(&self, path: &str) -> Res<Option<bool>>;
    fn set_task_enabled(&mut self, path: &str, enabled: bool) -> Res<()>;

    /// Built-in and Store apps installed for the current user.
    fn apps(&self) -> Res<Vec<InstalledApp>>;
    /// Removes an app for the current user.
    fn remove_app(&mut self, name: &str) -> Res<()>;
    /// Puts a removed app back from the copy Windows keeps, if there is one.
    fn reinstall_app(&mut self, name: &str) -> Res<()>;

    /// Whether this process runs with administrator rights.
    fn is_admin(&self) -> bool;
    /// The Windows build number (19045, 22631, 26100, ...).
    fn windows_build(&self) -> u32;
    /// Creates a System Restore point (administrator only).
    fn create_restore_point(&mut self, description: &str) -> Res<()>;
}

/// Reads the current state of a target.
pub fn read(sys: &dyn System, target: &Target) -> Res<Snap> {
    Ok(match target {
        Target::Reg { hive, path, name } => Snap::Reg(sys.reg_get(*hive, path, name)?),
        Target::Service { name } => Snap::Service(sys.service_start(name)?),
        Target::Task { path } => Snap::Task(sys.task_enabled(path)?),
        Target::App { name } => Snap::App(sys.apps()?.iter().any(|a| a.name == *name)),
    })
}

/// Puts a target into a state.
pub fn write(sys: &mut dyn System, target: &Target, snap: &Snap) -> Res<()> {
    match (target, snap) {
        (Target::Reg { hive, path, name }, Snap::Reg(Some(v))) => sys.reg_set(*hive, path, name, v),
        (Target::Reg { hive, path, name }, Snap::Reg(None)) => sys.reg_delete(*hive, path, name),
        (Target::Service { name }, Snap::Service(Some(s))) => sys.set_service_start(name, *s),
        (Target::Task { path }, Snap::Task(Some(e))) => sys.set_task_enabled(path, *e),
        (Target::Service { .. }, Snap::Service(None)) | (Target::Task { .. }, Snap::Task(None)) => {
            Err("it is not installed on this PC".into())
        }
        (Target::App { name }, Snap::App(false)) => sys.remove_app(name),
        (Target::App { name }, Snap::App(true)) => sys.reinstall_app(name),
        _ => Err("internal error: the value does not fit the target".into()),
    }
}

/// Everything kept in memory. Used by the tests, the self-test and the demo.
#[derive(Clone, Debug, Default)]
pub struct MemorySystem {
    pub reg: BTreeMap<(Hive, String, String), RegValue>,
    pub services: BTreeMap<String, StartType>,
    pub tasks: BTreeMap<String, bool>,
    pub apps: Vec<InstalledApp>,
    /// Apps that were removed but can be put back.
    pub removed: Vec<InstalledApp>,
    pub admin: bool,
    pub build: u32,
    pub restore_points: Vec<String>,
    /// Targets whose writes fail (to test error handling).
    pub fail: BTreeSet<String>,
    /// Number of successful writes.
    pub writes: usize,
}

fn key(hive: Hive, path: &str, name: &str) -> (Hive, String, String) {
    (hive, path.to_lowercase(), name.to_lowercase())
}

impl MemorySystem {
    pub fn new() -> Self {
        MemorySystem {
            admin: true,
            build: 22631,
            ..Default::default()
        }
    }

    fn check(&self, what: &str) -> Res<()> {
        if self.fail.contains(&what.to_lowercase()) {
            Err(format!("simulated failure for {what}"))
        } else {
            Ok(())
        }
    }

    /// Adds an installed app (test and demo data).
    pub fn add_app(&mut self, name: &str, framework: bool, non_removable: bool, signature: &str) {
        self.apps.push(InstalledApp {
            name: name.to_string(),
            full_name: format!("{name}_1.0.0.0_x64__8wekyb3d8bbwe"),
            version: "1.0.0.0".into(),
            family: format!("{name}_8wekyb3d8bbwe"),
            is_framework: framework,
            non_removable,
            signature: signature.to_string(),
        });
    }
}

impl System for MemorySystem {
    fn reg_get(&self, hive: Hive, path: &str, name: &str) -> Res<Option<RegValue>> {
        Ok(self.reg.get(&key(hive, path, name)).cloned())
    }

    fn reg_set(&mut self, hive: Hive, path: &str, name: &str, value: &RegValue) -> Res<()> {
        self.check(name)?;
        self.reg.insert(key(hive, path, name), value.clone());
        self.writes += 1;
        Ok(())
    }

    fn reg_delete(&mut self, hive: Hive, path: &str, name: &str) -> Res<()> {
        self.check(name)?;
        self.reg.remove(&key(hive, path, name));
        self.writes += 1;
        Ok(())
    }

    fn service_start(&self, name: &str) -> Res<Option<StartType>> {
        Ok(self.services.get(&name.to_lowercase()).copied())
    }

    fn set_service_start(&mut self, name: &str, start: StartType) -> Res<()> {
        self.check(name)?;
        match self.services.get_mut(&name.to_lowercase()) {
            Some(s) => {
                *s = start;
                self.writes += 1;
                Ok(())
            }
            None => Err(format!("the service {name} is not installed")),
        }
    }

    fn task_enabled(&self, path: &str) -> Res<Option<bool>> {
        Ok(self.tasks.get(&path.to_lowercase()).copied())
    }

    fn set_task_enabled(&mut self, path: &str, enabled: bool) -> Res<()> {
        self.check(path)?;
        match self.tasks.get_mut(&path.to_lowercase()) {
            Some(t) => {
                *t = enabled;
                self.writes += 1;
                Ok(())
            }
            None => Err(format!("the task {path} does not exist")),
        }
    }

    fn apps(&self) -> Res<Vec<InstalledApp>> {
        Ok(self.apps.clone())
    }

    fn remove_app(&mut self, name: &str) -> Res<()> {
        self.check(name)?;
        let Some(i) = self.apps.iter().position(|a| a.name == name) else {
            return Err(format!("{name} is not installed"));
        };
        let app = self.apps.remove(i);
        self.removed.push(app);
        self.writes += 1;
        Ok(())
    }

    fn reinstall_app(&mut self, name: &str) -> Res<()> {
        self.check(name)?;
        let Some(i) = self.removed.iter().position(|a| a.name == name) else {
            return Err(format!(
                "Windows has no copy of {name} to restore; install it from the Microsoft Store"
            ));
        };
        let app = self.removed.remove(i);
        self.apps.push(app);
        self.writes += 1;
        Ok(())
    }

    fn is_admin(&self) -> bool {
        self.admin
    }

    fn windows_build(&self) -> u32 {
        self.build
    }

    fn create_restore_point(&mut self, description: &str) -> Res<()> {
        if !self.admin {
            return Err("administrator rights are needed".into());
        }
        self.restore_points.push(description.to_string());
        Ok(())
    }
}

/// Registers the services and tasks named in the catalog as installed with
/// their Windows defaults, so a [`MemorySystem`] looks like a fresh PC.
pub fn install_catalog_defaults(sys: &mut MemorySystem, tweaks: &[crate::model::Tweak]) {
    use crate::model::Op;
    for t in tweaks {
        for op in t.ops {
            match *op {
                Op::Service { name, default, .. } => {
                    sys.services.insert(name.to_lowercase(), default);
                }
                Op::Task {
                    path,
                    private_enabled,
                } => {
                    sys.tasks.insert(path.to_lowercase(), !private_enabled);
                }
                Op::Reg { .. } => {}
            }
        }
    }
}
