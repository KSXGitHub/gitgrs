use crate::{
    bidi::copyable,
    env::{Effect, Env},
    icon::Icon,
    notice::Notice,
    theme::SMALL_TEXT_SIZE,
};
use egui::{
    Align, Align2, Area, Context, Frame, Id, Label, Layout, Margin, Order, ProgressBar, RichText,
    Sense, Spinner, TextWrapMode, Ui, vec2,
};
use gitgrs_text::{spell_controls, spell_controls_in_lines};
use gitgrs_worker::{Cancel, JobFailure, Progress, Task};

const WIDTH: f32 = 460.0;
/// How far above the edge of the window it stays, because some views have a row of buttons there.
const ELEVATION: f32 = 64.0;
/// For how many seconds a success stays that nobody has to read.
const LINGERING: f64 = 3.0;

/// Something that the user has started, shown at the bottom of the window until it is over.
pub(crate) struct Operation {
    title: String,
    state: State,
}

enum State {
    Running(Task<Outcome, Notice>),
    Succeeded {
        message: String,
        /// Whether a part of it did not happen.
        is_partial: bool,
        /// When to go away. Something that offers a choice, or that has to be read, waits for
        /// the user.
        until: Option<f64>,
        offer: Option<Offer>,
    },
    Failed(Notice),
}

/// Something to do in the window once an operation is done.
pub(crate) type Sequel = Box<dyn FnOnce(&mut Env<'_>) + Send>;

/// A button for what the user may want to do next.
pub(crate) struct Offer {
    pub(crate) label: &'static str,
    pub(crate) sequel: Sequel,
}

/// What an operation did.
#[derive(Default)]
pub(crate) struct Outcome {
    /// What to tell the user. Without it, the operation goes away at once.
    pub(crate) message: String,
    /// Whether a part of it did not happen, which the message explains.
    pub(crate) is_partial: bool,
    pub(crate) sequel: Option<Sequel>,
    /// Only an operation that is shown until it is over can have one.
    pub(crate) offer: Option<Offer>,
}

impl Outcome {
    pub(crate) fn done(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            ..Self::default()
        }
    }

    /// Add a button to the message.
    pub(crate) fn with_offer(
        self,
        label: &'static str,
        sequel: impl FnOnce(&mut Env<'_>) + Send + 'static,
    ) -> Self {
        let sequel = Box::new(sequel);
        Self {
            offer: Some(Offer { label, sequel }),
            ..self
        }
    }

    /// Go on with something else.
    pub(crate) fn then(sequel: impl FnOnce(&mut Env<'_>) + Send + 'static) -> Self {
        Self {
            sequel: Some(Box::new(sequel)),
            ..Self::default()
        }
    }
}

/// Run a job that changes the repository, and read the repository again afterwards.
///
/// A job that was cancelled is over without a message, or says what it has done until then.
pub(crate) fn start(
    title: impl Into<String>,
    env: &mut Env<'_>,
    job: impl FnOnce(&Cancel, &Progress) -> Result<Outcome, Notice> + Send + 'static,
) {
    follow(title, env.spawner.spawn_writing(job), env);
}

/// Run a program of the user, which may be an editor or a terminal, and read the repository
/// again afterwards. It stays when the window closes.
pub(crate) fn start_program(
    title: impl Into<String>,
    env: &mut Env<'_>,
    job: impl FnOnce(&Cancel, &Progress) -> Result<Outcome, Notice> + Send + 'static,
) {
    follow(title, env.spawner.spawn_waiting(job).outlive(), env);
}

fn follow(title: impl Into<String>, task: Task<Outcome, Notice>, env: &mut Env<'_>) {
    env.emit(Effect::Start(Operation {
        title: title.into(),
        state: State::Running(task),
    }));
}

/// Show one more operation. It takes the place of one with a problem, if that was about the
/// same.
pub(crate) fn begin(operations: &mut Vec<Operation>, new: Operation) {
    operations.retain(|known| !(known.has_problem() && known.title == new.title));
    operations.push(new);
}

/// Whether an operation with a problem is shown.
pub(crate) fn has_problem(operations: &[Operation]) -> bool {
    operations.iter().any(Operation::has_problem)
}

/// Close the latest operation with a problem, if there is one.
pub(crate) fn close_problem(operations: &mut Vec<Operation>) {
    let latest = operations.iter().rposition(Operation::has_problem);
    let mut places = 0..;
    operations.retain(|_| places.next() != latest);
}

impl Operation {
    /// Whether it failed, or a part of it did not happen.
    fn has_problem(&self) -> bool {
        match self.state {
            State::Running(_) => false,
            State::Succeeded { is_partial, .. } => is_partial,
            State::Failed(_) => true,
        }
    }

    /// Take over the result. Returns whether there is nothing more to show.
    pub(crate) fn poll(&mut self, context: &Context, env: &mut Env<'_>) -> bool {
        let now = context.input(|input| input.time);
        let result = match &mut self.state {
            State::Running(task) => task.poll(),
            State::Succeeded { until: None, .. } | State::Failed(_) => return false,
            State::Succeeded {
                until: Some(until), ..
            } => {
                let left = *until - now;
                #[expect(clippy::cast_possible_truncation, reason = "it is a matter of seconds")]
                context.request_repaint_after_secs(left.max(0.0) as f32);
                return left <= 0.0;
            }
        };
        let Some(result) = result else {
            return false;
        };
        env.emit(Effect::Reload);
        let notice = match result {
            Ok(Outcome {
                message,
                is_partial,
                sequel,
                offer,
            }) => {
                if let Some(sequel) = sequel {
                    sequel(env);
                }
                let is_over = message.is_empty();
                let waits = is_partial || offer.is_some();
                let until = (!waits).then_some(now + LINGERING);
                self.state = State::Succeeded {
                    message,
                    is_partial,
                    until,
                    offer,
                };
                return is_over;
            }
            Err(JobFailure::Failed(notice)) => notice,
            Err(failure) => Notice::error(self.title.clone(), &failure),
        };
        self.state = State::Failed(notice);
        false
    }

    /// Draw the card. Returns whether it was closed.
    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> bool {
        let mut is_closed = false;
        ui.horizontal(|ui| {
            let (icon, colour) = match &self.state {
                State::Running(_) => (None, env.theme.ink.text),
                State::Succeeded {
                    is_partial: true, ..
                } => (Some(Icon::Error), env.theme.ink.warning),
                State::Succeeded { .. } => (Some(Icon::Check), env.theme.ink.success),
                State::Failed(_) => (Some(Icon::Error), env.theme.ink.error),
            };
            match icon {
                None => drop(ui.add(Spinner::new().size(20.0))),
                Some(icon) => {
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    icon.paint(ui.painter(), rect, colour);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                is_closed = self.show_button(ui) || self.show_offer(ui, env);
                ui.with_layout(Layout::top_down(Align::Min), |ui| self.show_text(ui));
            });
        });
        is_closed
    }

    fn show_button(&self, ui: &mut Ui) -> bool {
        let State::Running(task) = &self.state else {
            return ui.button("Close").clicked();
        };
        let is_cancelled = task.cancel_token().is_cancelled();
        if ui
            .add_enabled(!is_cancelled, egui::Button::new("Cancel"))
            .clicked()
        {
            task.cancel();
        }
        false
    }

    /// Draw what can be done next. Returns whether the user chose it.
    fn show_offer(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> bool {
        match &mut self.state {
            State::Running(_) => {}
            State::Failed(notice) => notice.show_remedy(ui, env),
            State::Succeeded { offer, .. } => {
                let chosen = offer.take_if(|offer| ui.button(offer.label).clicked());
                if let Some(chosen) = chosen {
                    (chosen.sequel)(env);
                    return true;
                }
            }
        }
        false
    }

    fn show_text(&self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 4.0;
        let (title, text) = match &self.state {
            State::Running(_) => (&self.title, ""),
            State::Succeeded { message, .. } => (&self.title, message.as_str()),
            State::Failed(notice) => (&notice.title, notice.text.as_str()),
        };
        ui.add(Label::new(RichText::new(spell_controls(title)).strong()).wrap());
        if !text.is_empty() {
            let text = RichText::new(spell_controls_in_lines(text)).size(SMALL_TEXT_SIZE);
            copyable(ui, text, TextWrapMode::Wrap);
        }
        if let State::Running(task) = &self.state
            && let Some(fraction) = task.progress().fraction()
        {
            ui.add(ProgressBar::new(fraction.get()).desired_height(6.0));
        }
    }
}

/// Go on with the jobs that nothing is shown about.
pub(crate) fn poll_awaited(jobs: &mut Vec<Task<Outcome, Notice>>, env: &mut Env<'_>) {
    jobs.retain_mut(|job| {
        match job.poll() {
            None => return true,
            Some(Ok(Outcome { sequel, .. })) => {
                if let Some(sequel) = sequel {
                    sequel(env);
                }
            }
            Some(Err(JobFailure::Failed(notice))) => env.report(notice),
            Some(Err(failure)) => {
                env.report(Notice::error("Something in gitgrs went wrong", &failure))
            }
        }
        false
    });
}

/// Draw the operations at the bottom of the window, and drop those that are over.
pub(crate) fn show_all(operations: &mut Vec<Operation>, ui: &Ui, env: &mut Env<'_>) {
    operations.retain_mut(|operation| !operation.poll(ui.ctx(), env));
    if operations.is_empty() {
        return;
    }
    let area = Area::new(Id::unique("operations"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -ELEVATION));
    area.show(ui.ctx(), |ui| {
        ui.set_width(WIDTH);
        operations.retain_mut(|operation| {
            let frame = Frame::popup(ui.style()).inner_margin(Margin::same(12));
            !frame.show(ui, |ui| operation.show(ui, env)).inner
        });
    });
}

#[cfg(test)]
mod tests;
