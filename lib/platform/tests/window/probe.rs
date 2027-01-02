use super::observer::Observer;
use egui::{CentralPanel, Context, Event, Id, TextEdit, Ui, vec2};
use gitgrs_fixture::XServer;
use gitgrs_platform::{
    App, Environment, PlatformError, Window, WindowHandle, WindowOptions, WindowState, run,
};
use std::{
    mem::take,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Much longer than anything here takes on a machine that is not overloaded.
pub(super) const PATIENCE: Duration = Duration::from_secs(20);

/// Something to look at, in the place of the field.
pub(super) type Scene = fn(&mut Ui);

type Order = Box<dyn FnOnce(&mut Ui, &mut Window) + Send>;

/// What an app saw in a frame.
#[derive(Clone, Debug)]
pub(super) struct Report {
    /// The text of a field that has the focus and fills the window.
    pub(super) text: String,
    pub(super) events: Vec<Event>,
    pub(super) state: WindowState,
    pub(super) panics: Vec<String>,
}

/// An app that reports what happens to it, and does what a test orders.
struct Probe {
    text: String,
    has_field: Arc<AtomicBool>,
    may_close: bool,
    scene: Option<Scene>,
    orders: Receiver<Order>,
    reports: Sender<Report>,
    panics: Vec<String>,
}

/// A window on another thread.
pub(super) struct TestWindow {
    pub(super) handle: WindowHandle,
    pub(super) context: Context,
    /// The window on an X server. Zero elsewhere.
    pub(super) id: u32,
    has_field: Arc<AtomicBool>,
    orders: Sender<Order>,
    reports: Receiver<Report>,
    thread: JoinHandle<Result<(), PlatformError>>,
}

impl App for Probe {
    fn frame(&mut self, ui: &mut Ui, window: &mut Window) {
        let events = ui.input(|input| input.events.clone());
        let has_field = self.has_field.load(Ordering::Relaxed);
        CentralPanel::default().show(ui, |ui| {
            if let Some(draw) = self.scene {
                return draw(ui);
            }
            if !has_field {
                return;
            }
            let field = TextEdit::multiline(&mut self.text)
                .id(Id::unique("field"))
                .desired_width(f32::INFINITY);
            ui.add_sized(ui.available_size(), field).request_focus();
        });
        while let Ok(order) = self.orders.try_recv() {
            order(ui, window);
        }
        let report = Report {
            text: self.text.clone(),
            events,
            state: window.state().clone(),
            panics: take(&mut self.panics),
        };
        // The test may be over.
        let _ = self.reports.send(report);
    }

    fn may_close(&mut self) -> bool {
        self.may_close
    }

    fn frame_panicked(&mut self, message: &str) {
        self.panics.push(message.to_owned());
    }
}

/// What the window of a test is like unless the test says otherwise.
pub(super) fn options(server: &XServer, title: &str) -> WindowOptions {
    WindowOptions {
        size: vec2(400.0, 300.0),
        environment: Environment {
            display: Some(server.display().to_owned()),
            ..Environment::default()
        },
        ..WindowOptions::new("gitgrs-test", title)
    }
}

/// How an app begins.
#[derive(Default)]
pub(super) struct Beginning {
    pub(super) text: String,
    pub(super) refuses_to_close: bool,
    pub(super) scene: Option<Scene>,
}

impl TestWindow {
    pub(super) fn open(server: &XServer, observer: &Observer, title: &str) -> Self {
        Self::open_with(observer, options(server, title), Beginning::default())
    }

    /// Open a window and give it the focus.
    pub(super) fn open_with(
        observer: &Observer,
        options: WindowOptions,
        beginning: Beginning,
    ) -> Self {
        let title = options.title.clone();
        let mut window = Self::start(options, beginning);
        window.id = observer.wait_for_window(&title);
        observer.focus(window.id);
        window.wait_for("the focus", |report| report.state.is_focused);
        window
    }

    /// Open a window, and do not wait for it to appear.
    pub(super) fn start(options: WindowOptions, beginning: Beginning) -> Self {
        let (orders, orders_to_follow) = channel();
        let (reports_to_send, reports) = channel();
        let (send_handles, handles) = channel();
        let has_field = Arc::new(AtomicBool::new(true));
        let shows_field = Arc::clone(&has_field);
        let thread = thread::Builder::new()
            .spawn(move || {
                run(options, move |context, handle| {
                    send_handles
                        .send((context.clone(), handle.clone()))
                        .unwrap();
                    Ok(Probe {
                        text: beginning.text,
                        has_field: shows_field,
                        scene: beginning.scene,
                        may_close: !beginning.refuses_to_close,
                        orders: orders_to_follow,
                        reports: reports_to_send,
                        panics: Vec::new(),
                    })
                })
            })
            .unwrap();
        let (context, handle) = handles.recv_timeout(PATIENCE).unwrap();
        Self {
            handle,
            context,
            id: 0,
            has_field,
            orders,
            reports,
            thread,
        }
    }

    /// Have the app do something during a frame.
    pub(super) fn order(&self, order: impl FnOnce(&mut Ui, &mut Window) + Send + 'static) {
        self.orders.send(Box::new(order)).unwrap();
        self.handle.wake();
    }

    /// Have the app look something up during a frame.
    pub(super) fn ask<Answer: Send + 'static>(
        &self,
        question: impl FnOnce(&mut Ui) -> Answer + Send + 'static,
    ) -> Answer {
        let (answer, receive) = channel();
        self.order(move |ui, _| answer.send(question(ui)).unwrap());
        receive.recv_timeout(PATIENCE).unwrap()
    }

    /// Take the field away, where it would spend its time on the layout of a large text.
    pub(super) fn without_field(&self) {
        self.has_field.store(false, Ordering::Relaxed);
        self.handle.wake();
        self.settle();
    }

    /// Wait for a frame that is as expected.
    pub(super) fn wait_for(&self, what: &str, is_expected: impl Fn(&Report) -> bool) -> Report {
        let deadline = Instant::now() + PATIENCE;
        let mut last = None;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.reports.recv_timeout(left) {
                Ok(report) if is_expected(&report) => return report,
                Ok(report) => last = Some(report),
                Err(error) => panic!("no frame with {what} ({error}); the last one: {last:?}"),
            }
        }
    }

    /// Wait until an event arrives, and return it with everything before it.
    pub(super) fn events_until(&self, what: &str, is_last: impl Fn(&Event) -> bool) -> Vec<Event> {
        let mut events = Vec::new();
        loop {
            let report = self.wait_for(what, |report| !report.events.is_empty());
            for event in report.events {
                let is_over = is_last(&event);
                events.push(event);
                if is_over {
                    return events;
                }
            }
        }
    }

    /// Wait until the window has nothing to draw for a while.
    pub(super) fn settle(&self) -> Option<Report> {
        let mut last = None;
        loop {
            match self.reports.recv_timeout(Duration::from_millis(300)) {
                Ok(report) => last = Some(report),
                Err(RecvTimeoutError::Timeout) => return last,
                Err(RecvTimeoutError::Disconnected) => panic!("the window closed"),
            }
        }
    }

    /// Look at the frames that are there.
    pub(super) fn take_reports(&self, take: impl FnMut(Report)) {
        self.reports.try_iter().for_each(take);
    }

    pub(super) fn has_frame_within(&self, duration: Duration) -> bool {
        self.reports.recv_timeout(duration).is_ok()
    }

    /// Wait until the window has closed by itself, and check that nothing went wrong.
    pub(super) fn closes_well(self) {
        let error = self.wait_for_end();
        assert!(error.is_none(), "{error:?}");
    }

    /// Wait until the window has closed, and return why if something went wrong.
    pub(super) fn wait_for_end(self) -> Option<PlatformError> {
        let deadline = Instant::now() + PATIENCE;
        while !self.thread.is_finished() {
            assert!(Instant::now() < deadline, "the window does not close");
            thread::sleep(Duration::from_millis(2));
        }
        self.thread.join().unwrap().err()
    }

    pub(super) fn close(self) {
        self.order(|_, window| window.close());
        self.closes_well();
    }
}
