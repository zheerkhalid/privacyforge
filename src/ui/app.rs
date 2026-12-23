//! Application state and the window frame: navigation rail, the worker
//! thread that reads and changes the PC, the preview dialog every change goes
//! through, toasts, and screenshots.

use super::theme::{self, pal, pal_ctx, regular, semibold, Icon};
use super::widgets;
use crate::apply::{self, Ran};
use crate::apps::{self, AppRow};
use crate::backend::{Res, System};
use crate::engine::{self, Change, Elevator, Reverted, Side, Status, Summary};
use crate::journal::{Journal, Pending, UndoStep};
use crate::model::{Category, InstalledApp, Level, Snap, Target, Tweak};
use crate::profile::{Profile, ProfilePlan};
use crate::settings::{Settings, ThemeChoice};
use eframe::egui::{
    self, vec2, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, Sense,
    Stroke, TextureHandle, Ui,
};
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::Instant;

const READING: &str = "Reading your settings";

/// How the window was started.
#[derive(Clone, Default)]
pub struct Options {
    /// Invented data in memory; nothing on the PC is read or changed.
    pub demo: bool,
    /// Render one frame of the chosen view to this PNG, then exit.
    pub screenshot: Option<PathBuf>,
    /// Which page / dialog to open first (see `App::apply_view`).
    pub view: Option<String>,
    /// Force the light theme (for screenshots).
    pub light: bool,
    /// Where the journal and settings live.
    pub data_dir: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Overview,
    Settings,
    Apps,
    History,
    Profiles,
}

/// Something a page asks the application to do. Pages never change the PC
/// themselves: every change goes through the preview dialog.
pub enum Action {
    Go(Tab),
    /// Open the settings page on one category.
    GoCategory(Category),
    /// Preview "Apply recommended".
    PreviewRecommended,
    /// Preview moving settings to a side.
    PreviewTweaks(Vec<(&'static str, Side)>, String),
    /// Preview applying a profile.
    PreviewProfile(Profile),
    /// Preview putting back settings that Windows reverted (empty = all of them).
    PreviewReapply(Vec<Reverted>),
    /// Preview undoing journal entries.
    PreviewUndo(Vec<u64>, String),
    /// Preview removing apps (package names).
    PreviewRemoveApps(Vec<String>),
    /// Preview reinstalling removed apps (package names).
    PreviewReinstallApps(Vec<String>),
    /// Save a profile to a file the user picks.
    ExportProfile(Profile),
    /// Pick a profile file and preview it.
    ImportProfile,
    /// Save the report to a file the user picks.
    ExportReport,
    /// Read every setting again.
    Refresh,
    /// List the apps again.
    RefreshApps,
    /// Open a link or Store page.
    Open(String),
    SetTheme(ThemeChoice),
    /// Change "make a restore point first" default.
    SetRestorePoint(bool),
    About,
}

/// Everything the pages read. Only the app changes it.
pub struct Model {
    pub catalog: &'static [Tweak],
    /// Same order as `catalog`; empty until the first read finished.
    pub statuses: Vec<Status>,
    pub journal: Journal,
    pub reverted: Vec<Reverted>,
    /// `None` while the list is loading.
    pub apps: Option<Result<Vec<AppRow>, String>>,
    pub admin: bool,
    pub build: u32,
    pub demo: bool,
    pub settings: Settings,
    /// What the worker is doing, if anything.
    pub busy: Option<String>,
    pub data_dir: PathBuf,
    pub now: i64,
}

impl Model {
    pub fn loaded(&self) -> bool {
        self.statuses.len() == self.catalog.len()
    }

    pub fn status(&self, id: &str) -> Option<&Status> {
        self.statuses.iter().find(|s| s.id == id)
    }

    pub fn summary(&self) -> Summary {
        engine::summary(self.catalog, &self.statuses)
    }

    /// Ids of settings with at least one reverted part.
    pub fn reverted_ids(&self) -> BTreeSet<&str> {
        self.reverted.iter().map(|r| r.tweak.as_str()).collect()
    }

    /// Package names PrivacyForge removed (and did not put back).
    pub fn removed_apps(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for e in self.journal.latest_active() {
            if let (Target::App { name }, Snap::App(false)) = (&e.target, &e.after) {
                out.push((name.clone(), e.title.clone()));
            }
        }
        out
    }
}

enum PlanKind {
    Recommended,
    Tweaks(Vec<(&'static str, Side)>),
    Profile(Profile),
}

enum Job {
    /// The journal to compare with; it is read again from the disk (except
    /// in the demo), because `--apply-profile` may have added to it.
    Refresh(Journal),
    Apps,
    Plan(String, PlanKind),
    Execute {
        journal: Journal,
        work: Pending,
        restore: Option<String>,
    },
}

enum Done {
    Refreshed {
        /// The journal, and what there is to tell about it.
        journal: Result<(Journal, Vec<String>), String>,
        statuses: Vec<Status>,
        reverted: Vec<Reverted>,
        admin: bool,
        build: u32,
    },
    Apps(Res<Vec<InstalledApp>>),
    Planned(String, Res<ProfilePlan>),
    Executed {
        work: Pending,
        ran: Result<Ran, String>,
    },
}

/// Owns the system: every read and change happens on this thread, one job
/// at a time, so the window never freezes (not even while Windows asks for
/// administrator permission).
fn worker(
    mut sys: Box<dyn System + Send>,
    elevator: Option<Elevator>,
    // Where the journal is; `None` in the demo.
    dir: Option<PathBuf>,
    catalog: &'static [Tweak],
    jobs: Receiver<Job>,
    done: Sender<Done>,
    ctx: egui::Context,
) {
    while let Ok(job) = jobs.recv() {
        let result = match job {
            Job::Refresh(known) => {
                let journal = match &dir {
                    Some(dir) => apply::recover(sys.as_ref(), dir),
                    None => Ok((known.clone(), Vec::new())),
                };
                let current = journal.as_ref().map(|(j, _)| j).unwrap_or(&known);
                Done::Refreshed {
                    statuses: engine::statuses(sys.as_ref(), catalog),
                    reverted: engine::reverted(sys.as_ref(), current),
                    admin: sys.is_admin(),
                    build: sys.windows_build(),
                    journal,
                }
            }
            Job::Apps => Done::Apps(sys.apps()),
            Job::Plan(label, kind) => {
                let many = |list: Vec<(&'static Tweak, Side)>| {
                    let (changes, notes) = engine::plan_many(sys.as_ref(), list);
                    Ok(ProfilePlan { changes, notes })
                };
                let plan = match kind {
                    PlanKind::Recommended => many(
                        catalog
                            .iter()
                            .filter(|t| t.level == Level::Recommended)
                            .map(|t| (t, Side::Private))
                            .collect(),
                    ),
                    PlanKind::Tweaks(list) => many(
                        list.into_iter()
                            .filter_map(|(id, side)| {
                                catalog.iter().find(|t| t.id == id).map(|t| (t, side))
                            })
                            .collect(),
                    ),
                    PlanKind::Profile(p) => crate::profile::plan(sys.as_ref(), catalog, &p),
                };
                Done::Planned(label, plan)
            }
            Job::Execute {
                mut journal,
                work,
                restore,
            } => {
                let ran = match &dir {
                    Some(dir) => apply::run(sys.as_mut(), elevator, dir, work.clone(), restore),
                    None => {
                        let result =
                            engine::execute_split(sys.as_mut(), &work.changes, restore, None);
                        let restored = matches!(result.restore_point, Some(Ok(())));
                        apply::enter(&mut journal, &work, &result.outcomes, restored);
                        Ok(Ran {
                            result,
                            journal,
                            saved: Ok(()),
                            notes: Vec::new(),
                        })
                    }
                };
                Done::Executed { work, ran }
            }
        };
        if done.send(result).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// What the preview dialog shows.
pub struct Preview {
    pub label: String,
    pub changes: Vec<Change>,
    pub notes: Vec<String>,
    /// Set for undo previews: the journal steps to close afterwards.
    pub undo: Option<Vec<UndoStep>>,
    pub restore_point: bool,
    /// Settings (or apps) the user took out, by [`group_key`].
    pub skipped: BTreeSet<String>,
}

/// Changes with the same key are one line in the preview.
pub fn group_key(c: &Change) -> String {
    format!("{}\u{1}{}", c.tweak, c.title)
}

impl Preview {
    fn new(label: impl Into<String>, changes: Vec<Change>) -> Preview {
        Preview {
            label: label.into(),
            changes,
            notes: Vec::new(),
            undo: None,
            restore_point: false,
            skipped: BTreeSet::new(),
        }
    }

    /// The changes that will be made.
    pub fn chosen(&self) -> impl Iterator<Item = &Change> {
        self.changes
            .iter()
            .filter(|c| !self.skipped.contains(&group_key(c)))
    }

    /// The work to do, without what the user took out.
    fn work(&self, time: i64) -> Pending {
        let undo = self.undo.as_ref().map(|steps| {
            steps
                .iter()
                .filter(|s| {
                    s.change
                        .as_ref()
                        .is_none_or(|c| !self.skipped.contains(&group_key(c)))
                })
                .cloned()
                .collect()
        });
        Pending {
            label: self.label.clone(),
            time,
            changes: self.chosen().cloned().collect(),
            undo,
        }
    }
}

/// What happened after an apply, when something failed.
pub struct ResultInfo {
    pub label: String,
    pub done: usize,
    pub failed: Vec<(Change, String)>,
    pub restore: Option<Result<(), String>>,
}

/// A rail entry: page, icon, label and an optional count badge.
type RailItem = (Tab, Icon, &'static str, Option<(usize, Color32)>);

struct Toast {
    text: String,
    error: bool,
    born: Instant,
}

struct Shot {
    path: PathBuf,
    frames: u32,
    requested: bool,
}

pub struct App {
    pub(super) m: Model,
    pub(super) tab: Tab,
    pub(super) settings_view: super::settings_view::SettingsState,
    pub(super) apps_view: super::apps_view::AppsState,
    pub(super) history_view: super::history_view::HistoryState,
    pub(super) profiles_view: super::profiles_view::ProfilesState,
    pub(super) preview: Option<Preview>,
    pub(super) result: Option<ResultInfo>,
    /// Something the user has to know, shown until it is confirmed.
    pub(super) notice: Option<String>,
    /// What each job the worker still has to answer is doing.
    waiting: VecDeque<&'static str>,
    /// The window was closed while changes were being made.
    closing: bool,
    about_open: bool,
    toasts: Vec<Toast>,
    logo: Option<TextureHandle>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    shot: Option<Shot>,
    /// A view to open once the first read is in (screenshots of dialogs).
    pending_view: Option<String>,
}

/// Opens the window and returns when it is closed.
pub fn run(options: Options, icon: egui::IconData) -> eframe::Result<()> {
    let viewport = egui::ViewportBuilder::default()
        .with_title(if options.demo {
            "PrivacyForge (demo)"
        } else {
            "PrivacyForge"
        })
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([1040.0, 640.0])
        .with_icon(icon.clone());
    let native = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "PrivacyForge",
        native,
        Box::new(move |cc| Ok(Box::new(App::new(cc, options, icon)))),
    )
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, options: Options, icon: egui::IconData) -> Self {
        let ctx = &cc.egui_ctx;
        theme::install(ctx);
        let catalog = crate::catalog::catalog();
        let demo = options.demo;
        let (sys, elevator, journal, mut settings): (
            Box<dyn System + Send>,
            Option<Elevator>,
            Journal,
            Settings,
        ) = if demo {
            (
                Box::new(crate::demo::system()),
                None,
                crate::demo::journal(),
                Settings::default(),
            )
        } else {
            // Shown at once; the first refresh reads it properly and reports
            // problems.
            let journal = Journal::load(&options.data_dir).unwrap_or_default();
            (
                Box::new(crate::live::LiveSystem::new()),
                Some(crate::elevate::run_elevated as Elevator),
                journal,
                Settings::load(&options.data_dir),
            )
        };
        if options.light {
            settings.theme = ThemeChoice::Light;
        }
        theme::apply_choice(ctx, settings.theme);

        let (job_tx, job_rx) = channel();
        let (done_tx, done_rx) = channel();
        let wctx = ctx.clone();
        let dir = (!demo).then(|| options.data_dir.clone());
        std::thread::spawn(move || worker(sys, elevator, dir, catalog, job_rx, done_tx, wctx));

        let logo = (icon.width > 0).then(|| {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            ctx.load_texture("logo", image, egui::TextureOptions::LINEAR)
        });
        let mut app = App {
            m: Model {
                catalog,
                statuses: Vec::new(),
                journal: journal.clone(),
                reverted: Vec::new(),
                apps: None,
                admin: false,
                build: 0,
                demo,
                settings,
                busy: None,
                data_dir: options.data_dir.clone(),
                now: if demo {
                    crate::demo::NOW
                } else {
                    crate::sys::now()
                },
            },
            tab: Tab::Overview,
            settings_view: Default::default(),
            apps_view: Default::default(),
            history_view: Default::default(),
            profiles_view: Default::default(),
            preview: None,
            result: None,
            notice: None,
            waiting: VecDeque::new(),
            closing: false,
            about_open: false,
            toasts: Vec::new(),
            logo,
            jobs: job_tx,
            done: done_rx,
            shot: options.screenshot.clone().map(|path| Shot {
                path,
                frames: 0,
                requested: false,
            }),
            pending_view: None,
        };
        let view = options.view.unwrap_or_else(|| "overview".into());
        app.apply_view(&view);
        app.send(Job::Refresh(journal), READING);
        app.send(Job::Apps, "");
        app
    }

    /// Opens a page (and for screenshots, a dialog) by name.
    fn apply_view(&mut self, view: &str) {
        match view {
            "settings" => self.tab = Tab::Settings,
            "settings-ai" => {
                self.tab = Tab::Settings;
                self.settings_view.category = Some(Category::Ai);
                self.settings_view
                    .expanded
                    .insert("ai.recall_snapshots".into());
            }
            "settings-search" => {
                self.tab = Tab::Settings;
                self.settings_view.search = "camera".into();
            }
            "apps" => self.tab = Tab::Apps,
            "history" => self.tab = Tab::History,
            "profiles" => self.tab = Tab::Profiles,
            "about" => self.about_open = true,
            "interrupted" => {
                self.tab = Tab::History;
                self.notice = Some(apply::Settled::example().describe());
            }
            "preview" | "pending" => {
                // Needs the first read: done when it arrives.
                self.pending_view = Some(view.to_string());
            }
            _ => self.tab = Tab::Overview,
        }
    }

    fn after_first_read(&mut self) {
        match self.pending_view.take().as_deref() {
            Some("preview") => self.run_action(Action::PreviewRecommended),
            Some("pending") => {
                // Mark the first three not-private settings of the first
                // category that has some.
                self.tab = Tab::Settings;
                let open: Vec<(&'static Tweak, &Status)> = self
                    .m
                    .catalog
                    .iter()
                    .zip(&self.m.statuses)
                    .filter(|(_, s)| s.state == engine::State::NotPrivate)
                    .collect();
                if let Some((first, _)) = open.first() {
                    let cat = first.category;
                    self.settings_view.category = Some(cat);
                    for (t, _) in open.iter().filter(|(t, _)| t.category == cat).take(3) {
                        self.settings_view.pending.insert(t.id, Side::Private);
                    }
                }
            }
            _ => {}
        }
    }

    fn send(&mut self, job: Job, busy: &'static str) {
        if self.jobs.send(job).is_ok() {
            self.waiting.push_back(busy);
        }
        self.show_busy();
    }

    fn show_busy(&mut self) {
        let all = || self.waiting.iter().rev().filter(|t| !t.is_empty());
        self.m.busy = all()
            .find(|t| t.starts_with("Applying"))
            .or_else(|| all().next())
            .map(|t| t.to_string());
    }

    fn applying(&self) -> bool {
        self.waiting.iter().any(|t| t.starts_with("Applying"))
    }

    fn tell(&mut self, notes: Vec<String>) {
        for n in notes {
            match &mut self.notice {
                Some(text) if text.contains(&n) => {}
                Some(text) => text.push_str(&format!("\n\n{n}")),
                None => self.notice = Some(n),
            }
        }
    }

    pub(super) fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toasts.push(Toast {
            text: text.into(),
            error,
            born: Instant::now(),
        });
    }

    fn poll(&mut self) {
        loop {
            let done = match self.done.try_recv() {
                Ok(done) => done,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    if !self.waiting.is_empty() {
                        self.waiting.clear();
                        self.show_busy();
                        self.tell(vec![
                            "Something went wrong inside PrivacyForge. Close it and start it again; changes that were made are then entered in Undo & history.".into(),
                        ]);
                    }
                    return;
                }
            };
            self.waiting.pop_front();
            self.show_busy();
            match done {
                Done::Refreshed {
                    journal,
                    statuses,
                    reverted,
                    admin,
                    build,
                } => {
                    let first = !self.m.loaded();
                    match journal {
                        Ok((j, notes)) => {
                            self.m.journal = j;
                            self.tell(notes);
                        }
                        Err(e) => self.tell(vec![format!(
                            "{e}\n\nPrivacyForge changes nothing until it can read it. Choose \u{201c}Read again\u{201d} on the overview to try again."
                        )]),
                    }
                    self.m.statuses = statuses;
                    self.m.reverted = reverted;
                    self.m.admin = admin;
                    self.m.build = build;
                    if first {
                        self.after_first_read();
                    }
                }
                Done::Apps(list) => {
                    self.m.apps = Some(list.map(|a| apps::rows(&a)));
                }
                Done::Planned(label, plan) => match plan {
                    Ok(plan) if plan.changes.is_empty() => {
                        let mut text =
                            "Nothing to change: everything is already that way.".to_string();
                        if let Some(n) = plan.notes.first() {
                            text = format!("{text} {n}");
                        }
                        self.toast(text, false);
                    }
                    Ok(plan) => {
                        self.preview = Some(Preview {
                            notes: plan.notes,
                            restore_point: self.m.settings.restore_point,
                            ..Preview::new(label, plan.changes)
                        });
                    }
                    Err(e) => self.toast(format!("Could not work out the changes: {e}"), true),
                },
                Done::Executed { work, ran } => self.finish(work, ran),
            }
        }
    }

    /// Reports what worked and what did not, and reads everything again.
    fn finish(&mut self, work: Pending, ran: Result<Ran, String>) {
        let Ran {
            result,
            journal,
            saved,
            notes,
        } = match ran {
            Ok(ran) => ran,
            Err(e) => {
                self.closing = false;
                self.tell(vec![e]);
                return;
            }
        };
        self.m.journal = journal;
        self.tell(notes);
        if let Err(e) = saved {
            self.tell(vec![format!(
                "The undo journal could not be saved: {e}\n\nThe changes are noted and will be entered the next time PrivacyForge starts."
            )]);
        }
        let failed: Vec<(Change, String)> = result
            .outcomes
            .iter()
            .filter_map(|o| o.error.clone().map(|e| (o.change.clone(), e)))
            .collect();
        let done = result.outcomes.len() - failed.len();
        let apps_changed = result
            .outcomes
            .iter()
            .any(|o| matches!(o.change.target, Target::App { .. }));
        let journal = self.m.journal.clone();
        self.send(Job::Refresh(journal), READING);
        if apps_changed {
            self.m.apps = None;
            self.send(Job::Apps, "");
        }
        if work.changes.is_empty() {
            self.toast("Done: those changes had already been replaced.", false);
        } else if failed.is_empty() && !matches!(result.restore_point, Some(Err(_))) {
            let undo = work.undo.is_some();
            let verb = if undo { "undone" } else { "applied" };
            let extra = if undo {
                ""
            } else {
                " You can undo it from Undo & history."
            };
            self.toast(
                format!(
                    "{done} change{} {verb}.{extra}",
                    if done == 1 { "" } else { "s" }
                ),
                false,
            );
        } else {
            self.result = Some(ResultInfo {
                label: work.label,
                done,
                failed,
                restore: result.restore_point,
            });
        }
    }

    pub(super) fn run_action(&mut self, action: Action) {
        match action {
            Action::Go(tab) => self.tab = tab,
            Action::GoCategory(c) => {
                self.tab = Tab::Settings;
                self.settings_view.category = Some(c);
            }
            Action::PreviewRecommended => self.send(
                Job::Plan("Apply recommended".into(), PlanKind::Recommended),
                "Working out the changes",
            ),
            Action::PreviewTweaks(list, label) => self.send(
                Job::Plan(label, PlanKind::Tweaks(list)),
                "Working out the changes",
            ),
            Action::PreviewProfile(p) => {
                let label = if p.name.is_empty() {
                    "Apply profile".to_string()
                } else {
                    format!("Apply profile \u{201c}{}\u{201d}", p.name)
                };
                self.send(
                    Job::Plan(label, PlanKind::Profile(p)),
                    "Working out the changes",
                )
            }
            Action::PreviewReapply(list) => {
                let list = if list.is_empty() {
                    self.m.reverted.clone()
                } else {
                    list
                };
                let changes = engine::plan_reapply(&list);
                if !changes.is_empty() {
                    self.preview =
                        Some(Preview::new("Re-apply settings Windows put back", changes));
                }
            }
            Action::PreviewUndo(ids, label) => {
                let steps = self.m.journal.undo_plan(&ids);
                let changes = crate::journal::changes_of(&steps);
                if changes.is_empty() && steps.is_empty() {
                    self.toast("Nothing to undo.", false);
                    return;
                }
                if changes.is_empty() {
                    // Only entries that later changes replaced: nothing to
                    // write but the journal.
                    self.preview = Some(Preview {
                        undo: Some(steps),
                        ..Preview::new(label, changes)
                    });
                    self.confirm_preview();
                    return;
                }
                self.preview = Some(Preview {
                    undo: Some(steps),
                    ..Preview::new(label, changes)
                });
            }
            Action::PreviewRemoveApps(names) => {
                let rows = match &self.m.apps {
                    Some(Ok(rows)) => rows.clone(),
                    _ => Vec::new(),
                };
                let changes: Vec<Change> = names
                    .iter()
                    .filter_map(|n| rows.iter().find(|r| &r.app.name == n && !r.protected))
                    .map(|r| Change {
                        tweak: "app".into(),
                        title: r.friendly.clone(),
                        target: Target::App {
                            name: r.app.name.clone(),
                        },
                        before: Snap::App(true),
                        after: Snap::App(false),
                    })
                    .collect();
                if !changes.is_empty() {
                    let label = format!(
                        "Remove {} app{}",
                        changes.len(),
                        if changes.len() == 1 { "" } else { "s" }
                    );
                    self.preview = Some(Preview::new(label, changes));
                }
            }
            Action::PreviewReinstallApps(names) => {
                let removed = self.m.removed_apps();
                let mut ids = Vec::new();
                for n in &names {
                    if let Some(e) = self
                        .m
                        .journal
                        .latest_active()
                        .into_iter()
                        .find(|e| matches!(&e.target, Target::App { name } if name == n))
                    {
                        ids.push(e.id);
                    }
                }
                if !ids.is_empty() {
                    let title = removed
                        .iter()
                        .find(|(n, _)| names.contains(n))
                        .map(|(_, t)| t.clone())
                        .unwrap_or_default();
                    self.run_action(Action::PreviewUndo(
                        ids,
                        if names.len() == 1 {
                            format!("Reinstall {title}")
                        } else {
                            format!("Reinstall {} apps", names.len())
                        },
                    ));
                } else {
                    let changes: Vec<Change> = names
                        .iter()
                        .map(|n| Change {
                            tweak: "app".into(),
                            title: n.clone(),
                            target: Target::App { name: n.clone() },
                            before: Snap::App(false),
                            after: Snap::App(true),
                        })
                        .collect();
                    self.preview = Some(Preview::new("Reinstall apps", changes));
                }
            }
            Action::ExportProfile(p) => {
                if self.m.demo {
                    self.toast("The demo does not write files.", false);
                    return;
                }
                let file = rfd::FileDialog::new()
                    .set_title("Save profile")
                    .add_filter("PrivacyForge profile", &["json"])
                    .set_file_name(format!(
                        "privacyforge-{}.json",
                        if p.name.is_empty() {
                            "profile".to_string()
                        } else {
                            p.name.to_lowercase().replace(' ', "-")
                        }
                    ))
                    .save_file();
                if let Some(path) = file {
                    match crate::settings::write_atomic(&path, p.to_json().as_bytes()) {
                        Ok(()) => self.toast(format!("Saved {}", path.display()), false),
                        Err(e) => self.toast(format!("Could not save: {e}"), true),
                    }
                }
            }
            Action::ImportProfile => {
                if self.m.demo {
                    self.toast("The demo does not read files.", false);
                    return;
                }
                let file = rfd::FileDialog::new()
                    .set_title("Open profile")
                    .add_filter("PrivacyForge profile", &["json"])
                    .pick_file();
                if let Some(path) = file {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|t| Profile::from_json(&t))
                    {
                        Ok(p) => self.run_action(Action::PreviewProfile(p)),
                        Err(e) => self.toast(format!("Could not open the profile: {e}"), true),
                    }
                }
            }
            Action::ExportReport => {
                if self.m.demo {
                    self.toast("The demo does not write files.", false);
                    return;
                }
                let text = self.report_text();
                let file = rfd::FileDialog::new()
                    .set_title("Save report")
                    .add_filter("Text", &["txt", "md"])
                    .set_file_name(format!(
                        "privacyforge-report-{}.txt",
                        crate::sys::format_date(crate::sys::now())
                    ))
                    .save_file();
                if let Some(path) = file {
                    match crate::settings::write_atomic(&path, text.as_bytes()) {
                        Ok(()) => self.toast(format!("Saved {}", path.display()), false),
                        Err(e) => self.toast(format!("Could not save: {e}"), true),
                    }
                }
            }
            Action::Refresh => {
                let journal = self.m.journal.clone();
                self.send(Job::Refresh(journal), READING);
            }
            Action::RefreshApps => {
                self.m.apps = None;
                self.send(Job::Apps, "");
            }
            Action::Open(target) => {
                if !self.m.demo {
                    crate::sys::open(&target);
                }
            }
            Action::SetTheme(t) => {
                self.m.settings.theme = t;
                self.save_settings();
            }
            Action::SetRestorePoint(on) => {
                self.m.settings.restore_point = on;
                self.save_settings();
            }
            Action::About => self.about_open = true,
        }
    }

    fn save_settings(&mut self) {
        if !self.m.demo {
            if let Err(e) = self.m.settings.save(&self.m.data_dir) {
                self.toast(format!("Settings could not be saved: {e}"), true);
            }
        }
    }

    pub(super) fn report_text(&self) -> String {
        crate::report::text(&crate::report::Input {
            catalog: self.m.catalog,
            statuses: &self.m.statuses,
            journal: &self.m.journal,
            reverted: &self.m.reverted,
            build: self.m.build,
            admin: self.m.admin,
            now: self.m.now_or_real(),
        })
    }

    /// Starts the changes of the preview dialog.
    pub(super) fn confirm_preview(&mut self) {
        let Some(p) = self.preview.take() else { return };
        let needs_admin = p.chosen().any(|c| c.needs_admin());
        let restore = (p.restore_point && p.undo.is_none())
            .then(|| format!("PrivacyForge: before {}", p.label.to_lowercase()));
        let busy = if needs_admin && !self.m.admin && !self.m.demo {
            "Applying: Windows will ask for administrator permission"
        } else {
            "Applying the changes"
        };
        self.send(
            Job::Execute {
                journal: self.m.journal.clone(),
                work: p.work(self.m.now_or_real()),
                restore,
            },
            busy,
        );
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        ctx.request_repaint();
        shot.frames += 1;
        if shot.frames == 1 {
            ctx.set_pixels_per_point(1.0);
        }
        if shot.frames == 3 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1280.0, 800.0)));
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            let [w, h] = image.size;
            if let Some(parent) = shot.path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = image::save_buffer(
                &shot.path,
                image.as_raw(),
                w as u32,
                h as u32,
                image::ColorType::Rgba8,
            ) {
                eprintln!("screenshot failed: {e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            self.shot = None;
            return;
        }
        if !shot.requested && shot.frames > 40 {
            shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
    }

    // ----------------------------------------------------------------------------------
    // Frame
    // ----------------------------------------------------------------------------------

    fn rail(&mut self, ctx: &egui::Context) {
        let p = pal_ctx(ctx);
        let summary = self.m.summary();
        let reverted = self.m.reverted.len();
        egui::SidePanel::left("rail")
            .exact_width(216.0)
            .resizable(false)
            .frame(Frame::new().fill(p.rail).inner_margin(Margin::symmetric(10, 14)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.painter().vline(
                    full.right() + 10.0,
                    full.y_range().expand(14.0),
                    Stroke::new(1.0_f32, p.border),
                );
                // Brand.
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    if let Some(logo) = &self.logo {
                        ui.painter().image(
                            logo.id(),
                            rect,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.label(RichText::new("PrivacyForge").font(semibold(17.0)));
                });
                ui.add_space(14.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                let open = if self.m.loaded() {
                    summary.not_private + summary.partial
                } else {
                    0
                };
                let removed = self.m.removed_apps().len();
                let items: [RailItem; 5] = [
                    (Tab::Overview, Icon::SHIELD, "Overview", None),
                    (
                        Tab::Settings,
                        Icon::SLIDERS,
                        "Privacy settings",
                        (open > 0).then_some((open, p.muted)),
                    ),
                    (
                        Tab::Apps,
                        Icon::APPS,
                        "Built-in apps",
                        (removed > 0).then_some((removed, p.muted)),
                    ),
                    (
                        Tab::History,
                        Icon::HISTORY,
                        "Undo & history",
                        (reverted > 0).then_some((reverted, p.warn)),
                    ),
                    (Tab::Profiles, Icon::DOCUMENT, "Profiles & report", None),
                ];
                for (tab, icon, label, count) in items {
                    let active = self.tab == tab;
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                    if active {
                        ui.painter().rect_filled(rect, CornerRadius::same(9), p.selected);
                        let bar =
                            Rect::from_min_size(rect.left_center() - vec2(0.0, 9.0), vec2(3.0, 18.0));
                        ui.painter().rect_filled(bar, CornerRadius::same(2), p.accent);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(9), p.hover);
                    }
                    let fg = if active { p.text } else { p.muted };
                    ui.painter().text(
                        rect.left_center() + vec2(24.0, 0.0),
                        Align2::CENTER_CENTER,
                        icon.glyph(),
                        regular(16.0),
                        if active { p.accent } else { fg },
                    );
                    ui.painter().text(
                        rect.left_center() + vec2(46.0, -1.0),
                        Align2::LEFT_CENTER,
                        label,
                        if active { semibold(14.5) } else { regular(14.5) },
                        fg,
                    );
                    if let Some((n, color)) = count {
                        let text = n.to_string();
                        let galley = ui.painter().layout_no_wrap(text, semibold(11.5), color);
                        let w = galley.size().x + 14.0;
                        let r = Rect::from_min_size(
                            egui::pos2(rect.right() - w - 8.0, rect.center().y - 10.0),
                            vec2(w, 20.0),
                        );
                        ui.painter()
                            .rect_filled(r, CornerRadius::same(10), color.gamma_multiply(0.16));
                        ui.painter().galley(
                            egui::pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0),
                            galley,
                            color,
                        );
                    }
                    if resp.clicked() {
                        self.tab = tab;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        let dark = ui.visuals().dark_mode;
                        let (icon, tip, next) = if dark {
                            ("\u{E706}", "Light theme", ThemeChoice::Light)
                        } else {
                            ("\u{E708}", "Dark theme", ThemeChoice::Dark)
                        };
                        let glyph = if Icon::SETTINGS.glyph().is_empty() { "T" } else { icon };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(glyph).size(15.0).color(p.muted))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(vec2(32.0, 32.0)),
                            )
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.run_action(Action::SetTheme(next));
                        }
                        if widgets::icon_button(ui, Icon::INFO, "About PrivacyForge").clicked() {
                            self.about_open = true;
                        }
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(12.0)
                                .color(p.faint),
                        );
                    });
                    ui.add_space(4.0);
                    let (text, color, tip) = if self.m.demo {
                        (
                            Icon::INFO.with("Demo: invented data"),
                            p.info,
                            "Nothing on this PC is read or changed in the demo.",
                        )
                    } else if self.m.admin {
                        (
                            Icon::ADMIN.with("Running as administrator"),
                            p.good,
                            "Machine-wide settings can be changed without asking again.",
                        )
                    } else {
                        (
                            Icon::ADMIN.with("Asks for admin when needed"),
                            p.muted,
                            "Settings for this account change right away. For machine-wide settings, Windows asks for administrator permission once per apply.",
                        )
                    };
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(RichText::new(text).size(12.0).color(color))
                            .on_hover_text(tip);
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(Icon::LOCK.with("No telemetry, offline"))
                                .size(12.0)
                                .color(p.good),
                        )
                        .on_hover_text(
                            "PrivacyForge makes no network requests. Its undo journal stays in a folder on this PC.",
                        );
                    });
                });
            });
    }

    fn about_dialog(&mut self, ctx: &egui::Context) {
        if !self.about_open {
            return;
        }
        let p = pal_ctx(ctx);
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("about"))
            .frame(
                Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(28)),
            )
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
                    if let Some(logo) = &self.logo {
                        ui.painter().image(
                            logo.id(),
                            rect,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("PrivacyForge").font(semibold(26.0)));
                    ui.label(
                        RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                            .color(p.muted),
                    );
                    ui.add_space(10.0);
                    ui.label("Windows privacy settings and built-in app cleanup.");
                    ui.label(
                        RichText::new(
                            "Every change is shown before it is made and can be undone. PrivacyForge makes no network requests.",
                        )
                        .color(p.muted),
                    );
                    ui.add_space(10.0);
                    ui.label(RichText::new("Developed by Zheer Khalid").font(semibold(15.0)));
                    ui.add_space(2.0);
                    ui.hyperlink_to(RichText::new("zheer.dev").color(p.accent), "https://zheer.dev");
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(if self.m.build > 0 {
                            format!("Windows build {}", self.m.build)
                        } else {
                            String::new()
                        })
                        .size(12.0)
                        .color(p.faint),
                    );
                    ui.label(
                        RichText::new("Free and open source under the MIT License.")
                            .size(12.0)
                            .color(p.faint),
                    );
                    ui.add_space(14.0);
                    if widgets::primary_button(ui, "Close", true).clicked() {
                        close = true;
                    }
                });
            });
        if close || modal.should_close() {
            self.about_open = false;
        }
    }

    fn busy_overlay(&mut self, ctx: &egui::Context) {
        // Only changes block the window; reading is shown in the pages.
        let Some(text) = self.m.busy.clone() else {
            return;
        };
        if !text.starts_with("Applying") {
            return;
        }
        let p = pal_ctx(ctx);
        egui::Modal::new(egui::Id::new("busy"))
            .frame(widgets::modal_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(22.0).color(p.accent));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(text.as_str()).font(semibold(15.0)));
                        ui.label(
                            RichText::new(if self.closing {
                                "PrivacyForge closes when the changes are made."
                            } else {
                                "Every change was written to the undo journal first."
                            })
                            .size(12.5)
                            .color(p.muted),
                        );
                    });
                });
            });
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        self.toasts
            .retain(|t| t.born.elapsed().as_secs_f32() < if t.error { 8.0 } else { 4.0 });
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let p = pal_ctx(ctx);
        egui::Area::new(egui::Id::new("toasts"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                    for t in self.toasts.iter().rev().take(4) {
                        let color = if t.error { p.danger } else { p.accent };
                        Frame::new()
                            .fill(p.card)
                            .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.7)))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_max_width(440.0);
                                ui.horizontal(|ui| {
                                    let icon = if t.error { Icon::ERROR } else { Icon::DONE };
                                    ui.label(RichText::new(icon.glyph()).color(color));
                                    ui.add(egui::Label::new(t.text.as_str()).wrap());
                                });
                            });
                    }
                });
            });
    }
}

impl Model {
    /// "Now" for the journal: the invented time in the demo, the clock otherwise.
    pub fn now_or_real(&self) -> i64 {
        if self.demo {
            self.now
        } else {
            crate::sys::now()
        }
    }
}

/// The standard page header: title, subtitle and right-aligned actions.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str, actions: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 56.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).font(semibold(24.0)));
                ui.label(RichText::new(subtitle).color(p.muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), actions);
        },
    );
    ui.add_space(8.0);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        // Closing in the middle of the changes waits for them; closing once
        // more does not (the journal then sorts it out at the next start).
        if ctx.input(|i| i.viewport().close_requested()) && self.applying() && !self.closing {
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if self.closing && !self.applying() {
            self.closing = false;
            if self.result.is_none() && self.notice.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.handle_screenshot(ctx);
        self.rail(ctx);

        let p = pal_ctx(ctx);
        let mut actions = Vec::new();
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(26, 20)),
            )
            .show(ctx, |ui| match self.tab {
                Tab::Overview => super::overview::ui(ui, &self.m, &mut actions),
                Tab::Settings => self.settings_view.ui(ui, &self.m, &mut actions),
                Tab::Apps => self.apps_view.ui(ui, &self.m, &mut actions),
                Tab::History => self.history_view.ui(ui, &self.m, &mut actions),
                Tab::Profiles => self.profiles_view.ui(ui, &self.m, &mut actions),
            });
        for a in actions {
            self.run_action(a);
        }

        self.preview_dialog(ctx);
        self.result_dialog(ctx);
        self.notice_dialog(ctx);
        self.about_dialog(ctx);
        self.busy_overlay(ctx);
        self.toasts_ui(ctx);
        if self.m.busy.is_some() || self.m.apps.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Screenshots must not depend on where the mouse happens to be.
        if self.shot.is_some() {
            raw_input.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::PointerMoved(_)
                        | egui::Event::MouseMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::MouseWheel { .. }
                )
            });
            raw_input.events.push(egui::Event::PointerGone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Hive;

    fn change(title: &str, name: &str) -> Change {
        Change {
            tweak: title.into(),
            title: title.into(),
            target: Target::Reg {
                hive: Hive::CurrentUser,
                path: "Software\\Test".into(),
                name: name.into(),
            },
            before: Snap::Reg(None),
            after: Snap::Reg(None),
        }
    }

    #[test]
    fn what_is_unticked_in_the_preview_is_left_out() {
        let (a, b, c) = (change("One", "a"), change("One", "b"), change("Two", "c"));
        let mut p = Preview::new("Apply", vec![a.clone(), b.clone(), c.clone()]);
        assert_eq!(p.work(5).changes.len(), 3);
        p.skipped.insert(group_key(&a));
        let work = p.work(5);
        assert_eq!(work.changes, vec![c.clone()]);
        assert_eq!((work.undo, work.time), (None, 5));
        // In an undo, the entries of what was unticked must stay open.
        let step = |c: Option<&Change>, id| UndoStep {
            change: c.cloned(),
            entries: vec![id],
        };
        p.undo = Some(vec![step(Some(&a), 1), step(Some(&c), 2), step(None, 3)]);
        let undo = p.work(5).undo.unwrap();
        assert_eq!(undo, vec![step(Some(&c), 2), step(None, 3)]);
    }
}
