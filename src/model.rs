//! The vocabulary shared by the catalog, the engine, the journal and the UI:
//! what a privacy setting is, what it changes, and how it is classified.

use serde::{Deserialize, Serialize};

/// The two registry hives PrivacyForge touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Hive {
    /// HKEY_CURRENT_USER: this account only, no administrator rights needed.
    CurrentUser,
    /// HKEY_LOCAL_MACHINE: every account on the PC, needs administrator rights.
    LocalMachine,
}

impl Hive {
    pub fn short(self) -> &'static str {
        match self {
            Hive::CurrentUser => "HKCU",
            Hive::LocalMachine => "HKLM",
        }
    }
}

/// A registry value as read from or written to the registry.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum RegValue {
    Dword(u32),
    String(String),
    /// Any other type (`REG_EXPAND_SZ`, `REG_BINARY`, ...), byte for byte, so
    /// that an undo puts back exactly what was there.
    Raw {
        /// The registry's number for the type (3 = `REG_BINARY`).
        kind: u32,
        /// The bytes as lower-case hexadecimal text.
        hex: String,
    },
}

/// The registry's numbers for the types PrivacyForge writes back.
pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_DWORD: u32 = 4;
pub const REG_MULTI_SZ: u32 = 7;
pub const REG_QWORD: u32 = 11;

/// The text in the bytes of a registry value (parts of a list on lines).
fn wide_text(bytes: &[u8]) -> String {
    let wide: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let text = String::from_utf16_lossy(&wide);
    let parts: Vec<&str> = text.split('\0').filter(|s| !s.is_empty()).collect();
    parts.join("\n")
}

fn wide_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

impl RegValue {
    /// A value from its registry type and bytes.
    pub fn from_bytes(kind: u32, bytes: &[u8]) -> RegValue {
        match (kind, bytes) {
            (REG_DWORD, &[a, b, c, d]) => RegValue::Dword(u32::from_le_bytes([a, b, c, d])),
            // Text that would come out the same when it is written again.
            (REG_SZ, _) if wide_bytes(&wide_text(bytes)) == bytes => {
                RegValue::String(wide_text(bytes))
            }
            _ => RegValue::Raw {
                kind,
                hex: bytes.iter().map(|b| format!("{b:02x}")).collect(),
            },
        }
    }

    /// The registry type and the bytes; `None` for damaged hexadecimal text.
    pub fn to_bytes(&self) -> Option<(u32, Vec<u8>)> {
        match self {
            RegValue::Dword(v) => Some((REG_DWORD, v.to_le_bytes().to_vec())),
            RegValue::String(s) => Some((REG_SZ, wide_bytes(s))),
            RegValue::Raw { kind, hex } => {
                if hex.len() % 2 != 0 || !hex.is_ascii() {
                    return None;
                }
                (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
                    .collect::<Option<Vec<u8>>>()
                    .map(|b| (*kind, b))
            }
        }
    }

    /// The text of a text value, whichever of the text types it has.
    pub fn text(&self) -> Option<String> {
        match self {
            RegValue::String(s) => Some(s.clone()),
            RegValue::Raw {
                kind: REG_SZ | REG_EXPAND_SZ | REG_MULTI_SZ,
                ..
            } => self.to_bytes().map(|(_, b)| wide_text(&b)),
            _ => None,
        }
    }
}

impl std::fmt::Display for RegValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(text) = self.text() {
            return write!(f, "\"{text}\"");
        }
        match (self, self.to_bytes()) {
            (RegValue::Dword(v), _) => write!(f, "{v}"),
            (_, Some((REG_QWORD, b))) if b.len() == 8 => {
                let mut a = [0u8; 8];
                a.copy_from_slice(&b);
                write!(f, "{}", u64::from_le_bytes(a))
            }
            (_, Some((_, b))) => write!(f, "binary data, {} bytes", b.len()),
            _ => write!(f, "binary data"),
        }
    }
}

/// A registry value as the catalog describes it (static data).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Val {
    Dword(u32),
    Str(&'static str),
    /// The value does not exist.
    Absent,
}

impl Val {
    pub fn to_value(self) -> Option<RegValue> {
        match self {
            Val::Dword(v) => Some(RegValue::Dword(v)),
            Val::Str(s) => Some(RegValue::String(s.to_string())),
            Val::Absent => None,
        }
    }

    /// Whether a value read from the registry is this one.
    pub fn matches(self, current: Option<&RegValue>) -> bool {
        match (self, current) {
            (Val::Absent, None) => true,
            (Val::Dword(a), Some(RegValue::Dword(b))) => a == *b,
            (Val::Str(a), Some(b)) => b.text().is_some_and(|b| a.eq_ignore_ascii_case(&b)),
            _ => false,
        }
    }
}

/// How a Windows service starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StartType {
    /// Starts at boot (2), possibly delayed.
    Automatic,
    /// Starts when something asks for it (3).
    Manual,
    /// Never starts (4).
    Disabled,
}

impl StartType {
    /// The `Start` value under `HKLM\SYSTEM\CurrentControlSet\Services\<name>`.
    pub fn registry_value(self) -> u32 {
        match self {
            StartType::Automatic => 2,
            StartType::Manual => 3,
            StartType::Disabled => 4,
        }
    }

    pub fn from_registry_value(v: u32) -> Option<StartType> {
        match v {
            0..=2 => Some(StartType::Automatic),
            3 => Some(StartType::Manual),
            4 => Some(StartType::Disabled),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StartType::Automatic => "Automatic",
            StartType::Manual => "Manual",
            StartType::Disabled => "Disabled",
        }
    }
}

/// One low-level change a setting makes. `private` is the value that keeps
/// the data on the PC; `default` is what a fresh Windows install has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Reg {
        hive: Hive,
        /// Key path below the hive, with backslashes.
        path: &'static str,
        name: &'static str,
        private: Val,
        default: Val,
    },
    Service {
        name: &'static str,
        private: StartType,
        default: StartType,
    },
    /// A scheduled task, by its full path (`\Microsoft\Windows\...\Name`).
    Task {
        path: &'static str,
        /// Private = disabled. The Windows default is enabled.
        private_enabled: bool,
    },
}

impl Op {
    /// Whether this change needs administrator rights.
    pub fn needs_admin(&self) -> bool {
        match self {
            Op::Reg { hive, .. } => *hive == Hive::LocalMachine,
            Op::Service { .. } | Op::Task { .. } => true,
        }
    }

    /// The target this op works on.
    pub fn target(&self) -> Target {
        match *self {
            Op::Reg {
                hive, path, name, ..
            } => Target::Reg {
                hive,
                path: path.to_string(),
                name: name.to_string(),
            },
            Op::Service { name, .. } => Target::Service {
                name: name.to_string(),
            },
            Op::Task { path, .. } => Target::Task {
                path: path.to_string(),
            },
        }
    }

    /// The value this op writes for the private side.
    pub fn private_snap(&self) -> Snap {
        match *self {
            Op::Reg { private, .. } => Snap::Reg(private.to_value()),
            Op::Service { private, .. } => Snap::Service(Some(private)),
            Op::Task {
                private_enabled, ..
            } => Snap::Task(Some(private_enabled)),
        }
    }

    /// The value a fresh Windows install has.
    pub fn default_snap(&self) -> Snap {
        match *self {
            Op::Reg { default, .. } => Snap::Reg(default.to_value()),
            Op::Service { default, .. } => Snap::Service(Some(default)),
            Op::Task {
                private_enabled, ..
            } => Snap::Task(Some(!private_enabled)),
        }
    }

    /// Whether `current` is the private value of this op.
    pub fn is_private(&self, current: &Snap) -> bool {
        match (*self, current) {
            (Op::Reg { private, .. }, Snap::Reg(v)) => private.matches(v.as_ref()),
            (Op::Service { private, .. }, Snap::Service(Some(s))) => {
                // "Disabled" is also private when the private side is "Manual".
                *s == private || (private == StartType::Manual && *s == StartType::Disabled)
            }
            (
                Op::Task {
                    private_enabled, ..
                },
                Snap::Task(Some(e)),
            ) => *e == private_enabled,
            _ => false,
        }
    }
}

/// Something on the PC that a change is made to. Owned, so it can be
/// journaled and sent to the elevated helper.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Target {
    Reg {
        hive: Hive,
        path: String,
        name: String,
    },
    Service {
        name: String,
    },
    Task {
        path: String,
    },
    /// A built-in Store app (Appx package), by package name
    /// (`Microsoft.BingNews`), installed for the current user.
    App {
        name: String,
    },
}

impl Target {
    pub fn needs_admin(&self) -> bool {
        match self {
            Target::Reg { hive, .. } => *hive == Hive::LocalMachine,
            Target::Service { .. } | Target::Task { .. } => true,
            Target::App { .. } => false,
        }
    }

    /// A short, technical description (shown under "What exactly changes").
    pub fn describe(&self) -> String {
        match self {
            Target::Reg { hive, path, name } => format!("{}\\{path}  ›  {name}", hive.short()),
            Target::Service { name } => format!("Service {name}"),
            Target::Task { path } => format!("Scheduled task {path}"),
            Target::App { name } => format!("App {name}"),
        }
    }
}

/// The state of one target at one moment. `None` inside means "not there":
/// a missing registry value, a service or task that is not installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum Snap {
    Reg(Option<RegValue>),
    Service(Option<StartType>),
    Task(Option<bool>),
    /// Whether the app is installed for the current user.
    App(bool),
}

impl Snap {
    pub fn describe(&self) -> String {
        match self {
            Snap::Reg(None) => "not set".into(),
            Snap::Reg(Some(v)) => v.to_string(),
            Snap::Service(None) | Snap::Task(None) => "not installed".into(),
            Snap::Service(Some(s)) => s.label().to_string(),
            Snap::Task(Some(true)) => "enabled".into(),
            Snap::Task(Some(false)) => "disabled".into(),
            Snap::App(true) => "installed".into(),
            Snap::App(false) => "removed".into(),
        }
    }

    /// A service or task that does not exist on this PC cannot be changed.
    pub fn missing(&self) -> bool {
        matches!(self, Snap::Service(None) | Snap::Task(None))
    }
}

/// How safe a setting is to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    /// Safe for everyone. Part of "Apply recommended".
    Recommended,
    /// Fine for most people, but it switches off something some use.
    Limited,
    /// Can break things people rely on. Never applied in bulk.
    NotRecommended,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Recommended => "Recommended",
            Level::Limited => "Limited",
            Level::NotRecommended => "Not recommended",
        }
    }

    /// Weight in the privacy score.
    pub fn weight(self) -> u32 {
        match self {
            Level::Recommended => 3,
            Level::Limited => 1,
            Level::NotRecommended => 0,
        }
    }
}

/// The groups settings are shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Category {
    Telemetry,
    Ads,
    Activity,
    Search,
    Ai,
    Permissions,
    Edge,
    Office,
    Sharing,
    Widgets,
    Gaming,
    Services,
}

impl Category {
    pub const ALL: [Category; 12] = [
        Category::Telemetry,
        Category::Ads,
        Category::Activity,
        Category::Search,
        Category::Ai,
        Category::Permissions,
        Category::Edge,
        Category::Office,
        Category::Sharing,
        Category::Widgets,
        Category::Gaming,
        Category::Services,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Category::Telemetry => "Diagnostics & feedback",
            Category::Ads => "Ads & suggestions",
            Category::Activity => "Activity & clipboard",
            Category::Search => "Search & Start",
            Category::Ai => "Copilot & AI",
            Category::Permissions => "App permissions",
            Category::Edge => "Microsoft Edge",
            Category::Office => "Microsoft Office",
            Category::Sharing => "Updates & sharing",
            Category::Widgets => "Widgets & news",
            Category::Gaming => "Gaming",
            Category::Services => "Background services",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Category::Telemetry => "What Windows reports about how you use your PC, and how often it asks for feedback.",
            Category::Ads => "The advertising ID, tailored experiences, and suggestions shown in Start, the lock screen, Explorer, Settings and notifications.",
            Category::Activity => "What Windows remembers about what you did, and what it syncs to your account.",
            Category::Search => "Whether searches you type in Start go to Bing, and what else Start shows.",
            Category::Ai => "Copilot, Recall, Click to Do and other AI features.",
            Category::Permissions => "Which apps may use your location, camera, microphone, contacts and other personal data.",
            Category::Edge => "Policies that limit tracking-related features of Microsoft Edge.",
            Category::Office => "Diagnostic data and connected experiences in Microsoft 365 / Office apps.",
            Category::Sharing => "Sharing updates with other PCs, Wi-Fi sharing and syncing settings.",
            Category::Widgets => "The Widgets board, news and interests on the taskbar.",
            Category::Gaming => "Xbox Game Bar and background game recording.",
            Category::Services => "Diagnostic services and scheduled tasks that collect and send data.",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Category::Telemetry => "telemetry",
            Category::Ads => "ads",
            Category::Activity => "activity",
            Category::Search => "search",
            Category::Ai => "ai",
            Category::Permissions => "permissions",
            Category::Edge => "edge",
            Category::Office => "office",
            Category::Sharing => "sharing",
            Category::Widgets => "widgets",
            Category::Gaming => "gaming",
            Category::Services => "services",
        }
    }
}

/// One privacy setting as the user sees it: a switch between the Windows
/// default and the private side.
#[derive(Clone, Copy, Debug)]
pub struct Tweak {
    /// Stable id used in profiles and the journal, e.g. `telemetry.level`.
    pub id: &'static str,
    pub category: Category,
    /// What the private side does, in a few words ("Turn off the advertising ID").
    pub title: &'static str,
    /// Plain-language explanation: what it is and what changes.
    pub explain: &'static str,
    pub level: Level,
    /// For Limited and Not recommended: what stops working, and why. Empty otherwise.
    pub caveat: &'static str,
    pub ops: &'static [Op],
    /// The lowest Windows build this applies to (0 = any). Recall needs 26100, etc.
    pub min_build: u32,
}

impl Tweak {
    /// Whether any part of this setting needs administrator rights.
    pub fn needs_admin(&self) -> bool {
        self.ops.iter().any(|o| o.needs_admin())
    }

    /// Lower-case text that search matches against.
    pub fn haystack(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.title,
            self.explain,
            self.caveat,
            self.category.title(),
            self.id
        )
        .to_lowercase()
    }
}

/// A built-in app as listed by Windows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledApp {
    /// Package name, e.g. `Microsoft.BingNews`.
    pub name: String,
    /// Full package name, including version and architecture.
    pub full_name: String,
    pub version: String,
    /// Package family name (used for the Store link).
    #[serde(default)]
    pub family: String,
    pub is_framework: bool,
    pub non_removable: bool,
    /// "System", "Store", "Developer", ...
    #[serde(default)]
    pub signature: String,
}
