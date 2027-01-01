use super::{FIRST_FIELD, Form, FormDialog, Readiness, text_field};
use crate::{env::Env, notice::Notice, operation::Outcome, testing::Stage};
use egui::{Key, Modifiers, Ui};
use gitgrs_worker::Task;
use std::sync::mpsc::{Receiver, channel};

/// A name, and what a job waits for before it refuses that.
struct Refused {
    name: String,
    hold: Option<Receiver<()>>,
}

impl Form for Refused {
    fn title(&self) -> String {
        "A form".to_owned()
    }

    fn confirm(&self) -> &'static str {
        "Send"
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> bool {
        text_field(ui, "Name", &mut self.name, *FIRST_FIELD)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let hold = self.hold.take()?;
        let refuse = move |_: &_, _: &_| {
            // The sender goes away once the job may end.
            let _ = hold.recv();
            Err(Notice::error("Refused", &"the name is taken"))
        };
        Some(env.spawner.spawn(refuse))
    }
}

/// The field is disabled while the job runs, and nothing disabled has the keyboard.
#[test]
fn a_form_has_the_keyboard_again_after_a_long_job_has_failed() {
    let mut stage = Stage::with_home();
    let (release, hold) = channel::<()>();
    let form = Refused {
        name: "first".to_owned(),
        hold: Some(hold),
    };
    stage.act(|env| FormDialog::open(form, env));
    stage.wait_for("A form");
    stage.key(Modifiers::NONE, Key::End);
    stage.key(Modifiers::NONE, Key::Enter);
    for _ in 0..3 {
        stage.frame();
    }
    drop(release);
    stage.wait_for("Refused: The name is taken");
    stage.write(" or second");
    assert!(stage.shows("first or second"), "{:#?}", stage.texts());
}
