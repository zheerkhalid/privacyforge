//! Built-in Store apps: friendly names, advice, and which ones are protected.
//!
//! The catalog only describes packages. Whether a package may be removed at
//! all is decided by [`is_protected`], which always wins over the catalog.
use crate::model::InstalledApp;
use serde_json::Value;

/// What PrivacyForge suggests for an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Advice {
    /// Safe to remove for most people: ads, promos, rarely used extras.
    Remove,
    /// Some people use it; remove if you don't.
    Optional,
    /// Better kept (useful, or other things depend on it), but removable.
    Keep,
}

impl Advice {
    pub fn label(self) -> &'static str {
        match self {
            Advice::Remove => "Remove",
            Advice::Optional => "Optional",
            Advice::Keep => "Keep",
        }
    }
}

/// What PrivacyForge knows about a package name.
#[derive(Clone, Copy, Debug)]
pub struct AppInfo {
    /// Package name, or a prefix ending in `*` (e.g. `Microsoft.Xbox*`).
    pub name: &'static str,
    pub friendly: &'static str,
    pub description: &'static str,
    pub advice: Advice,
}

/// One app as shown in the list.
#[derive(Clone, Debug)]
pub struct AppRow {
    pub app: InstalledApp,
    pub friendly: String,
    pub description: String,
    /// `None` for apps the catalog does not know.
    pub advice: Option<Advice>,
    /// Never offered for removal (Store, shell, frameworks, system parts).
    pub protected: bool,
}

const fn app(
    name: &'static str,
    friendly: &'static str,
    description: &'static str,
    advice: Advice,
) -> AppInfo {
    AppInfo {
        name,
        friendly,
        description,
        advice,
    }
}

use Advice::{Keep, Optional, Remove};

/// Built-in and preinstalled apps that may be removed for the current user.
/// Exact names match case-insensitively; names ending in `*` match by prefix.
/// An exact entry always wins over a prefix entry, and a longer prefix wins
/// over a shorter one.
pub static CATALOG: &[AppInfo] = &[
    // --- News, weather and other Bing content apps ---
    app("Microsoft.BingNews", "News", "Shows a feed of headlines and stories picked by Microsoft.", Remove),
    app("Microsoft.BingWeather", "Weather", "Shows forecasts for places you choose; any weather website does the same.", Remove),
    app("Microsoft.BingFinance", "Money", "Shows stock prices and market news.", Remove),
    app("Microsoft.BingSports", "Sports", "Shows scores and sports news.", Remove),
    app("Microsoft.BingTranslator", "Translator", "Translates text with Microsoft's online translation service.", Remove),
    app("Microsoft.BingFoodAndDrink", "Food & Drink", "An old recipe app that is no longer updated.", Remove),
    app("Microsoft.BingHealthAndFitness", "Health & Fitness", "An old health tips app that is no longer updated.", Remove),
    app("Microsoft.BingTravel", "Travel", "An old travel guide app that is no longer updated.", Remove),
    app("Microsoft.BingSearch", "Bing Search", "Sends web searches typed in Start and the taskbar to Bing.", Remove),
    app("Microsoft.Bing*", "Bing app", "An app that shows content from Microsoft's Bing service.", Remove),
    // --- Tips, help and feedback ---
    app("Microsoft.GetHelp", "Get Help", "Opens Microsoft's online support assistant.", Remove),
    app("Microsoft.Getstarted", "Tips", "Shows tips about Windows features and suggests Microsoft services.", Remove),
    app("Microsoft.WindowsFeedbackHub", "Feedback Hub", "Sends feedback and problem reports to Microsoft and lets you vote on others' reports.", Remove),
    // --- Promotional and retired Microsoft apps ---
    app("Microsoft.MicrosoftOfficeHub", "Microsoft 365 (Office) hub", "A launcher that advertises Microsoft 365 subscriptions; installed Office apps work without it.", Remove),
    app("Microsoft.Microsoft3DViewer", "3D Viewer", "Opens 3D model files, which few people need.", Remove),
    app("Microsoft.Print3D", "Print 3D", "Sends 3D models to a 3D printer; Microsoft has retired it.", Remove),
    app("Microsoft.MSPaint", "Paint 3D", "A 3D drawing app that Microsoft has retired; the classic Paint is a separate app.", Remove),
    app("Microsoft.MixedReality.Portal", "Mixed Reality Portal", "Sets up Windows virtual reality headsets, which are no longer supported.", Remove),
    app("Microsoft.MicrosoftSolitaireCollection", "Solitaire Collection", "Card games with ads unless you pay for a subscription.", Remove),
    app("Microsoft.MinecraftUWP", "Minecraft trial", "A trial version of Minecraft that was preinstalled on some PCs.", Remove),
    app("Microsoft.SkypeApp", "Skype", "Microsoft's old calling app, which has been shut down.", Remove),
    app("Microsoft.windowscommunicationsapps", "Mail and Calendar (old)", "The old Mail and Calendar apps, which Microsoft has retired in favour of the new Outlook.", Remove),
    app("Microsoft.People", "People", "An old contacts app used by the retired Mail app.", Remove),
    app("Microsoft.Messaging", "Messaging", "An old text messaging app that is no longer used.", Remove),
    app("Microsoft.OneConnect", "Mobile Plans", "Offers to buy mobile data plans for PCs with a SIM card.", Remove),
    app("Microsoft.Wallet", "Wallet", "An old payment app that is no longer used.", Remove),
    app("Microsoft.CommsPhone", "Phone (old)", "An old calling app from early versions of Windows 10.", Remove),
    app("Microsoft.ConnectivityStore", "Connectivity Store", "An old app for buying Wi-Fi and data access.", Remove),
    app("Microsoft.WindowsPhone", "Phone Companion (old)", "An old app for setting up a phone with your PC; Phone Link replaced it.", Remove),
    app("Microsoft.Office.Sway", "Sway", "Makes web-based presentations stored in your Microsoft account.", Remove),
    app("Microsoft.MicrosoftPowerBIForWindows", "Power BI", "Shows business reports from Microsoft's Power BI service.", Remove),
    app("Microsoft.NetworkSpeedTest", "Network Speed Test", "Measures your internet speed; any speed test website does the same.", Remove),
    app("Microsoft.Windows.DevHome", "Dev Home", "A dashboard for software developers that Microsoft has retired.", Remove),
    app("Microsoft.Edge.GameAssist", "Edge Game Assist", "Opens a small Edge browser over games; only useful if you use it while playing.", Remove),
    // --- AI and assistants ---
    app("Microsoft.Copilot", "Copilot", "Microsoft's AI chat app, which sends what you type to Microsoft's servers.", Remove),
    app("Microsoft.Windows.Ai.Copilot.Provider", "Copilot connector", "Connects the Copilot app to Windows; not needed if you do not use Copilot.", Remove),
    app("Microsoft.549981C3F5F10", "Cortana", "Microsoft's old voice assistant, which has been shut down.", Remove),
    // --- Video ---
    app("Clipchamp.Clipchamp", "Clipchamp", "An online video editor that pushes a paid subscription.", Remove),
    // --- Apps some people use ---
    app("Microsoft.YourPhone", "Phone Link", "Shows your phone's messages, calls and photos on the PC.", Optional),
    app("MicrosoftWindows.CrossDevice", "Cross-device experience", "Lets Windows use a linked phone, for example as a webcam or in File Explorer.", Optional),
    app("MicrosoftTeams", "Microsoft Teams (personal)", "The chat and video calling app that comes with Windows 11.", Optional),
    app("MSTeams", "Microsoft Teams", "Microsoft's chat and video meeting app.", Optional),
    app("Microsoft.OutlookForWindows", "Outlook (new)", "Microsoft's new mail and calendar app.", Optional),
    app("Microsoft.Todos", "Microsoft To Do", "A to-do list that syncs with your Microsoft account.", Optional),
    app("Microsoft.MicrosoftStickyNotes", "Sticky Notes", "Notes that stay on your desktop and sync with your Microsoft account.", Optional),
    app("Microsoft.Office.OneNote", "OneNote", "A note-taking app that stores notes in your Microsoft account.", Optional),
    app("Microsoft.MicrosoftJournal", "Journal", "Handwritten notes for pen-enabled PCs.", Optional),
    app("Microsoft.Whiteboard", "Whiteboard", "A shared drawing board for meetings and pen input.", Optional),
    app("Microsoft.PowerAutomateDesktop", "Power Automate", "Records and runs automated tasks on your PC.", Optional),
    app("Microsoft.RemoteDesktop", "Remote Desktop (Store app)", "Connects to other PCs over Remote Desktop.", Optional),
    app("Microsoft.WindowsAlarms", "Clock", "Alarms, timers, a stopwatch and focus sessions.", Optional),
    app("Microsoft.WindowsMaps", "Maps", "Offline and online maps with directions.", Optional),
    app("Microsoft.WindowsSoundRecorder", "Sound Recorder", "Records audio from your microphone.", Optional),
    app("Microsoft.ZuneMusic", "Media Player", "Plays music and video files; also known as Groove Music on older Windows.", Optional),
    app("Microsoft.ZuneVideo", "Films & TV", "Plays video files and rents films from the Microsoft Store.", Optional),
    app("MicrosoftCorporationII.QuickAssist", "Quick Assist", "Lets someone you trust see or control your PC to help you; remove it if you never do this.", Optional),
    app("MicrosoftCorporationII.MicrosoftFamily", "Microsoft Family Safety", "Shows parental controls and screen time for a Microsoft family group.", Optional),
    // --- Xbox and games ---
    app("Microsoft.GamingApp", "Xbox", "The Xbox app for PC games and Game Pass.", Optional),
    app("Microsoft.XboxApp", "Xbox Console Companion", "The older Xbox app for consoles and friends lists.", Optional),
    app("Microsoft.XboxGamingOverlay", "Xbox Game Bar", "The overlay opened with Windows+G for recording and game widgets.", Optional),
    app("Microsoft.XboxGameOverlay", "Xbox Game Bar plugin", "Adds parts of the Game Bar overlay inside games.", Optional),
    app("Microsoft.XboxSpeechToTextOverlay", "Xbox speech-to-text", "Turns voice chat into text in games that support it.", Optional),
    app("Microsoft.XboxIdentityProvider", "Xbox sign-in", "Signs games and the Xbox app in to your Xbox account; games that use Xbox services need it.", Optional),
    app("Microsoft.Xbox.TCUI", "Xbox in-game screens", "Shows Xbox profile and friends screens inside games; games and the Xbox app need it.", Optional),
    app("Microsoft.Xbox*", "Xbox component", "Part of the Xbox features in Windows; only needed if you play games that use Xbox services.", Optional),
    // --- Useful built-in apps ---
    app("Microsoft.WindowsCalculator", "Calculator", "The Windows calculator.", Keep),
    app("Microsoft.WindowsNotepad", "Notepad", "A simple text editor.", Keep),
    app("Microsoft.Paint", "Paint", "A simple drawing and image editing app.", Keep),
    app("Microsoft.Windows.Photos", "Photos", "The default viewer for pictures and videos.", Keep),
    app("Microsoft.ScreenSketch", "Snipping Tool", "Takes screenshots and screen recordings.", Keep),
    app("Microsoft.WindowsTerminal", "Terminal", "Runs command prompts and PowerShell in tabs.", Keep),
    app("Microsoft.WindowsCamera", "Camera", "Takes photos and videos with your webcam.", Keep),
    app("Microsoft.WindowsScan", "Windows Scan", "Scans documents and photos from a scanner.", Keep),
    // --- Third-party apps placed on new PCs to promote them ---
    app("SpotifyAB.SpotifyMusic", "Spotify", "A music streaming app placed on many new PCs as a promotion.", Remove),
    app("Disney.*", "Disney+", "A streaming app placed on many new PCs as a promotion.", Remove),
    app("AmazonVideo.PrimeVideo", "Prime Video", "Amazon's streaming app, placed on many new PCs as a promotion.", Remove),
    app("4DF9E0F8.Netflix", "Netflix", "A streaming app placed on many new PCs as a promotion.", Remove),
    app("BytedancePte.Ltd.TikTok", "TikTok", "A short video app placed on many new PCs as a promotion.", Remove),
    app("Facebook.*", "Facebook, Instagram or Messenger", "A social media app placed on many new PCs as a promotion.", Remove),
    app("5319275A.WhatsAppDesktop", "WhatsApp", "A messaging app that is sometimes preinstalled.", Optional),
    app("7EE7776C.LinkedInforWindows", "LinkedIn", "A professional networking app placed on many new PCs as a promotion.", Remove),
    app("9E2F88E3.Twitter", "X (Twitter)", "A social media app placed on many new PCs as a promotion.", Remove),
    app("king.com.*", "King games (Candy Crush and others)", "A free-to-play game with in-app purchases, placed on new PCs as a promotion.", Remove),
    app("A278AB0D.*", "Gameloft games", "A free-to-play game with in-app purchases, placed on new PCs as a promotion.", Remove),
    app("GAMELOFTSA.*", "Gameloft games", "A free-to-play game with in-app purchases, placed on new PCs as a promotion.", Remove),
    app("D52A8D61.FarmVille2CountryEscape", "FarmVille 2", "A free-to-play game placed on new PCs as a promotion.", Remove),
    app("Nordcurrent.CookingFever", "Cooking Fever", "A free-to-play game placed on new PCs as a promotion.", Remove),
    app("Flipboard.Flipboard", "Flipboard", "A news reader placed on new PCs as a promotion.", Remove),
    app("ShazamEntertainmentLtd.Shazam", "Shazam", "A song recognition app placed on new PCs as a promotion.", Remove),
    app("PandoraMediaInc.29680B314EFC2", "Pandora", "A music streaming app placed on new PCs as a promotion.", Remove),
    app("AdobeSystemsIncorporated.AdobePhotoshopExpress", "Photoshop Express", "A photo editor placed on new PCs as a promotion.", Remove),
    app("2FE3CB00.PicsArt-PhotoStudio", "PicsArt", "A photo editor placed on new PCs as a promotion.", Remove),
    app("89006A2E.AutodeskSketchBook", "SketchBook", "A drawing app placed on new PCs as a promotion.", Remove),
    app("Duolingo-LearnLanguagesforFree", "Duolingo", "A language learning app placed on new PCs as a promotion.", Remove),
    app("PricelinePartnerNetwork.Booking.comBigsavingsonhot", "Booking.com", "A travel booking app placed on new PCs as a promotion.", Remove),
    app("5A894077.McAfeeSecurity", "McAfee Security", "A trial of a paid antivirus; Windows Security already protects the PC.", Remove),
    app("DolbyLaboratories.DolbyAccess", "Dolby Access", "Sets up Dolby Atmos sound; keep it if you use Dolby headphones or speakers.", Optional),
];

/// Packages that are never offered for removal, by name. Matching is
/// case-insensitive; `*` matches any run of characters.
///
/// Deliberately protected although removable in principle:
/// - `MicrosoftWindows.Client.WebExperience` (the Widgets board): it also
///   feeds the lock screen weather and other shell surfaces, and the Widgets
///   settings in the privacy catalog already turn it off without removing it.
/// - `Microsoft.StartExperiencesApp`: newer Start menu panels depend on it.
/// - `Microsoft.GamingServices`: installed games stop starting without it.
///
/// An exact catalog entry (such as `Microsoft.Windows.Photos`) overrides a
/// broad pattern here (such as `Microsoft.Windows.*`), so that the broad
/// patterns can protect everything else under that name.
pub static PROTECTED: &[&str] = &[
    // Store, app installer and its sources
    "Microsoft.WindowsStore",
    "Microsoft.StorePurchaseApp",
    "Microsoft.DesktopAppInstaller",
    "Microsoft.Winget.*",
    "Microsoft.Services.Store.Engagement",
    // Frameworks and runtimes other apps are built on
    "Microsoft.VCLibs*",
    "Microsoft.NET.*",
    "Microsoft.UI.Xaml*",
    "Microsoft.WindowsAppRuntime*",
    "Microsoft.DirectXRuntime*",
    "Microsoft.Advertising.Xaml*",
    "Microsoft.WidgetsPlatformRuntime",
    "Microsoft.GamingServices",
    // Media codecs: Photos, browsers and many apps use them
    "*ImageExtension*",
    "*VideoExtension*",
    "*AudioExtension*",
    "Microsoft.WebMediaExtensions",
    // Languages
    "Microsoft.Language*",
    // Security, sign-in and accounts
    "Microsoft.SecHealthUI",
    "Microsoft.AAD.BrokerPlugin",
    "Microsoft.AccountsControl",
    "Microsoft.CredDialogHost",
    "Microsoft.BioEnrollment",
    "Microsoft.LockApp",
    "Microsoft.ECApp",
    // Shell and system parts
    "Microsoft.Windows.*",
    "MicrosoftWindows.*",
    "Windows.*",
    "Microsoft.Win32WebViewHost",
    "Microsoft.AsyncTextService",
    "Microsoft.ApplicationCompatibilityEnhancements",
    "Microsoft.StartExperiencesApp",
    "Microsoft.XboxGameCallableUI",
    "Microsoft.MicrosoftEdge*",
    "Microsoft.OneDriveSync",
    "InputApp",
    "NcsiUwpApp",
    // System pieces registered under a GUID instead of a name
    "c5e2524a-ea46-4f67-841f-6a9465d9d515",
    "E2A4F912-2574-4A75-9BB0-0D023378592B",
    "F46D4000-FD22-4DB4-AC8E-4E1DDDE828FE",
    "1527c705-839a-4832-9118-54d4Bd6a0c89",
];

/// Case-insensitive match where `*` stands for any run of characters.
fn glob_match(pattern: &str, name: &str) -> bool {
    let p = pattern.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == n;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !n.starts_with(first) || n.len() < first.len() + last.len() || !n.ends_with(last) {
        return false;
    }
    let mut rest = &n[first.len()..n.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

fn exact_entry(name: &str) -> Option<&'static AppInfo> {
    CATALOG
        .iter()
        .find(|i| !i.name.contains('*') && i.name.eq_ignore_ascii_case(name))
}

/// What the catalog knows about a package name: an exact entry, else the
/// longest matching prefix entry.
pub fn info(name: &str) -> Option<&'static AppInfo> {
    exact_entry(name).or_else(|| {
        CATALOG
            .iter()
            .filter(|i| i.name.contains('*') && glob_match(i.name, name))
            .max_by_key(|i| i.name.len())
    })
}

/// Whether a package name is on the protected list.
pub fn is_protected_name(name: &str) -> bool {
    exact_entry(name).is_none() && PROTECTED.iter().any(|p| glob_match(p, name))
}

/// Never offered for removal: frameworks, packages Windows marks as not
/// removable, system-signed packages, and the protected list.
pub fn is_protected(app: &InstalledApp) -> bool {
    app.is_framework
        || app.non_removable
        || app.signature.eq_ignore_ascii_case("System")
        || is_protected_name(&app.name)
}

const PUBLISHER_PREFIXES: &[&str] = &[
    "MicrosoftCorporationII.",
    "MicrosoftWindows.Client.",
    "MicrosoftWindows.",
    "Microsoft.Windows.",
    "Microsoft.",
];

/// Splits `CamelCase` into words, keeping acronyms together ("PowerBIApp" → "Power BI App").
fn split_camel(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower) {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

/// A readable name derived from a package name the catalog does not know.
pub fn derive_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let stripped = PUBLISHER_PREFIXES
        .iter()
        .find(|p| lower.starts_with(&p.to_ascii_lowercase()) && name.len() > p.len())
        .map(|p| &name[p.len()..]);
    let core = match stripped {
        Some(rest) => rest.to_string(),
        // Another publisher: the last part is the app's own name.
        None => name.rsplit('.').next().unwrap_or(name).to_string(),
    };
    let words: Vec<String> = core
        .split(['.', '_', '-'])
        .filter(|w| !w.is_empty())
        .map(split_camel)
        .collect();
    let out = words.join(" ");
    if out.trim().is_empty() {
        name.to_string()
    } else {
        out
    }
}

pub fn friendly_name(app: &InstalledApp) -> String {
    match info(&app.name) {
        Some(i) => i.friendly.to_string(),
        None => derive_name(&app.name),
    }
}

/// One plain sentence about the app.
pub fn description(app: &InstalledApp) -> String {
    if is_protected(app) {
        return if app.is_framework {
            "A shared component other apps are built on, so it stays.".into()
        } else {
            "Part of Windows or needed by other apps, so it stays.".into()
        };
    }
    match info(&app.name) {
        Some(i) => i.description.to_string(),
        None => "Not in PrivacyForge's list; check what it is before removing it.".into(),
    }
}

/// The catalog's advice, or `None` for unknown and protected apps.
pub fn advice(app: &InstalledApp) -> Option<Advice> {
    if is_protected(app) {
        None
    } else {
        info(&app.name).map(|i| i.advice)
    }
}

/// The Microsoft Store page of a package family.
pub fn store_link(family: &str) -> String {
    format!("ms-windows-store://pdp/?PFN={family}")
}

/// PowerShell that prints the current user's packages as JSON: always an
/// array of objects with Name, PackageFullName, Version, PackageFamilyName,
/// IsFramework, NonRemovable and SignatureKind.
pub const LIST_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$list = @(Get-AppxPackage | ForEach-Object {
    [pscustomobject]@{
        Name = [string]$_.Name
        PackageFullName = [string]$_.PackageFullName
        Version = [string]$_.Version
        PackageFamilyName = [string]$_.PackageFamilyName
        IsFramework = [bool]$_.IsFramework
        NonRemovable = [bool]$_.NonRemovable
        SignatureKind = [string]$_.SignatureKind
    }
})
ConvertTo-Json -Compress -Depth 2 -InputObject $list
"#;

fn field<'a>(obj: &'a serde_json::Map<String, Value>, key: &str) -> Option<&'a Value> {
    obj.get(key).or_else(|| {
        obj.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    })
}

fn as_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn as_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true") || s == "1",
        _ => false,
    }
}

fn version_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Object(o)) => ["Major", "Minor", "Build", "Revision"]
            .iter()
            .map(|k| match field(o, k).and_then(Value::as_i64) {
                Some(n) if n >= 0 => n.to_string(),
                _ => "0".to_string(),
            })
            .collect::<Vec<_>>()
            .join("."),
        other => as_text(other),
    }
}

fn signature_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Number(n)) => match n.as_i64() {
            Some(0) => "None",
            Some(1) => "Developer",
            Some(2) => "Enterprise",
            Some(3) => "Store",
            Some(4) => "System",
            _ => "",
        }
        .to_string(),
        other => as_text(other),
    }
}

fn parse_one(v: &Value) -> Option<InstalledApp> {
    let o = v.as_object()?;
    let name = as_text(field(o, "Name"));
    if name.is_empty() {
        return None;
    }
    Some(InstalledApp {
        full_name: as_text(field(o, "PackageFullName")),
        version: version_text(field(o, "Version")),
        family: as_text(field(o, "PackageFamilyName")),
        is_framework: as_bool(field(o, "IsFramework")),
        non_removable: as_bool(field(o, "NonRemovable")),
        signature: signature_text(field(o, "SignatureKind")),
        name,
    })
}

/// Parses the output of [`LIST_SCRIPT`]. Accepts an array or a single
/// object, a leading byte-order mark, stray text before the JSON, and empty
/// output (no packages). Entries without a name are skipped.
pub fn parse_appx_json(text: &str) -> Result<Vec<InstalledApp>, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let start = text
        .find(['[', '{'])
        .ok_or_else(|| "the app list is not JSON".to_string())?;
    let value: Value = serde_json::from_str(&text[start..])
        .map_err(|e| format!("could not read the app list: {e}"))?;
    match value {
        Value::Array(items) => Ok(items.iter().filter_map(parse_one).collect()),
        Value::Object(_) => Ok(parse_one(&value).into_iter().collect()),
        Value::Null => Ok(Vec::new()),
        _ => Err("the app list has an unexpected shape".into()),
    }
}

fn sort_rank(row: &AppRow) -> (bool, u8) {
    let advice = match row.advice {
        Some(Advice::Remove) => 0,
        Some(Advice::Optional) => 1,
        Some(Advice::Keep) => 2,
        None => 3,
    };
    (row.protected, advice)
}

/// Rows for the list, sorted: advice first (Remove, Optional, Keep, unknown),
/// then by friendly name; protected apps come last.
pub fn rows(apps: &[InstalledApp]) -> Vec<AppRow> {
    let mut rows: Vec<AppRow> = apps
        .iter()
        .map(|a| AppRow {
            app: a.clone(),
            friendly: friendly_name(a),
            description: description(a),
            advice: advice(a),
            protected: is_protected(a),
        })
        .collect();
    rows.sort_by(|a, b| {
        sort_rank(a)
            .cmp(&sort_rank(b))
            .then_with(|| a.friendly.to_lowercase().cmp(&b.friendly.to_lowercase()))
            .then_with(|| a.app.name.cmp(&b.app.name))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn mk(name: &str) -> InstalledApp {
        InstalledApp {
            name: name.into(),
            full_name: format!("{name}_1.0.0.0_x64__8wekyb3d8bbwe"),
            version: "1.0.0.0".into(),
            family: format!("{name}_8wekyb3d8bbwe"),
            is_framework: false,
            non_removable: false,
            signature: "Store".into(),
        }
    }

    #[test]
    fn parses_array() {
        let t = r#"[{"Name":"Microsoft.BingNews","PackageFullName":"Microsoft.BingNews_4.1_x64__8wekyb3d8bbwe","Version":"4.1.0.0","PackageFamilyName":"Microsoft.BingNews_8wekyb3d8bbwe","IsFramework":false,"NonRemovable":false,"SignatureKind":"Store"},
                   {"Name":"Microsoft.VCLibs.140.00","PackageFullName":"x","Version":"14.0.0.0","PackageFamilyName":"y","IsFramework":true,"NonRemovable":false,"SignatureKind":"Store"}]"#;
        let apps = parse_appx_json(t).unwrap();
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "Microsoft.BingNews");
        assert_eq!(apps[0].version, "4.1.0.0");
        assert_eq!(apps[0].family, "Microsoft.BingNews_8wekyb3d8bbwe");
        assert_eq!(apps[0].signature, "Store");
        assert!(!apps[0].is_framework);
        assert!(apps[1].is_framework);
    }

    #[test]
    fn parses_single_object_and_missing_fields() {
        let t = r#"{"Name":"Microsoft.WindowsCalculator","PackageFullName":"c","Version":"11.0","PackageFamilyName":"f","IsFramework":false,"SignatureKind":"Store"}"#;
        let apps = parse_appx_json(t).unwrap();
        assert_eq!(apps.len(), 1);
        assert!(!apps[0].non_removable);
    }

    #[test]
    fn parses_empty_and_bom() {
        assert!(parse_appx_json("").unwrap().is_empty());
        assert!(parse_appx_json("  \r\n").unwrap().is_empty());
        assert!(parse_appx_json("[]").unwrap().is_empty());
        assert!(parse_appx_json("\u{feff}[]").unwrap().is_empty());
        let t = "\u{feff}[{\"Name\":\"Microsoft.BingWeather\"}]\r\n";
        assert_eq!(parse_appx_json(t).unwrap()[0].name, "Microsoft.BingWeather");
        assert!(parse_appx_json("not json").is_err());
    }

    #[test]
    fn parses_numeric_signature_and_version_object() {
        let t = r#"[{"Name":"A","Version":{"Major":1,"Minor":2,"Build":3,"Revision":4},"SignatureKind":4,"NonRemovable":true},
                   {"Name":"B","SignatureKind":3},{"Name":"C","SignatureKind":0},{"Name":""}]"#;
        let apps = parse_appx_json(t).unwrap();
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0].version, "1.2.3.4");
        assert_eq!(apps[0].signature, "System");
        assert!(apps[0].non_removable);
        assert_eq!(apps[1].signature, "Store");
        assert_eq!(apps[2].signature, "None");
        assert!(is_protected(&apps[0]));
    }

    #[test]
    fn protection() {
        assert!(is_protected(&mk("Microsoft.WindowsStore")));
        assert!(is_protected(&mk("microsoft.windowsstore")));
        assert!(is_protected(&mk("Microsoft.DesktopAppInstaller")));
        let mut vclibs = mk("Microsoft.VCLibs.140.00.UWPDesktop");
        assert!(is_protected(&vclibs));
        vclibs.name = "Some.Framework".into();
        vclibs.is_framework = true;
        assert!(is_protected(&vclibs));
        let mut sys = mk("Some.Thing");
        assert!(!is_protected(&sys));
        sys.signature = "System".into();
        assert!(is_protected(&sys));
        let mut nr = mk("Some.Thing");
        nr.non_removable = true;
        assert!(is_protected(&nr));
        assert!(is_protected(&mk("Microsoft.HEIFImageExtension")));
        assert!(is_protected(&mk("Microsoft.HEVCVideoExtension")));
        assert!(is_protected(&mk("Microsoft.VP9VideoExtensions")));
        assert!(is_protected(&mk("Microsoft.WebMediaExtensions")));
        assert!(is_protected(&mk("Microsoft.Windows.ShellExperienceHost")));
        assert!(is_protected(&mk(
            "Microsoft.Windows.StartMenuExperienceHost"
        )));
        assert!(is_protected(&mk("MicrosoftWindows.Client.WebExperience")));
        assert!(is_protected(&mk("windows.immersivecontrolpanel")));
        assert!(is_protected(&mk("Microsoft.SecHealthUI")));
        assert!(is_protected(&mk("Microsoft.LanguageExperiencePacken-GB")));
        assert!(!is_protected(&mk("Microsoft.BingNews")));
        // Exact catalog entries under a protected prefix stay removable.
        assert!(!is_protected(&mk("Microsoft.Windows.Photos")));
        assert!(!is_protected(&mk("MicrosoftWindows.CrossDevice")));
        // ...but only when the package itself is not system-signed.
        let mut photos = mk("Microsoft.Windows.Photos");
        photos.signature = "System".into();
        assert!(is_protected(&photos));
    }

    #[test]
    fn glob() {
        assert!(glob_match(
            "Microsoft.Windows.*Host",
            "microsoft.windows.ShellExperienceHost"
        ));
        assert!(!glob_match(
            "Microsoft.Windows.*Host",
            "Microsoft.Windows.HostThing"
        ));
        assert!(glob_match(
            "*ImageExtension*",
            "Microsoft.WebpImageExtension"
        ));
        assert!(glob_match("a*", "a"));
        assert!(!glob_match("ab*ba", "aba"));
        assert!(glob_match("abc", "ABC"));
    }

    #[test]
    fn exact_beats_prefix_and_longest_prefix_wins() {
        assert_eq!(info("microsoft.xboxapp").unwrap().name, "Microsoft.XboxApp");
        assert_eq!(
            info("Microsoft.XboxNewThing").unwrap().name,
            "Microsoft.Xbox*"
        );
        assert_eq!(
            info("Microsoft.Xbox.TCUI").unwrap().name,
            "Microsoft.Xbox.TCUI"
        );
        assert_eq!(
            info("Microsoft.BingSearch").unwrap().name,
            "Microsoft.BingSearch"
        );
        assert_eq!(
            info("Microsoft.BingShopping").unwrap().name,
            "Microsoft.Bing*"
        );
        assert_eq!(
            info("king.com.CandyCrushSaga").unwrap().advice,
            Advice::Remove
        );
        assert_eq!(
            info("KING.COM.BubbleWitch3Saga").unwrap().name,
            "king.com.*"
        );
        assert!(info("king.co").is_none());
        assert!(info("Contoso.Unknown").is_none());
    }

    #[test]
    fn derived_names() {
        assert_eq!(
            derive_name("Microsoft.PowerBIForWindows"),
            "Power BI For Windows"
        );
        assert_eq!(
            derive_name("MicrosoftCorporationII.SomeNewApp"),
            "Some New App"
        );
        assert_eq!(
            derive_name("Microsoft.Windows.NarratorQuickStart"),
            "Narrator Quick Start"
        );
        assert_eq!(derive_name("Contoso.CoolApp"), "Cool App");
        assert_eq!(derive_name("4DF9E0F8.MyStreamingApp"), "My Streaming App");
        assert_eq!(derive_name("SingleWord"), "Single Word");
        assert_eq!(derive_name("Microsoft."), "Microsoft.");
        assert_eq!(friendly_name(&mk("Microsoft.BingNews")), "News");
        assert_eq!(friendly_name(&mk("Contoso.PhotoTool")), "Photo Tool");
    }

    #[test]
    fn rows_are_ordered() {
        let mut fw = mk("Microsoft.VCLibs.140.00");
        fw.is_framework = true;
        let apps = vec![
            fw,
            mk("Contoso.Zeta"),
            mk("Microsoft.WindowsCalculator"),
            mk("Microsoft.YourPhone"),
            mk("Microsoft.WindowsStore"),
            mk("Microsoft.BingWeather"),
            mk("Contoso.Alpha"),
            mk("Microsoft.BingNews"),
        ];
        let r = rows(&apps);
        let names: Vec<&str> = r.iter().map(|r| r.app.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Microsoft.BingNews",
                "Microsoft.BingWeather",
                "Microsoft.YourPhone",
                "Microsoft.WindowsCalculator",
                "Contoso.Alpha",
                "Contoso.Zeta",
                "Microsoft.VCLibs.140.00",
                "Microsoft.WindowsStore",
            ]
        );
        assert!(r[6].protected && r[7].protected);
        assert!(r[6].advice.is_none());
        assert_eq!(r[0].advice, Some(Advice::Remove));
        assert!(!r[0].description.is_empty());
    }

    #[test]
    fn catalog_is_well_formed() {
        let mut seen = HashSet::new();
        for i in CATALOG {
            assert!(
                seen.insert(i.name.to_ascii_lowercase()),
                "duplicate {}",
                i.name
            );
            assert!(!i.friendly.trim().is_empty(), "{}", i.name);
            assert!(i.description.ends_with('.'), "{}", i.name);
            assert!(i.description.len() > 10, "{}", i.name);
            if let Some(p) = i.name.find('*') {
                assert_eq!(p, i.name.len() - 1, "only trailing * in {}", i.name);
            }
            let probe = i.name.replace('*', "Example");
            assert!(!is_protected(&mk(&probe)), "{} is protected", i.name);
            assert_eq!(advice(&mk(&probe)), Some(i.advice));
        }
        assert!(CATALOG.len() >= 70, "{}", CATALOG.len());
        let mut seen = HashSet::new();
        for p in PROTECTED {
            assert!(seen.insert(p.to_ascii_lowercase()), "duplicate {p}");
        }
    }

    #[test]
    fn store_link_format() {
        assert_eq!(
            store_link("Microsoft.BingNews_8wekyb3d8bbwe"),
            "ms-windows-store://pdp/?PFN=Microsoft.BingNews_8wekyb3d8bbwe"
        );
    }
}
