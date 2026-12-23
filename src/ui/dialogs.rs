//! The preview dialog every change goes through, and the result dialog shown
//! when something did not work.

use super::app::{group_key, App};
use super::theme::{pal_ctx, semibold, Icon};
use super::widgets;
use crate::engine::Change;
use eframe::egui::{self, vec2, RichText, ScrollArea};

/// Changes grouped by setting (or app), in plan order.
fn groups(changes: &[Change]) -> Vec<(String, Vec<&Change>)> {
    let mut out: Vec<(String, Vec<&Change>)> = Vec::new();
    for c in changes {
        let key = group_key(c);
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(c),
            None => out.push((key, vec![c])),
        }
    }
    out
}

impl App {
    pub(super) fn preview_dialog(&mut self, ctx: &egui::Context) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        let p = pal_ctx(ctx);
        let admin = self.m.admin;
        let demo = self.m.demo;
        let mut apply = false;
        let mut cancel = false;
        let groups = groups(&preview.changes);
        let n = preview.chosen().count();
        let admin_n = preview.chosen().filter(|c| c.needs_admin()).count();
        let items = groups.len() - preview.skipped.len();
        let mut toggle = None;
        let is_undo = preview.undo.is_some();
        let modal = egui::Modal::new(egui::Id::new("preview-dialog"))
            .frame(widgets::modal_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(640.0);
                ui.label(RichText::new(&preview.label).font(semibold(20.0)));
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!(
                        "{n} change{} to {} item{}. Nothing is changed until you press {}.",
                        if n == 1 { "" } else { "s" },
                        items,
                        if items == 1 { "" } else { "s" },
                        if is_undo { "Undo" } else { "Apply" }
                    ))
                    .color(p.muted),
                );
                ui.add_space(8.0);
                let list_height = (ctx.screen_rect().height() - 360.0).clamp(140.0, 380.0);
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical()
                            .id_salt("preview-list")
                            .max_height(list_height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (key, list) in &groups {
                                    let title = key.split('\u{1}').nth(1).unwrap_or_default();
                                    let on = !preview.skipped.contains(key);
                                    ui.horizontal(|ui| {
                                        // With a single item there is nothing to choose.
                                        if groups.len() > 1 {
                                            let (rect, tick) = ui.allocate_exact_size(
                                                vec2(20.0, 20.0),
                                                egui::Sense::click(),
                                            );
                                            widgets::paint_checkbox(
                                                ui,
                                                rect,
                                                Some(on),
                                                tick.hovered(),
                                            );
                                            if tick
                                                .on_hover_text("Untick to leave this one as it is")
                                                .clicked()
                                            {
                                                toggle = Some(key.clone());
                                            }
                                        }
                                        let color = if on { p.text } else { p.faint };
                                        let name = ui.add(
                                            egui::Label::new(
                                                RichText::new(title)
                                                    .font(semibold(14.0))
                                                    .color(color),
                                            )
                                            .sense(egui::Sense::click()),
                                        );
                                        if groups.len() > 1 && name.clicked() {
                                            toggle = Some(key.clone());
                                        }
                                        if !on {
                                            widgets::badge(ui, "Left as it is", p.muted);
                                        }
                                        if list.iter().any(|c| c.needs_admin()) {
                                            widgets::badge(ui, "Whole PC", p.info);
                                        }
                                    });
                                    for c in list {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add_space(12.0);
                                            ui.label(
                                                RichText::new(c.target.describe())
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(p.faint),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  \u{2192}  {}",
                                                    c.before.describe(),
                                                    c.after.describe()
                                                ))
                                                .size(12.5)
                                                .color(p.muted),
                                            );
                                        });
                                    }
                                    ui.add_space(6.0);
                                }
                            });
                    });
                ui.add_space(8.0);
                for note in &preview.notes {
                    ui.label(RichText::new(Icon::INFO.with(note)).size(12.5).color(p.warn));
                }
                if admin_n > 0 && !admin {
                    ui.label(
                        RichText::new(Icon::ADMIN.with(&format!(
                            "{admin_n} of these change the whole PC. Windows will ask once for administrator permission{}.",
                            if demo { " (not in the demo)" } else { "" }
                        )))
                        .size(12.5)
                        .color(p.info),
                    );
                }
                if !is_undo {
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::click());
                        widgets::paint_checkbox(ui, rect, Some(preview.restore_point), resp.hovered());
                        let label = ui.add(
                            egui::Label::new("Create a restore point first")
                                .sense(egui::Sense::click()),
                        );
                        if resp.clicked() || label.clicked() {
                            preview.restore_point = !preview.restore_point;
                        }
                        ui.label(
                            RichText::new("(needs administrator rights; Windows allows one a day)")
                                .size(12.0)
                                .color(p.faint),
                        );
                    });
                    ui.label(
                        RichText::new(Icon::UNDO.with(
                            "An undo snapshot is kept: every change is recorded with the value it replaces.",
                        ))
                        .size(12.5)
                        .color(p.good),
                    );
                }
                ui.add_space(10.0);
                widgets::button_row(ui, |ui| {
                    let text = if is_undo {
                        format!("Undo {n} change{}", if n == 1 { "" } else { "s" })
                    } else {
                        format!("Apply {n} change{}", if n == 1 { "" } else { "s" })
                    };
                    if widgets::primary_button(ui, &text, n > 0).clicked() {
                        apply = true;
                    }
                    if widgets::ghost_button(ui, "Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if let (Some(key), Some(preview)) = (toggle, &mut self.preview) {
            if !preview.skipped.remove(&key) {
                preview.skipped.insert(key);
            }
        }
        if apply {
            self.confirm_preview();
        } else if cancel || modal.should_close() {
            self.preview = None;
        }
    }

    /// Something that must not go by unread, such as unfinished work.
    pub(super) fn notice_dialog(&mut self, ctx: &egui::Context) {
        let Some(text) = &self.notice else {
            return;
        };
        let p = pal_ctx(ctx);
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("notice-dialog"))
            .frame(widgets::modal_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(RichText::new("Please note").font(semibold(20.0)));
                ui.add_space(4.0);
                ui.label(RichText::new(text).color(p.muted));
                ui.add_space(10.0);
                widgets::button_row(ui, |ui| {
                    if widgets::primary_button(ui, "Close", true).clicked() {
                        close = true;
                    }
                });
            });
        if close || modal.should_close() {
            self.notice = None;
        }
    }

    pub(super) fn result_dialog(&mut self, ctx: &egui::Context) {
        let Some(info) = &self.result else {
            return;
        };
        let p = pal_ctx(ctx);
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("result-dialog"))
            .frame(widgets::modal_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.label(RichText::new(&info.label).font(semibold(20.0)));
                ui.add_space(4.0);
                let failed = info.failed.len();
                ui.label(
                    RichText::new(format!(
                        "{} change{} made, {failed} not made.",
                        info.done,
                        if info.done == 1 { "" } else { "s" }
                    ))
                    .color(p.muted),
                );
                if let Some(Err(e)) = &info.restore {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            Icon::WARNING.with(&format!("No restore point was made: {e}")),
                        )
                        .color(p.warn),
                    );
                } else if let Some(Ok(())) = &info.restore {
                    ui.label(
                        RichText::new(Icon::DONE.with("A restore point was made first."))
                            .color(p.good),
                    );
                }
                ui.add_space(8.0);
                ScrollArea::vertical()
                    .id_salt("result-list")
                    .max_height(320.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (c, e) in &info.failed {
                            ui.label(RichText::new(&c.title).font(semibold(14.0)));
                            ui.label(
                                RichText::new(c.target.describe())
                                    .size(12.0)
                                    .monospace()
                                    .color(p.faint),
                            );
                            ui.label(RichText::new(e).size(12.5).color(p.danger));
                            ui.add_space(6.0);
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Changes that were made are in Undo & history and can be undone.",
                    )
                    .size(12.5)
                    .color(p.muted),
                );
                ui.add_space(8.0);
                widgets::button_row(ui, |ui| {
                    if widgets::primary_button(ui, "Close", true).clicked() {
                        close = true;
                    }
                });
            });
        if close || modal.should_close() {
            self.result = None;
        }
    }
}
