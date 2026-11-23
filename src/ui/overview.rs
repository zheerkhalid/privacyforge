//! The one-screen overview: the score, the counts, "Apply recommended",
//! settings Windows put back, and the categories at a glance.

use super::app::{page_header, Action, Model, Tab};
use super::theme::{pal, regular, semibold, Icon};
use super::widgets;
use crate::engine::State;
use crate::model::{Category, Level};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, Rect, RichText, Sense, Shape, Stroke, Ui,
};

fn category_icon(c: Category) -> Icon {
    match c {
        Category::Telemetry => Icon::CHART,
        Category::Ads => Icon::TAG,
        Category::Activity => Icon::CLOCK,
        Category::Search => Icon::SEARCH,
        Category::Ai => Icon::SPARKLE,
        Category::Permissions => Icon::LOCK,
        Category::Edge => Icon::GLOBE,
        Category::Office => Icon::DOCUMENT,
        Category::Sharing => Icon::REFRESH,
        Category::Widgets => Icon::APPS,
        Category::Gaming => Icon::PLAY,
        Category::Services => Icon::SERVICE,
    }
}

pub fn category_glyph(c: Category) -> &'static str {
    category_icon(c).glyph()
}

/// Paints the score ring.
fn ring(ui: &mut Ui, score: u32, size: f32) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let c = rect.center();
    let r = size / 2.0 - 10.0;
    ui.painter()
        .circle_stroke(c, r, Stroke::new(12.0_f32, p.hover));
    let color = score_color(ui, score);
    let frac = (score as f32 / 100.0).clamp(0.0, 1.0);
    if frac > 0.0 {
        let n = (80.0 * frac).max(2.0) as usize;
        let start = -std::f32::consts::FRAC_PI_2;
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|i| {
                let a = start + std::f32::consts::TAU * frac * i as f32 / n as f32;
                pos2(c.x + r * a.cos(), c.y + r * a.sin())
            })
            .collect();
        ui.painter()
            .add(Shape::line(pts, Stroke::new(12.0_f32, color)));
        for end in [0.0, frac] {
            let a = start + std::f32::consts::TAU * end;
            ui.painter()
                .circle_filled(pos2(c.x + r * a.cos(), c.y + r * a.sin()), 6.0, color);
        }
    }
    ui.painter().text(
        c - vec2(0.0, 8.0),
        Align2::CENTER_CENTER,
        score.to_string(),
        semibold(size * 0.27),
        p.text,
    );
    ui.painter().text(
        c + vec2(0.0, size * 0.17),
        Align2::CENTER_CENTER,
        "privacy score",
        regular(12.5),
        p.muted,
    );
}

fn score_color(ui: &Ui, score: u32) -> Color32 {
    let p = pal(ui);
    if score >= 80 {
        p.good
    } else if score >= 50 {
        p.accent
    } else {
        p.warn
    }
}

fn verdict(score: u32) -> &'static str {
    if score >= 90 {
        "Very private"
    } else if score >= 70 {
        "Mostly private"
    } else if score >= 45 {
        "Room for improvement"
    } else {
        "Windows defaults: a lot is shared"
    }
}

pub fn ui(ui: &mut Ui, m: &Model, actions: &mut Vec<Action>) {
    let p = pal(ui);
    page_header(
        ui,
        "Overview",
        "How private this PC is, and what PrivacyForge can change for you.",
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
            ui.add_space(8.0);
            ui.label(RichText::new("Reading your settings…").color(p.muted));
        });
        return;
    }
    let s = m.summary();
    egui::ScrollArea::vertical()
        .id_salt("overview")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // The hero card.
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ring(ui, s.score, 168.0);
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new(verdict(s.score)).font(semibold(22.0)));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 28.0;
                            widgets::stat(ui, &s.private.to_string(), "private", Some(p.good));
                            widgets::stat(
                                ui,
                                &(s.not_private + s.partial).to_string(),
                                "not private",
                                Some(if s.not_private + s.partial > 0 { p.warn } else { p.text }),
                            );
                            widgets::stat(
                                ui,
                                &m.reverted_ids().len().to_string(),
                                "put back by Windows",
                                Some(if m.reverted.is_empty() { p.text } else { p.danger }),
                            );
                            widgets::stat(
                                ui,
                                &s.not_applicable.to_string(),
                                "not on this PC",
                                Some(p.faint),
                            );
                        });
                        ui.add_space(10.0);
                        let open = s.recommended_open;
                        let rec_admin = m
                            .catalog
                            .iter()
                            .zip(&m.statuses)
                            .filter(|(t, st)| {
                                t.level == Level::Recommended
                                    && matches!(st.state, State::NotPrivate | State::Partial)
                                    && t.needs_admin()
                            })
                            .count();
                        ui.horizontal(|ui| {
                            let text = if open == 0 {
                                Icon::DONE.with("All recommended settings are applied")
                            } else {
                                Icon::SHIELD.with(&format!(
                                    "Apply recommended ({open} setting{})",
                                    if open == 1 { "" } else { "s" }
                                ))
                            };
                            if widgets::primary_button(ui, &text, open > 0 && m.busy.is_none())
                                .clicked()
                            {
                                actions.push(Action::PreviewRecommended);
                            }
                            if widgets::ghost_button(ui, "Review one by one").clicked() {
                                actions.push(Action::Go(Tab::Settings));
                            }
                        });
                        ui.add_space(2.0);
                        let admin_note = if rec_admin > 0 && !m.admin {
                            format!(
                                " {rec_admin} of them change the whole PC, so Windows will ask for administrator permission once."
                            )
                        } else {
                            String::new()
                        };
                        ui.label(
                            RichText::new(format!(
                                "You see every change before it is made. A restore point (optional) and an undo snapshot come first.{admin_note}"
                            ))
                            .size(12.5)
                            .color(p.muted),
                        );
                    });
                });
            });
            ui.add_space(12.0);

            // Settings that Windows put back.
            if !m.reverted.is_empty() {
                let n = m.reverted_ids().len();
                egui::Frame::new()
                    .fill(p.warn.gamma_multiply(0.10))
                    .stroke(Stroke::new(1.0_f32, p.warn.gamma_multiply(0.6)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::button_row(ui, |ui| {
                            if widgets::primary_button(ui, "Re-apply all", m.busy.is_none())
                                .clicked()
                            {
                                actions.push(Action::PreviewReapply(Vec::new()));
                            }
                            if widgets::ghost_button(ui, "See which").clicked() {
                                actions.push(Action::Go(Tab::History));
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(Icon::WARNING.glyph())
                                        .size(18.0)
                                        .color(p.warn),
                                );
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(
                                        RichText::new(format!(
                                            "Windows put {n} setting{} back",
                                            if n == 1 { "" } else { "s" }
                                        ))
                                        .font(semibold(15.0)),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "PrivacyForge changed them earlier; they no longer have the value it set. This usually happens after a big Windows update.",
                                        )
                                        .size(12.5)
                                        .color(p.muted),
                                    );
                                });
                            });
                        });
                    });
                ui.add_space(12.0);
            }

            // The categories.
            widgets::section(ui, "By category");
            ui.add_space(2.0);
            let cols = 3;
            let gap = 12.0;
            let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
            let h = 92.0;
            let cats: Vec<Category> = Category::ALL
                .iter()
                .copied()
                .filter(|c| m.catalog.iter().any(|t| t.category == *c))
                .collect();
            for row in cats.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &c in row {
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                        category_tile(ui, rect, resp.hovered(), m, c);
                        if resp.clicked() {
                            actions.push(Action::GoCategory(c));
                        }
                    }
                });
                ui.add_space(gap - 8.0);
            }
            ui.add_space(8.0);

            // The last change.
            widgets::card(ui, |ui| {
                widgets::button_row(ui, |ui| match m.journal.batches.last() {
                    Some(b) => {
                        let ids = m.journal.ids_of_batch(b.id);
                        if widgets::ghost_button_enabled(
                            ui,
                            &Icon::UNDO.with("Undo it"),
                            !ids.is_empty() && m.busy.is_none(),
                        )
                        .clicked()
                        {
                            actions.push(Action::PreviewUndo(ids, format!("Undo: {}", b.label)));
                        }
                        if widgets::ghost_button(ui, "History").clicked() {
                            actions.push(Action::Go(Tab::History));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(Icon::HISTORY.glyph()).size(18.0).color(p.accent));
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(
                                    RichText::new(format!("Last change: {}", b.label))
                                        .font(semibold(14.5)),
                                );
                                let count = m.journal.entries_of_batch(b.id).len();
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {count} change{}{}",
                                        crate::sys::format_time(b.time),
                                        if count == 1 { "" } else { "s" },
                                        if b.restore_point {
                                            " · restore point made first"
                                        } else {
                                            ""
                                        }
                                    ))
                                    .size(12.5)
                                    .color(p.muted),
                                );
                            });
                        });
                    }
                    None => {
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(Icon::HISTORY.glyph()).size(18.0).color(p.faint));
                            ui.label(
                                RichText::new(
                                    "Nothing changed yet. Every change PrivacyForge makes is recorded with the value it replaced, so it can be undone.",
                                )
                                .color(p.muted),
                            );
                        });
                    }
                });
            });
        });
}

fn category_tile(ui: &Ui, rect: Rect, hovered: bool, m: &Model, c: Category) {
    let p = pal(ui);
    let (mut private, mut total) = (0usize, 0usize);
    for (t, st) in m.catalog.iter().zip(&m.statuses) {
        if t.category != c || st.state == State::NotApplicable {
            continue;
        }
        total += 1;
        if st.state == State::Private {
            private += 1;
        }
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(12),
        if hovered { p.hover } else { p.card },
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(16.0, 14.0));
    let done = total > 0 && private == total;
    let color = if done { p.good } else { p.accent };
    ui.painter().text(
        inner.left_top() + vec2(10.0, 11.0),
        Align2::CENTER_CENTER,
        category_glyph(c),
        regular(17.0),
        color,
    );
    widgets::text_in(
        ui,
        Rect::from_min_max(
            inner.left_top() + vec2(30.0, 0.0),
            pos2(inner.right() - 60.0, inner.top() + 22.0),
        ),
        c.title(),
        semibold(14.5),
        p.text,
    );
    let count = if total == 0 {
        "n/a".to_string()
    } else {
        format!("{private}/{total}")
    };
    widgets::text_in_right(
        ui,
        Rect::from_min_max(
            pos2(inner.right() - 60.0, inner.top()),
            pos2(inner.right(), inner.top() + 22.0),
        ),
        &count,
        semibold(13.0),
        if done { p.good } else { p.muted },
    );
    widgets::text_in(
        ui,
        Rect::from_min_max(
            pos2(inner.left(), inner.top() + 26.0),
            pos2(inner.right(), inner.top() + 44.0),
        ),
        c.blurb(),
        regular(12.0),
        p.muted,
    );
    let bar = Rect::from_min_size(
        pos2(inner.left(), inner.bottom() - 6.0),
        vec2(inner.width(), 6.0),
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::same(3), p.hover);
    if total > 0 && private > 0 {
        let w = bar.width() * private as f32 / total as f32;
        ui.painter().rect_filled(
            Rect::from_min_size(bar.min, vec2(w.max(6.0), 6.0)),
            CornerRadius::same(3),
            color,
        );
    }
}
