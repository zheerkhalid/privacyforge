//! Undo & history: every change PrivacyForge made, newest first, grouped by
//! the "Apply" that made it, with the value it replaced. Settings Windows put
//! back are shown at the top so they can be re-applied.

use super::app::{page_header, Action, Model};
use super::theme::{pal, regular, semibold, Icon};
use super::widgets;
use crate::journal::{Batch, Entry};
use crate::sys::format_time;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Rect,
    RichText, Sense, Stroke, Ui, UiBuilder,
};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct HistoryState {
    /// Batches whose open/closed state differs from the default (only the
    /// newest batch starts open).
    toggled: BTreeSet<u64>,
}

const ENTRY_H: f32 = 64.0;
const REVERTED_H: f32 = 64.0;

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A right-to-left strip of controls at a fixed place in a hand-painted row.
fn controls(ui: &mut Ui, rect: Rect) -> Ui {
    ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
    )
}

impl HistoryState {
    pub fn ui(&mut self, ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
        let p = pal(ui);
        let all = m.journal.ids_all();
        page_header(
            ui,
            "Undo & history",
            "Every change PrivacyForge made, with the value it replaced. Undo any of it at any time.",
            |ui| {
                if widgets::danger_button(
                    ui,
                    &Icon::UNDO.with("Undo everything"),
                    !all.is_empty() && m.busy.is_none(),
                )
                .clicked()
                {
                    actions.push(Action::PreviewUndo(all.clone(), "Undo everything".into()));
                }
            },
        );
        if m.journal.entries.is_empty() && m.reverted.is_empty() {
            widgets::empty_state(
                ui,
                Icon::HISTORY,
                p.accent,
                "Nothing changed yet",
                "When you apply settings or remove apps, every change is listed here with the value it replaced, so you can undo it at any time.",
            );
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("history-page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !m.reverted.is_empty() {
                    reverted_card(ui, m, actions);
                    ui.add_space(12.0);
                } else if !all.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(
                                Icon::CHECK
                                    .with("Every change PrivacyForge made is still in place."),
                            )
                            .color(p.good),
                        );
                    });
                    ui.add_space(8.0);
                }
                let mut batches: Vec<&Batch> = m.journal.batches.iter().collect();
                batches.sort_by(|a, b| b.time.cmp(&a.time).then(b.id.cmp(&a.id)));
                let newest = batches.first().map(|b| b.id);
                for b in batches {
                    let open = (Some(b.id) == newest) != self.toggled.contains(&b.id);
                    if self.batch_card(ui, m, b, open, actions) && !self.toggled.remove(&b.id) {
                        self.toggled.insert(b.id);
                    }
                    ui.add_space(8.0);
                }
                ui.add_space(8.0);
            });
    }

    /// Returns true when the header was clicked (open/close).
    fn batch_card(
        &mut self,
        ui: &mut Ui,
        m: &Model,
        b: &Batch,
        open: bool,
        actions: &mut Vec<Action>,
    ) -> bool {
        let p = pal(ui);
        let entries: Vec<&Entry> = m.journal.entries_of_batch(b.id);
        let undone = entries.iter().filter(|e| e.undone).count();
        let active_ids = m.journal.ids_of_batch(b.id);
        let mut clicked = false;
        widgets::card_plain(ui, |ui| {
            let w = ui.available_width();
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 48.0), Sense::click());
            if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(8), p.hover);
            }
            let chevron = if open {
                Icon::CHEVRON_DOWN
            } else {
                Icon::CHEVRON_RIGHT
            };
            ui.painter().text(
                pos2(rect.left() + 16.0, rect.center().y),
                Align2::CENTER_CENTER,
                chevron.glyph(),
                regular(11.0),
                p.muted,
            );
            let buttons_w = 150.0;
            let x0 = rect.left() + 34.0;
            let x1 = rect.right() - buttons_w;
            // Title on the first line, details on the second.
            widgets::text_in(
                ui,
                Rect::from_min_max(pos2(x0, rect.top() + 4.0), pos2(x1, rect.top() + 25.0)),
                &b.label,
                semibold(14.5),
                if active_ids.is_empty() {
                    p.muted
                } else {
                    p.text
                },
            );
            let mut detail = format!(
                "{}  ·  {}",
                format_time(b.time),
                plural(entries.len(), "change", "changes")
            );
            if undone > 0 {
                if undone == entries.len() {
                    detail.push_str("  ·  all undone");
                } else {
                    detail.push_str(&format!("  ·  {undone} undone"));
                }
            }
            let detail_galley =
                widgets::elided(ui, &detail, regular(12.5), p.muted, (x1 - x0).max(40.0));
            let detail_w = detail_galley.size().x;
            ui.painter()
                .galley(pos2(x0, rect.top() + 26.0), detail_galley, p.muted);
            if b.restore_point {
                let bx = x0 + detail_w + 10.0;
                if bx + 150.0 < x1 {
                    widgets::paint_badge(
                        ui,
                        Rect::from_min_max(
                            pos2(bx, rect.top() + 26.0),
                            pos2(x1, rect.top() + 44.0),
                        ),
                        "restore point made first",
                        p.info,
                    );
                }
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                clicked = true;
            }
            let mut cui = controls(
                ui,
                Rect::from_min_max(
                    pos2(x1, rect.top()),
                    pos2(rect.right() - 8.0, rect.bottom()),
                ),
            );
            if active_ids.is_empty() {
                cui.label(RichText::new("Undone").size(13.0).color(p.faint));
            } else if widgets::ghost_button_enabled(
                &mut cui,
                &Icon::UNDO.with("Undo this"),
                m.busy.is_none(),
            )
            .clicked()
            {
                actions.push(Action::PreviewUndo(
                    active_ids.clone(),
                    format!("Undo: {}", b.label),
                ));
            }

            if open {
                ui.add_space(2.0);
                widgets::divider(ui);
                ui.add_space(2.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                if entries.is_empty() {
                    ui.label(RichText::new("No changes recorded.").color(p.faint));
                }
                for e in &entries {
                    entry_row(ui, m, e, actions);
                }
            }
        });
        clicked
    }
}

fn entry_row(ui: &mut Ui, m: &Model, e: &Entry, actions: &mut Vec<Action>) {
    let p = pal(ui);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, ENTRY_H), Sense::hover());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.hover);
    }
    let x0 = rect.left() + 34.0;
    let x1 = rect.right() - 96.0;
    let title_color = if e.undone { p.muted } else { p.text };
    let title_galley = widgets::elided(
        ui,
        &e.title,
        semibold(13.5),
        title_color,
        (x1 - x0 - 80.0).max(40.0),
    );
    let tw = title_galley.size().x;
    ui.painter()
        .galley(pos2(x0, rect.top() + 6.0), title_galley, title_color);
    if e.undone {
        widgets::paint_badge(
            ui,
            Rect::from_min_max(
                pos2(x0 + tw + 8.0, rect.top() + 6.0),
                pos2(x1, rect.top() + 26.0),
            ),
            "Undone",
            p.faint,
        );
    }
    let target = e.target.describe();
    let target_cut = widgets::text_in(
        ui,
        Rect::from_min_max(pos2(x0, rect.top() + 25.0), pos2(x1, rect.top() + 42.0)),
        &target,
        mono(11.5),
        p.faint,
    );
    let change = format!("{}  →  {}", e.before.describe(), e.after.describe());
    let change_cut = widgets::text_in(
        ui,
        Rect::from_min_max(pos2(x0, rect.top() + 42.0), pos2(x1, rect.top() + 60.0)),
        &change,
        regular(12.5),
        if e.undone { p.faint } else { p.muted },
    );
    if target_cut || change_cut {
        resp.on_hover_text(format!("{target}\n{change}"));
    }
    if !e.undone {
        let mut cui = controls(
            ui,
            Rect::from_min_max(
                pos2(x1, rect.top()),
                pos2(rect.right() - 12.0, rect.bottom()),
            ),
        );
        let enabled = m.busy.is_none();
        let color = if enabled { p.accent } else { p.faint };
        let r = cui
            .add(
                egui::Label::new(
                    RichText::new(Icon::UNDO.with("Undo"))
                        .size(13.0)
                        .color(color),
                )
                .sense(Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Put back the value it replaced");
        if r.clicked() && enabled {
            actions.push(Action::PreviewUndo(
                vec![e.id],
                format!("Undo: {}", e.title),
            ));
        }
    }
}

fn reverted_card(ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
    let p = pal(ui);
    let settings: BTreeSet<&str> = m.reverted.iter().map(|r| r.tweak.as_str()).collect();
    let n = settings.len();
    Frame::new()
        .fill(p.warn.gamma_multiply(0.06))
        .stroke(Stroke::new(1.0_f32, p.warn.gamma_multiply(0.7)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(Icon::WARNING.glyph())
                        .font(regular(18.0))
                        .color(p.warn),
                );
                ui.label(
                    RichText::new(format!(
                        "Windows put {} back",
                        plural(n, "setting", "settings")
                    ))
                    .font(semibold(16.0)),
                );
            });
            ui.label(
                RichText::new(
                    "This usually happens after a big Windows update. PrivacyForge can set them again; you will see every change first.",
                )
                .color(p.muted),
            );
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for item in &m.reverted {
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(vec2(w, REVERTED_H), Sense::hover());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(8), p.hover);
                }
                let x0 = rect.left() + 10.0;
                let x1 = rect.right() - 120.0;
                widgets::text_in(
                    ui,
                    Rect::from_min_max(pos2(x0, rect.top() + 4.0), pos2(x1, rect.top() + 24.0)),
                    &item.title,
                    semibold(13.5),
                    p.text,
                );
                let target = item.target.describe();
                let a = widgets::text_in(
                    ui,
                    Rect::from_min_max(pos2(x0, rect.top() + 24.0), pos2(x1, rect.top() + 41.0)),
                    &target,
                    mono(11.5),
                    p.faint,
                );
                let line = format!(
                    "Now {}, PrivacyForge set {}",
                    item.found.describe(),
                    item.expected.describe()
                );
                let b = widgets::text_in(
                    ui,
                    Rect::from_min_max(pos2(x0, rect.top() + 41.0), pos2(x1, rect.top() + 60.0)),
                    &line,
                    regular(12.5),
                    p.warn,
                );
                if a || b {
                    resp.on_hover_text(format!("{target}\n{line}"));
                }
                let mut cui = controls(
                    ui,
                    Rect::from_min_max(pos2(x1, rect.top()), pos2(rect.right() - 6.0, rect.bottom())),
                );
                if widgets::ghost_button_enabled(&mut cui, "Re-apply", m.busy.is_none()).clicked() {
                    actions.push(Action::PreviewReapply(vec![item.clone()]));
                }
            }
            ui.add_space(8.0);
            widgets::button_row(ui, |ui| {
                if widgets::primary_button(ui, "Re-apply all", m.busy.is_none()).clicked() {
                    actions.push(Action::PreviewReapply(Vec::new()));
                }
            });
        });
}
