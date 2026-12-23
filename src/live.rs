//! The real PC: registry, services, scheduled tasks, app packages.
//!
//! * Registry: through `winreg`, always in the 64-bit view
//!   (`KEY_WOW64_64KEY`). `REG_DWORD` is read as [`RegValue::Dword`], `REG_SZ`
//!   as [`RegValue::String`]; every other type keeps its type and bytes
//!   ([`RegValue::Raw`]), so an undo writes back exactly what was there.
//! * Services: the `Start` value under
//!   `HKLM\SYSTEM\CurrentControlSet\Services\<name>`. Changing it does not
//!   stop or start a running service; the new start type takes effect the
//!   next time Windows starts.
//! * Scheduled tasks: the COM Task Scheduler API.
//! * Apps: `Get-AppxPackage` / `Remove-AppxPackage` / `Add-AppxPackage`
//!   through a hidden `powershell.exe`. Scripts are passed with
//!   `-EncodedCommand` (UTF-16LE, base64) so nothing is lost to command-line
//!   quoting, and only validated package names are ever put into a script.
use crate::apps;
use crate::backend::{MemorySystem, Res, System};
use crate::model::{Hive, InstalledApp, RegValue, StartType};
use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use winreg::enums::{
    RegType, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE,
    KEY_WOW64_64KEY, KEY_WRITE,
};
use winreg::RegKey;

/// Reads and changes the real PC.
#[derive(Clone, Copy, Debug, Default)]
pub struct LiveSystem;

impl LiveSystem {
    pub fn new() -> Self {
        LiveSystem
    }
}

// ---------------------------------------------------------------- registry

fn predef(hive: Hive) -> RegKey {
    match hive {
        Hive::CurrentUser => RegKey::predef(HKEY_CURRENT_USER),
        Hive::LocalMachine => RegKey::predef(HKEY_LOCAL_MACHINE),
    }
}

/// A plain-English message for a registry error.
fn reg_err(e: &io::Error, what: &str) -> String {
    if e.kind() == io::ErrorKind::PermissionDenied {
        format!("{what}: needs administrator rights (Windows denied access)")
    } else {
        format!("{what}: {e}")
    }
}

fn describe(root: &str, path: &str, name: &str) -> String {
    let name = if name.is_empty() { "(Default)" } else { name };
    format!("{root}\\{path} \u{203a} {name}")
}

/// The `winreg` name of a registry type number.
fn reg_type(kind: u32) -> Option<RegType> {
    Some(match kind {
        0 => RegType::REG_NONE,
        1 => RegType::REG_SZ,
        2 => RegType::REG_EXPAND_SZ,
        3 => RegType::REG_BINARY,
        4 => RegType::REG_DWORD,
        5 => RegType::REG_DWORD_BIG_ENDIAN,
        6 => RegType::REG_LINK,
        7 => RegType::REG_MULTI_SZ,
        8 => RegType::REG_RESOURCE_LIST,
        9 => RegType::REG_FULL_RESOURCE_DESCRIPTOR,
        10 => RegType::REG_RESOURCE_REQUIREMENTS_LIST,
        11 => RegType::REG_QWORD,
        _ => return None,
    })
}

fn raw_get(root: &RegKey, root_name: &str, path: &str, name: &str) -> Res<Option<RegValue>> {
    let what = || describe(root_name, path, name);
    let key = match root.open_subkey_with_flags(path, KEY_QUERY_VALUE | KEY_WOW64_64KEY) {
        Ok(k) => k,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(reg_err(&e, &what())),
    };
    match key.get_raw_value(name) {
        Ok(raw) => Ok(Some(RegValue::from_bytes(raw.vtype as u32, &raw.bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(reg_err(&e, &what())),
    }
}

fn raw_set(root: &RegKey, root_name: &str, path: &str, name: &str, value: &RegValue) -> Res<()> {
    let what = || describe(root_name, path, name);
    if let RegValue::String(s) = value {
        // Up to version 1.0.1 the journal kept only this description of
        // values that are neither numbers nor text.
        if s.starts_with("(REG_") && s.ends_with(" bytes)") {
            return Err(format!(
                "{}: an older version of PrivacyForge did not record what was there exactly, so it cannot be put back",
                what()
            ));
        }
    }
    let (key, _) = root
        .create_subkey_with_flags(path, KEY_WRITE | KEY_WOW64_64KEY)
        .map_err(|e| reg_err(&e, &what()))?;
    let r = match value {
        RegValue::Dword(v) => key.set_value(name, v),
        RegValue::String(s) => key.set_value(name, s),
        RegValue::Raw { .. } => {
            let (kind, bytes) = value
                .to_bytes()
                .ok_or_else(|| format!("{}: the recorded value is damaged", what()))?;
            let vtype =
                reg_type(kind).ok_or_else(|| format!("{}: unknown value type {kind}", what()))?;
            key.set_raw_value(name, &winreg::RegValue { bytes, vtype })
        }
    };
    r.map_err(|e| reg_err(&e, &what()))
}

fn raw_delete(root: &RegKey, root_name: &str, path: &str, name: &str) -> Res<()> {
    let what = || describe(root_name, path, name);
    let key = match root.open_subkey_with_flags(path, KEY_SET_VALUE | KEY_WOW64_64KEY) {
        Ok(k) => k,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(reg_err(&e, &what())),
    };
    match key.delete_value(name) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(reg_err(&e, &what())),
    }
}

// ---------------------------------------------------------------- services

const SERVICES: &str = r"SYSTEM\CurrentControlSet\Services";

fn check_service_name(name: &str) -> Res<()> {
    if name.is_empty() || name.contains(['\\', '/']) {
        Err(format!("\"{name}\" is not a valid service name"))
    } else {
        Ok(())
    }
}

fn service_start(name: &str) -> Res<Option<StartType>> {
    check_service_name(name)?;
    let path = format!(r"{SERVICES}\{name}");
    match raw_get(&predef(Hive::LocalMachine), "HKLM", &path, "Start")? {
        None => Ok(None),
        Some(RegValue::Dword(v)) => StartType::from_registry_value(v)
            .map(Some)
            .ok_or_else(|| format!("the service {name} has an unknown start type ({v})")),
        Some(other) => Err(format!(
            "the service {name} has an unexpected start value {other}"
        )),
    }
}

fn set_service_start(name: &str, start: StartType) -> Res<()> {
    check_service_name(name)?;
    let path = format!(r"{SERVICES}\{name}");
    let hklm = predef(Hive::LocalMachine);
    // Open (never create) the service key: a service that is not installed
    // cannot be configured.
    let key = match hklm.open_subkey_with_flags(&path, KEY_SET_VALUE | KEY_WOW64_64KEY) {
        Ok(k) => k,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(format!("the service {name} is not installed"))
        }
        Err(e) => return Err(reg_err(&e, &format!("Service {name}"))),
    };
    key.set_value("Start", &start.registry_value())
        .map_err(|e| reg_err(&e, &format!("Service {name}")))
}

// ---------------------------------------------------------------- tasks

mod tasks {
    use crate::backend::Res;
    use windows::core::{BSTR, HRESULT, VARIANT};
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, VARIANT_FALSE, VARIANT_TRUE};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::TaskScheduler::{IRegisteredTask, ITaskService, TaskScheduler};

    /// Initializes COM for this call and undoes it on drop (only when this
    /// call actually initialized it).
    struct Com {
        uninit: bool,
    }

    impl Com {
        fn init() -> Res<Com> {
            // SAFETY: plain COM initialization for the current thread; the
            // reserved pointer must be None.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr == RPC_E_CHANGED_MODE {
                // The thread already uses a single-threaded apartment: fine,
                // the Task Scheduler works there too. Nothing to undo.
                Ok(Com { uninit: false })
            } else if hr.is_ok() {
                Ok(Com { uninit: true })
            } else {
                Err(format!("could not start COM: {}", hr.message()))
            }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.uninit {
                // SAFETY: balances the successful CoInitializeEx above, on
                // the same thread; all COM objects of the call are dropped
                // before this guard (it is created first).
                unsafe { CoUninitialize() };
            }
        }
    }

    const NOT_FOUND: [HRESULT; 2] = [
        HRESULT(0x8007_0002_u32 as i32), // ERROR_FILE_NOT_FOUND
        HRESULT(0x8007_0003_u32 as i32), // ERROR_PATH_NOT_FOUND
    ];
    const ACCESS_DENIED: HRESULT = HRESULT(0x8007_0005_u32 as i32);

    fn err(e: &windows::core::Error, path: &str) -> String {
        if e.code() == ACCESS_DENIED {
            format!("Scheduled task {path}: needs administrator rights (Windows denied access)")
        } else {
            format!("Scheduled task {path}: {}", e.message().trim())
        }
    }

    /// Splits `\Folder\Sub\Name` into (`\Folder\Sub`, `Name`).
    pub(super) fn split(path: &str) -> Res<(String, String)> {
        let p = path.trim();
        let Some((parent, name)) = p.rsplit_once('\\') else {
            return Err(format!(
                "\"{path}\" is not a task path (it must start with \\)"
            ));
        };
        if !p.starts_with('\\') || name.is_empty() {
            return Err(format!("\"{path}\" is not a task path"));
        }
        let parent = if parent.is_empty() { "\\" } else { parent };
        Ok((parent.to_string(), name.to_string()))
    }

    /// Runs `f` on the task, or returns `Ok(None)` when it does not exist.
    fn with_task<T>(
        path: &str,
        f: impl FnOnce(&IRegisteredTask) -> windows::core::Result<T>,
    ) -> Res<Option<T>> {
        let (parent, name) = split(path)?;
        let _com = Com::init()?;
        // SAFETY: COM is initialized on this thread (guard above, dropped
        // last); every interface pointer is owned by a windows-rs smart
        // pointer and released on drop; BSTR/VARIANT arguments live across
        // the calls that borrow them.
        unsafe {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| err(&e, path))?;
            let empty = VARIANT::default();
            service
                .Connect(&empty, &empty, &empty, &empty)
                .map_err(|e| err(&e, path))?;
            let folder = match service.GetFolder(&BSTR::from(parent.as_str())) {
                Ok(f) => f,
                Err(e) if NOT_FOUND.contains(&e.code()) => return Ok(None),
                Err(e) => return Err(err(&e, path)),
            };
            let task = match folder.GetTask(&BSTR::from(name.as_str())) {
                Ok(t) => t,
                Err(e) if NOT_FOUND.contains(&e.code()) => return Ok(None),
                Err(e) => return Err(err(&e, path)),
            };
            f(&task).map(Some).map_err(|e| err(&e, path))
        }
    }

    pub(super) fn enabled(path: &str) -> Res<Option<bool>> {
        // SAFETY: `t` is a live IRegisteredTask inside with_task.
        with_task(path, |t| unsafe { t.Enabled() }.map(|v| v.as_bool()))
    }

    pub(super) fn set_enabled(path: &str, enabled: bool) -> Res<()> {
        let v = if enabled { VARIANT_TRUE } else { VARIANT_FALSE };
        // SAFETY: `t` is a live IRegisteredTask inside with_task.
        match with_task(path, |t| unsafe { t.SetEnabled(v) })? {
            Some(()) => Ok(()),
            None => Err(format!("the task {path} does not exist")),
        }
    }
}

// ---------------------------------------------------------------- PowerShell

/// Standard base64 (for `-EncodedCommand`).
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// The output of a PowerShell run.
struct PsOutput {
    code: i32,
    stdout: String,
    stderr: String,
}

/// Collapses whitespace and cuts to a readable length.
fn tidy(text: &str) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 400 {
        let cut: String = one.chars().take(400).collect();
        format!("{cut}...")
    } else {
        one
    }
}

/// Runs a script in a hidden `powershell.exe` and waits for it. The output
/// is UTF-8 and progress bars are off (they would otherwise appear as CLIXML
/// on stderr).
fn powershell(script: &str) -> Res<PsOutput> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let full = format!(
        "$ProgressPreference='SilentlyContinue'\n\
         [Console]::OutputEncoding=[Text.Encoding]::UTF8\n{script}"
    );
    let utf16: Vec<u8> = full.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let out = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &base64(&utf16),
        ])
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("could not run PowerShell: {e}"))?;
    Ok(PsOutput {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Wraps a script so that any error stops it, prints only the message on
/// stderr and exits with code 1.
fn strict(body: &str) -> String {
    format!(
        "$ErrorActionPreference='Stop'\n\
         try {{\n{body}\n}} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}\n\
         exit 0"
    )
}

/// Package names only ever contain these characters; anything else is
/// refused before it gets near a script.
pub fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn list_apps() -> Res<Vec<InstalledApp>> {
    let out = powershell(apps::LIST_SCRIPT)?;
    if out.code != 0 && out.stdout.trim().is_empty() {
        return Err(format!(
            "could not list the installed apps: {}",
            tidy(&out.stderr)
        ));
    }
    apps::parse_appx_json(&out.stdout)
}

fn remove_app(name: &str) -> Res<()> {
    if !valid_package_name(name) {
        return Err(format!("\"{name}\" is not a valid package name"));
    }
    let list = list_apps()?;
    let Some(app) = list.iter().find(|a| a.name.eq_ignore_ascii_case(name)) else {
        return Err(format!("{name} is not installed"));
    };
    if apps::is_protected(app) {
        return Err(format!(
            "{name} is part of Windows and is not removed by PrivacyForge"
        ));
    }
    let out = powershell(&strict(&format!(
        "Get-AppxPackage -Name '{name}' | Remove-AppxPackage"
    )))?;
    if out.code != 0 {
        return Err(format!("could not remove {name}: {}", tidy(&out.stderr)));
    }
    Ok(())
}

const NO_COPY: i32 = 3;
const NO_COPY_DENIED: i32 = 4;

fn reinstall_app(name: &str) -> Res<()> {
    if !valid_package_name(name) {
        return Err(format!("\"{name}\" is not a valid package name"));
    }
    // Looks for a copy Windows keeps (installed for another account, or
    // provisioned) and registers it for this account.
    let body = format!(
        "$denied = $false\n\
         try {{ $all = @(Get-AppxPackage -AllUsers -Name '{name}') }} catch {{ $all = @(); $denied = $true }}\n\
         $p = $all | Where-Object {{ $_.InstallLocation -and (Test-Path -LiteralPath (Join-Path $_.InstallLocation 'AppxManifest.xml')) }} |\n\
              Sort-Object {{ [version]$_.Version }} -Descending | Select-Object -First 1\n\
         if (-not $p) {{ if ($denied) {{ exit {NO_COPY_DENIED} }} else {{ exit {NO_COPY} }} }}\n\
         Add-AppxPackage -DisableDevelopmentMode -Register (Join-Path $p.InstallLocation 'AppxManifest.xml')"
    );
    let out = powershell(&strict(&body))?;
    match out.code {
        0 => Ok(()),
        NO_COPY => Err(format!(
            "Windows has no copy of {name} to restore; it can be installed again from the Microsoft Store"
        )),
        NO_COPY_DENIED => Err(format!(
            "no copy of {name} was found (looking for copies kept for other accounts needs administrator rights); \
             it can be installed again from the Microsoft Store"
        )),
        _ => Err(format!(
            "could not put {name} back: {}; it can be installed again from the Microsoft Store",
            tidy(&out.stderr)
        )),
    }
}

/// Keeps letters, digits, spaces and simple punctuation; at most 64 characters.
fn sanitize_description(d: &str) -> String {
    let s: String = d
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '.' | ',' | '-' | '_' | '(' | ')' | ':') {
                c
            } else {
                ' '
            }
        })
        .take(64)
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        "PrivacyForge".into()
    } else {
        s
    }
}

const RP_SKIPPED: i32 = 5;

fn create_restore_point(description: &str) -> Res<()> {
    if !is_admin() {
        return Err("creating a restore point needs administrator rights".into());
    }
    let desc = sanitize_description(description);
    let body = format!(
        "$w = $null\n\
         Checkpoint-Computer -Description '{desc}' -RestorePointType MODIFY_SETTINGS -WarningVariable w -WarningAction SilentlyContinue\n\
         if ($w) {{ [Console]::Error.WriteLine(($w | ForEach-Object {{ \"$_\" }}) -join ' '); exit {RP_SKIPPED} }}"
    );
    let out = powershell(&strict(&body))?;
    let msg = tidy(&out.stderr);
    let lower = msg.to_lowercase();
    match out.code {
        0 => Ok(()),
        RP_SKIPPED if lower.contains("1440") || lower.contains("already been created") => Err(
            "Windows did not make a new restore point because one was already made in the last 24 hours \
             (Windows allows one per day). The earlier restore point can still be used to go back."
                .into(),
        ),
        RP_SKIPPED => Err(format!("Windows did not make a restore point: {msg}")),
        _ if lower.contains("disabled")
            || lower.contains("turned off")
            || lower.contains("0x80070422")
            || lower.contains("not enabled") =>
        {
            Err(format!(
                "Windows could not make a restore point. System Protection may be turned off for the \
                 system drive (Control Panel > System > System Protection). Details: {msg}"
            ))
        }
        _ if lower.contains("access") && lower.contains("denied") => {
            Err("creating a restore point needs administrator rights".into())
        }
        _ => Err(format!("Windows could not make a restore point: {msg}")),
    }
}

// ---------------------------------------------------------------- admin / build

/// Whether this process runs elevated (UAC "Run as administrator").
pub fn is_admin() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of the current process needs no closing;
    // `token` receives a real handle that is closed below; the buffer passed
    // to GetTokenInformation is a TOKEN_ELEVATION of exactly the size given.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// The Windows build number, 0 when it cannot be read.
pub fn windows_build() -> u32 {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

impl System for LiveSystem {
    fn reg_get(&self, hive: Hive, path: &str, name: &str) -> Res<Option<RegValue>> {
        raw_get(&predef(hive), hive.short(), path, name)
    }
    fn reg_set(&mut self, hive: Hive, path: &str, name: &str, value: &RegValue) -> Res<()> {
        raw_set(&predef(hive), hive.short(), path, name, value)
    }
    fn reg_delete(&mut self, hive: Hive, path: &str, name: &str) -> Res<()> {
        raw_delete(&predef(hive), hive.short(), path, name)
    }
    fn service_start(&self, name: &str) -> Res<Option<StartType>> {
        service_start(name)
    }
    /// Takes effect the next time Windows starts; a running service keeps running.
    fn set_service_start(&mut self, name: &str, start: StartType) -> Res<()> {
        set_service_start(name, start)
    }
    fn task_enabled(&self, path: &str) -> Res<Option<bool>> {
        tasks::enabled(path)
    }
    fn set_task_enabled(&mut self, path: &str, enabled: bool) -> Res<()> {
        tasks::set_enabled(path, enabled)
    }
    fn apps(&self) -> Res<Vec<InstalledApp>> {
        list_apps()
    }
    fn remove_app(&mut self, name: &str) -> Res<()> {
        remove_app(name)
    }
    fn reinstall_app(&mut self, name: &str) -> Res<()> {
        reinstall_app(name)
    }
    fn is_admin(&self) -> bool {
        is_admin()
    }
    fn windows_build(&self) -> u32 {
        windows_build()
    }
    fn create_restore_point(&mut self, description: &str) -> Res<()> {
        create_restore_point(description)
    }
}

// ---------------------------------------------------------------- self-test

const TEST_PARENT: &str = r"Software\PrivacyForgeTest";

/// For `--selftest`: registry values go to a scratch key under
/// `HKCU\Software\PrivacyForgeTest` (removed on drop); services, tasks and
/// apps are kept in memory.
///
/// The scratch key is `HKCU\Software\PrivacyForgeTest\<pid>-<n>`, where `n`
/// counts instances in this process, so two instances (for example parallel
/// tests) never share or delete each other's values. Inside it, `HKCU\<path>`
/// and `HKLM\<path>` stand for the two hives.
pub struct TestKeySystem {
    pub memory: MemorySystem,
    /// Below HKCU, e.g. `Software\PrivacyForgeTest\1234-0`.
    sub: String,
}

impl TestKeySystem {
    pub fn new() -> Res<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let sub = format!(r"{TEST_PARENT}\{}-{n}", std::process::id());
        RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(&sub, KEY_WRITE | KEY_WOW64_64KEY)
            .map_err(|e| reg_err(&e, &format!("HKCU\\{sub}")))?;
        Ok(TestKeySystem {
            memory: MemorySystem::new(),
            sub,
        })
    }

    /// The scratch key, for messages (`HKCU\Software\PrivacyForgeTest\...`).
    pub fn root(&self) -> String {
        format!(r"HKCU\{}", self.sub)
    }

    fn path(&self, hive: Hive, path: &str) -> String {
        format!(
            r"{}\{}\{}",
            self.sub,
            hive.short(),
            path.trim_start_matches('\\')
        )
    }
}

impl Drop for TestKeySystem {
    fn drop(&mut self) {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(&self.sub);
        // Removes the parent only when it is empty (RegDeleteKey fails on a
        // key that still has subkeys, e.g. another running instance's).
        let _ = hkcu.delete_subkey(TEST_PARENT);
    }
}

impl System for TestKeySystem {
    fn reg_get(&self, hive: Hive, path: &str, name: &str) -> Res<Option<RegValue>> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        raw_get(&hkcu, "HKCU", &self.path(hive, path), name)
    }
    fn reg_set(&mut self, hive: Hive, path: &str, name: &str, value: &RegValue) -> Res<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        raw_set(&hkcu, "HKCU", &self.path(hive, path), name, value)
    }
    fn reg_delete(&mut self, hive: Hive, path: &str, name: &str) -> Res<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        raw_delete(&hkcu, "HKCU", &self.path(hive, path), name)
    }
    fn service_start(&self, name: &str) -> Res<Option<StartType>> {
        self.memory.service_start(name)
    }
    fn set_service_start(&mut self, name: &str, start: StartType) -> Res<()> {
        self.memory.set_service_start(name, start)
    }
    fn task_enabled(&self, path: &str) -> Res<Option<bool>> {
        self.memory.task_enabled(path)
    }
    fn set_task_enabled(&mut self, path: &str, enabled: bool) -> Res<()> {
        self.memory.set_task_enabled(path, enabled)
    }
    fn apps(&self) -> Res<Vec<InstalledApp>> {
        self.memory.apps()
    }
    fn remove_app(&mut self, name: &str) -> Res<()> {
        self.memory.remove_app(name)
    }
    fn reinstall_app(&mut self, name: &str) -> Res<()> {
        self.memory.reinstall_app(name)
    }
    fn is_admin(&self) -> bool {
        self.memory.is_admin()
    }
    fn windows_build(&self) -> u32 {
        self.memory.windows_build()
    }
    fn create_restore_point(&mut self, description: &str) -> Res<()> {
        self.memory.create_restore_point(description)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_exists(sub: &str) -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(sub, KEY_READ | KEY_WOW64_64KEY)
            .is_ok()
    }

    #[test]
    fn test_key_round_trip_and_cleanup() {
        let sub;
        {
            let mut s = TestKeySystem::new().expect("scratch key");
            sub = s.sub.clone();
            assert!(s.root().starts_with(r"HKCU\Software\PrivacyForgeTest\"));
            assert!(key_exists(&sub));
            let (lm, cu) = (Hive::LocalMachine, Hive::CurrentUser);
            let p = r"SOFTWARE\Policies\Example\Sub";
            assert_eq!(s.reg_get(lm, p, "Num").unwrap(), None);
            s.reg_set(lm, p, "Num", &RegValue::Dword(7)).unwrap();
            s.reg_set(cu, p, "Text", &RegValue::String("Deny".into()))
                .unwrap();
            assert_eq!(s.reg_get(lm, p, "Num").unwrap(), Some(RegValue::Dword(7)));
            assert_eq!(
                s.reg_get(cu, p, "Text").unwrap(),
                Some(RegValue::String("Deny".into()))
            );
            // The hives are kept apart.
            assert_eq!(s.reg_get(cu, p, "Num").unwrap(), None);
            s.reg_set(lm, p, "Num", &RegValue::Dword(0xFFFF_FFFF))
                .unwrap();
            assert_eq!(
                s.reg_get(lm, p, "Num").unwrap(),
                Some(RegValue::Dword(0xFFFF_FFFF))
            );
            s.reg_delete(lm, p, "Num").unwrap();
            assert_eq!(s.reg_get(lm, p, "Num").unwrap(), None);
            // Deleting what is not there is fine (missing value, missing key).
            s.reg_delete(lm, p, "Num").unwrap();
            s.reg_delete(lm, r"SOFTWARE\Nothing\Here", "X").unwrap();
            // Services etc. live in memory.
            assert_eq!(s.service_start("DiagTrack").unwrap(), None);
            assert!(key_exists(&format!(r"{sub}\HKCU\{p}")));
        }
        assert!(!key_exists(&sub), "scratch key must be removed on drop");
    }

    #[test]
    fn live_read_only() {
        let live = LiveSystem::new();
        assert!(live.windows_build() > 0);
        let _ = live.is_admin();
        assert_eq!(
            live.reg_get(
                Hive::CurrentUser,
                r"Software\PrivacyForgeNoSuchKey\Really",
                "Nope"
            )
            .unwrap(),
            None
        );
        assert_eq!(
            live.reg_get(
                Hive::LocalMachine,
                r"SOFTWARE\PrivacyForgeNoSuchKey",
                "Nope"
            )
            .unwrap(),
            None
        );
        assert_eq!(
            live.service_start("PrivacyForgeNoSuchService").unwrap(),
            None
        );
        assert_eq!(
            live.task_enabled(r"\PrivacyForgeNoSuchFolder\NoSuchTask")
                .unwrap(),
            None
        );
        assert_eq!(live.task_enabled(r"\PrivacyForgeNoSuchTask").unwrap(), None);
        assert!(live.task_enabled("no-backslash").is_err());
        assert!(live.service_start(r"a\b").is_err());
    }

    #[test]
    fn task_path_split() {
        assert_eq!(
            tasks::split(r"\Microsoft\Windows\X\Name").unwrap(),
            (r"\Microsoft\Windows\X".to_string(), "Name".to_string())
        );
        assert_eq!(
            tasks::split(r"\Top").unwrap(),
            ("\\".to_string(), "Top".to_string())
        );
        assert!(tasks::split(r"\Folder\").is_err());
    }

    #[test]
    fn helpers() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert!(valid_package_name("Microsoft.BingNews"));
        assert!(valid_package_name("Clipchamp.Clipchamp_1-x"));
        assert!(!valid_package_name("a'; rm"));
        assert!(!valid_package_name(""));
        assert!(!valid_package_name("a b"));
        assert_eq!(
            sanitize_description("Before 'x'; $(evil) PrivacyForge"),
            "Before x (evil) PrivacyForge"
        );
        assert_eq!(sanitize_description("'''"), "PrivacyForge");
        assert_eq!(tidy("  a \r\n b  "), "a b");
        let dword = winreg::RegValue {
            bytes: 5u32.to_le_bytes().to_vec(),
            vtype: RegType::REG_DWORD,
        };
        let convert =
            |raw: &winreg::RegValue| RegValue::from_bytes(raw.vtype.clone() as u32, &raw.bytes);
        assert_eq!(convert(&dword), RegValue::Dword(5));
        let bin = winreg::RegValue {
            bytes: vec![1, 2, 3],
            vtype: RegType::REG_BINARY,
        };
        assert_eq!(convert(&bin).to_string(), "binary data, 3 bytes");
        assert_eq!(convert(&bin).to_bytes(), Some((3, vec![1, 2, 3])));
        let sz: Vec<u8> = "Hi\0"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let s = winreg::RegValue {
            bytes: sz,
            vtype: RegType::REG_EXPAND_SZ,
        };
        assert_eq!(convert(&s).text().as_deref(), Some("Hi"));
        assert_eq!(convert(&s).to_string(), "\"Hi\"");
        for kind in 0..=11 {
            assert_eq!(reg_type(kind).unwrap() as u32, kind);
        }
        assert!(reg_type(12).is_none());
    }

    /// An undo must put back type and bytes, whatever was there.
    #[test]
    fn every_value_type_is_put_back_exactly() {
        let mut sys = TestKeySystem::new().unwrap();
        let (hive, path) = (Hive::LocalMachine, r"SOFTWARE\Types");
        let wide = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let cases = [
            (RegType::REG_BINARY, vec![1, 2, 3, 0, 255]),
            (RegType::REG_EXPAND_SZ, wide("%TEMP%\\x\0")),
            (RegType::REG_MULTI_SZ, wide("one\0two\0\0")),
            (RegType::REG_QWORD, 7u64.to_le_bytes().to_vec()),
            (RegType::REG_DWORD, vec![9, 0, 0, 0]),
            // A number of the wrong length, and text without its final zero.
            (RegType::REG_DWORD, vec![9, 0]),
            (RegType::REG_SZ, wide("open")),
            (RegType::REG_SZ, wide("")),
            (RegType::REG_SZ, wide("text\0")),
            (RegType::REG_NONE, vec![]),
        ];
        let key = |sys: &TestKeySystem| {
            RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey_with_flags(
                    sys.path(hive, path),
                    KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
                )
                .unwrap()
                .0
        };
        for (vtype, bytes) in cases {
            let raw = winreg::RegValue { bytes, vtype };
            key(&sys).set_raw_value("v", &raw).unwrap();
            let before = sys.reg_get(hive, path, "v").unwrap().unwrap();
            // Through the journal's text form, as in real life.
            let kept: RegValue =
                serde_json::from_str(&serde_json::to_string(&before).unwrap()).unwrap();
            sys.reg_set(hive, path, "v", &RegValue::Dword(1)).unwrap();
            sys.reg_set(hive, path, "v", &kept).unwrap();
            let back = key(&sys).get_raw_value("v").unwrap();
            assert_eq!((back.vtype, back.bytes), (raw.vtype, raw.bytes));
        }
        // Version 1.0.1 kept only a description of such values.
        let old = RegValue::String("(REG_BINARY value, 5 bytes)".into());
        assert!(sys.reg_set(hive, path, "v", &old).is_err());
    }

    /// Lists apps through PowerShell (read-only). Run with `--ignored`.
    #[test]
    #[ignore]
    fn live_apps_list() {
        let apps = LiveSystem::new().apps().expect("list");
        println!("{} packages", apps.len());
    }
}
