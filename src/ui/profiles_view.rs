//! Profiles & report: save the setup to a file, apply a profile (always
//! previewed first), save a report, and the few preferences.

use super::app::{page_header, Action, Model};
use super::theme::{pal, regular, semibold, Icon};
use super::widgets;
use crate::engine::Side;
use crate::model::{Level, Tweak};
use crate::profile::Profile;
use crate::settings::ThemeChoice;
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Ui};

#[derive(Default)]
pub struct ProfilesState {}

/// Recommended plus Limited, all on the private side.
fn strict(catalog: &[Tweak]) -> Profile {
    let mut p = Profile::new("Strict");
    for t in catalog
        .iter()
        .filter(|t| matches!(t.level, Level::Recommended | Level::Limited))
    {
        p.settings.insert(t.id.into(), Side::Private);
    }
    p
}

fn card_title(ui: &mut Ui, icon: Icon, title: &str) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(icon.glyph())
                .font(regular(17.0))
                .color(p.accent),
        );
        ui.label(RichText::new(title).font(semibold(16.0)));
    });
    ui.add_space(2.0);
}

fn muted(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.label(RichText::new(text).color(p.muted));
}

/// A wrapping row of buttons (left to right). Its height follows its content.
fn buttons(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        add(ui)
    });
}

impl ProfilesState {
    pub fn ui(&mut self, ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
        page_header(
            ui,
            "Profiles & report",
            "Save your setup to use again or on another PC, and keep a report of what is private.",
            |_| {},
        );
        egui::ScrollArea::vertical()
            .id_salt("profiles-page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if ui.available_width() >= 760.0 {
                    ui.columns(2, |cols| {
                        let (left, right) = cols.split_at_mut(1);
                        let plain = Layout::top_down(Align::Min);
                        left[0].with_layout(plain, |ui| {
                            ui.spacing_mut().item_spacing.y = 12.0;
                            save_card(ui, m, actions);
                            apply_card(ui, m, actions);
                        });
                        right[0].with_layout(plain, |ui| {
                            ui.spacing_mut().item_spacing.y = 12.0;
                            report_card(ui, m, actions);
                            preferences_card(ui, m, actions);
                            cli_card(ui);
                        });
                    });
                } else {
                    ui.spacing_mut().item_spacing.y = 12.0;
                    save_card(ui, m, actions);
                    apply_card(ui, m, actions);
                    report_card(ui, m, actions);
                    preferences_card(ui, m, actions);
                    cli_card(ui);
                }
                ui.add_space(8.0);
            });
    }
}

fn save_card(ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        card_title(ui, Icon::SAVE, "Save your setup as a profile");
        muted(
            ui,
            "A profile is a small file that lists which side each setting is on. Keep it as a backup, or open it on another PC to set it up the same way.",
        );
        ui.add_space(6.0);
        buttons(ui, |ui| {
            let loaded = m.loaded();
            let r = widgets::primary_button(ui, "Save current settings…", loaded);
            let r = if loaded {
                r
            } else {
                r.on_disabled_hover_text("Waiting for the settings to be read")
            };
            if r.clicked() {
                actions.push(Action::ExportProfile(Profile::from_current(
                    "My settings",
                    m.catalog,
                    &m.statuses,
                )));
            }
            if widgets::ghost_button(ui, "Save the recommended profile…").clicked() {
                actions.push(Action::ExportProfile(Profile::recommended(m.catalog)));
            }
        });
    });
}

fn apply_card(ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
    let p = pal(ui);
    let enabled = m.loaded() && m.busy.is_none();
    widgets::card(ui, |ui| {
        card_title(ui, Icon::IMPORT, "Apply a profile");
        muted(
            ui,
            "Opening a profile changes nothing by itself: you see every change it would make first, and can undo it later.",
        );
        ui.add_space(6.0);
        buttons(ui, |ui| {
            if widgets::primary_button(ui, &Icon::FOLDER_OPEN.with("Open profile…"), enabled)
                .clicked()
            {
                actions.push(Action::ImportProfile);
            }
        });
        ui.add_space(8.0);
        widgets::divider(ui);
        ui.add_space(8.0);
        ui.label(RichText::new("Built-in profiles").font(semibold(14.0)));

        let recommended = m
            .catalog
            .iter()
            .filter(|t| t.level == Level::Recommended)
            .count();
        let limited: Vec<&Tweak> = m
            .catalog
            .iter()
            .filter(|t| t.level == Level::Limited)
            .collect();

        builtin_row(
            ui,
            "Recommended",
            &format!(
                "{recommended} settings that are safe for everyone: tracking, ads and suggestions off. Nothing you use stops working."
            ),
            p.good,
            enabled,
            || actions.push(Action::PreviewProfile(Profile::recommended(m.catalog))),
        );
        if !limited.is_empty() {
            let examples: Vec<&str> = limited.iter().take(3).map(|t| t.title).collect();
            let more = limited.len().saturating_sub(examples.len());
            let mut text = format!(
                "Recommended plus {} Limited settings. These also switch off things some people use, for example: {}",
                limited.len(),
                examples.join("; ")
            );
            if more > 0 {
                text.push_str(&format!("; and {more} more."));
            } else {
                text.push('.');
            }
            let all: Vec<&str> = limited.iter().map(|t| t.title).collect();
            let hover = format!("Also switched off:\n• {}", all.join("\n• "));
            let mut clicked = false;
            builtin_row(ui, "Strict", &text, p.warn, enabled, || clicked = true);
            ui.label(
                RichText::new(Icon::INFO.with("Hover to see everything Strict switches off"))
                    .size(12.0)
                    .color(p.faint),
            )
            .on_hover_text(hover);
            if clicked {
                actions.push(Action::PreviewProfile(strict(m.catalog)));
            }
        }
    });
}

fn builtin_row(
    ui: &mut Ui,
    name: &str,
    text: &str,
    color: egui::Color32,
    enabled: bool,
    on_click: impl FnOnce(),
) {
    let p = pal(ui);
    ui.add_space(4.0);
    Frame::new()
        .fill(p.bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::dot(ui, color);
                ui.label(RichText::new(name).font(semibold(14.5)));
            });
            ui.label(RichText::new(text).size(12.5).color(p.muted));
            ui.add_space(4.0);
            if widgets::ghost_button_enabled(ui, &format!("Preview {name}…"), enabled).clicked() {
                on_click();
            }
        });
}

fn report_card(ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
    let p = pal(ui);
    widgets::card(ui, |ui| {
        card_title(ui, Icon::DOCUMENT, "Report");
        muted(
            ui,
            "A plain-text report of this PC: the privacy score, every setting and its state, the apps PrivacyForge removed, and the history of changes.",
        );
        ui.add_space(8.0);
        if m.loaded() {
            let s = m.summary();
            let score_color = if s.score >= 80 {
                p.good
            } else if s.score >= 50 {
                p.warn
            } else {
                p.danger
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 28.0;
                widgets::stat(ui, &s.score.to_string(), "privacy score", Some(score_color));
                widgets::stat(ui, &s.private.to_string(), "private", Some(p.good));
                widgets::stat(
                    ui,
                    &(s.not_private + s.partial).to_string(),
                    "not private yet",
                    None,
                );
                widgets::stat(
                    ui,
                    &m.journal.ids_all().len().to_string(),
                    "changes in place",
                    None,
                );
            });
            if s.recommended_open > 0 {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!(
                        "{} recommended setting{} not private yet.",
                        s.recommended_open,
                        if s.recommended_open == 1 {
                            " is"
                        } else {
                            "s are"
                        }
                    ))
                    .size(12.5)
                    .color(p.muted),
                );
            }
        } else {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(p.accent));
                ui.label(RichText::new("Reading settings…").color(p.muted));
            });
        }
        ui.add_space(8.0);
        buttons(ui, |ui| {
            if widgets::primary_button(ui, &Icon::EXPORT.with("Save report…"), m.loaded()).clicked()
            {
                actions.push(Action::ExportReport);
            }
        });
    });
}

fn preferences_card(ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
    let p = pal(ui);
    widgets::card(ui, |ui| {
        card_title(ui, Icon::SETTINGS, "Preferences");
        let current = match m.settings.theme {
            ThemeChoice::Dark => 0,
            ThemeChoice::Light => 1,
            ThemeChoice::System => 2,
        };
        widgets::setting_row(ui, "Theme", "", |ui| {
            // Right-to-left: `segmented` keeps the options in reading order.
            if let Some(i) = widgets::segmented(ui, &["Dark", "Light", "System"], current) {
                actions.push(Action::SetTheme(match i {
                    0 => ThemeChoice::Dark,
                    1 => ThemeChoice::Light,
                    _ => ThemeChoice::System,
                }));
            }
        });
        widgets::setting_row(
            ui,
            "Make a restore point before applying",
            "Needs administrator rights; Windows allows one restore point per day by default.",
            |ui| {
                let on = m.settings.restore_point;
                if widgets::toggle(ui, on, true).clicked() {
                    actions.push(Action::SetRestorePoint(!on));
                }
            },
        );
        ui.add_space(4.0);
        widgets::divider(ui);
        ui.add_space(8.0);
        ui.label(RichText::new("Data folder").size(14.0));
        ui.label(
            RichText::new("The undo history, settings and saved files live here.")
                .size(12.0)
                .color(p.muted),
        );
        if m.demo {
            ui.label(
                RichText::new("(demo: nothing is saved)")
                    .size(12.5)
                    .color(p.faint),
            );
        } else {
            let path = m.data_dir.display().to_string();
            ui.add(
                egui::Label::new(RichText::new(&path).monospace().size(12.0).color(p.faint)).wrap(),
            );
        }
        ui.add_space(4.0);
        buttons(ui, |ui| {
            if !m.demo && widgets::ghost_button(ui, &Icon::FOLDER.with("Open folder")).clicked() {
                actions.push(Action::Open(m.data_dir.display().to_string()));
            }
            if widgets::ghost_button(ui, &Icon::INFO.with("About PrivacyForge")).clicked() {
                actions.push(Action::About);
            }
        });
    });
}

fn cli_card(ui: &mut Ui) {
    let p = pal(ui);
    widgets::card(ui, |ui| {
        card_title(ui, Icon::LIST, "Command line");
        muted(ui, "For scripts and setting up several PCs:");
        ui.add_space(4.0);
        for (cmd, what) in [
            (
                "PrivacyForge.exe --report [--out file]",
                "Print the report, or save it to a file.",
            ),
            (
                "PrivacyForge.exe --apply-profile <file> [--dry-run]",
                "Apply a profile; --dry-run only lists the changes.",
            ),
            (
                "PrivacyForge.exe --demo",
                "Open with invented data. Nothing on the PC is read or changed.",
            ),
        ] {
            Frame::new()
                .fill(p.bg)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(RichText::new(cmd).monospace().size(12.5).color(p.text))
                            .wrap(),
                    );
                });
            ui.label(RichText::new(what).size(12.0).color(p.muted));
            ui.add_space(2.0);
        }
    });
}
