use super::{Run, history::Keeper};
use crate::{
    bidi::line_field,
    dialog::{Choice, Confirm, Dialog, FIRST_FIELD, Step, focus_once, show_named_buttons},
    env::{Effect, Env},
    icon::Icon,
    notice::Notice,
    operation::Outcome,
    widget::put_cursor_at_end,
};
use egui::{Key, Label, Modifiers, Sense, Ui, vec2};
use gitgrs_custom_action::Level;
use std::sync::Arc;

/// How many earlier inputs are offered at once.
const SUGGESTED: usize = 6;

/// Asks for what `$input` stands for.
struct InputDialog {
    run: Option<Run>,
    title: String,
    keeper: Keeper,
    text: String,
    /// The newest last.
    earlier: Vec<String>,
    /// The earlier input in the field, and what was there before.
    recalled: Option<(usize, String)>,
    is_new: bool,
}

/// Ask for an input, once the earlier ones are read.
pub(super) fn ask_for_input(run: Run, env: &mut Env<'_>) {
    let prompt = &run.action.input;
    let scope = run.subject.scope();
    let name = format!("{scope}.{}", run.action.id);
    let location = run.repository.location();
    let keeper = Keeper::new(&prompt.history, name, location.root(), env.user);
    let files = Arc::clone(env.files);
    let job = env.spawner.spawn(move |_, _| {
        let (earlier, problem) = match keeper.read(&files) {
            Ok(earlier) => (earlier, None),
            Err(error) => {
                let notice = Notice::warning("The earlier inputs could not be read", &error);
                (Vec::new(), Some(notice))
            }
        };
        let dialog = InputDialog {
            title: run.action.input.title.clone(),
            text: run.action.input.text.clone(),
            is_new: !run.action.input.shows_placeholder,
            run: Some(run),
            keeper,
            earlier,
            recalled: None,
        };
        Ok(Outcome::then(move |env| {
            env.emit(Effect::Show(Box::new(dialog)));
            if let Some(problem) = problem {
                env.report(problem);
            }
        }))
    });
    env.emit(Effect::Await(job));
}

impl InputDialog {
    /// Put an older or a newer input in the field. After the newest comes what was there
    /// before.
    fn recall(&mut self, ui: &Ui) {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let position = self.recalled.as_ref().map(|(position, _)| *position);
        let wanted = if pressed(Key::ArrowUp) {
            position.unwrap_or(self.earlier.len()).checked_sub(1)
        } else if pressed(Key::ArrowDown) {
            position.map(|position| position.saturating_add(1))
        } else {
            return;
        };
        let Some(wanted) = wanted else {
            return;
        };
        if let Some(earlier) = self.earlier.get(wanted).cloned() {
            let before = std::mem::replace(&mut self.text, earlier);
            let draft = self.recalled.take().map(|(_, draft)| draft);
            self.recalled = Some((wanted, draft.unwrap_or(before)));
        } else if let Some((_, draft)) = self.recalled.take() {
            self.text = draft;
        }
        put_cursor_at_end(ui, *FIRST_FIELD, &self.text);
    }

    /// Offer the earlier inputs that begin with what is in the field.
    fn suggest(&mut self, ui: &mut Ui) {
        if self.text.is_empty() || self.recalled.is_some() {
            return;
        }
        let earlier = self.earlier.iter().rev();
        let fitting = earlier.filter(|input| input.starts_with(&self.text));
        let fitting = fitting.filter(|input| **input != self.text);
        let mut chosen = None;
        for input in fitting.take(SUGGESTED) {
            if ui.selectable_label(false, input).clicked() {
                chosen = Some(input.clone());
            }
        }
        if let Some(chosen) = chosen {
            self.text = chosen;
            put_cursor_at_end(ui, *FIRST_FIELD, &self.text);
            ui.memory_mut(|memory| memory.request_focus(*FIRST_FIELD));
        }
    }
}

impl Dialog for InputDialog {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(420.0);
        focus_once(ui, &mut self.is_new, *FIRST_FIELD);
        if ui.memory(|memory| memory.has_focus(*FIRST_FIELD)) {
            self.recall(ui);
        }
        let Some(run) = &self.run else {
            return Step::Close;
        };
        let prompt = run.action.input.clone();
        let label = ui.label(&prompt.label);
        let field = line_field(ui, &mut self.text, *FIRST_FIELD, |field| {
            let field = field.hint_text(&prompt.placeholder);
            field.desired_width(f32::INFINITY)
        });
        let field = field.labelled_by(label.id);
        if field.changed() {
            self.recalled = None;
        }
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        self.suggest(ui);
        let confirm = Confirm {
            label: &prompt.confirm,
            is_enabled: !self.text.trim().is_empty(),
            is_destructive: false,
        };
        let is_entered = is_entered && confirm.is_enabled;
        let clicked = show_named_buttons(ui, env, confirm, &prompt.cancel);
        match clicked.or(is_entered.then_some(Choice::Confirm)) {
            None => return Step::Stay,
            Some(Choice::Cancel) => {}
            Some(Choice::Confirm) => {
                self.keeper.clone().remember(self.text.clone(), env);
                if let Some(run) = self.run.take() {
                    run.with_input(&self.text, env);
                }
            }
        }
        Step::Close
    }
}

/// Asks for the consent that `$question` stands for.
struct ConsentDialog {
    run: Option<Run>,
    title: String,
}

pub(super) fn ask_for_consent(run: Run, env: &mut Env<'_>) {
    env.emit(Effect::Show(Box::new(ConsentDialog {
        title: run.action.question.title.clone(),
        run: Some(run),
    })));
}

impl Dialog for ConsentDialog {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        let Some(run) = &self.run else {
            return Step::Close;
        };
        let question = run.action.question.clone();
        let ink = &env.theme.ink;
        let (icon, colour) = match question.level {
            Level::Info | Level::Question => (Icon::Info, ink.link),
            Level::Warning => (Icon::Error, ink.warning),
            Level::Error => (Icon::Error, ink.error),
        };
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            icon.paint(ui.painter(), rect, colour);
            ui.add(Label::new(&question.message).wrap());
        });
        let confirm = Confirm {
            label: &question.confirm,
            is_enabled: true,
            is_destructive: matches!(question.level, Level::Warning | Level::Error),
        };
        match show_named_buttons(ui, env, confirm, &question.cancel) {
            None => return Step::Stay,
            Some(Choice::Cancel) => {}
            Some(Choice::Confirm) => {
                if let Some(run) = self.run.take() {
                    run.start(env);
                }
            }
        }
        Step::Close
    }
}
