<div align="center">

<img src="docs/assets/privacyforge-icon.png" alt="PrivacyForge logo" width="128" height="128" />

# PrivacyForge

### See what Windows shares, switch it off, and undo any of it.

A privacy and debloat app for Windows 10 and 11, written in **Rust**.
PrivacyForge reads where 135 privacy settings stand on your PC, explains each one in plain words, and changes only what you pick. Every change is shown before it is made and recorded with the value it replaced, so you can undo one setting or everything.

<p>
  <img alt="Platform" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=for-the-badge&logo=windows11&logoColor=white" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-B7410E?style=for-the-badge&logo=rust&logoColor=white" />
  <img alt="License" src="https://img.shields.io/badge/License-MIT-0B7A78?style=for-the-badge" />
  <img alt="EXE size" src="https://img.shields.io/badge/EXE-4.6%20MB-F2B53A?style=for-the-badge" />
</p>

<p>
  <img alt="Settings" src="https://img.shields.io/badge/settings-135-0B7A78?style=flat-square" />
  <img alt="Undo" src="https://img.shields.io/badge/undo-every%20change-F2B53A?style=flat-square" />
  <img alt="Setup and portable" src="https://img.shields.io/badge/setup%20%2B%20portable-no%20runtimes-10C98F?style=flat-square" />
  <img alt="No telemetry" src="https://img.shields.io/badge/telemetry-none-10C98F?style=flat-square" />
  <img alt="Tests" src="https://img.shields.io/badge/tests-66%20passing-10C98F?style=flat-square" />
  <img alt="Made by Zheer Khalid" src="https://img.shields.io/badge/made%20by-Zheer%20Khalid-FF5A4E?style=flat-square" />
</p>

[**Features**](#-features) ·
[**Levels**](#-levels) ·
[**Screenshots**](#%EF%B8%8F-screenshots) ·
[**Download**](#-download) ·
[**Good to know**](#%EF%B8%8F-good-to-know) ·
[**Developer**](#-developer)

<img src="docs/screenshots/overview.png" alt="PrivacyForge overview" width="900" />

</div>

---

> [!NOTE]
> **New program.** Reading the current state of every setting, the whole apply / undo / revert-detection cycle, profiles and the report have been tested, the cycle against a scratch registry key and an in-memory PC. Applying settings, removing apps, the administrator prompt and restore points have **not** yet been run on a real PC: the developer's own PC was only read, never changed. Make a restore point (PrivacyForge offers to) before your first apply.

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

### 🛡️ One-screen overview
- A privacy score and counts of private and not-private settings
- **Apply recommended**: lists every change first, then makes an optional restore point and an undo snapshot
- Settings that Windows put back since you changed them, with one-click re-apply
- Every category at a glance

</td>
<td width="50%" valign="top">

### 🎚️ Settings by category
- Diagnostics and feedback, ads and suggestions, activity history, Bing in Start, Copilot, Recall and other AI features, Cortana, app permissions, clipboard sync, Edge and Office policies, delivery optimisation, Wi-Fi sharing, widgets, Game Bar, error reporting, telemetry services and tasks
- Each with a plain explanation, its current state read from your PC, and a level
- Search across everything; filters for not private, changed, and put back by Windows
- "What exactly changes" shows every registry value, service and task

</td>
</tr>
<tr>
<td valign="top">

### 🧹 Built-in apps
- Lists the Store apps that came with Windows, with friendly names and descriptions
- Marks the ones that are usually safe to remove
- Removes them for your account only; puts them back where Windows keeps a copy
- Never offers the Store, the shell, app frameworks or other system parts

</td>
<td valign="top">

### ↩️ Undo and safety
- Every change journaled with its previous value, before it is made: also after a crash, what was changed can be undone
- Untick anything in the preview that should stay as it is
- Undo one setting, one apply, or everything
- Optional System Restore point before applying
- Profiles (JSON) to save your setup and apply it on another PC
- A text report of where everything stands and what changed
- Asks for administrator permission only for machine-wide changes

</td>
</tr>
</table>

## 🚦 Levels

| Level | Meaning |
|---|---|
| **Recommended** | Safe for everyone. These are what "Apply recommended" changes. |
| **Limited** | Fine for most people, but it switches off a feature some use. The reason is shown. |
| **Not recommended** | Can break things people rely on (for example camera access for video calls). Never changed in bulk. |

Settings marked **Whole PC** change a machine-wide value, service or scheduled task. Windows asks for administrator permission once per apply; settings for your own account change without it. PrivacyForge never touches Windows Update, Defender, SmartScreen, the firewall or UAC.

## 🖼️ Screenshots

<table>
<tr>
<td width="50%" align="center"><b>Privacy settings</b><br><img src="docs/screenshots/settings.png" alt="Privacy settings" /></td>
<td width="50%" align="center"><b>Details of a setting</b><br><img src="docs/screenshots/settings-ai.png" alt="Copilot and AI settings" /></td>
</tr>
<tr>
<td width="50%" align="center"><b>Preview before applying</b><br><img src="docs/screenshots/preview.png" alt="Preview" /></td>
<td width="50%" align="center"><b>Marked changes</b><br><img src="docs/screenshots/pending.png" alt="Marked changes" /></td>
</tr>
<tr>
<td width="50%" align="center"><b>Built-in apps</b><br><img src="docs/screenshots/apps.png" alt="Built-in apps" /></td>
<td width="50%" align="center"><b>Undo and history</b><br><img src="docs/screenshots/history.png" alt="Undo and history" /></td>
</tr>
<tr>
<td width="50%" align="center"><b>Profiles and report</b><br><img src="docs/screenshots/profiles.png" alt="Profiles and report" /></td>
<td width="50%" align="center"><b>Light theme</b><br><img src="docs/screenshots/light-theme.png" alt="Light theme" /></td>
</tr>
</table>

<sub>Screenshots use the built-in demo mode (<code>PrivacyForge.exe --demo</code>), with an invented PC.</sub>

## 📥 Download

Get it from the [**latest release**](https://github.com/zheerkhalid/privacyforge/releases/latest):

| File | What it is |
|---|---|
| `PrivacyForge-Setup.exe` | Installer with shortcuts and an uninstaller (no administrator rights needed) |
| `PrivacyForge-x.y.z-portable-x64.zip` | Portable: unzip and run |
| `PrivacyForge.exe` | The bare 4.6 MB EXE |

## ⚠️ Good to know

- **Tested so far:** reading every setting on a real Windows 11 PC; the apply, revert detection, re-apply, undo and profile cycle against a scratch registry key (`HKCU\Software\PrivacyForgeTest`, deleted afterwards) and an in-memory PC; the elevated helper's checks. **Not yet run on a real PC:** applying settings, removing or reinstalling apps, the administrator prompt, restore points.
- Some policies only take effect on certain editions (for example the lowest diagnostic data level on Enterprise and Education), and some changes take effect after signing out or restarting. The explanation of each setting says so where it matters.
- Service changes take effect after a restart; running services are not stopped.
- Big Windows updates can put settings back. PrivacyForge notices this the next time it starts and offers to re-apply them.
- Removed apps can be put back only while Windows still keeps a copy; otherwise reinstall them from the Microsoft Store (the link is in the app).
- Windows allows one restore point a day by default; a second one the same day is skipped by Windows, and PrivacyForge then changes nothing until you untick the option.
- Uninstalling PrivacyForge does not undo your settings; use **Undo everything** first if you want them back.
- PrivacyForge makes no network requests.

## 🏗️ Build from source

Requires Rust (stable, MSVC toolchain) on Windows.

```powershell
git clone https://github.com/zheerkhalid/privacyforge
cd privacyforge
cargo build --release
# -> target\release\PrivacyForge.exe
cargo test
```

| Command | What it does |
|---|---|
| `PrivacyForge.exe --demo` | An invented PC; nothing is read or changed |
| `PrivacyForge.exe --report [--out file]` | Where every setting stands, what changed, what Windows put back |
| `PrivacyForge.exe --apply-profile <file> [--dry-run]` | Apply a saved profile (or only list its changes) |
| `PrivacyForge.exe --selftest` | Apply, revert detection and undo against a scratch registry key that is deleted afterwards |

The icon is drawn in code at build time. The C runtime is linked statically, so the EXE runs on a clean Windows install.

## 👨‍💻 Developer

<table>
<tr>
<td align="center" width="140">
  <a href="https://zheer.dev">
    <img src="docs/assets/zheer-logo.png" alt="Zheer Khalid logo" width="110" />
  </a>
</td>
<td>

**Designed and developed by [Zheer Khalid](https://zheer.dev)**

🌐 Website: **[zheer.dev](https://zheer.dev)**  
🐙 GitHub: **[@zheerkhalid](https://github.com/zheerkhalid)**  
🧩 All the Forge apps in one place: **[ForgeDock](https://github.com/zheerkhalid/forgedock)**

If PrivacyForge is useful to you, a ⭐ on the repo is appreciated.

</td>
</tr>
</table>

## 📄 License

MIT © 2026 [Zheer Khalid](https://zheer.dev). See [`LICENSE`](LICENSE).

<div align="center">
<sub>Built with 🦀 Rust and ❤️ by <a href="https://zheer.dev">zheer.dev</a></sub>
</div>
