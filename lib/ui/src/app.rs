use crate::{
    author, avatar,
    bidi::Reordering,
    credentials::{Questions, credentials},
    dialog::{self, Dialog, Exit},
    env::{Effect, Env, WindowCommand, WindowInfo},
    external::External,
    header::{self, Header, Place, Side},
    keyboard::notice_keyboard,
    notice::{Notice, Notices},
    operation::{self, Operation, Outcome},
    projects::ProjectsView,
    repository::Opened,
    text_font,
    theme::Theme,
    user::User,
    workspace::{StartSelection, Workspace},
};
use egui::{Context, Rect, Stroke, StrokeKind, Ui, UiBuilder};
use gitgrs_avatar::Avatars;
use gitgrs_git::{GitResult, RefName, Repository};
use gitgrs_remote::Credentials;
use gitgrs_settings::{Activity, Files, StoreError, ThemeChoice};
use gitgrs_worker::{JobFailure, SpawnError, Spawner, Task, Waker};
use opening::Openings;
use std::{
    fmt::Display,
    mem,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

mod keys;
mod menu;
mod opening;

const BACKGROUND_THREADS: NonZeroUsize = NonZeroUsize::new(2).unwrap();

/// What a window shows at first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Start {
    /// The repository to open. Without one the window lists the projects.
    pub repository: Option<PathBuf>,
    /// What takes the place of the working directory of that repository, as `GIT_WORK_TREE`
    /// does for git.
    pub work_tree: Option<PathBuf>,
    pub activity: Option<Activity>,
    pub selection: StartSelection,
}

impl Start {
    /// Open a repository in the way that the user prefers.
    #[must_use]
    pub fn on(repository: PathBuf) -> Self {
        Self {
            repository: Some(repository),
            ..Self::default()
        }
    }
}

/// Everything in a window.
pub struct App {
    tools: Tools,
    screen: Screen,
    projects: ProjectsView,
    openings: Openings,
    overlay: Overlay,
    external: External,
    saving: Option<Task<(), StoreError>>,
    effects: Vec<Effect>,
    in_effect: InEffect,
}

/// What has been done about the preferences and the desktop so far.
#[derive(Default)]
struct InEffect {
    reduces_motion: bool,
    font: Option<String>,
}

/// What every view needs.
struct Tools {
    files: Arc<Files>,
    user: Arc<User>,
    spawner: Spawner,
    background: Spawner,
    theme: Theme,
    credentials: Credentials,
}

/// What is shown on top of the screen.
struct Overlay {
    questions: Questions,
    notices: Notices,
    dialogs: Vec<Box<dyn Dialog>>,
    operations: Vec<Operation>,
    /// Jobs that are not shown.
    awaited: Vec<Task<Outcome, Notice>>,
}

impl Overlay {
    fn new(questions: Questions) -> Self {
        Self {
            questions,
            notices: Notices::default(),
            dialogs: Vec::new(),
            operations: Vec::new(),
            awaited: Vec::new(),
        }
    }

    fn show(&mut self, ui: &Ui, env: &mut Env<'_>) {
        self.questions.show_new(env);
        operation::poll_awaited(&mut self.awaited, env);
        operation::show_all(&mut self.operations, ui, env);
        dialog::show_top(&mut self.dialogs, ui, env);
    }
}

/// Take back what has not been finished. A program that ends before would leave files half
/// changed.
impl Drop for App {
    fn drop(&mut self) {
        let mut dialogs = mem::take(&mut self.overlay.dialogs);
        self.with_env(WindowInfo::default(), |_, env| {
            for dialog in &mut dialogs {
                dialog.leave(Exit::Window, env);
            }
        });
        drop(dialogs);
        // Without the questions, nobody waits for an answer of the user any more.
        self.overlay = Overlay::new(Questions::none());
        // Some may hold a job that has just begun.
        self.effects.clear();
        self.screen = Screen::Projects;
        self.projects = ProjectsView::default();
        self.tools.spawner.wait_for_writers();
    }
}

/// What of an [`App`] can change while the tools are in use.
struct Parts<'app> {
    screen: &'app mut Screen,
    projects: &'app mut ProjectsView,
    openings: &'app mut Openings,
    overlay: &'app mut Overlay,
    external: &'app mut External,
}

enum Screen {
    Projects,
    Workspace(Box<Workspace>),
}

/// One more than there are processors, because some of the jobs wait for the disk.
pub(crate) fn job_threads() -> NonZeroUsize {
    let processors = thread::available_parallelism();
    processors.unwrap_or(NonZeroUsize::MIN).saturating_add(1)
}

impl App {
    /// # Errors
    ///
    /// If the system refuses to start a thread.
    pub fn new(context: &Context, files: Arc<Files>, start: Start) -> Result<Self, SpawnError> {
        let waker = context.clone();
        let waker = Waker::new(move || waker.request_repaint());
        let theme = Theme::dark();
        theme.apply(context, false);
        context.add_plugin(Reordering::default());
        if let Ok(avatars) = Avatars::of_user() {
            avatar::find_in(context, avatars);
        }
        let (credentials, questions) = credentials(waker.clone());
        let tools = Tools {
            credentials,
            files,
            user: Arc::new(User::current()),
            background: Spawner::new(BACKGROUND_THREADS, waker.clone())?,
            spawner: Spawner::new(job_threads(), waker)?,
            theme,
        };
        Ok(Self {
            tools,
            screen: Screen::Projects,
            projects: ProjectsView::default(),
            openings: Openings::new(start),
            overlay: Overlay::new(questions),
            saving: None,
            external: External::default(),
            effects: Vec::new(),
            in_effect: InEffect::default(),
        })
    }

    /// Show the questions of somebody else.
    #[cfg(test)]
    pub(crate) fn listen_to(&mut self, questions: Questions) {
        self.overlay.questions = questions;
    }

    /// Work with the files of somebody else.
    #[cfg(test)]
    pub(crate) fn act_for(&mut self, user: User) {
        self.tools.user = Arc::new(user);
    }

    #[cfg(test)]
    pub(crate) fn is_watching(&self) -> bool {
        matches!(&self.screen, Screen::Workspace(workspace) if workspace.is_watching())
    }

    /// Do something that a view would do in a frame.
    #[cfg(test)]
    pub(crate) fn act(&mut self, act: impl FnOnce(&mut Env<'_>)) {
        self.with_env(WindowInfo::default(), |_, env| act(env));
    }

    /// Show the user that something outside of the app went wrong.
    pub fn report(&mut self, title: impl Into<String>, reason: &(impl Display + 'static)) {
        self.overlay.notices.push(Notice::error(title, reason));
    }

    /// Show the user that the program goes on, though not quite as it was asked to.
    pub fn warn(&mut self, title: impl Into<String>, reason: &(impl Display + 'static)) {
        self.overlay.notices.push(Notice::warning(title, reason));
    }

    /// The path that the repository that is open can be opened with again.
    #[must_use]
    pub fn repository(&self) -> Option<PathBuf> {
        let opened = self.screen.opened()?;
        Some(opened.repository.address().to_owned())
    }

    /// Whether a repository is on its way to the screen.
    #[must_use]
    pub fn is_opening(&self) -> bool {
        self.openings.is_busy()
    }

    /// Say which families of a fixed width the user can choose from.
    pub fn offer_text_fonts(&self, context: &Context, families: Vec<String>) {
        text_font::offer(context, families);
    }

    /// Say why the font that the user has chosen is not in use, or that it is.
    pub fn judge_text_font(&self, context: &Context, problem: Option<String>) {
        text_font::judge(context, problem);
    }

    /// Draw the window, and say what it asks of the window system.
    pub fn frame(&mut self, ui: &mut Ui, window: WindowInfo) -> Vec<WindowCommand> {
        self.choose_theme(ui.ctx(), window);
        self.choose_font();
        let rect = ui.max_rect();
        let pane = self.tools.theme.surface.pane;
        ui.painter().rect_filled(rect, 0.0, pane);
        notice_keyboard(ui);
        self.with_env(window, |app, env| {
            app.external.poll(env);
            if let Some(workspace) = app.openings.poll(env) {
                *app.screen = Screen::Workspace(Box::new(workspace));
            }
            keys::react(ui, app.screen, app.overlay, env);
            let Parts {
                screen,
                projects,
                openings,
                overlay,
                ..
            } = app;
            if let Screen::Workspace(workspace) = screen {
                workspace.poll(env);
            }
            let (bar, body) = rect.split_top_bottom_at_y(rect.top() + header::HEIGHT);
            let body = show_notice(&mut overlay.notices, ui, body, env);
            match (openings.progress(), screen) {
                (Some(opening), _) => opening.show(ui, bar, body, env),
                (None, Screen::Projects) => show_projects(projects, ui, bar, body, env),
                (None, Screen::Workspace(workspace)) => {
                    show_workspace(workspace, ui, bar, body, env);
                }
            }
            overlay.show(ui, env);
        });
        if !window.is_maximized {
            let border = Stroke::new(1.0, self.tools.theme.surface.border);
            ui.painter()
                .rect_stroke(rect, 0.0, border, StrokeKind::Inside);
        }
        let commands = self.apply(ui.ctx());
        self.save();
        commands
    }

    /// Do something that needs what a view needs.
    fn with_env(&mut self, window: WindowInfo, act: impl FnOnce(Parts<'_>, &mut Env<'_>)) {
        let is_blocked = !self.overlay.dialogs.is_empty();
        let preferences = self.tools.files.preferences.get();
        let mut env = Env {
            theme: &self.tools.theme,
            preferences: &preferences,
            files: &self.tools.files,
            user: &self.tools.user,
            spawner: &self.tools.spawner,
            background: &self.tools.background,
            credentials: &self.tools.credentials,
            window,
            is_blocked,
            effects: &mut self.effects,
        };
        let parts = Parts {
            screen: &mut self.screen,
            projects: &mut self.projects,
            openings: &mut self.openings,
            overlay: &mut self.overlay,
            external: &mut self.external,
        };
        act(parts, &mut env);
    }

    fn choose_theme(&mut self, context: &Context, window: WindowInfo) {
        let wants_dark = match self.tools.files.preferences.get().interface.theme {
            ThemeChoice::System => window.prefers_dark.unwrap_or(true),
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
        };
        let is_known = wants_dark == self.tools.theme.is_dark
            && window.reduces_motion == self.in_effect.reduces_motion;
        if !is_known {
            self.tools.theme = if wants_dark {
                Theme::dark()
            } else {
                Theme::light()
            };
            self.tools.theme.apply(context, window.reduces_motion);
            self.in_effect.reduces_motion = window.reduces_motion;
        }
    }

    fn choose_font(&mut self) {
        let preferences = self.tools.files.preferences.get();
        let wanted = preferences.interface.monospace_font.clone();
        // The name is empty before the user has entered one.
        let wanted = wanted.filter(|family| !family.trim().is_empty());
        if wanted != self.in_effect.font {
            self.in_effect.font.clone_from(&wanted);
            let command = WindowCommand::UseTextFont(wanted);
            self.effects.push(Effect::Window(command));
        }
    }

    /// Do what the views have asked for. Returns what only the window system can do.
    fn apply(&mut self, context: &Context) -> Vec<WindowCommand> {
        let mut commands = Vec::new();
        for effect in mem::take(&mut self.effects) {
            context.request_repaint();
            match effect {
                Effect::Window(command) => commands.push(command),
                Effect::Report(notice) => self.overlay.notices.push(notice),
                Effect::Settle(title) => self.overlay.notices.settle(title),
                Effect::Show(dialog) => {
                    dialog::forget_fields(context);
                    self.overlay.dialogs.push(dialog);
                }
                Effect::Start(operation) => {
                    operation::begin(&mut self.overlay.operations, operation);
                }
                Effect::Await(job) => self.overlay.awaited.push(job),
                Effect::ShowProjects => {
                    self.screen = Screen::Projects;
                    self.projects.refresh();
                    self.overlay.notices.clear();
                    commands.push(WindowCommand::SetTitle("gitgrs".to_owned()));
                }
                Effect::Reload => self.reload(),
                Effect::FollowRename(names) => self.screen.follow_rename(names),
                // A directory above is not searched, because the user would then work on
                // another repository than the one in the list.
                Effect::Open(path) => self.open(path, Repository::open),
                Effect::OpenAround(path) => self.open(path, Repository::discover),
                Effect::ShowAuthorDetails => {
                    self.with_env(WindowInfo::default(), |app, env| {
                        author::show(app.screen.opened(), env);
                    });
                }
                Effect::CopyText(text) => context.copy_text(text),
                Effect::OpenVersion(repository, version) => {
                    self.with_env(WindowInfo::default(), |app, env| {
                        app.external.open(repository, version, env);
                    });
                }
            }
        }
        commands
    }

    fn open(&mut self, path: PathBuf, find: fn(&Path) -> GitResult<Repository>) {
        self.overlay.notices.clear();
        self.with_env(WindowInfo::default(), |app, env| {
            app.openings.start(path, find, app.screen.opened(), env);
        });
    }

    fn reload(&mut self) {
        self.with_env(WindowInfo::default(), |app, env| match app.screen {
            Screen::Projects => app.projects.reload(),
            Screen::Workspace(workspace) => workspace.refresh(env),
        });
    }

    /// Write the files that have changed, in the background.
    fn save(&mut self) {
        match self.saving.as_mut().and_then(Task::poll) {
            Some(Err(JobFailure::Failed(error))) => {
                let notice = Notice::error("The settings could not be saved", &error);
                self.overlay.notices.push(notice);
                self.saving = None;
            }
            Some(_) => self.saving = None,
            None => {}
        }
        if self.saving.is_none() && !self.tools.files.is_saved() {
            let files = Arc::clone(&self.tools.files);
            self.saving = Some(self.tools.spawner.spawn(move |_, _| files.save()));
        }
    }
}

impl Screen {
    fn follow_rename(&mut self, names: [RefName; 2]) {
        if let Self::Workspace(workspace) = self {
            workspace.follow_rename(names);
        }
    }

    fn opened(&self) -> Option<&Opened> {
        match self {
            Self::Projects => None,
            Self::Workspace(workspace) => Some(workspace.opened().as_ref()),
        }
    }
}

/// Draw the message under the header bar if there is one. Returns what it leaves.
fn show_notice(notices: &mut Notices, ui: &mut Ui, body: Rect, env: &mut Env<'_>) -> Rect {
    let Some(shown) = notices.top() else {
        return body;
    };
    let builder = UiBuilder::new().max_rect(body);
    let strip = ui.scope_builder(builder, |ui| shown.show(ui, env));
    if strip.inner {
        notices.close();
    }
    body.with_min_y(strip.response.rect.bottom())
}

fn show_projects(
    projects: &mut ProjectsView,
    ui: &mut Ui,
    bar: Rect,
    body: Rect,
    env: &mut Env<'_>,
) {
    let title = projects.title();
    let header = Header {
        title: &title,
        subtitle: "",
        place: projects.place(env),
        is_searching: projects.is_searching(env),
    };
    let action = header.show(ui, bar, env, &mut |ui, env, side| match side {
        Side::Start => projects.show_header_start(ui, env),
        Side::End => {
            projects.show_header_end(ui, env);
            menu::show_for_projects(ui, env);
        }
    });
    if action.toggles_search {
        projects.toggle_search();
    }
    projects.show(ui, body, env);
}

fn show_workspace(
    workspace: &mut Workspace,
    ui: &mut Ui,
    bar: Rect,
    body: Rect,
    env: &mut Env<'_>,
) {
    let header = Header {
        title: &workspace.heading.title,
        subtitle: &workspace.heading.branch,
        place: if workspace.can_commit() {
            Place::Activity(workspace.activity())
        } else {
            Place::BareRepository
        },
        is_searching: workspace.is_searching(),
    };
    let action = header.show(ui, bar, env, &mut |ui, env, side| {
        if side == Side::End {
            menu::show_for_repository(ui, workspace.opened(), env);
        }
    });
    if let Some(activity) = action.activity {
        workspace.show_activity(activity);
    }
    if action.toggles_search {
        workspace.history.toggle_search(ui);
    }
    if action.goes_back {
        env.emit(Effect::ShowProjects);
    }
    workspace.show(ui, body, env);
}

#[cfg(test)]
mod tests;
