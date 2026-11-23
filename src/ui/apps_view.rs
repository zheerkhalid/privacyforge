//! Built-in apps: the Store apps that came with Windows, with advice on
//! which ones are safe to remove. Removing and reinstalling always goes
//! through the preview dialog.

use super::app::{page_header, Action, Model};
use super::theme::{pal, regular, semibold, Icon};
use super::widgets;
use crate::apps::{Advice, AppRow};
use eframe::egui::{
    self, pos2, vec2, Align, Color32, CornerRadius, Layout, Margin, Rect, RichText, Sense, Ui,
    UiBuilder,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    Suggested,
    Removable,
    Removed,
}

#[derive(Default)]
pub struct AppsState {
    filter: Filter,
    search: String,
    /// Package names marked for removal.
    selected: BTreeSet<String>,
    show_protected: bool,
}

const ROW_H: f32 = 58.0;
const BAR_H: f32 = 64.0;

fn advice_badge(ui: &Ui, advice: Option<Advice>) -> (&'static str, Color32) {
    let p = pal(ui);
    match advice {
        Some(Advice::Remove) => ("Suggested to remove", p.warn),
        Some(Advice::Optional) => ("Optional", p.info),
        Some(Advice::Keep) => ("Useful, keep", p.good),
        None => ("Other app", p.faint),
    }
}

fn advice_rank(advice: Option<Advice>) -> u8 {
    match advice {
        Some(Advice::Remove) => 0,
        Some(Advice::Optional) => 1,
        Some(Advice::Keep) => 2,
        None => 3,
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A Store search link for an app that is no longer installed (its package
/// family name is not known any more).
fn store_search_link(query: &str) -> String {
    let mut q = String::new();
    for b in query.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            q.push(b as char);
        } else {
            q.push_str(&format!("%{b:02X}"));
        }
    }
    format!("ms-windows-store://search/?query={q}")
}

/// A small clickable text in the accent colour.
fn link(ui: &mut Ui, text: &str) -> egui::Response {
    let p = pal(ui);
    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(p.accent)).sense(Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Width of a badge as `widgets::paint_badge` draws it.
fn badge_width(ui: &Ui, text: &str) -> f32 {
    ui.fonts(|f| {
        f.layout_no_wrap(text.to_string(), semibold(11.5), Color32::WHITE)
            .size()
            .x
    }) + 14.0
}

fn row_background(ui: &Ui, rect: Rect, selected: bool, hovered: bool) {
    let p = pal(ui);
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.selected);
    } else if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.hover);
    }
}

impl AppsState {
    pub fn ui(&mut self, ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
        let p = pal(ui);
        page_header(
            ui,
            "Built-in apps",
            "Apps that came with Windows. Removing one only removes it for your account; most can be put back.",
            |ui| {
                if widgets::ghost_button(ui, &Icon::REFRESH.with("Refresh")).clicked() {
                    actions.push(Action::RefreshApps);
                }
            },
        );
        let rows: &[AppRow] = match &m.apps {
            None => {
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    ui.add(egui::Spinner::new().size(32.0).color(p.accent));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Listing apps…").color(p.muted));
                });
                return;
            }
            Some(Err(e)) => {
                widgets::empty_state(
                    ui,
                    Icon::WARNING,
                    p.danger,
                    "The apps could not be listed",
                    &format!("{e}\n\nTry Refresh in a moment."),
                );
                return;
            }
            Some(Ok(rows)) => rows,
        };

        // Forget selections of apps that are gone or may not be removed.
        self.selected
            .retain(|name| rows.iter().any(|r| !r.protected && &r.app.name == name));

        let removed = m.removed_apps();
        let suggested_n = rows
            .iter()
            .filter(|r| !r.protected && r.advice == Some(Advice::Remove))
            .count();
        let removable_n = rows.iter().filter(|r| !r.protected).count();

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(format!("{}  Search apps", Icon::SEARCH.glyph()))
                    .desired_width(240.0)
                    .margin(Margin::symmetric(10, 7)),
            );
            for (f, label, n) in [
                (Filter::Suggested, "Suggested to remove", suggested_n),
                (Filter::Removable, "All removable", removable_n),
                (Filter::Removed, "Removed by PrivacyForge", removed.len()),
            ] {
                if widgets::chip(ui, label, Some(n), self.filter == f).clicked() {
                    self.filter = f;
                }
            }
        });
        ui.add_space(4.0);
        let hint = match self.filter {
            Filter::Suggested => "Ads, promotions and extras most people never open.",
            Filter::Removable => {
                "Everything you can remove. Click a row to select it; nothing changes until you review it."
            }
            Filter::Removed => {
                "Apps PrivacyForge removed. Reinstall puts one back; the Store has the rest."
            }
        };
        ui.label(RichText::new(hint).size(12.5).color(p.muted));
        ui.add_space(4.0);

        let words: Vec<String> = self
            .search
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();

        let full = ui.available_rect_before_wrap();
        let list_rect = Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - BAR_H));
        let mut lui = ui.new_child(
            UiBuilder::new()
                .max_rect(list_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        match self.filter {
            Filter::Removed => self.removed_list(&mut lui, m, rows, &removed, &words, actions),
            _ => self.app_list(&mut lui, rows, &words),
        }

        let bar = Rect::from_min_max(pos2(full.left(), full.bottom() - BAR_H + 10.0), full.max);
        let mut bui = ui.new_child(
            UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::top_down(Align::Min)),
        );
        match self.filter {
            Filter::Removed => removed_bar(&mut bui, m, rows, &removed, actions),
            _ => self.selection_bar(&mut bui, m, rows, actions),
        }
        ui.allocate_rect(full, Sense::hover());
    }

    fn matches(words: &[String], friendly: &str, name: &str, description: &str) -> bool {
        if words.is_empty() {
            return true;
        }
        let hay = format!("{friendly} {name} {description}").to_lowercase();
        words.iter().all(|w| hay.contains(w.as_str()))
    }

    fn app_list(&mut self, ui: &mut Ui, rows: &[AppRow], words: &[String]) {
        let p = pal(ui);
        let mut shown: Vec<&AppRow> = rows
            .iter()
            .filter(|r| !r.protected)
            .filter(|r| self.filter != Filter::Suggested || r.advice == Some(Advice::Remove))
            .filter(|r| Self::matches(words, &r.friendly, &r.app.name, &r.description))
            .collect();
        shown.sort_by(|a, b| {
            advice_rank(a.advice)
                .cmp(&advice_rank(b.advice))
                .then_with(|| a.friendly.to_lowercase().cmp(&b.friendly.to_lowercase()))
        });
        let protected: Vec<&AppRow> = rows.iter().filter(|r| r.protected).collect();

        egui::ScrollArea::vertical()
            .id_salt("apps-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if shown.is_empty() {
                    if words.is_empty() && self.filter == Filter::Suggested {
                        widgets::empty_state(
                            ui,
                            Icon::CHECK,
                            p.good,
                            "Nothing left to remove",
                            "None of the apps PrivacyForge suggests removing are installed. \"All removable\" lists the rest.",
                        );
                    } else if words.is_empty() {
                        widgets::empty_state(
                            ui,
                            Icon::APPS,
                            p.muted,
                            "No removable apps",
                            "Every app on this PC is a protected part of Windows.",
                        );
                    } else {
                        widgets::empty_state(
                            ui,
                            Icon::SEARCH,
                            p.muted,
                            "No apps match",
                            "Try another word, or the \"All removable\" filter.",
                        );
                    }
                } else {
                    widgets::card_plain(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for r in &shown {
                            self.app_row(ui, r);
                        }
                    });
                }
                if !protected.is_empty() {
                    ui.add_space(8.0);
                    self.protected_note(ui, &protected);
                }
                ui.add_space(8.0);
            });
    }

    fn app_row(&mut self, ui: &mut Ui, r: &AppRow) {
        let p = pal(ui);
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
        let selected = self.selected.contains(&r.app.name);
        let hovered = resp.hovered();
        row_background(ui, rect, selected, hovered);

        let check = Rect::from_min_size(rect.left_top() + vec2(6.0, 0.0), vec2(26.0, ROW_H));
        widgets::paint_checkbox(ui, check, Some(selected), hovered);
        let icon =
            Rect::from_center_size(pos2(rect.left() + 56.0, rect.center().y), vec2(34.0, 34.0));
        widgets::program_icon(ui, icon, &r.friendly, None);

        let (badge_text, badge_color) = advice_badge(ui, r.advice);
        let right_w = (badge_width(ui, badge_text) + 12.0)
            .max(230.0)
            .min(w * 0.35);
        let x0 = rect.left() + 86.0;
        let x1 = rect.right() - right_w - 12.0;
        widgets::text_in(
            ui,
            Rect::from_min_max(pos2(x0, rect.top() + 8.0), pos2(x1, rect.top() + 29.0)),
            &r.friendly,
            semibold(14.5),
            p.text,
        );
        let description = if r.description.is_empty() {
            "No description."
        } else {
            r.description.as_str()
        };
        let cut = widgets::text_in(
            ui,
            Rect::from_min_max(pos2(x0, rect.top() + 30.0), pos2(x1, rect.top() + 50.0)),
            description,
            regular(12.5),
            p.muted,
        );

        let bw = badge_width(ui, badge_text);
        let badge_rect = Rect::from_min_max(
            pos2(rect.right() - 12.0 - bw, rect.top() + 9.0),
            pos2(rect.right() - 12.0, rect.top() + 29.0),
        );
        widgets::paint_badge(ui, badge_rect, badge_text, badge_color);
        widgets::text_in_right(
            ui,
            Rect::from_min_max(
                pos2(rect.right() - right_w, rect.top() + 31.0),
                pos2(rect.right() - 12.0, rect.top() + 50.0),
            ),
            &r.app.name,
            regular(11.5),
            p.faint,
        );

        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let resp = if cut {
            resp.on_hover_text(description)
        } else {
            resp
        };
        if resp.clicked() {
            if selected {
                self.selected.remove(&r.app.name);
            } else {
                self.selected.insert(r.app.name.clone());
            }
        }
    }

    fn protected_note(&mut self, ui: &mut Ui, protected: &[&AppRow]) {
        let p = pal(ui);
        widgets::card_plain(ui, |ui| {
            let w = ui.available_width();
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 34.0), Sense::click());
            if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(8), p.hover);
            }
            let chevron = if self.show_protected {
                Icon::CHEVRON_DOWN
            } else {
                Icon::CHEVRON_RIGHT
            };
            ui.painter().text(
                pos2(rect.left() + 16.0, rect.center().y),
                egui::Align2::CENTER_CENTER,
                chevron.glyph(),
                regular(11.0),
                p.muted,
            );
            ui.painter().text(
                pos2(rect.left() + 40.0, rect.center().y),
                egui::Align2::CENTER_CENTER,
                Icon::LOCK.glyph(),
                regular(13.0),
                p.faint,
            );
            widgets::text_in(
                ui,
                Rect::from_min_max(
                    pos2(rect.left() + 56.0, rect.top()),
                    pos2(rect.right() - 8.0, rect.bottom()),
                ),
                &format!(
                    "{} hidden (Store, app frameworks, system components)",
                    if protected.len() == 1 {
                        "1 protected part of Windows is".to_string()
                    } else {
                        format!("{} protected parts of Windows are", protected.len())
                    }
                ),
                regular(13.0),
                p.muted,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.show_protected = !self.show_protected;
            }
            if self.show_protected {
                ui.add_space(4.0);
                egui::Frame::new()
                    .inner_margin(Margin {
                        left: 56,
                        right: 8,
                        top: 0,
                        bottom: 6,
                    })
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "Windows needs these to work, so PrivacyForge never offers to remove them.",
                            )
                            .size(12.5)
                            .color(p.muted),
                        );
                        let mut names: Vec<&str> =
                            protected.iter().map(|r| r.friendly.as_str()).collect();
                        names.sort_by_key(|n| n.to_lowercase());
                        names.dedup();
                        ui.label(RichText::new(names.join(" · ")).size(12.0).color(p.faint));
                    });
            }
        });
    }

    fn removed_list(
        &mut self,
        ui: &mut Ui,
        m: &Model,
        rows: &[AppRow],
        removed: &[(String, String)],
        words: &[String],
        actions: &mut Vec<Action>,
    ) {
        let p = pal(ui);
        let shown: Vec<&(String, String)> = removed
            .iter()
            .filter(|(name, title)| Self::matches(words, title, name, ""))
            .collect();
        egui::ScrollArea::vertical()
            .id_salt("apps-removed")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if shown.is_empty() {
                    if words.is_empty() {
                        widgets::empty_state(
                            ui,
                            Icon::APPS,
                            p.muted,
                            "No apps removed yet",
                            "Apps you remove with PrivacyForge are listed here, so you can put them back.",
                        );
                    } else {
                        widgets::empty_state(
                            ui,
                            Icon::SEARCH,
                            p.muted,
                            "No apps match",
                            "Try another word.",
                        );
                    }
                    return;
                }
                widgets::card_plain(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (name, title) in shown {
                        let back = rows.iter().any(|r| &r.app.name == name);
                        removed_row(ui, m, name, title, back, actions);
                    }
                });
                ui.add_space(8.0);
            });
    }

    fn selection_bar(
        &mut self,
        ui: &mut Ui,
        m: &Model,
        rows: &[AppRow],
        actions: &mut Vec<Action>,
    ) {
        let p = pal(ui);
        let n = self.selected.len();
        let suggested: Vec<String> = rows
            .iter()
            .filter(|r| !r.protected && r.advice == Some(Advice::Remove))
            .map(|r| r.app.name.clone())
            .collect();
        let all_suggested = suggested.iter().all(|s| self.selected.contains(s));
        bar_frame(ui, n > 0, |ui| {
            widgets::button_row(ui, |ui| {
                if widgets::primary_button(ui, "Remove selected…", n > 0 && m.busy.is_none())
                    .clicked()
                {
                    actions.push(Action::PreviewRemoveApps(
                        self.selected.iter().cloned().collect(),
                    ));
                }
                if n > 0 && widgets::ghost_button(ui, "Clear").clicked() {
                    self.selected.clear();
                }
                if widgets::ghost_button_enabled(
                    ui,
                    "Select suggested",
                    !suggested.is_empty() && !all_suggested,
                )
                .clicked()
                {
                    self.selected.extend(suggested.iter().cloned());
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if n == 0 {
                        ui.label(
                            RichText::new("Click the apps you want to remove")
                                .size(13.5)
                                .color(p.muted),
                        );
                    } else {
                        ui.label(RichText::new(format!("{n} selected")).font(semibold(14.5)));
                        ui.label(
                            RichText::new("· removed for your account only")
                                .size(12.5)
                                .color(p.muted),
                        );
                    }
                });
            });
        });
    }
}

fn bar_frame(ui: &mut Ui, active: bool, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(
            1.0_f32,
            if active {
                p.accent.gamma_multiply(0.7)
            } else {
                p.border
            },
        ))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
}

fn removed_row(
    ui: &mut Ui,
    m: &Model,
    name: &str,
    title: &str,
    back: bool,
    actions: &mut Vec<Action>,
) {
    let p = pal(ui);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::hover());
    row_background(ui, rect, false, resp.hovered());
    let icon = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(34.0, 34.0));
    widgets::program_icon(ui, icon, title, None);
    let controls_w = 330.0_f32.min(w * 0.45);
    let x0 = rect.left() + 58.0;
    let x1 = rect.right() - controls_w - 8.0;
    widgets::text_in(
        ui,
        Rect::from_min_max(pos2(x0, rect.top() + 8.0), pos2(x1, rect.top() + 29.0)),
        title,
        semibold(14.5),
        p.text,
    );
    widgets::text_in(
        ui,
        Rect::from_min_max(pos2(x0, rect.top() + 30.0), pos2(x1, rect.top() + 50.0)),
        name,
        regular(11.5),
        p.faint,
    );
    let controls = Rect::from_min_max(
        pos2(rect.right() - controls_w, rect.top()),
        pos2(rect.right() - 10.0, rect.bottom()),
    );
    let mut cui = ui.new_child(
        UiBuilder::new()
            .max_rect(controls)
            .layout(Layout::right_to_left(Align::Center)),
    );
    cui.spacing_mut().item_spacing.x = 14.0;
    if back {
        cui.label(
            RichText::new(Icon::CHECK.with("Installed again"))
                .size(13.0)
                .color(p.good),
        )
        .on_hover_text("Windows or the Store has put this app back since.");
    } else {
        if widgets::ghost_button_enabled(&mut cui, "Reinstall", m.busy.is_none()).clicked() {
            actions.push(Action::PreviewReinstallApps(vec![name.to_string()]));
        }
        if link(&mut cui, "Open in Microsoft Store")
            .on_hover_text("Search for this app in the Microsoft Store")
            .clicked()
        {
            actions.push(Action::Open(store_search_link(title)));
        }
    }
}

fn removed_bar(
    ui: &mut Ui,
    m: &Model,
    rows: &[AppRow],
    removed: &[(String, String)],
    actions: &mut Vec<Action>,
) {
    let p = pal(ui);
    let missing: Vec<String> = removed
        .iter()
        .filter(|(name, _)| !rows.iter().any(|r| &r.app.name == name))
        .map(|(name, _)| name.clone())
        .collect();
    bar_frame(ui, false, |ui| {
        widgets::button_row(ui, |ui| {
            if widgets::primary_button(
                ui,
                "Reinstall all…",
                !missing.is_empty() && m.busy.is_none(),
            )
            .clicked()
            {
                actions.push(Action::PreviewReinstallApps(missing.clone()));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let text = if missing.is_empty() {
                    "Nothing to put back".to_string()
                } else {
                    format!(
                        "{} removed by PrivacyForge",
                        plural(missing.len(), "app", "apps")
                    )
                };
                ui.label(RichText::new(text).size(13.5).color(p.muted));
            });
        });
    });
}
