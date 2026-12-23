//! The few preferences PrivacyForge keeps: one JSON file in the data folder.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Offer a restore point before applying (when it can be made).
    pub restore_point: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::Dark,
            restore_point: true,
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Settings {
        let bytes = read_patiently(&dir.join("settings.json")).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_start_matches('\u{feff}');
        if text.is_empty() {
            return Settings::default();
        }
        serde_json::from_str(text).unwrap_or_else(|_| {
            // Damaged, or edited by hand with a slip: keep a copy, and every
            // setting in it that can still be read.
            let _ = std::fs::write(dir.join("settings.json.damaged"), &bytes);
            let mut good = serde_json::to_value(Settings::default()).unwrap_or_default();
            if let Ok(serde_json::Value::Object(found)) = serde_json::from_str(text) {
                for (key, value) in found {
                    let mut with = good.clone();
                    with[key.as_str()] = value;
                    if serde_json::from_value::<Settings>(with.clone()).is_ok() {
                        good = with;
                    }
                }
            }
            serde_json::from_value(good).unwrap_or_default()
        })
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&dir.join("settings.json"), text.as_bytes()).map_err(|e| e.to_string())
    }
}

/// Reads a file that another program (a backup, a virus scanner) may have
/// open for a moment.
pub(crate) fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
            Err(e) if tries < 20 && matches!(e.raw_os_error(), Some(32 | 33)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

/// Writes a temporary file, makes sure it is on the disk, then renames it
/// over `path`: after a power cut there is the old file or the new one.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let done = std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| {
            let mut tries = 0;
            loop {
                match std::fs::rename(&tmp, path) {
                    // Held by another program for a moment.
                    Err(e) if tries < 20 && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                        tries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    other => return other,
                }
            }
        });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}
