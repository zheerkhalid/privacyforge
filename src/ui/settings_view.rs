//! Privacy settings by category: each with an explanation, its state read
//! from the PC, its level, and a switch. Switches only mark changes; they are
//! made together after a preview.

use super::app::{page_header, Action, Model};
use super::overview::category_glyph;
use super::theme::{pal, regular, semibold, Icon};
use super::widgets;
use crate::engine::{Side, State};
use crate::model::{Category, Level, Tweak};
use eframe::egui::{
    self, vec2, Align, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Ui,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    NotPrivate,
    Changed,
    Reverted,
}

#[derive(Default)]
pub struct SettingsState {
    /// `None` = all categories.
    pub category: Option<Category>,
    pub search: String,
    pub filter: Filter,
    /// Settings whose details are open.
    pub expanded: BTreeSet<String>,
    /// Switches flipped but not applied yet.
    pub pending: BTreeMap<&'static str, Side>,
}

fn level_color(ui: &Ui, level: Level) -> egui::Color32 {
    let p = pal(ui);
    match level {
        Level::Recommended => p.good,
        Level::Limited => p.warn,
        Level::NotRecommended => p.danger,
    }
}

impl SettingsState {
    fn matches(&self, m: &Model, t: &Tweak, words: &[String]) -> bool {
        if let Some(c) = self.category {
            if t.category != c {
                return false;
            }
        }
        if !words.is_empty() {
            let hay = t.haystack();
            if !words.iter().all(|w| hay.contains(w.as_str())) {
                return false;
            }
        }
        let state = m.status(t.id).map(|s| s.state);
        match self.filter {
            Filter::All => true,
            Filter::NotPrivate => matches!(state, Some(State::NotPrivate | State::Partial)),
            Filter::Changed => m.journal.is_changed(t.id),
            Filter::Reverted => m.reverted.iter().any(|r| r.tweak == t.id),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
        let p = pal(ui);
        page_header(
            ui,
            "Privacy settings",
            "Flip the switches you want, then review and apply them together. Nothing changes until then.",
            |ui| {
                if widgets::ghost_button(ui, &Icon::REFRESH.with("Read again")).clicked() {
                    actions.push(Action::Refresh);
                }
            },
        );
        if !m.loaded() {
            ui.vertical_centered(|ui| {
                ui.add_space(120.0);
                ui.add(egui::Spinner::new().size(32.0).color(p.accent));
            });
            return;
        }
        let words: Vec<String> = self
            .search
            .to_lowercase()
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        let full = ui.available_rect_before_wrap();
        let bar_h = if self.pending.is_empty() { 0.0 } else { 62.0 };
        let left_w = 226.0;

        // Category list on the left.
        let left = egui::Rect::from_min_size(full.min, vec2(left_w, full.height() - bar_h));
        let mut lui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left)
                .layout(Layout::top_down(Align::Min)),
        );
        lui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical()
            .id_salt("cats")
            .auto_shrink([false, false])
            .show(&mut lui, |ui| {
                let mut entries: Vec<(Option<Category>, String, usize)> = vec![(
                    None,
                    "All settings".into(),
                    m.statuses
                        .iter()
                        .filter(|s| matches!(s.state, State::NotPrivate | State::Partial))
                        .count(),
                )];
                for c in Category::ALL {
                    if !m.catalog.iter().any(|t| t.category == c) {
                        continue;
                    }
                    let open = m
                        .catalog
                        .iter()
                        .zip(&m.statuses)
                        .filter(|(t, s)| {
                            t.category == c && matches!(s.state, State::NotPrivate | State::Partial)
                        })
                        .count();
                    entries.push((Some(c), c.title().into(), open));
                }
                for (c, title, open) in entries {
                    let active = self.category == c;
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(left_w - 12.0, 34.0), Sense::click());
                    if active {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(8), p.selected);
                    } else if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(8), p.hover);
                    }
                    let glyph = c.map(category_glyph).unwrap_or(Icon::LIST.glyph());
                    ui.painter().text(
                        rect.left_center() + vec2(16.0, 0.0),
                        egui::Align2::CENTER_CENTER,
                        glyph,
                        regular(14.0),
                        if active { p.accent } else { p.muted },
                    );
                    widgets::text_in(
                        ui,
                        egui::Rect::from_min_max(
                            rect.left_top() + vec2(34.0, 0.0),
                            egui::pos2(rect.right() - 34.0, rect.bottom()),
                        ),
                        &title,
                        if active {
                            semibold(13.5)
                        } else {
                            regular(13.5)
                        },
                        if active { p.text } else { p.muted },
                    );
                    if open > 0 {
                        widgets::text_in_right(
                            ui,
                            egui::Rect::from_min_max(
                                egui::pos2(rect.right() - 34.0, rect.top()),
                                egui::pos2(rect.right() - 10.0, rect.bottom()),
                            ),
                            &open.to_string(),
                            regular(12.0),
                            p.warn,
                        );
                    }
                    if resp.clicked() {
                        self.category = c;
                    }
                }
            });

        // The list on the right.
        let right = egui::Rect::from_min_max(
            egui::pos2(full.left() + left_w + 14.0, full.top()),
            egui::pos2(full.right(), full.bottom() - bar_h),
        );
        let mut rui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right)
                .layout(Layout::top_down(Align::Min)),
        );
        self.list(&mut rui, m, actions, &words);

        // The pending bar.
        if !self.pending.is_empty() {
            let bar = egui::Rect::from_min_max(
                egui::pos2(full.left(), full.bottom() - bar_h + 10.0),
                full.max,
            );
            let mut bui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.pending_bar(&mut bui, m, actions);
        }
        ui.allocate_rect(full, Sense::hover());
    }

    fn list(&mut self, ui: &mut Ui, m: &Model, actions: &mut Vec<Action>, words: &[String]) {
        let p = pal(ui);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(format!("{}  Search all settings", Icon::SEARCH.glyph()))
                    .desired_width(240.0)
                    .margin(Margin::symmetric(10, 7)),
            );
            let reverted = m.reverted_ids().len();
            let changed = m
                .catalog
                .iter()
                .filter(|t| m.journal.is_changed(t.id))
                .count();
            let open = m
                .statuses
                .iter()
                .filter(|s| matches!(s.state, State::NotPrivate | State::Partial))
                .count();
            for (f, label, n) in [
                (Filter::All, "All", None),
                (Filter::NotPrivate, "Not private", Some(open)),
                (Filter::Changed, "Changed", Some(changed)),
                (Filter::Reverted, "Put back by Windows", Some(reverted)),
            ] {
                if f == Filter::Reverted && reverted == 0 && self.filter != Filter::Reverted {
                    continue;
                }
                if widgets::chip(ui, label, n, self.filter == f).clicked() {
                    self.filter = f;
                }
            }
        });
        ui.add_space(6.0);
        if let Some(c) = self.category {
            ui.label(RichText::new(c.blurb()).color(p.muted));
            ui.add_space(4.0);
        }
        let shown: Vec<&'static Tweak> = m
            .catalog
            .iter()
            .filter(|t| self.matches(m, t, words))
            .collect();
        if shown.is_empty() {
            widgets::empty_state(
                ui,
                Icon::SEARCH,
                p.muted,
                "No settings match",
                "Try another word, another category, or the All filter.",
            );
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("settings-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for t in shown {
                    self.row(ui, m, t, actions);
                    ui.add_space(6.0);
                }
            });
    }

    fn row(&mut self, ui: &mut Ui, m: &Model, t: &'static Tweak, actions: &mut Vec<Action>) {
        let p = pal(ui);
        let status = m.status(t.id);
        let state = status.map(|s| s.state).unwrap_or(State::NotApplicable);
        let pending = self.pending.get(t.id).copied();
        let reverted = m.reverted.iter().any(|r| r.tweak == t.id);
        let changed = m.journal.is_changed(t.id);
        let on = match pending {
            Some(side) => side == Side::Private,
            None => state == State::Private,
        };
        let expanded = self.expanded.contains(t.id);
        let fill = if pending.is_some() {
            p.accent.gamma_multiply(0.07)
        } else {
            p.card
        };
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(
                1.0_f32,
                if pending.is_some() {
                    p.accent.gamma_multiply(0.6)
                } else {
                    p.border
                },
            ))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w - 70.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new(t.title).font(semibold(15.0)));
                            widgets::badge(ui, t.level.label(), level_color(ui, t.level));
                            if t.needs_admin() {
                                widgets::badge(ui, "Whole PC", p.info)
                                    .on_hover_text("Changes a machine-wide setting: needs administrator permission.");
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (text, color) = match state {
                                State::Private => (Icon::CHECK.with("Private"), p.good),
                                State::Partial => (Icon::WARNING.with("Partly private"), p.warn),
                                State::NotPrivate => ("Not private".to_string(), p.muted),
                                State::NotApplicable => ("Not on this PC".to_string(), p.faint),
                            };
                            ui.label(RichText::new(text).size(12.5).color(color));
                            if reverted {
                                widgets::badge(ui, "Put back by Windows", p.danger);
                            } else if changed {
                                widgets::badge(ui, "Changed by PrivacyForge", p.accent);
                            }
                            if let Some(side) = pending {
                                widgets::badge(
                                    ui,
                                    match side {
                                        Side::Private => "Will be made private",
                                        Side::Default => "Will go back to the Windows default",
                                    },
                                    p.accent,
                                );
                            }
                        });
                        ui.label(RichText::new(t.explain).color(p.muted));
                        if !t.caveat.is_empty() {
                            ui.label(
                                RichText::new(Icon::INFO.with(t.caveat))
                                    .size(12.5)
                                    .color(level_color(ui, t.level)),
                            );
                        }
                        let details = if expanded {
                            Icon::CHEVRON_DOWN.with("Hide details")
                        } else {
                            Icon::CHEVRON_RIGHT.with("What exactly changes")
                        };
                        if ui
                            .add(
                                egui::Label::new(RichText::new(details).size(12.5).color(p.accent))
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            if expanded {
                                self.expanded.remove(t.id);
                            } else {
                                self.expanded.insert(t.id.to_string());
                            }
                        }
                        if expanded {
                            details_ui(ui, m, t, actions);
                        }
                    });
                    let enabled = state != State::NotApplicable && m.busy.is_none();
                    let resp = widgets::toggle(ui, on, enabled);
                    if resp.clicked() && enabled {
                        match pending {
                            Some(_) => {
                                self.pending.remove(t.id);
                            }
                            None => {
                                let side = if state == State::Private {
                                    Side::Default
                                } else {
                                    Side::Private
                                };
                                self.pending.insert(t.id, side);
                            }
                        }
                    }
                });
            });
    }

    fn pending_bar(&mut self, ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
        let p = pal(ui);
        let n = self.pending.len();
        let admin = self
            .pending
            .keys()
            .filter_map(|id| m.catalog.iter().find(|t| t.id == *id))
            .filter(|t| t.needs_admin())
            .count();
        Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.accent.gamma_multiply(0.7)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::button_row(ui, |ui| {
                    if widgets::primary_button(ui, "Review and apply…", m.busy.is_none()).clicked() {
                        let list: Vec<(&'static str, Side)> =
                            self.pending.iter().map(|(k, v)| (*k, *v)).collect();
                        actions.push(Action::PreviewTweaks(
                            list,
                            format!("Apply {n} setting{}", if n == 1 { "" } else { "s" }),
                        ));
                        self.pending.clear();
                    }
                    if widgets::ghost_button(ui, "Clear").clicked() {
                        self.pending.clear();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{n} setting{} marked",
                                if n == 1 { "" } else { "s" }
                            ))
                            .font(semibold(14.5)),
                        );
                        if admin > 0 && !m.admin {
                            ui.label(
                                RichText::new(format!(
                                    "· {admin} change the whole PC (Windows will ask for permission)"
                                ))
                                .size(12.5)
                                .color(p.muted),
                            );
                        }
                    });
                });
            });
    }
}

fn details_ui(ui: &mut Ui, m: &Model, t: &'static Tweak, actions: &mut Vec<Action>) {
    let p = pal(ui);
    let Some(status) = m.status(t.id) else { return };
    Frame::new()
        .fill(p.bg)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (op, st) in t.ops.iter().zip(&status.ops) {
                ui.label(
                    RichText::new(st.target.describe())
                        .monospace()
                        .size(12.0)
                        .color(p.muted),
                );
                let line = if st.missing {
                    "Not installed on this PC: skipped.".to_string()
                } else {
                    format!(
                        "Now: {}   ·   Private: {}   ·   Windows default: {}",
                        st.current.describe(),
                        op.private_snap().describe(),
                        op.default_snap().describe()
                    )
                };
                ui.label(RichText::new(line).size(12.5).color(if st.private {
                    p.good
                } else {
                    p.text
                }));
                ui.add_space(2.0);
            }
            if let Some(e) = &status.error {
                ui.label(
                    RichText::new(format!("Could not read everything: {e}"))
                        .size(12.5)
                        .color(p.danger),
                );
            }
            if t.min_build > 0 && m.build > 0 && m.build < t.min_build {
                ui.label(
                    RichText::new(format!(
                        "Needs Windows build {} or later; this PC has {}.",
                        t.min_build, m.build
                    ))
                    .size(12.5)
                    .color(p.faint),
                );
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let ids = m.journal.ids_of_tweak(t.id);
                if !ids.is_empty()
                    && widgets::ghost_button(ui, &Icon::UNDO.with("Undo PrivacyForge's change"))
                        .clicked()
                {
                    actions.push(Action::PreviewUndo(ids, format!("Undo: {}", t.title)));
                }
                if status.state != State::NotApplicable
                    && widgets::ghost_button(ui, "Restore the Windows default").clicked()
                {
                    actions.push(Action::PreviewTweaks(
                        vec![(t.id, Side::Default)],
                        format!("Windows default: {}", t.title),
                    ));
                }
            });
        });
}
