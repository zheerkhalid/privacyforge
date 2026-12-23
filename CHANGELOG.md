# Changelog

What changed in each version of PrivacyForge, in plain words.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/).

## [1.1.0] - 2026-12-23

Undo histories, settings and profiles of earlier versions open as they are.

### Added

- **Leave single settings out.** Every line of the preview has a tick box now: untick what should stay as it is, then apply (or undo) the rest. This also works for "Apply recommended" and for profiles.
- **Changes survive a crash.** PrivacyForge writes down what it is about to change before the first change. If it, or Windows, stops half way, the next start looks at the PC, enters the changes that were made in the undo history, and tells you.

### Fixed

- **The undo history could be lost.** A damaged or briefly locked history file was treated as empty and written over by the next change, so nothing done before could be undone. Now everything readable is recovered from the file and from a backup of it, the damaged file is kept, and nothing is changed while the history cannot be read or written.
- **Undo did not always put back what was there.** Values that are neither a plain number nor plain text (binary data, lists, text with variables) came back as text, or as a description of the value. They are recorded and put back byte for byte.
- If the administrator helper gave no answer, changes it had already made were reported as not made and could not be undone.
- Applying a profile from the command line while the window was open could drop one of the two from the history. Both now read the history fresh, and only one can make changes at a time.
- Closing the window while changes were being made stopped them half way. It now closes when they are done.
- One setting that Windows does not let PrivacyForge read stopped "Apply recommended" and profiles completely. It is now skipped and named.
- A setting that could only partly be read could show as private or as "not on this PC".
- After removing several built-in apps, reading the settings became slow, because the app list was fetched once for each of them.
- The "Applying" message could disappear before the changes were finished.
- One damaged value in the settings file reset all settings; profiles and reports were not written safely over an existing file.

## [1.0.1] - 2026-12-19

### Changed

- Updated dependencies: security fixes (serde_json, url) and replacements for yanked crate versions (serde, pin-project-lite, owned_ttf_parser). PrivacyForge works exactly as before.

## [1.0.0] - 2026-11-24

First release.
