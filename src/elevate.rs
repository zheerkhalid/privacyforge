//! Running changes that need administrator rights in a short-lived elevated
//! copy of PrivacyForge.
//!
//! The normal (non-elevated) process writes an [`ElevatedRequest`] as JSON to
//! a fresh file in `%TEMP%`, starts `PrivacyForge.exe --elevated-apply
//! <request.json> <response.json>` with the "runas" verb (the UAC prompt),
//! waits for it and reads the [`ElevatedResponse`] it wrote. Both files are
//! always deleted afterwards.
//!
//! The elevated side ([`serve_files`]) does not trust the request: the file
//! sits in a folder the normal user can write to. Every change must pass
//! [`validate`] (only targets PrivacyForge's own catalog knows) or nothing is
//! done at all.
use crate::backend::Res;
use crate::catalog;
use crate::engine::{self, ElevatedRequest, ElevatedResponse, Outcome};
use crate::live::LiveSystem;
use crate::model::{Hive, Op, RegValue, Snap, Target, Tweak, Val};
use std::path::{Path, PathBuf};

const CANCELLED: &str =
    "Administrator permission was not given, so the machine-wide changes were not made.";

/// Deletes the temporary files when dropped.
struct TempFiles(Vec<PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Asks for administrator permission (UAC), runs the request in an elevated
/// `PrivacyForge.exe --elevated-apply <request.json> <response.json>`, waits,
/// and returns its answer.
///
/// This blocks until the helper finishes (including while the UAC prompt is
/// shown), so call it from a worker thread, not the UI thread.
pub fn run_elevated(req: &ElevatedRequest) -> Res<ElevatedResponse> {
    let mut resp = run_helper(&spell_out(req, catalog::catalog()))?;
    // Answer in the caller's own words.
    for (o, c) in resp.outcomes.iter_mut().zip(&req.changes) {
        if o.change.target == c.target {
            o.change.after = c.after.clone();
        }
    }
    Ok(resp)
}

/// An undo may have to put back a value whose type is not the one the catalog
/// uses (somebody had stored a number as text). The helper accepts that only
/// when type and bytes are spelled out, so it cannot happen by mistake.
fn spell_out(req: &ElevatedRequest, catalog: &[Tweak]) -> ElevatedRequest {
    let mut req = req.clone();
    for c in &mut req.changes {
        let alone = ElevatedRequest {
            restore_point: None,
            changes: vec![c.clone()],
        };
        if let (Err(_), Snap::Reg(Some(v))) = (validate(&alone, catalog), &c.after) {
            if let Some((kind, bytes)) = v.to_bytes() {
                let hex = bytes.iter().map(|b| format!("{b:02x}")).collect();
                c.after = Snap::Reg(Some(RegValue::Raw { kind, hex }));
            }
        }
    }
    req
}

fn run_helper(req: &ElevatedRequest) -> Res<ElevatedResponse> {
    use std::io::Write;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let base = format!("PrivacyForge-{}-{nanos}", std::process::id());
    let dir = std::env::temp_dir();
    let req_path = dir.join(format!("{base}-req.json"));
    let resp_path = dir.join(format!("{base}-resp.json"));
    let _cleanup = TempFiles(vec![req_path.clone(), resp_path.clone()]);

    let json =
        serde_json::to_vec(req).map_err(|e| format!("could not prepare the request: {e}"))?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&req_path)
        .and_then(|mut f| f.write_all(&json))
        .map_err(|e| format!("could not write {}: {e}", req_path.display()))?;
    // A stale response file must never be mistaken for the helper's answer.
    let _ = std::fs::remove_file(&resp_path);

    let exe =
        std::env::current_exe().map_err(|e| format!("could not find PrivacyForge.exe: {e}"))?;
    let params = format!(
        "--elevated-apply {} {}",
        quote_arg(&req_path.to_string_lossy()),
        quote_arg(&resp_path.to_string_lossy())
    );
    let code = shell_runas_wait(&exe, &params)?;

    match std::fs::read(&resp_path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("the administrator helper gave an unreadable answer: {e}")),
        Err(_) => Err(format!(
            "the administrator helper stopped without an answer (exit code {code})"
        )),
    }
}

/// Quotes one command-line argument for the C runtime / Rust argument
/// parser: inside quotes, backslashes before a quote and at the end are
/// doubled, and quotes are escaped.
fn quote_arg(s: &str) -> String {
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in s.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Starts `exe params` elevated (UAC prompt), waits, and returns its exit code.
fn shell_runas_wait(exe: &Path, params: &str) -> Res<u32> {
    use windows::core::{HRESULT, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(params);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: `info` is fully initialized with the right cbSize; the three
    // wide strings are NUL-terminated and outlive the call.
    let started = unsafe { ShellExecuteExW(&mut info) };
    if let Err(e) = started {
        if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            return Err(CANCELLED.into());
        }
        return Err(format!(
            "could not start the administrator helper: {}",
            e.message().trim()
        ));
    }
    if info.hProcess.is_invalid() {
        return Err("the administrator helper did not start".into());
    }
    let mut code = 0u32;
    // SAFETY: hProcess is a valid process handle owned by us
    // (SEE_MASK_NOCLOSEPROCESS); it is closed exactly once below.
    unsafe {
        let waited = WaitForSingleObject(info.hProcess, INFINITE);
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if waited != WAIT_OBJECT_0 || got.is_err() {
            return Err("could not wait for the administrator helper".into());
        }
    }
    Ok(code)
}

/// Whether two registry values have the same type.
fn same_reg_type(v: &RegValue, catalog: Val) -> Option<bool> {
    match catalog {
        Val::Absent => None,
        Val::Dword(_) => Some(matches!(v, RegValue::Dword(_))),
        Val::Str(_) => Some(matches!(v, RegValue::String(_))),
    }
}

/// Whether `after` may be written to the target of `op`.
fn allowed_after(op: &Op, after: &Snap) -> bool {
    if *after == op.private_snap() || *after == op.default_snap() {
        return true;
    }
    // Undo puts back whatever was there before, so any value of the same
    // kind is allowed, as long as a registry value keeps the catalog's type.
    match (op, after) {
        (Op::Reg { .. }, Snap::Reg(None)) => true,
        // What was there with another type, spelled out byte for byte.
        (Op::Reg { .. }, Snap::Reg(Some(v @ RegValue::Raw { .. }))) => v
            .to_bytes()
            .is_some_and(|(kind, b)| kind <= 11 && b.len() <= 64 * 1024),
        (
            Op::Reg {
                private, default, ..
            },
            Snap::Reg(Some(v)),
        ) => match (same_reg_type(v, *private), same_reg_type(v, *default)) {
            (None, None) => true,
            (a, b) => a.unwrap_or(false) || b.unwrap_or(false),
        },
        (Op::Service { .. }, Snap::Service(Some(_))) => true,
        (Op::Task { .. }, Snap::Task(Some(_))) => true,
        _ => false,
    }
}

/// Whether two targets are the same (registry paths and service/task names
/// compare without case, as Windows does).
fn same_target(a: &Target, b: &Target) -> bool {
    match (a, b) {
        (
            Target::Reg {
                hive: h1,
                path: p1,
                name: n1,
            },
            Target::Reg {
                hive: h2,
                path: p2,
                name: n2,
            },
        ) => h1 == h2 && p1.eq_ignore_ascii_case(p2) && n1.eq_ignore_ascii_case(n2),
        (Target::Service { name: a }, Target::Service { name: b }) => a.eq_ignore_ascii_case(b),
        (Target::Task { path: a }, Target::Task { path: b }) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// Checks that an elevated request only does what PrivacyForge itself would
/// do. The rules:
///
/// * The hard rule: every target must be the target of an op in `catalog`.
/// * The new value must be that op's private or default value, or (for undo)
///   any value of the same kind; a registry value must keep the type the
///   catalog uses for it (number or text), or be deleted.
/// * App targets are refused (apps are per user, never elevated), and so are
///   HKCU registry targets (the elevated process may run as another account,
///   whose HKCU would be the wrong one).
pub fn validate(req: &ElevatedRequest, catalog: &[Tweak]) -> Result<(), String> {
    for c in &req.changes {
        match &c.target {
            Target::App { .. } => {
                return Err(format!(
                    "{}: apps are not changed by the administrator helper",
                    c.target.describe()
                ))
            }
            Target::Reg {
                hive: Hive::CurrentUser,
                ..
            } => {
                return Err(format!(
                    "{}: per-user settings are not changed by the administrator helper",
                    c.target.describe()
                ))
            }
            _ => {}
        }
        let ops: Vec<&Op> = catalog
            .iter()
            .flat_map(|t| t.ops.iter())
            .filter(|op| same_target(&op.target(), &c.target))
            .collect();
        if ops.is_empty() {
            return Err(format!(
                "{}: not a setting PrivacyForge knows",
                c.target.describe()
            ));
        }
        if !ops.iter().any(|op| allowed_after(op, &c.after)) {
            return Err(format!(
                "{}: the value {} is not allowed",
                c.target.describe(),
                c.after.describe()
            ));
        }
    }
    Ok(())
}

fn write_response(path: &Path, resp: &ElevatedResponse) -> bool {
    match serde_json::to_vec(resp) {
        // Never over an existing file: this process has administrator
        // rights, and the path comes from one that does not.
        Ok(bytes) => std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, &bytes))
            .is_ok(),
        Err(_) => false,
    }
}

/// The elevated side: reads the request, checks it, applies it to the live
/// system, writes the response. Returns the process exit code: 0 when the
/// request was carried out (individual changes may still have failed; see
/// the outcomes), 2 for an unreadable or refused request (a refused request
/// still gets a response with every change marked as not made), 1 when the
/// response could not be written.
pub fn serve_files(request: &Path, response: &Path) -> i32 {
    let req: ElevatedRequest = match std::fs::read(request)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
    {
        Some(r) => r,
        None => return 2,
    };
    if let Err(e) = validate(&req, catalog::catalog()) {
        let msg = format!("Refused by the administrator helper, nothing was changed: {e}");
        let resp = ElevatedResponse {
            restore_point: req.restore_point.as_ref().map(|_| Err(msg.clone())),
            outcomes: req
                .changes
                .iter()
                .map(|c| Outcome {
                    change: c.clone(),
                    error: Some(msg.clone()),
                })
                .collect(),
        };
        write_response(response, &resp);
        return 2;
    }
    let resp = engine::serve(&mut LiveSystem::new(), &req);
    if write_response(response, &resp) {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Change;
    use crate::model::{Category, Level, StartType};

    static OPS: &[Op] = &[
        Op::Reg {
            hive: Hive::LocalMachine,
            path: r"SOFTWARE\Policies\Test",
            name: "AllowThing",
            private: Val::Dword(0),
            default: Val::Absent,
        },
        Op::Reg {
            hive: Hive::CurrentUser,
            path: r"Software\Test",
            name: "UserThing",
            private: Val::Dword(0),
            default: Val::Dword(1),
        },
        Op::Service {
            name: "TestSvc",
            private: StartType::Disabled,
            default: StartType::Automatic,
        },
        Op::Task {
            path: r"\Test\Task",
            private_enabled: false,
        },
    ];

    static TWEAKS: &[Tweak] = &[Tweak {
        id: "test.one",
        category: Category::Telemetry,
        title: "Test",
        explain: "",
        level: Level::Recommended,
        caveat: "",
        ops: OPS,
        min_build: 0,
    }];

    fn change(target: Target, after: Snap) -> Change {
        Change {
            tweak: "test.one".into(),
            title: "Test".into(),
            before: after.clone(),
            target,
            after,
        }
    }

    fn reg(path: &str, name: &str) -> Target {
        Target::Reg {
            hive: Hive::LocalMachine,
            path: path.into(),
            name: name.into(),
        }
    }

    fn req(changes: Vec<Change>) -> ElevatedRequest {
        ElevatedRequest {
            restore_point: Some("x".into()),
            changes,
        }
    }

    #[test]
    fn allows_catalog_targets() {
        let ok = req(vec![
            change(
                reg(r"SOFTWARE\Policies\Test", "AllowThing"),
                Snap::Reg(Some(RegValue::Dword(0))),
            ),
            // Case differences are fine.
            change(
                reg(r"software\policies\TEST", "allowthing"),
                Snap::Reg(None),
            ),
            // Undo to an earlier value of the same type.
            change(
                reg(r"SOFTWARE\Policies\Test", "AllowThing"),
                Snap::Reg(Some(RegValue::Dword(3))),
            ),
            change(
                Target::Service {
                    name: "TestSvc".into(),
                },
                Snap::Service(Some(StartType::Manual)),
            ),
            change(
                Target::Task {
                    path: r"\Test\Task".into(),
                },
                Snap::Task(Some(true)),
            ),
        ]);
        assert_eq!(validate(&ok, TWEAKS), Ok(()));
        assert_eq!(validate(&req(vec![]), TWEAKS), Ok(()));
    }

    #[test]
    fn refuses_everything_else() {
        let bad = [
            change(
                reg(r"SOFTWARE\Policies\Other", "AllowThing"),
                Snap::Reg(None),
            ),
            change(reg(r"SOFTWARE\Policies\Test", "Other"), Snap::Reg(None)),
            // Wrong registry type.
            change(
                reg(r"SOFTWARE\Policies\Test", "AllowThing"),
                Snap::Reg(Some(RegValue::String("0".into()))),
            ),
            // Wrong kind of value.
            change(
                reg(r"SOFTWARE\Policies\Test", "AllowThing"),
                Snap::Service(Some(StartType::Disabled)),
            ),
            change(
                Target::Service {
                    name: "OtherSvc".into(),
                },
                Snap::Service(Some(StartType::Disabled)),
            ),
            change(
                Target::Service {
                    name: "TestSvc".into(),
                },
                Snap::Service(None),
            ),
            change(
                Target::Task {
                    path: r"\Test\Other".into(),
                },
                Snap::Task(Some(false)),
            ),
            change(
                Target::App {
                    name: "Microsoft.BingNews".into(),
                },
                Snap::App(false),
            ),
            // HKCU is never changed elevated, even when in the catalog.
            change(
                Target::Reg {
                    hive: Hive::CurrentUser,
                    path: r"Software\Test".into(),
                    name: "UserThing".into(),
                },
                Snap::Reg(Some(RegValue::Dword(0))),
            ),
        ];
        let good = change(
            reg(r"SOFTWARE\Policies\Test", "AllowThing"),
            Snap::Reg(Some(RegValue::Dword(0))),
        );
        for b in bad {
            // One bad change refuses the whole request.
            let r = req(vec![good.clone(), b.clone()]);
            assert!(validate(&r, TWEAKS).is_err(), "should refuse {b:?}");
        }
        // An empty catalog allows nothing.
        assert!(validate(&req(vec![good]), &[]).is_err());
    }

    #[test]
    fn quoting() {
        assert_eq!(quote_arg(r"C:\a b\c.json"), r#""C:\a b\c.json""#);
        assert_eq!(quote_arg(r"C:\dir\"), r#""C:\dir\\""#);
        assert_eq!(quote_arg(r#"a"b"#), r#""a\"b""#);
    }

    #[test]
    fn serve_files_rejects_bad_input() {
        let dir = std::env::temp_dir();
        let base = format!("PrivacyForge-test-{}", std::process::id());
        let rq = dir.join(format!("{base}-req.json"));
        let rs = dir.join(format!("{base}-resp.json"));
        let _cleanup = TempFiles(vec![rq.clone(), rs.clone()]);
        // Unreadable request.
        std::fs::write(&rq, b"not json").unwrap();
        assert_eq!(serve_files(&rq, &rs), 2);
        assert!(!rs.exists());
        // An app change is always refused, whatever the catalog holds, so
        // this never touches the PC.
        let r = req(vec![change(
            Target::App {
                name: "Microsoft.BingNews".into(),
            },
            Snap::App(false),
        )]);
        std::fs::write(&rq, serde_json::to_vec(&r).unwrap()).unwrap();
        assert_eq!(serve_files(&rq, &rs), 2);
        let resp: ElevatedResponse = serde_json::from_slice(&std::fs::read(&rs).unwrap()).unwrap();
        assert_eq!(resp.outcomes.len(), 1);
        assert!(resp.outcomes[0].error.is_some());
        assert!(matches!(resp.restore_point, Some(Err(_))));
    }

    /// Undoing may have to put back a value of another type.
    #[test]
    fn an_undo_of_another_type_is_spelled_out() {
        let t = || reg(r"SOFTWARE\Policies\Test", "AllowThing");
        let text = Snap::Reg(Some(RegValue::String("0".into())));
        let plain = req(vec![change(t(), text)]);
        assert!(validate(&plain, TWEAKS).is_err());
        let sent = spell_out(&plain, TWEAKS);
        validate(&sent, TWEAKS).unwrap();
        let Snap::Reg(Some(v)) = &sent.changes[0].after else {
            panic!()
        };
        assert_eq!(v.to_bytes(), RegValue::String("0".into()).to_bytes());
        // What the catalog knows stays as it is, and a target that is not in
        // the catalog stays refused.
        let known = req(vec![change(t(), Snap::Reg(Some(RegValue::Dword(0))))]);
        assert_eq!(spell_out(&known, TWEAKS).changes, known.changes);
        let raw = |hex: String| Snap::Reg(Some(RegValue::Raw { kind: 3, hex }));
        let other = req(vec![change(reg(r"SOFTWARE\Other", "X"), raw("00".into()))]);
        assert!(validate(&other, TWEAKS).is_err());
        let huge = req(vec![change(t(), raw("00".repeat(65 * 1024)))]);
        assert!(validate(&huge, TWEAKS).is_err());
        let broken = req(vec![change(t(), raw("0x".into()))]);
        assert!(validate(&broken, TWEAKS).is_err());
    }

    #[test]
    fn the_helper_never_writes_over_a_file() {
        let dir = std::env::temp_dir().join(format!("pf-answer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("answer.json");
        std::fs::write(&path, "precious").unwrap();
        assert!(!write_response(&path, &ElevatedResponse::default()));
        assert_eq!(std::fs::read(&path).unwrap(), b"precious");
        assert!(write_response(
            &dir.join("new.json"),
            &ElevatedResponse::default()
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
