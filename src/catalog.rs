//! The catalog of privacy settings.
//!
//! Every entry is a switch between what a fresh Windows install has (the
//! `default` of each op) and the private side. Nothing here weakens
//! security: Defender, SmartScreen, the firewall, UAC and Windows Update
//! itself are never touched.

use crate::model::Category::{self, *};
use crate::model::Val::{Absent, Dword, Str};
use crate::model::{Hive, Level, Op, StartType, Tweak, Val};

// ---------------------------------------------------------------------------
// Helpers that keep the table below readable.
// ---------------------------------------------------------------------------

/// A value under HKEY_CURRENT_USER (no administrator rights needed).
const fn cu(path: &'static str, name: &'static str, private: Val, default: Val) -> Op {
    Op::Reg {
        hive: Hive::CurrentUser,
        path,
        name,
        private,
        default,
    }
}

/// A value under HKEY_LOCAL_MACHINE (administrator rights needed).
const fn lm(path: &'static str, name: &'static str, private: Val, default: Val) -> Op {
    Op::Reg {
        hive: Hive::LocalMachine,
        path,
        name,
        private,
        default,
    }
}

/// A Microsoft Edge machine policy (absent on a fresh install).
const fn edge(name: &'static str, private: u32) -> Op {
    lm(EDGE, name, Dword(private), Absent)
}

/// A per-user app permission under the consent store: private is "Deny",
/// a fresh install has "Allow".
const fn consent(path: &'static str) -> Op {
    cu(path, "Value", Str("Deny"), Str("Allow"))
}

/// A scheduled task that is enabled on a fresh install.
const fn task(path: &'static str) -> Op {
    Op::Task {
        path,
        private_enabled: false,
    }
}

const fn service(name: &'static str, private: StartType, default: StartType) -> Op {
    Op::Service {
        name,
        private,
        default,
    }
}

const fn rec(
    id: &'static str,
    category: Category,
    title: &'static str,
    explain: &'static str,
    ops: &'static [Op],
) -> Tweak {
    Tweak {
        id,
        category,
        title,
        explain,
        level: Level::Recommended,
        caveat: "",
        ops,
        min_build: 0,
    }
}

const fn lim(
    id: &'static str,
    category: Category,
    title: &'static str,
    explain: &'static str,
    caveat: &'static str,
    ops: &'static [Op],
) -> Tweak {
    Tweak {
        id,
        category,
        title,
        explain,
        level: Level::Limited,
        caveat,
        ops,
        min_build: 0,
    }
}

const fn notrec(
    id: &'static str,
    category: Category,
    title: &'static str,
    explain: &'static str,
    caveat: &'static str,
    ops: &'static [Op],
) -> Tweak {
    Tweak {
        id,
        category,
        title,
        explain,
        level: Level::NotRecommended,
        caveat,
        ops,
        min_build: 0,
    }
}

/// Only on this Windows build or later.
const fn since(min_build: u32, t: Tweak) -> Tweak {
    Tweak { min_build, ..t }
}

/// Windows 11.
const WIN11: u32 = 22000;
/// Windows 11 24H2 (Recall, Click to Do and other on-device AI).
const WIN11_24H2: u32 = 26100;

// ---------------------------------------------------------------------------
// Registry paths used more than once.
// ---------------------------------------------------------------------------

const DATACOLLECTION: &str = r"SOFTWARE\Policies\Microsoft\Windows\DataCollection";
const CDM: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const ADVANCED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const CLOUD_CONTENT: &str = r"SOFTWARE\Policies\Microsoft\Windows\CloudContent";
const SYSTEM_POLICY: &str = r"SOFTWARE\Policies\Microsoft\Windows\System";
const SEARCH_POLICY: &str = r"SOFTWARE\Policies\Microsoft\Windows\Windows Search";
const SEARCH_SETTINGS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\SearchSettings";
const WINDOWS_AI: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI";
const COPILOT_POLICY: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot";
const EDGE: &str = r"SOFTWARE\Policies\Microsoft\Edge";
const OFFICE_COMMON: &str = r"SOFTWARE\Policies\Microsoft\Office\16.0\Common";
const OFFICE_PRIVACY: &str = r"SOFTWARE\Policies\Microsoft\Office\16.0\Common\Privacy";
const OFFICE_FEEDBACK: &str = r"SOFTWARE\Policies\Microsoft\Office\16.0\Common\Feedback";
const OFFICE_OSM: &str = r"SOFTWARE\Policies\Microsoft\Office\16.0\OSM";
const CLIPBOARD: &str = r"SOFTWARE\Microsoft\Clipboard";
const GAME_DVR: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR";
const DSH: &str = r"SOFTWARE\Policies\Microsoft\Dsh";

macro_rules! consent_path {
    ($cap:literal) => {
        concat!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\",
            $cap
        )
    };
}

macro_rules! sync_group {
    ($group:literal) => {
        concat!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\SettingSync\Groups\",
            $group
        )
    };
}

// ---------------------------------------------------------------------------
// The catalog.
// ---------------------------------------------------------------------------

pub static CATALOG: &[Tweak] = &[
    // ----- Diagnostics & feedback ------------------------------------------
    rec(
        "telemetry.diagnostic_level",
        Telemetry,
        "Send only required diagnostic data",
        "Limits the diagnostic data Windows sends to Microsoft to the required minimum (device health and security basics), for every account on this PC. The lowest level, which sends nothing at all, is only honoured by the Enterprise and Education editions, so this uses the lowest level every edition accepts.",
        &[lm(DATACOLLECTION, "AllowTelemetry", Dword(1), Absent)],
    ),
    rec(
        "telemetry.device_name",
        Telemetry,
        "Leave the PC name out of diagnostic data",
        "Stops Windows from including this PC's name in the diagnostic data it sends. Applies to the whole PC.",
        &[lm(DATACOLLECTION, "AllowDeviceNameInTelemetry", Dword(0), Absent)],
    ),
    rec(
        "telemetry.tailored_experiences",
        Telemetry,
        "Don't use diagnostic data for tailored tips and ads",
        "Stops Microsoft from using your diagnostic data to personalise tips, offers and recommendations for your account.",
        &[cu(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Privacy",
            "TailoredExperiencesWithDiagnosticDataEnabled",
            Dword(0),
            Dword(1),
        )],
    ),
    rec(
        "telemetry.feedback_frequency",
        Telemetry,
        "Never ask for feedback",
        "Windows sometimes pops up short surveys asking how it is working for you. This sets the feedback frequency to never for your account.",
        &[cu(
            r"SOFTWARE\Microsoft\Siuf\Rules",
            "NumberOfSIUFInPeriod",
            Dword(0),
            Absent,
        )],
    ),
    rec(
        "telemetry.feedback_notifications",
        Telemetry,
        "Turn off feedback notifications for everyone",
        "Stops Windows feedback requests for every account on this PC. The Feedback Hub app still works if you open it yourself.",
        &[lm(DATACOLLECTION, "DoNotShowFeedbackNotifications", Dword(1), Absent)],
    ),
    rec(
        "telemetry.inking_typing_personalization",
        Telemetry,
        "Stop collecting your typing and handwriting for a personal dictionary",
        "Windows learns words from what you type and write, and from your contacts, to improve suggestions. This stops that collection and removes the personal dictionary from use.",
        &[
            cu(
                r"SOFTWARE\Microsoft\InputPersonalization",
                "RestrictImplicitInkCollection",
                Dword(1),
                Absent,
            ),
            cu(
                r"SOFTWARE\Microsoft\InputPersonalization",
                "RestrictImplicitTextCollection",
                Dword(1),
                Absent,
            ),
            cu(
                r"SOFTWARE\Microsoft\InputPersonalization\TrainedDataStore",
                "HarvestContacts",
                Dword(0),
                Absent,
            ),
            cu(
                r"SOFTWARE\Microsoft\Personalization\Settings",
                "AcceptedPrivacyPolicy",
                Dword(0),
                Absent,
            ),
        ],
    ),
    rec(
        "telemetry.improve_inking_typing",
        Telemetry,
        "Don't send inking and typing data to Microsoft",
        "Stops Windows from sending samples of what you type and write to Microsoft to improve its language recognition.",
        &[cu(r"SOFTWARE\Microsoft\Input\TIPC", "Enabled", Dword(0), Absent)],
    ),
    rec(
        "telemetry.handwriting_sharing",
        Telemetry,
        "Don't share handwriting data or error reports",
        "Stops the handwriting recogniser from sending samples and error reports to Microsoft. Applies to the whole PC.",
        &[
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\TabletPC",
                "PreventHandwritingDataSharing",
                Dword(1),
                Absent,
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\HandwritingErrorReports",
                "PreventHandwritingErrorReports",
                Dword(1),
                Absent,
            ),
        ],
    ),
    rec(
        "telemetry.ceip",
        Telemetry,
        "Leave the Customer Experience Improvement Program",
        "Stops Windows from collecting usage statistics for the Customer Experience Improvement Program. Applies to the whole PC.",
        &[lm(
            r"SOFTWARE\Policies\Microsoft\SQMClient\Windows",
            "CEIPEnable",
            Dword(0),
            Absent,
        )],
    ),
    rec(
        "telemetry.app_compat",
        Telemetry,
        "Turn off app compatibility telemetry",
        "Windows keeps an inventory of installed programs and how they run, and sends it to Microsoft to judge compatibility. This turns off that inventory, the application telemetry engine and the Steps Recorder. Applies to the whole PC.",
        &[
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\AppCompat",
                "AITEnable",
                Dword(0),
                Absent,
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\AppCompat",
                "DisableInventory",
                Dword(1),
                Absent,
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\AppCompat",
                "DisableUAR",
                Dword(1),
                Absent,
            ),
        ],
    ),
    lim(
        "telemetry.app_launch_tracking",
        Telemetry,
        "Stop tracking which apps you start",
        "Windows records which apps you open to rank Start and search results. This stops that tracking for your account.",
        "The \"Most used\" apps list in Start stays empty, and search no longer ranks apps by how often you use them.",
        &[cu(ADVANCED, "Start_TrackProgs", Dword(0), Absent)],
    ),
    lim(
        "telemetry.error_reporting",
        Telemetry,
        "Turn off Windows Error Reporting",
        "When a program crashes, Windows sends a report (which can include parts of memory) to Microsoft. This stops those reports for the whole PC.",
        "Microsoft no longer receives your crash reports, so you will not be offered fixes found from them, and the Reliability Monitor shows fewer details.",
        &[
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\Windows Error Reporting",
                "Disabled",
                Dword(1),
                Absent,
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\Windows Error Reporting",
                "DontSendAdditionalData",
                Dword(1),
                Absent,
            ),
        ],
    ),
    lim(
        "telemetry.online_speech",
        Telemetry,
        "Turn off online speech recognition",
        "Online speech recognition sends your voice to Microsoft's cloud to turn it into text. This turns it off for your account.",
        "Voice typing and dictation in some apps stop working or fall back to less accurate on-device recognition.",
        &[cu(
            r"SOFTWARE\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy",
            "HasAccepted",
            Dword(0),
            Dword(1),
        )],
    ),
    lim(
        "telemetry.online_speech_policy",
        Telemetry,
        "Block online speech recognition for everyone",
        "Prevents every account on this PC from turning on cloud speech recognition and input personalisation.",
        "Nobody on this PC can use cloud-based voice typing or dictation; the setting is greyed out in Settings.",
        &[lm(
            r"SOFTWARE\Policies\Microsoft\InputPersonalization",
            "AllowInputPersonalization",
            Dword(0),
            Absent,
        )],
    ),
    lim(
        "telemetry.diagnostic_viewer",
        Telemetry,
        "Turn off the Diagnostic Data Viewer",
        "The Diagnostic Data Viewer keeps a local copy of the diagnostic events Windows sends, so you can read them. This turns it off and stops keeping that copy. Applies to the whole PC.",
        "You can no longer look at the diagnostic data Windows sends from Settings.",
        &[lm(DATACOLLECTION, "DisableDiagnosticDataViewer", Dword(1), Absent)],
    ),
    lim(
        "telemetry.onesettings",
        Telemetry,
        "Stop downloading diagnostic configuration from Microsoft",
        "Windows regularly downloads instructions from Microsoft about which diagnostic data to collect. This stops those downloads for the whole PC.",
        "Microsoft can no longer adjust diagnostics remotely; some features that are switched on gradually may reach this PC later.",
        &[lm(DATACOLLECTION, "DisableOneSettingsDownloads", Dword(1), Absent)],
    ),
    // ----- Ads & suggestions ------------------------------------------------
    rec(
        "ads.advertising_id",
        Ads,
        "Turn off the advertising ID",
        "Windows gives your account an advertising ID that apps can read to show you personalised ads. This turns it off, so apps see no ID.",
        &[cu(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
            "Enabled",
            Dword(0),
            Dword(1),
        )],
    ),
    rec(
        "ads.advertising_id_policy",
        Ads,
        "Turn off the advertising ID for everyone",
        "Turns off the advertising ID for every account on this PC, so apps cannot use it to track you for ads.",
        &[lm(
            r"SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo",
            "DisabledByGroupPolicy",
            Dword(1),
            Absent,
        )],
    ),
    rec(
        "ads.tailored_experiences_policy",
        Ads,
        "Block tailored experiences for this account",
        "A policy for your account that stops Microsoft from using diagnostic data to personalise tips, ads and recommendations, and hides the option in Settings.",
        &[cu(
            CLOUD_CONTENT,
            "DisableTailoredExperiencesWithDiagnosticData",
            Dword(1),
            Absent,
        )],
    ),
    rec(
        "ads.start_suggestions",
        Ads,
        "Turn off app suggestions in Start",
        "Stops Start from showing suggested apps from the Microsoft Store.",
        &[
            cu(CDM, "SubscribedContent-338388Enabled", Dword(0), Dword(1)),
            cu(CDM, "SystemPaneSuggestionsEnabled", Dword(0), Dword(1)),
        ],
    ),
    rec(
        "ads.lock_screen_tips",
        Ads,
        "Turn off fun facts and tips on the lock screen",
        "Stops the lock screen from showing fun facts, tips and promotions on top of the picture.",
        &[
            cu(CDM, "RotatingLockScreenOverlayEnabled", Dword(0), Dword(1)),
            cu(CDM, "SubscribedContent-338387Enabled", Dword(0), Dword(1)),
        ],
    ),
    rec(
        "ads.settings_suggestions",
        Ads,
        "Turn off suggested content in Settings",
        "Stops the Settings app from showing suggested content and promotions.",
        &[
            cu(CDM, "SubscribedContent-338393Enabled", Dword(0), Dword(1)),
            cu(CDM, "SubscribedContent-353694Enabled", Dword(0), Dword(1)),
            cu(CDM, "SubscribedContent-353696Enabled", Dword(0), Dword(1)),
        ],
    ),
    rec(
        "ads.tips_notifications",
        Ads,
        "Turn off tips and suggestions notifications",
        "Stops Windows from sending notifications with tips, tricks and suggestions as you use it.",
        &[
            cu(CDM, "SubscribedContent-338389Enabled", Dword(0), Dword(1)),
            cu(CDM, "SoftLandingEnabled", Dword(0), Dword(1)),
        ],
    ),
    rec(
        "ads.welcome_experience",
        Ads,
        "Don't show the welcome experience after updates",
        "Stops Windows from showing a full-screen \"what's new\" welcome after updates and sign-ins.",
        &[cu(CDM, "SubscribedContent-310093Enabled", Dword(0), Dword(1))],
    ),
    rec(
        "ads.finish_setup",
        Ads,
        "Don't suggest ways to finish setting up the PC",
        "Stops Windows from showing screens that suggest signing up for Microsoft services such as OneDrive backup and Microsoft 365.",
        &[cu(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\UserProfileEngagement",
            "ScoobeSystemSettingEnabled",
            Dword(0),
            Absent,
        )],
    ),
    rec(
        "ads.silent_app_installs",
        Ads,
        "Stop suggested apps from installing by themselves",
        "Windows can quietly install promoted apps and games for your account. This stops those automatic installs; apps already installed stay.",
        &[
            cu(CDM, "SilentInstalledAppsEnabled", Dword(0), Dword(1)),
            cu(CDM, "OemPreInstalledAppsEnabled", Dword(0), Dword(1)),
            cu(CDM, "PreInstalledAppsEnabled", Dword(0), Dword(1)),
            cu(CDM, "PreInstalledAppsEverEnabled", Dword(0), Dword(1)),
        ],
    ),
    rec(
        "ads.explorer_sync_notifications",
        Ads,
        "Turn off sync provider ads in File Explorer",
        "Stops File Explorer from showing banners that promote OneDrive and Microsoft 365.",
        &[cu(ADVANCED, "ShowSyncProviderNotifications", Dword(0), Absent)],
    ),
    rec(
        "ads.suggested_notifications",
        Ads,
        "Turn off suggested actions notifications",
        "Stops Windows from showing notifications that suggest things to do, such as trying a feature or app.",
        &[cu(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Notifications\Settings\Windows.SystemToast.Suggested",
            "Enabled",
            Dword(0),
            Absent,
        )],
    ),
    since(
        WIN11,
        rec(
            "ads.start_recommendations",
            Ads,
            "Turn off tips and app promotions in Start",
            "Stops the Recommended section of Start from showing tips, shortcuts and new apps that Microsoft promotes.",
            &[cu(ADVANCED, "Start_IrisRecommendations", Dword(0), Absent)],
        ),
    ),
    since(
        WIN11,
        rec(
            "ads.start_account_notifications",
            Ads,
            "Turn off account notifications in Start",
            "Stops Start from showing Microsoft account reminders and offers, such as backing up with OneDrive.",
            &[cu(ADVANCED, "Start_AccountNotifications", Dword(0), Absent)],
        ),
    ),
    rec(
        "ads.language_list",
        Ads,
        "Don't share your language list with websites",
        "Windows lets websites read your list of languages to show local content. Turning this off stops websites from using it to fingerprint you.",
        &[cu(
            r"Control Panel\International\User Profile",
            "HttpAcceptLanguageOptOut",
            Dword(1),
            Absent,
        )],
    ),
    rec(
        "ads.third_party_suggestions",
        Ads,
        "Turn off suggestions from other companies",
        "Stops Windows Spotlight and Start from showing app and content suggestions from third-party publishers for your account.",
        &[cu(CLOUD_CONTENT, "DisableThirdPartySuggestions", Dword(1), Absent)],
    ),
    rec(
        "ads.consumer_features",
        Ads,
        "Turn off Microsoft consumer experiences",
        "A machine-wide policy that stops Windows from installing promoted apps and showing personalised offers to every account. Microsoft only honours it fully on Enterprise and Education; Home and Pro may ignore part of it, which does no harm.",
        &[lm(CLOUD_CONTENT, "DisableWindowsConsumerFeatures", Dword(1), Absent)],
    ),
    lim(
        "ads.desktop_spotlight",
        Ads,
        "Turn off Windows Spotlight on the desktop",
        "Windows Spotlight can change your desktop background daily and adds a \"Learn about this picture\" icon that links to Bing. This turns that off for your account.",
        "Your desktop no longer gets a new picture from Microsoft every day; you pick your own background.",
        &[cu(CLOUD_CONTENT, "DisableSpotlightCollectionOnDesktop", Dword(1), Absent)],
    ),
    lim(
        "ads.lock_screen_spotlight",
        Ads,
        "Turn off Windows Spotlight on the lock screen",
        "Stops the lock screen from downloading a new picture from Microsoft every day, along with the content that comes with it.",
        "The lock screen shows a picture or slideshow you choose instead of the daily image.",
        &[cu(CDM, "RotatingLockScreenEnabled", Dword(0), Dword(1))],
    ),
    // ----- Activity & clipboard ---------------------------------------------
    rec(
        "activity.history",
        Activity,
        "Turn off activity history",
        "Stops Windows from collecting the apps, files and websites you use as an activity history, and from uploading it to your Microsoft account. Applies to the whole PC.",
        &[
            lm(SYSTEM_POLICY, "EnableActivityFeed", Dword(0), Absent),
            lm(SYSTEM_POLICY, "PublishUserActivities", Dword(0), Absent),
            lm(SYSTEM_POLICY, "UploadUserActivities", Dword(0), Absent),
        ],
    ),
    rec(
        "activity.cloud_clipboard",
        Activity,
        "Don't sync the clipboard across devices",
        "Stops what you copy from being uploaded to your Microsoft account and shared with your other devices.",
        &[cu(CLIPBOARD, "EnableCloudClipboard", Dword(0), Absent)],
    ),
    rec(
        "activity.cloud_clipboard_policy",
        Activity,
        "Block clipboard sync across devices for everyone",
        "Prevents every account on this PC from syncing the clipboard through Microsoft's cloud.",
        &[lm(SYSTEM_POLICY, "AllowCrossDeviceClipboard", Dword(0), Absent)],
    ),
    since(
        WIN11,
        rec(
            "activity.office_com_files",
            Activity,
            "Don't show Office.com files in File Explorer",
            "Stops File Explorer's Home page from fetching and listing your recent files from Microsoft 365 online.",
            &[cu(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
                "ShowCloudFilesInQuickAccess",
                Dword(0),
                Absent,
            )],
        ),
    ),
    lim(
        "activity.clipboard_history",
        Activity,
        "Turn off clipboard history",
        "Clipboard history keeps a list of the things you copied, so anyone using your account can see them with Windows+V. This turns it off.",
        "Windows+V no longer shows earlier items; only the last thing you copied can be pasted.",
        &[cu(CLIPBOARD, "EnableClipboardHistory", Dword(0), Absent)],
    ),
    lim(
        "activity.recent_items",
        Activity,
        "Don't show recently opened items",
        "Stops Windows from listing files you opened recently in Start, jump lists and File Explorer.",
        "Recent files disappear from Start, from right-clicking taskbar icons and from File Explorer.",
        &[cu(ADVANCED, "Start_TrackDocs", Dword(0), Absent)],
    ),
    lim(
        "activity.quick_access_history",
        Activity,
        "Don't show recent and frequent items in Quick Access",
        "Stops File Explorer from listing recently used files and frequently used folders in Quick Access and Home.",
        "Quick Access only shows the folders you pinned yourself.",
        &[
            cu(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
                "ShowRecent",
                Dword(0),
                Absent,
            ),
            cu(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
                "ShowFrequent",
                Dword(0),
                Absent,
            ),
        ],
    ),
    lim(
        "activity.settings_sync_policy",
        Activity,
        "Block syncing Windows settings for everyone",
        "Prevents every account on this PC from syncing Windows settings, such as themes, passwords and language preferences, to a Microsoft account.",
        "Your settings no longer follow you to other PCs or a new PC, and nobody can switch syncing back on in Settings.",
        &[
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\SettingSync",
                "DisableSettingSync",
                Dword(2),
                Absent,
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\SettingSync",
                "DisableSettingSyncUserOverride",
                Dword(1),
                Absent,
            ),
        ],
    ),
    lim(
        "activity.phone_link",
        Activity,
        "Block linking phones to this PC",
        "Prevents every account on this PC from linking an Android phone or iPhone through Phone Link, which copies messages, photos and notifications to the PC.",
        "Phone Link stops working: no texts, calls, photos or phone notifications on the PC.",
        &[lm(SYSTEM_POLICY, "EnableMmx", Dword(0), Absent)],
    ),
    // ----- Search & Start ---------------------------------------------------
    rec(
        "search.web_results",
        Search,
        "Turn off Bing web results in Start search",
        "Stops what you type in the Start search box from being sent to Bing, and removes web results and search suggestions from Start.",
        &[cu(
            r"SOFTWARE\Policies\Microsoft\Windows\Explorer",
            "DisableSearchBoxSuggestions",
            Dword(1),
            Absent,
        )],
    ),
    rec(
        "search.bing",
        Search,
        "Don't search the web from Start",
        "Turns off Bing search in Windows search for your account, so searches stay on this PC.",
        &[
            cu(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Search",
                "BingSearchEnabled",
                Dword(0),
                Absent,
            ),
            cu(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Search",
                "CortanaConsent",
                Dword(0),
                Absent,
            ),
        ],
    ),
    rec(
        "search.web_policy",
        Search,
        "Block web search in Windows search for everyone",
        "A machine-wide policy that keeps Windows search from looking things up on the web, for every account.",
        &[
            lm(SEARCH_POLICY, "ConnectedSearchUseWeb", Dword(0), Absent),
            lm(SEARCH_POLICY, "DisableWebSearch", Dword(1), Absent),
        ],
    ),
    rec(
        "search.highlights",
        Search,
        "Turn off search highlights",
        "Stops the search box and search home from showing trending searches, daily illustrations and other content from Bing.",
        &[cu(SEARCH_SETTINGS, "IsDynamicSearchBoxEnabled", Dword(0), Absent)],
    ),
    rec(
        "search.highlights_policy",
        Search,
        "Turn off search highlights for everyone",
        "A machine-wide policy that removes search highlights from Windows search for every account.",
        &[lm(SEARCH_POLICY, "EnableDynamicContentInWSB", Dword(0), Absent)],
    ),
    rec(
        "search.location",
        Search,
        "Don't let search use your location",
        "Stops Windows search from using your location to tailor results. Applies to the whole PC.",
        &[lm(SEARCH_POLICY, "AllowSearchToUseLocation", Dword(0), Absent)],
    ),
    lim(
        "search.cloud_content",
        Search,
        "Don't search your online accounts from Start",
        "Stops Windows search from looking in your Microsoft account and work or school account (OneDrive, Outlook, SharePoint) for results.",
        "Files and email stored online no longer appear in Start search results.",
        &[
            cu(SEARCH_SETTINGS, "IsMSACloudSearchEnabled", Dword(0), Absent),
            cu(SEARCH_SETTINGS, "IsAADCloudSearchEnabled", Dword(0), Absent),
        ],
    ),
    lim(
        "search.device_history",
        Search,
        "Don't keep search history on this PC",
        "Stops Windows from remembering what you searched for on this device.",
        "Start search no longer suggests your earlier searches.",
        &[cu(SEARCH_SETTINGS, "IsDeviceSearchHistoryEnabled", Dword(0), Absent)],
    ),
    // ----- Copilot & AI -----------------------------------------------------
    rec(
        "ai.cortana",
        Ai,
        "Turn off Cortana",
        "Turns off the Cortana assistant for every account on this PC. Microsoft has retired Cortana, so nothing else is lost.",
        &[lm(SEARCH_POLICY, "AllowCortana", Dword(0), Absent)],
    ),
    since(
        WIN11,
        rec(
            "ai.copilot_button",
            Ai,
            "Hide the Copilot button on the taskbar",
            "Removes the Copilot button from the taskbar for your account. Copilot itself is not removed.",
            &[cu(ADVANCED, "ShowCopilotButton", Dword(0), Absent)],
        ),
    ),
    since(
        WIN11,
        lim(
            "ai.copilot_user",
            Ai,
            "Turn off Windows Copilot for this account",
            "A policy for your account that turns off the Copilot side pane built into Windows.",
            "Copilot in Windows no longer opens. On recent Windows versions Copilot is a separate app that this policy may not affect.",
            &[cu(COPILOT_POLICY, "TurnOffWindowsCopilot", Dword(1), Absent)],
        ),
    ),
    since(
        WIN11,
        lim(
            "ai.copilot_machine",
            Ai,
            "Turn off Windows Copilot for everyone",
            "A machine-wide policy that turns off the Copilot side pane built into Windows for every account.",
            "Nobody on this PC can open Copilot in Windows. On recent Windows versions Copilot is a separate app that this policy may not affect.",
            &[lm(COPILOT_POLICY, "TurnOffWindowsCopilot", Dword(1), Absent)],
        ),
    ),
    since(
        WIN11_24H2,
        rec(
            "ai.recall_snapshots",
            Ai,
            "Don't let Recall save snapshots",
            "Recall takes regular screenshots of what is on your screen so you can search them later. This stops it from saving snapshots for your account.",
            &[cu(WINDOWS_AI, "DisableAIDataAnalysis", Dword(1), Absent)],
        ),
    ),
    since(
        WIN11_24H2,
        rec(
            "ai.recall_snapshots_machine",
            Ai,
            "Don't let Recall save snapshots for anyone",
            "A machine-wide policy that stops Recall from saving screenshots for every account on this PC.",
            &[lm(WINDOWS_AI, "DisableAIDataAnalysis", Dword(1), Absent)],
        ),
    ),
    since(
        WIN11_24H2,
        lim(
            "ai.recall_remove",
            Ai,
            "Don't allow Recall to be turned on",
            "A machine-wide policy that keeps the Recall feature switched off and lets Windows remove it, so nobody can enable it.",
            "Recall cannot be used on this PC until the policy is removed again.",
            &[lm(WINDOWS_AI, "AllowRecallEnablement", Dword(0), Absent)],
        ),
    ),
    since(
        WIN11_24H2,
        lim(
            "ai.click_to_do",
            Ai,
            "Turn off Click to Do",
            "Click to Do looks at what is on your screen to suggest actions such as summarising text or editing a picture. This turns it off for your account.",
            "The Click to Do shortcut (Windows key + mouse click) and its screen actions stop working.",
            &[cu(WINDOWS_AI, "DisableClickToDo", Dword(1), Absent)],
        ),
    ),
    since(
        WIN11_24H2,
        lim(
            "ai.generative_ai_apps",
            Ai,
            "Don't let apps use Windows' generative AI",
            "Stops apps from using the text and image generation models built into Windows for your account.",
            "Apps that rely on Windows' on-device AI models lose those features.",
            &[consent(consent_path!("systemAIModels"))],
        ),
    ),
    since(
        WIN11,
        lim(
            "ai.paint",
            Ai,
            "Turn off AI features in Paint",
            "Turns off Cocreator, generative fill and Image Creator in Paint for every account. Some of these send your prompts and pictures to Microsoft.",
            "Paint's AI drawing and image-generation tools disappear.",
            &[
                lm(
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint",
                    "DisableCocreator",
                    Dword(1),
                    Absent,
                ),
                lm(
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint",
                    "DisableGenerativeFill",
                    Dword(1),
                    Absent,
                ),
                lm(
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint",
                    "DisableImageCreator",
                    Dword(1),
                    Absent,
                ),
            ],
        ),
    ),
    since(
        WIN11,
        lim(
            "ai.notepad",
            Ai,
            "Turn off AI features in Notepad",
            "Turns off Notepad's AI writing features (rewrite, summarise, write) for every account. These send your text to Microsoft.",
            "Notepad's rewrite, summarise and write commands disappear.",
            &[lm(
                r"SOFTWARE\Policies\WindowsNotepad",
                "DisableAIFeatures",
                Dword(1),
                Absent,
            )],
        ),
    ),
    rec(
        "ai.edge_page_context",
        Ai,
        "Don't let Copilot in Edge read the page you are on",
        "Stops Copilot in Microsoft Edge from reading the content of the web page you are viewing. Applies to the whole PC.",
        &[edge("CopilotPageContext", 0)],
    ),
    lim(
        "ai.edge_sidebar",
        Ai,
        "Turn off the Copilot sidebar in Edge",
        "Turns off the Edge sidebar, where Copilot and other tools live, for every account on this PC.",
        "Copilot and the other sidebar tools are no longer available in Microsoft Edge.",
        &[edge("HubsSidebarEnabled", 0)],
    ),
    // ----- App permissions --------------------------------------------------
    rec(
        "permissions.account_info",
        Permissions,
        "Don't let apps read your account info",
        "Stops apps from reading your name, picture and other account information.",
        &[consent(consent_path!("userAccountInformation"))],
    ),
    rec(
        "permissions.app_diagnostics",
        Permissions,
        "Don't let apps read other apps' diagnostics",
        "Stops apps from reading diagnostic information about the other apps you run.",
        &[consent(consent_path!("appDiagnostics"))],
    ),
    rec(
        "permissions.tasks",
        Permissions,
        "Don't let apps read your tasks",
        "Stops apps from reading the to-do tasks stored in your account.",
        &[consent(consent_path!("userDataTasks"))],
    ),
    rec(
        "permissions.motion",
        Permissions,
        "Don't let apps read your motion activity",
        "Stops apps from reading your motion data, such as walking or driving, from the PC's sensors.",
        &[consent(consent_path!("activity"))],
    ),
    lim(
        "permissions.location",
        Permissions,
        "Don't let apps use your location",
        "Stops apps from reading your precise location for your account.",
        "Maps, Weather, the automatic time zone and other location-aware apps can no longer find where you are.",
        &[consent(consent_path!("location"))],
    ),
    lim(
        "permissions.location_machine",
        Permissions,
        "Turn off location services for the whole PC",
        "Turns off Windows location services for every account on this PC, so no app or Windows feature can read the location.",
        "Maps, Weather, the automatic time zone and Find My Device stop knowing where the PC is, for everyone.",
        &[lm(
            consent_path!("location"),
            "Value",
            Str("Deny"),
            Str("Allow"),
        )],
    ),
    notrec(
        "permissions.camera",
        Permissions,
        "Don't let apps use the camera",
        "Blocks every app on your account from using the camera.",
        "Video calls (Teams, Zoom, Skype and others), the Camera app and Windows Hello face sign-in in some apps stop working until you allow it again.",
        &[consent(consent_path!("webcam"))],
    ),
    notrec(
        "permissions.microphone",
        Permissions,
        "Don't let apps use the microphone",
        "Blocks every app on your account from using the microphone.",
        "Calls, meetings, voice recording, dictation and voice assistants stop working until you allow it again.",
        &[consent(consent_path!("microphone"))],
    ),
    lim(
        "permissions.contacts",
        Permissions,
        "Don't let apps read your contacts",
        "Stops apps from reading the contacts stored in your account.",
        "Mail, People and chat apps can no longer suggest or look up your contacts.",
        &[consent(consent_path!("contacts"))],
    ),
    lim(
        "permissions.calendar",
        Permissions,
        "Don't let apps read your calendar",
        "Stops apps from reading your calendar appointments.",
        "Calendar and mail apps, and the calendar in the taskbar, can no longer show your appointments.",
        &[consent(consent_path!("appointments"))],
    ),
    lim(
        "permissions.call_history",
        Permissions,
        "Don't let apps read your call history",
        "Stops apps from reading the history of calls made through this PC or a linked phone.",
        "Phone Link and calling apps can no longer show your recent calls.",
        &[consent(consent_path!("phoneCallHistory"))],
    ),
    lim(
        "permissions.email",
        Permissions,
        "Don't let apps read your email",
        "Stops apps from reading and sending email through the accounts set up on this PC.",
        "Apps other than your mail program can no longer read or send your email.",
        &[consent(consent_path!("email"))],
    ),
    lim(
        "permissions.messaging",
        Permissions,
        "Don't let apps read your text messages",
        "Stops apps from reading or sending text messages (SMS and MMS).",
        "Phone Link and messaging apps can no longer show or send text messages.",
        &[consent(consent_path!("chat"))],
    ),
    lim(
        "permissions.radios",
        Permissions,
        "Don't let apps control radios",
        "Stops apps from turning Bluetooth and other radios on or off.",
        "Apps that switch Bluetooth on by themselves, such as companion apps for headphones or watches, will ask you to do it.",
        &[consent(consent_path!("radios"))],
    ),
    lim(
        "permissions.notifications",
        Permissions,
        "Don't let apps read your notifications",
        "Stops apps from reading the notifications other apps show you.",
        "Companion apps for smartwatches and fitness bands can no longer forward your notifications.",
        &[consent(consent_path!("userNotificationListener"))],
    ),
    lim(
        "permissions.unpaired_devices",
        Permissions,
        "Don't let apps talk to unpaired devices",
        "Stops apps from exchanging data with wireless devices you have not paired with this PC.",
        "Apps that sync with nearby devices, such as fitness trackers, may stop syncing.",
        &[consent(consent_path!("bluetoothSync"))],
    ),
    lim(
        "permissions.documents",
        Permissions,
        "Don't let apps open your Documents library",
        "Stops Microsoft Store apps from opening your Documents library on their own. Ordinary desktop programs are not affected.",
        "Store apps can only open documents you pick for them in a file dialog.",
        &[consent(consent_path!("documentsLibrary"))],
    ),
    lim(
        "permissions.pictures",
        Permissions,
        "Don't let apps open your Pictures library",
        "Stops Microsoft Store apps from opening your Pictures library on their own. Ordinary desktop programs are not affected.",
        "The Photos app and other Store apps can no longer show your picture collection.",
        &[consent(consent_path!("picturesLibrary"))],
    ),
    lim(
        "permissions.videos",
        Permissions,
        "Don't let apps open your Videos library",
        "Stops Microsoft Store apps from opening your Videos library on their own. Ordinary desktop programs are not affected.",
        "Media Player and other Store apps can no longer show your video collection.",
        &[consent(consent_path!("videosLibrary"))],
    ),
    lim(
        "permissions.file_system",
        Permissions,
        "Don't let apps read all your files",
        "Stops Microsoft Store apps that ask for full file system access from reading all your files.",
        "Store apps that manage files across the whole disk, such as some file managers, can no longer see your files.",
        &[consent(consent_path!("broadFileSystemAccess"))],
    ),
    lim(
        "permissions.voice_activation",
        Permissions,
        "Don't let voice assistants listen for a keyword",
        "Stops voice assistant apps from listening for their wake word, including on the lock screen.",
        "Voice assistants no longer start when you say their keyword; you have to open them yourself.",
        &[
            cu(
                r"SOFTWARE\Microsoft\Speech_OneCore\Settings\VoiceActivation\UserPreferenceForAllApps",
                "AgentActivationEnabled",
                Dword(0),
                Absent,
            ),
            cu(
                r"SOFTWARE\Microsoft\Speech_OneCore\Settings\VoiceActivation\UserPreferenceForAllApps",
                "AgentActivationOnLockScreenEnabled",
                Dword(0),
                Absent,
            ),
        ],
    ),
    lim(
        "permissions.background_apps",
        Permissions,
        "Don't let Store apps run in the background",
        "Stops Microsoft Store apps from running, receiving information and sending notifications when you are not using them.",
        "Store apps such as Mail, Calendar and Phone Link stop updating and notifying you until you open them.",
        &[cu(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications",
            "GlobalUserDisabled",
            Dword(1),
            Absent,
        )],
    ),
    // ----- Microsoft Edge ---------------------------------------------------
    rec(
        "edge.diagnostic_data",
        Edge,
        "Send no optional diagnostic data from Edge",
        "Limits the usage and crash data Microsoft Edge sends to Microsoft to the required minimum, for every account on this PC.",
        &[edge("DiagnosticData", 0)],
    ),
    rec(
        "edge.personalization_reporting",
        Edge,
        "Don't use browsing history for ads and news",
        "Stops Microsoft Edge from sending your browsing history to Microsoft to personalise ads, news and other services. Applies to the whole PC.",
        &[edge("PersonalizationReportingEnabled", 0)],
    ),
    rec(
        "edge.do_not_track",
        Edge,
        "Send Do Not Track requests",
        "Makes Microsoft Edge ask every website not to track you. Websites may ignore the request. Applies to the whole PC.",
        &[edge("ConfigureDoNotTrack", 1)],
    ),
    rec(
        "edge.spotlight_recommendations",
        Edge,
        "Turn off Edge recommendations and promotions",
        "Stops Microsoft Edge from showing background images, recommendations and promotions from Microsoft, and its own feature suggestions. Applies to the whole PC.",
        &[
            edge("SpotlightExperiencesAndRecommendationsEnabled", 0),
            edge("ShowRecommendationsEnabled", 0),
        ],
    ),
    rec(
        "edge.shopping",
        Edge,
        "Turn off shopping features in Edge",
        "Stops Microsoft Edge from checking the pages you visit for coupons, price comparisons and cashback. Applies to the whole PC.",
        &[edge("EdgeShoppingAssistantEnabled", 0)],
    ),
    rec(
        "edge.alternate_error_pages",
        Edge,
        "Don't send failed addresses to Microsoft",
        "When a page cannot be found, Edge can send the address to Microsoft to suggest similar pages. This turns that off. Applies to the whole PC.",
        &[edge("AlternateErrorPagesEnabled", 0)],
    ),
    rec(
        "edge.feedback",
        Edge,
        "Turn off feedback in Edge",
        "Removes the feedback feature from Microsoft Edge, so it does not ask for or send feedback and screenshots. Applies to the whole PC.",
        &[edge("UserFeedbackAllowed", 0)],
    ),
    rec(
        "edge.new_tab_content",
        Edge,
        "Turn off Microsoft news on the new tab page",
        "Stops the Microsoft Edge new tab page from loading news and other content from Microsoft. Applies to the whole PC.",
        &[edge("NewTabPageContentEnabled", 0)],
    ),
    lim(
        "edge.search_suggestions",
        Edge,
        "Turn off search suggestions in the Edge address bar",
        "Stops Microsoft Edge from sending what you type in the address bar to the search engine as you type. Applies to the whole PC.",
        "The address bar no longer suggests searches while you type; it still suggests sites from your history and favourites.",
        &[edge("SearchSuggestEnabled", 0)],
    ),
    lim(
        "edge.tracking_prevention",
        Edge,
        "Use strict tracking prevention in Edge",
        "Makes Microsoft Edge block most trackers across websites, for every account on this PC.",
        "Some websites, embedded videos or sign-in buttons may not work properly; you can allow such a site in Edge.",
        &[edge("TrackingPrevention", 3)],
    ),
    lim(
        "edge.implicit_signin",
        Edge,
        "Don't sign in to Edge automatically",
        "Stops Microsoft Edge from signing in to your Microsoft account by itself using your Windows account. Applies to the whole PC.",
        "Favourites, passwords and history only sync after you sign in to Edge yourself.",
        &[edge("ImplicitSignInEnabled", 0)],
    ),
    lim(
        "edge.cloud_spellcheck",
        Edge,
        "Use only on-device spell checking in Edge",
        "Stops Microsoft Edge from sending the text you type in web forms to Microsoft's cloud spelling and grammar service. Applies to the whole PC.",
        "Grammar suggestions disappear; Edge falls back to basic spell checking on this PC.",
        &[edge("MicrosoftEditorProofingEnabled", 0)],
    ),
    // ----- Microsoft Office -------------------------------------------------
    rec(
        "office.diagnostic_data",
        Office,
        "Send no diagnostic data from Office",
        "Stops Microsoft 365 / Office apps from sending diagnostic data to Microsoft for your account, and turns off the Office telemetry agent.",
        &[
            cu(
                r"SOFTWARE\Policies\Microsoft\Office\Common\ClientTelemetry",
                "SendTelemetry",
                Dword(3),
                Absent,
            ),
            cu(
                r"SOFTWARE\Policies\Microsoft\Office\16.0\Common\ClientTelemetry",
                "DisableTelemetry",
                Dword(1),
                Absent,
            ),
        ],
    ),
    rec(
        "office.ceip",
        Office,
        "Leave the Office improvement program",
        "Stops Office apps from collecting usage statistics and reliability data for Microsoft's Customer Experience Improvement Program.",
        &[
            cu(OFFICE_COMMON, "QMEnable", Dword(0), Absent),
            cu(OFFICE_COMMON, "UpdateReliabilityData", Dword(0), Absent),
        ],
    ),
    rec(
        "office.feedback",
        Office,
        "Turn off feedback and surveys in Office",
        "Removes the Send Feedback feature and in-app surveys from Office apps, so they do not send comments or screenshots.",
        &[
            cu(OFFICE_FEEDBACK, "Enabled", Dword(0), Absent),
            cu(OFFICE_FEEDBACK, "IncludeScreenshot", Dword(0), Absent),
            cu(OFFICE_FEEDBACK, "SurveyEnabled", Dword(0), Absent),
        ],
    ),
    rec(
        "office.linkedin",
        Office,
        "Turn off LinkedIn features in Office",
        "Stops Office apps from showing LinkedIn information about people and from connecting to LinkedIn.",
        &[cu(OFFICE_COMMON, "LinkedIn", Dword(0), Absent)],
    ),
    rec(
        "office.telemetry_logging",
        Office,
        "Turn off Office telemetry logging and upload",
        "Stops Office from logging which documents and add-ins you use, and from uploading that log.",
        &[
            cu(OFFICE_OSM, "EnableLogging", Dword(0), Absent),
            cu(OFFICE_OSM, "EnableUpload", Dword(0), Absent),
        ],
    ),
    rec(
        "office.optional_connected",
        Office,
        "Turn off optional connected experiences in Office",
        "Turns off extra online features in Office that Microsoft considers optional, such as LinkedIn resume help and online 3D models.",
        &[cu(
            OFFICE_PRIVACY,
            "ControllerConnectedServicesEnabled",
            Dword(2),
            Absent,
        )],
    ),
    lim(
        "office.content_analysis",
        Office,
        "Don't let Office analyse your content online",
        "Stops Office from sending your document content to Microsoft for features such as Designer, Editor and translation.",
        "Designer ideas, online grammar checks, translation and dictation stop working in Office.",
        &[cu(OFFICE_PRIVACY, "UserContentDisabled", Dword(2), Absent)],
    ),
    lim(
        "office.online_content",
        Office,
        "Don't download online content in Office",
        "Stops Office from downloading online content such as templates, icons, stock images and 3D models.",
        "Online templates, icons, stock images and Office's online picture search are not available.",
        &[cu(OFFICE_PRIVACY, "DownloadContentDisabled", Dword(2), Absent)],
    ),
    notrec(
        "office.all_connected",
        Office,
        "Turn off all connected experiences in Office",
        "Turns off every Office feature that uses the internet to work for your account.",
        "Co-authoring, saving to and opening from OneDrive inside Office, sharing, online templates and many other features stop working.",
        &[cu(OFFICE_PRIVACY, "DisconnectedState", Dword(2), Absent)],
    ),
    // ----- Updates & sharing ------------------------------------------------
    rec(
        "sharing.delivery_optimization",
        Sharing,
        "Don't share updates with other PCs",
        "Windows can upload parts of updates to other PCs, including PCs on the internet, and download from them. This makes the PC download updates only from Microsoft. Updates themselves keep working. Applies to the whole PC.",
        &[lm(
            r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization",
            "DODownloadMode",
            Dword(0),
            Absent,
        )],
    ),
    rec(
        "sharing.wifi_sense",
        Sharing,
        "Don't connect to suggested open hotspots",
        "Stops Windows from automatically connecting to open Wi-Fi hotspots suggested by Microsoft or the PC maker. Applies to the whole PC.",
        &[lm(
            r"SOFTWARE\Microsoft\WcmSvc\wifinetworkmanager\config",
            "AutoConnectAllowedOEM",
            Dword(0),
            Absent,
        )],
    ),
    rec(
        "sharing.hotspot_reporting",
        Sharing,
        "Don't report Wi-Fi hotspots to Microsoft",
        "Stops Windows from sending information about the Wi-Fi hotspots you connect to, and from connecting to shared hotspots. Applies to the whole PC.",
        &[
            lm(
                r"SOFTWARE\Microsoft\PolicyManager\default\WiFi\AllowWiFiHotSpotReporting",
                "value",
                Dword(0),
                Dword(1),
            ),
            lm(
                r"SOFTWARE\Microsoft\PolicyManager\default\WiFi\AllowAutoConnectToWiFiSenseHotspots",
                "value",
                Dword(0),
                Dword(1),
            ),
        ],
    ),
    lim(
        "sharing.find_my_device",
        Sharing,
        "Turn off Find My Device",
        "Find My Device regularly sends this PC's location to your Microsoft account so you can find it if it is lost. This turns it off for the whole PC.",
        "You can no longer locate, lock or erase this PC from your Microsoft account if it is lost or stolen.",
        &[lm(
            r"SOFTWARE\Policies\Microsoft\FindMyDevice",
            "AllowFindMyDevice",
            Dword(0),
            Absent,
        )],
    ),
    lim(
        "sharing.settings_sync",
        Sharing,
        "Don't sync your settings to your Microsoft account",
        "Stops Windows from uploading your theme, passwords, language preferences, accessibility and other settings to your Microsoft account.",
        "Your settings no longer carry over to your other PCs or to a new PC.",
        &[
            cu(sync_group!("Personalization"), "Enabled", Dword(0), Absent),
            cu(sync_group!("Credentials"), "Enabled", Dword(0), Absent),
            cu(sync_group!("Language"), "Enabled", Dword(0), Absent),
            cu(sync_group!("Accessibility"), "Enabled", Dword(0), Absent),
            cu(sync_group!("Windows"), "Enabled", Dword(0), Absent),
            cu(sync_group!("BrowserSettings"), "Enabled", Dword(0), Absent),
        ],
    ),
    lim(
        "sharing.nearby_sharing",
        Sharing,
        "Turn off nearby sharing and shared experiences",
        "Stops your account from sharing files and links with nearby devices and from continuing tasks on your other devices.",
        "Nearby sharing and \"continue on PC\" stop working for your account.",
        &[
            cu(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\CDP",
                "RomeSdkChannelUserAuthzPolicy",
                Dword(0),
                Absent,
            ),
            cu(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\CDP",
                "NearShareChannelUserAuthzPolicy",
                Dword(0),
                Absent,
            ),
        ],
    ),
    lim(
        "sharing.cdp_policy",
        Sharing,
        "Turn off cross-device experiences for everyone",
        "A machine-wide policy that turns off the platform Windows uses to talk to your other devices, for every account.",
        "Nearby sharing, Phone Link and continuing tasks across devices stop working for everyone on this PC.",
        &[lm(SYSTEM_POLICY, "EnableCdp", Dword(0), Absent)],
    ),
    // ----- Widgets & news ---------------------------------------------------
    since(
        WIN11,
        rec(
            "widgets.taskbar_button",
            Widgets,
            "Hide the Widgets button on the taskbar",
            "Removes the Widgets button, with its weather and news, from the taskbar for your account. Some recent Windows versions protect this value; then use the Widgets policy instead.",
            &[cu(ADVANCED, "TaskbarDa", Dword(0), Absent)],
        ),
    ),
    since(
        WIN11,
        rec(
            "widgets.lock_screen",
            Widgets,
            "Turn off widgets on the lock screen",
            "Stops the lock screen from showing weather, stocks, news and other MSN content. Applies to the whole PC.",
            &[lm(DSH, "DisableWidgetsOnLockScreen", Dword(1), Absent)],
        ),
    ),
    since(
        WIN11,
        lim(
            "widgets.board",
            Widgets,
            "Turn off Widgets",
            "Turns off the Widgets board, which loads news and content from MSN, for every account on this PC.",
            "The Widgets board and its weather, news and calendar cards are no longer available.",
            &[lm(DSH, "AllowNewsAndInterests", Dword(0), Absent)],
        ),
    ),
    rec(
        "widgets.news_and_interests",
        Widgets,
        "Hide news and interests on the taskbar (Windows 10)",
        "Hides the Windows 10 weather and news button on the taskbar for your account.",
        &[cu(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Feeds",
            "ShellFeedsTaskbarViewMode",
            Dword(2),
            Absent,
        )],
    ),
    rec(
        "widgets.feeds_policy",
        Widgets,
        "Turn off news and interests for everyone (Windows 10)",
        "A machine-wide policy that turns off the Windows 10 news and interests feed on the taskbar for every account.",
        &[lm(
            r"SOFTWARE\Policies\Microsoft\Windows\Windows Feeds",
            "EnableFeeds",
            Dword(0),
            Absent,
        )],
    ),
    // ----- Gaming -----------------------------------------------------------
    rec(
        "gaming.background_recording",
        Gaming,
        "Don't record games in the background",
        "Stops Windows from constantly recording the last minutes of your games in the background.",
        &[cu(GAME_DVR, "HistoricalCaptureEnabled", Dword(0), Absent)],
    ),
    rec(
        "gaming.record_microphone",
        Gaming,
        "Don't record the microphone in game clips",
        "Stops game recordings from including sound from your microphone.",
        &[cu(GAME_DVR, "AudioCaptureEnabled", Dword(0), Absent)],
    ),
    lim(
        "gaming.captures",
        Gaming,
        "Turn off game captures",
        "Turns off game recording and screenshots through the Xbox Game Bar for your account.",
        "Game Bar recording, screenshots and the Windows+Alt+R shortcut stop working.",
        &[
            cu(r"System\GameConfigStore", "GameDVR_Enabled", Dword(0), Dword(1)),
            cu(GAME_DVR, "AppCaptureEnabled", Dword(0), Absent),
        ],
    ),
    lim(
        "gaming.game_dvr_policy",
        Gaming,
        "Turn off game recording for everyone",
        "A machine-wide policy that turns off game recording and broadcasting for every account on this PC.",
        "Nobody on this PC can record or broadcast games with the Xbox Game Bar.",
        &[lm(
            r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
            "AllowGameDVR",
            Dword(0),
            Absent,
        )],
    ),
    // ----- Background services ----------------------------------------------
    rec(
        "services.diagtrack",
        Services,
        "Disable the telemetry service",
        "The Connected User Experiences and Telemetry service (DiagTrack) collects and sends Windows diagnostic data. This disables it, so it no longer starts. Only Windows Insider builds and some diagnostic tools need it.",
        &[service(
            "DiagTrack",
            StartType::Disabled,
            StartType::Automatic,
        )],
    ),
    rec(
        "services.ceip_tasks",
        Services,
        "Disable the improvement program tasks",
        "Turns off the scheduled tasks that collect and send Customer Experience Improvement Program data about the PC and its USB devices.",
        &[
            task(r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator"),
            task(r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip"),
        ],
    ),
    rec(
        "services.autochk_proxy",
        Services,
        "Disable the disk check data task",
        "Turns off a scheduled task that collects and uploads usage data about disk checks.",
        &[task(r"\Microsoft\Windows\Autochk\Proxy")],
    ),
    rec(
        "services.disk_diagnostic",
        Services,
        "Disable the disk diagnostic data task",
        "Turns off a scheduled task that collects information about your disks and sends it to Microsoft. Disk health warnings from the drive itself still work.",
        &[task(
            r"\Microsoft\Windows\DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector",
        )],
    ),
    rec(
        "services.feedback_tasks",
        Services,
        "Disable the feedback tasks",
        "Turns off the scheduled tasks that download feedback surveys and their settings.",
        &[
            task(r"\Microsoft\Windows\Feedback\Siuf\DmClient"),
            task(r"\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload"),
        ],
    ),
    rec(
        "services.office_telemetry_tasks",
        Services,
        "Disable the Office telemetry tasks",
        "Turns off the scheduled tasks that start the Office telemetry agent at sign-in and periodically.",
        &[
            task(r"\Microsoft\Office\OfficeTelemetryAgentLogOn"),
            task(r"\Microsoft\Office\OfficeTelemetryAgentFallBack"),
            task(r"\Microsoft\Office\OfficeTelemetryAgentLogOn2016"),
            task(r"\Microsoft\Office\OfficeTelemetryAgentFallBack2016"),
        ],
    ),
    lim(
        "services.compat_appraiser",
        Services,
        "Disable the compatibility data tasks",
        "Turns off the scheduled tasks that scan your installed programs and send compatibility data to Microsoft.",
        "Windows may take longer to check whether a new feature update suits this PC; security updates are not affected.",
        &[
            task(r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser"),
            task(r"\Microsoft\Windows\Application Experience\ProgramDataUpdater"),
            task(r"\Microsoft\Windows\Application Experience\MareBackup"),
        ],
    ),
    lim(
        "services.error_reporting",
        Services,
        "Disable the error reporting service and its task",
        "Disables the Windows Error Reporting service and the task that sends queued crash reports.",
        "Crash reports are neither saved nor sent, so the Reliability Monitor and support staff have less to go on.",
        &[
            service("WerSvc", StartType::Disabled, StartType::Manual),
            task(r"\Microsoft\Windows\Windows Error Reporting\QueueReporting"),
        ],
    ),
    lim(
        "services.dmwappushservice",
        Services,
        "Disable the device management push service",
        "Disables the service that routes push messages for device management, which also carries some diagnostic data.",
        "PCs managed by work or school (Intune and other device management) may stop receiving policy updates promptly.",
        &[service(
            "dmwappushservice",
            StartType::Disabled,
            StartType::Manual,
        )],
    ),
    lim(
        "services.diagnostics_hub",
        Services,
        "Disable the diagnostics hub collector",
        "Disables the service that collects real-time diagnostic events for developer tools and some diagnostics.",
        "Profiling in Visual Studio and some troubleshooters no longer work.",
        &[service(
            "diagnosticshub.standardcollector.service",
            StartType::Disabled,
            StartType::Manual,
        )],
    ),
    since(
        WIN11_24H2,
        lim(
            "services.ai_fabric",
            Services,
            "Disable the AI fabric service",
            "Disables the service that runs Windows' on-device AI features in the background.",
            "Recall, Click to Do and other on-device AI features stop working.",
            &[service(
                "WSAIFabricSvc",
                StartType::Disabled,
                StartType::Automatic,
            )],
        ),
    ),
];

/// Every setting PrivacyForge knows.
pub fn catalog() -> &'static [Tweak] {
    CATALOG
}

/// A setting by id.
pub fn find(id: &str) -> Option<&'static Tweak> {
    CATALOG.iter().find(|t| t.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{install_catalog_defaults, MemorySystem};
    use crate::engine::{self, Side, State};
    use std::collections::{BTreeMap, HashSet};

    /// A fresh PC on a build new enough for every setting.
    fn fresh_pc() -> MemorySystem {
        let mut sys = MemorySystem::new();
        sys.build = 26200;
        install_catalog_defaults(&mut sys, CATALOG);
        for t in CATALOG {
            for op in t.ops {
                if let Op::Reg {
                    hive,
                    path,
                    name,
                    default,
                    ..
                } = *op
                {
                    if let Some(v) = default.to_value() {
                        crate::backend::System::reg_set(&mut sys, hive, path, name, &v).unwrap();
                    }
                }
            }
        }
        sys
    }

    fn move_all(sys: &mut MemorySystem, side: Side) {
        for t in CATALOG {
            let changes = engine::plan_tweak(sys, t, side).unwrap();
            for o in engine::execute(sys, &changes) {
                assert!(o.error.is_none(), "{}: {:?}", t.id, o.error);
            }
        }
    }

    #[test]
    fn catalog_size_is_reasonable() {
        assert!((90..=140).contains(&CATALOG.len()), "{}", CATALOG.len());
    }

    #[test]
    fn ids_are_unique_and_well_formed() {
        let mut seen = HashSet::new();
        for t in CATALOG {
            assert!(seen.insert(t.id), "duplicate id {}", t.id);
            let (prefix, rest) = t.id.split_once('.').expect("id has a dot");
            assert_eq!(prefix, t.category.key(), "{} is in the wrong group", t.id);
            assert!(!rest.is_empty() && !rest.contains('.'), "{}", t.id);
            assert!(
                rest.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "{}",
                t.id
            );
            assert!(std::ptr::eq(find(t.id).unwrap(), t));
        }
        assert!(find("no.such_setting").is_none());
        assert_eq!(catalog().len(), CATALOG.len());
    }

    #[test]
    fn every_category_has_settings() {
        for c in Category::ALL {
            let n = CATALOG.iter().filter(|t| t.category == c).count();
            assert!(n >= 2, "{c:?} has only {n} settings");
        }
    }

    #[test]
    fn texts_are_complete() {
        for t in CATALOG {
            assert!(!t.title.is_empty() && !t.title.ends_with('.'), "{}", t.id);
            assert!(!t.explain.trim().is_empty(), "{}", t.id);
            assert!(t.explain.ends_with('.'), "{} explain", t.id);
            assert!(!t.ops.is_empty(), "{} has no ops", t.id);
            match t.level {
                Level::Recommended => assert!(t.caveat.is_empty(), "{} has a caveat", t.id),
                _ => {
                    assert!(!t.caveat.trim().is_empty(), "{} needs a caveat", t.id);
                    assert!(t.caveat.ends_with('.'), "{} caveat", t.id);
                }
            }
        }
    }

    #[test]
    fn paths_are_well_formed() {
        for t in CATALOG {
            for op in t.ops {
                match *op {
                    Op::Reg { path, name, .. } => {
                        assert!(!path.starts_with('\\'), "{}: {path}", t.id);
                        assert!(!path.ends_with('\\'), "{}: {path}", t.id);
                        assert!(!path.to_uppercase().starts_with("HKEY"), "{}: {path}", t.id);
                        assert!(!path.to_uppercase().starts_with("HKLM"), "{}: {path}", t.id);
                        assert!(!path.to_uppercase().starts_with("HKCU"), "{}: {path}", t.id);
                        assert!(!path.contains('/') && !path.contains("\\\\"), "{}", t.id);
                        assert!(!name.is_empty(), "{}", t.id);
                    }
                    Op::Task { path, .. } => {
                        assert!(path.starts_with('\\'), "{}: {path}", t.id);
                        assert!(!path.ends_with('\\'), "{}: {path}", t.id);
                    }
                    Op::Service { name, .. } => {
                        assert!(!name.is_empty() && !name.contains('\\'), "{}", t.id)
                    }
                }
            }
        }
    }

    #[test]
    fn private_differs_from_default() {
        for t in CATALOG {
            for op in t.ops {
                assert!(!op.is_private(&op.default_snap()), "{}: {op:?}", t.id);
                assert!(op.is_private(&op.private_snap()), "{}: {op:?}", t.id);
            }
        }
    }

    #[test]
    fn no_conflicting_targets() {
        let mut seen: BTreeMap<crate::model::Target, (&str, crate::model::Snap)> = BTreeMap::new();
        for t in CATALOG {
            for op in t.ops {
                // Registry paths and names are case-insensitive.
                let key = match op.target() {
                    crate::model::Target::Reg { hive, path, name } => crate::model::Target::Reg {
                        hive,
                        path: path.to_lowercase(),
                        name: name.to_lowercase(),
                    },
                    crate::model::Target::Service { name } => crate::model::Target::Service {
                        name: name.to_lowercase(),
                    },
                    crate::model::Target::Task { path } => crate::model::Target::Task {
                        path: path.to_lowercase(),
                    },
                    other => other,
                };
                let private = op.private_snap();
                if let Some((other, p)) = seen.get(&key) {
                    assert!(
                        engine::same(p, &private),
                        "{} and {other} set {key:?} to different values",
                        t.id
                    );
                } else {
                    seen.insert(key, (t.id, private));
                }
            }
        }
    }

    #[test]
    fn fresh_pc_is_not_private() {
        let sys = fresh_pc();
        for t in CATALOG {
            assert_eq!(engine::status(&sys, t).state, State::NotPrivate, "{}", t.id);
        }
    }

    #[test]
    fn private_then_default_round_trip() {
        let mut sys = fresh_pc();
        move_all(&mut sys, Side::Private);
        for t in CATALOG {
            assert_eq!(engine::status(&sys, t).state, State::Private, "{}", t.id);
            assert!(engine::plan_tweak(&sys, t, Side::Private)
                .unwrap()
                .is_empty());
        }
        move_all(&mut sys, Side::Default);
        for t in CATALOG {
            assert_eq!(engine::status(&sys, t).state, State::NotPrivate, "{}", t.id);
        }
        // Restoring defaults gives back exactly the fresh install.
        let fresh = fresh_pc();
        assert_eq!(sys.reg, fresh.reg);
        assert_eq!(sys.services, fresh.services);
        assert_eq!(sys.tasks, fresh.tasks);
    }

    #[test]
    fn private_from_empty_registry() {
        // Values a fresh install lacks are treated the same way: an empty
        // registry is not private, and applying makes every setting private.
        let mut sys = MemorySystem::new();
        sys.build = 26200;
        install_catalog_defaults(&mut sys, CATALOG);
        move_all(&mut sys, Side::Private);
        for t in CATALOG {
            assert_eq!(engine::status(&sys, t).state, State::Private, "{}", t.id);
        }
    }

    #[test]
    fn newer_settings_do_not_apply_to_older_windows() {
        let mut sys = fresh_pc();
        sys.build = 19045;
        for t in CATALOG {
            let st = engine::status(&sys, t).state;
            if t.min_build > 19045 {
                assert_eq!(st, State::NotApplicable, "{}", t.id);
                assert!(engine::plan_tweak(&sys, t, Side::Private)
                    .unwrap()
                    .is_empty());
            } else {
                assert_eq!(st, State::NotPrivate, "{}", t.id);
            }
        }
        for id in [
            "ai.recall_snapshots",
            "ai.click_to_do",
            "services.ai_fabric",
        ] {
            assert_eq!(find(id).unwrap().min_build, WIN11_24H2, "{id}");
        }
    }

    #[test]
    fn missing_services_and_tasks_are_ignored() {
        // A PC without any of the services or tasks: those settings are
        // not applicable and planning them changes nothing.
        let mut sys = MemorySystem::new();
        sys.build = 26200;
        for t in CATALOG.iter().filter(|t| {
            t.ops
                .iter()
                .all(|o| matches!(o, Op::Service { .. } | Op::Task { .. }))
        }) {
            assert_eq!(
                engine::status(&sys, t).state,
                State::NotApplicable,
                "{}",
                t.id
            );
            assert!(engine::plan_tweak(&sys, t, Side::Private)
                .unwrap()
                .is_empty());
        }
        // "Apply recommended" still works on such a PC.
        let plan = engine::plan_recommended(&sys, CATALOG).unwrap();
        assert!(!plan.is_empty());
        for o in engine::execute(&mut sys, &plan) {
            assert!(o.error.is_none(), "{:?}", o.error);
        }
    }

    #[test]
    fn level_distribution() {
        let count = |l: Level| CATALOG.iter().filter(|t| t.level == l).count();
        let (r, l, n) = (
            count(Level::Recommended),
            count(Level::Limited),
            count(Level::NotRecommended),
        );
        assert!(r >= 40, "{r} recommended");
        assert!(l >= 30, "{l} limited");
        assert!(n >= 2, "{n} not recommended");
        assert!(n < r && n < l);
    }

    #[test]
    fn camera_microphone_and_location_are_not_recommended() {
        for t in CATALOG {
            for op in t.ops {
                if let Op::Reg { path, .. } = *op {
                    let p = path.to_lowercase();
                    if p.ends_with(r"consentstore\webcam")
                        || p.ends_with(r"consentstore\microphone")
                    {
                        assert_eq!(t.level, Level::NotRecommended, "{}", t.id);
                    }
                    if p.ends_with(r"consentstore\location") {
                        assert_ne!(t.level, Level::Recommended, "{}", t.id);
                    }
                }
            }
        }
        assert_eq!(
            find("permissions.camera").unwrap().level,
            Level::NotRecommended
        );
        assert_eq!(
            find("permissions.microphone").unwrap().level,
            Level::NotRecommended
        );
    }

    #[test]
    fn admin_matches_hive() {
        for t in CATALOG {
            let machine = t.ops.iter().any(|o| match o {
                Op::Reg { hive, .. } => *hive == Hive::LocalMachine,
                _ => true,
            });
            assert_eq!(t.needs_admin(), machine, "{}", t.id);
        }
        assert!(!find("ads.advertising_id").unwrap().needs_admin());
        assert!(find("ads.advertising_id_policy").unwrap().needs_admin());
        assert!(find("services.diagtrack").unwrap().needs_admin());
    }

    #[test]
    fn never_touches_security_features() {
        let banned = [
            "defender",
            "smartscreen",
            "firewall",
            "windowsupdate",
            "wuauserv",
            "enablelua",
            "consentpromptbehavior",
            "mpssvc",
            "windefend",
            "securityhealth",
            "bits",
        ];
        for t in CATALOG {
            for op in t.ops {
                let text = match *op {
                    Op::Reg { path, name, .. } => format!("{path}\\{name}"),
                    Op::Service { name, .. } => name.to_string(),
                    Op::Task { path, .. } => path.to_string(),
                }
                .to_lowercase()
                .replace(' ', "");
                for b in banned {
                    let hit = if b == "bits" {
                        text == "bits"
                    } else {
                        text.contains(b)
                    };
                    assert!(!hit, "{} touches {text}", t.id);
                }
            }
        }
    }
}
