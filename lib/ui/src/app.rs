use crate::{
    credentials::{Questions, credentials},
    dialog::{self, Dialog},
    env::{Effect, Env, WindowCommand, WindowInfo},
    external::External,
    header::{self, Header},
    icon::Icon,
    notice::Notice,
    operation::{self, Operation, Outcome},
    repository::Opened,
    theme::Theme,
    widget::header_button,
    workspace::{StartSelection, Workspace},
};
use egui::{Context, Key, KeyboardShortcut, Modifiers, Rect, Ui, UiBuilder};
use gitgrs_git::{GitError, Repository};
use gitgrs_remote::Credentials;
use gitgrs_settings::{Activity, Files, StoreError, ThemeChoice};
use gitgrs_worker::{JobFailure, SpawnError, Spawner, Task, Waker};
use std::{mem, num::NonZeroUsize, path::PathBuf, sync::Arc, thread};

const BACKGROUND_THREADS: NonZeroUsize = NonZeroUsize::new(2).unwrap();

/// What a window shows at first.
#[derive(Clone, Debug, Default)]
pub struct Start {
    /// The repository to open. Without one the window lists the projects.
    pub repository: Option<PathBuf>,
    pub activity: Option<Activity>,
    pub selection: StartSelection,
}

/// Everything in a window.
pub struct App {
    tools: Tools,
    start: Start,
    screen: Screen,
    overlay: Overlay,
    external: External,
    saving: Option<Task<(), StoreError>>,
    effects: Vec<Effect>,
}

/// What every view needs.
struct Tools {
    files: Arc<Files>,
    spawner: Spawner,
    background: Spawner,
    theme: Theme,
    credentials: Credentials,
}

/// What is shown on top of the screen.
struct Overlay {
    questions: Questions,
    notice: Option<Notice>,
    dialogs: Vec<Box<dyn Dialog>>,
    operations: Vec<Operation>,
    /// Jobs that are not shown.
    awaited: Vec<Task<Outcome, Notice>>,
}

impl Overlay {
    fn show(&mut self, ui: &Ui, env: &mut Env<'_>) {
        self.questions.show_new(env);
        operation::poll_awaited(&mut self.awaited, env);
        operation::show_all(&mut self.operations, ui, env);
        dialog::show_top(&mut self.dialogs, ui, env);
    }
}

/// What of an [`App`] can change while the tools are in use.
struct Parts<'app> {
    start: &'app Start,
    screen: &'app mut Screen,
    overlay: &'app mut Overlay,
    external: &'app mut External,
}

enum Screen {
    Projects,
    Opening(Task<Opened, GitError>),
    Workspace(Box<Workspace>),
}

impl App {
    /// # Errors
    ///
    /// If the system refuses to start a thread.
    pub fn new(context: &Context, files: Arc<Files>, start: Start) -> Result<Self, SpawnError> {
        let waker = context.clone();
        let waker = Waker::new(move || waker.request_repaint());
        // One more than there are processors, because some of the jobs wait for the disk.
        let threads = thread::available_parallelism()
            .unwrap_or(NonZeroUsize::MIN)
            .saturating_add(1);
        let theme = Theme::dark();
        theme.apply(context);
        let (credentials, questions) = credentials(waker.clone());
        let tools = Tools {
            credentials,
            files,
            background: Spawner::new(BACKGROUND_THREADS, waker.clone())?,
            spawner: Spawner::new(threads, waker)?,
            theme,
        };
        let mut app = Self {
            tools,
            screen: Screen::Projects,
            overlay: Overlay {
                questions,
                notice: None,
                dialogs: Vec::new(),
                operations: Vec::new(),
                awaited: Vec::new(),
            },
            saving: None,
            external: External::default(),
            effects: Vec::new(),
            start,
        };
        if let Some(path) = app.start.repository.clone() {
            app.open(path);
        }
        Ok(app)
    }

    /// Show the questions of somebody else.
    #[cfg(test)]
    pub(crate) fn listen_to(&mut self, questions: Questions) {
        self.overlay.questions = questions;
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

    fn open(&mut self, path: PathBuf) {
        let read = move |_: &_, _: &_| Opened::read(Repository::discover(&path)?);
        self.screen = Screen::Opening(self.tools.spawner.spawn(read));
    }

    /// Draw the window, and say what it asks of the window system.
    pub fn frame(&mut self, ui: &mut Ui, window: WindowInfo) -> Vec<WindowCommand> {
        self.choose_theme(ui.ctx(), window);
        let rect = ui.max_rect();
        let pane = self.tools.theme.surface.pane;
        ui.painter().rect_filled(rect, 0.0, pane);
        self.with_env(window, |app, env| {
            app.external.poll(env);
            Self::poll(app.screen, app.start, env);
            Self::show_screen(app.screen, &mut app.overlay.notice, ui, rect, env);
            app.overlay.show(ui, env);
        });
        let commands = self.apply(ui.ctx());
        self.save();
        commands
    }

    /// Do something that needs what a view needs.
    fn with_env(&mut self, window: WindowInfo, act: impl FnOnce(Parts<'_>, &mut Env<'_>)) {
        let preferences = self.tools.files.preferences.get();
        let mut env = Env {
            theme: &self.tools.theme,
            preferences: &preferences,
            files: &self.tools.files,
            spawner: &self.tools.spawner,
            background: &self.tools.background,
            credentials: &self.tools.credentials,
            window,
            effects: &mut self.effects,
        };
        let parts = Parts {
            start: &self.start,
            screen: &mut self.screen,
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
        if wants_dark != self.tools.theme.is_dark {
            self.tools.theme = if wants_dark {
                Theme::dark()
            } else {
                Theme::light()
            };
            self.tools.theme.apply(context);
        }
    }

    fn poll(screen: &mut Screen, start: &Start, env: &mut Env<'_>) {
        match screen {
            Screen::Projects => {}
            Screen::Opening(task) => match task.poll() {
                None => {}
                Some(Ok(opened)) => {
                    let preferred = env.preferences.interface.start_with;
                    let activity = start.activity.unwrap_or(preferred);
                    let workspace = Workspace::new(opened, activity, &start.selection, env);
                    *screen = Screen::Workspace(Box::new(workspace));
                }
                Some(Err(error)) => {
                    env.report(Notice::error("The repository could not be opened", &error));
                    *screen = Screen::Projects;
                }
            },
            Screen::Workspace(workspace) => workspace.poll(env),
        }
    }

    fn show_screen(
        screen: &mut Screen,
        notice: &mut Option<Notice>,
        ui: &mut Ui,
        rect: Rect,
        env: &mut Env<'_>,
    ) {
        let (bar, mut body) = rect.split_top_bottom_at_y(rect.top() + header::HEIGHT);
        if let Some(shown) = notice {
            let builder = UiBuilder::new().max_rect(body);
            let strip = ui.scope_builder(builder, |ui| shown.show(ui, env));
            body = body.with_min_y(strip.response.rect.bottom());
            if strip.inner {
                *notice = None;
            }
        }
        match screen {
            Screen::Projects | Screen::Opening(_) => {
                let header = Header {
                    title: "Projects",
                    subtitle: "",
                    activity: None,
                    is_searching: None,
                };
                header.show(ui, bar, env, &mut |_, _| {}, &mut |_, _| {});
            }
            Screen::Workspace(workspace) => {
                let header = Header {
                    title: &workspace.heading.title,
                    subtitle: &workspace.heading.branch,
                    activity: Some(workspace.activity),
                    is_searching: workspace.is_searching(),
                };
                let mut menu = |ui: &mut Ui, env: &mut Env<'_>| {
                    header_button(ui, Icon::Dots, "Menu", env.theme);
                };
                let action = header.show(ui, bar, env, &mut |_, _| {}, &mut menu);
                workspace.activity = action.activity.unwrap_or(workspace.activity);
                if action.toggles_search {
                    workspace.history.toggle_search(ui);
                }
                if action.goes_back {
                    env.emit(Effect::ShowProjects);
                }
                workspace.show(ui, body, env);
            }
        }
        react_to_keys(ui, env);
    }

    /// Do what the views have asked for. Returns what only the window system can do.
    fn apply(&mut self, context: &Context) -> Vec<WindowCommand> {
        let mut commands = Vec::new();
        for effect in mem::take(&mut self.effects) {
            context.request_repaint();
            match effect {
                Effect::Window(command) => commands.push(command),
                Effect::Report(notice) => self.overlay.notice = Some(notice),
                Effect::Show(dialog) => self.overlay.dialogs.push(dialog),
                Effect::Start(operation) => self.overlay.operations.push(operation),
                Effect::Await(job) => self.overlay.awaited.push(job),
                Effect::ShowProjects => {
                    self.screen = Screen::Projects;
                    commands.push(WindowCommand::SetTitle("gitgrs".to_owned()));
                }
                Effect::Reload => self.reload(),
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

    fn reload(&mut self) {
        self.with_env(WindowInfo::default(), |app, env| {
            if let Screen::Workspace(workspace) = app.screen {
                workspace.refresh(env);
            }
        });
    }

    /// Write the files that have changed, in the background.
    fn save(&mut self) {
        match self.saving.as_mut().and_then(Task::poll) {
            Some(Err(JobFailure::Failed(error))) => {
                let notice = Notice::error("The settings could not be saved", &error);
                self.overlay.notice = Some(notice);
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

/// The shortcuts that work everywhere.
fn react_to_keys(ui: &Ui, env: &mut Env<'_>) {
    let pressed = |modifiers, key| {
        let shortcut = KeyboardShortcut::new(modifiers, key);
        ui.input_mut(|input| input.consume_shortcut(&shortcut))
    };
    if pressed(Modifiers::COMMAND, Key::R) || pressed(Modifiers::NONE, Key::F5) {
        env.emit(Effect::Reload);
    }
    let windows = [
        (Key::N, WindowCommand::Open(None)),
        (Key::Q, WindowCommand::Quit),
        (Key::W, WindowCommand::Close),
    ];
    for (key, command) in windows {
        if pressed(Modifiers::COMMAND, key) {
            env.command(command);
        }
    }
}
