use super::{branch::judge, job::in_form};
use crate::{
    bidi::{copyable, page_field},
    dialog::{Dialog, FIRST_FIELD, Form, FormDialog, Readiness, Step, text_field},
    env::{Effect, Env},
    notice::Notice,
    operation::Outcome,
    repository::Opened,
};
use egui::{Grid, Id, RichText, ScrollArea, TextWrapMode, Ui};
use gitgrs_change::create_tag;
use gitgrs_git::{CommitId, GitError, Repository, Tag, TagName, TagObjectId};
use gitgrs_text::{DateFormat, spell_controls, spell_controls_in_lines};
use gitgrs_worker::Task;

struct CreateTag {
    repository: Repository,
    at: CommitId,
    name: String,
    message: String,
}

pub(super) fn create(opened: &Opened, at: CommitId, env: &mut Env<'_>) {
    let form = CreateTag {
        repository: opened.repository.clone(),
        at,
        name: String::new(),
        message: String::new(),
    };
    FormDialog::open(form, env);
}

impl Form for CreateTag {
    fn title(&self) -> String {
        "Create tag".to_owned()
    }

    fn confirm(&self) -> &'static str {
        "Create"
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> bool {
        let is_entered = text_field(ui, "Tag name", &mut self.name, *FIRST_FIELD);
        page_field(ui, &mut self.message, Id::unique("tag message"), |field| {
            field
                .desired_rows(5)
                .desired_width(f32::INFINITY)
                .hint_text("With a message the tag is an annotated one")
        });
        is_entered
    }

    fn readiness(&self) -> Readiness {
        judge(&self.name, TagName::new)
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let name = TagName::new(self.name.trim()).ok()?;
        let (at, message) = (self.at, self.message.clone());
        let failure = "Failed to create tag";
        Some(in_form(
            &self.repository,
            failure,
            env,
            move |repository, _| {
                create_tag(repository, &name, at, &message)?;
                Ok(Outcome::default())
            },
        ))
    }
}

/// Says what is in an annotated tag.
struct TagDialog {
    name: String,
    job: Option<Task<Tag, GitError>>,
    tag: Option<Tag>,
    problem: String,
}

pub(super) fn show(opened: &Opened, name: &TagName, tag: TagObjectId, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    let dialog = TagDialog {
        name: name.to_string(),
        job: Some(env.spawner.spawn(move |_, _| repository.tag(tag))),
        tag: None,
        problem: String::new(),
    };
    env.emit(Effect::Show(Box::new(dialog)));
}

impl Dialog for TagDialog {
    fn title(&self) -> String {
        self.name.clone()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        match self.job.as_mut().and_then(Task::poll) {
            Some(Ok(tag)) => self.tag = Some(tag),
            Some(Err(error)) => self.problem = error.to_string(),
            None => {}
        }
        if !self.problem.is_empty() {
            let text =
                RichText::new(spell_controls_in_lines(&self.problem)).color(env.theme.ink.error);
            copyable(ui, text, TextWrapMode::Wrap);
        }
        if let Some(tag) = &self.tag {
            show_tag(ui, tag, env);
        }
        if ui.button("Close").clicked() {
            return Step::Close;
        }
        Step::Stay
    }
}

fn show_tag(ui: &mut Ui, tag: &Tag, env: &Env<'_>) {
    Grid::new("tag").num_columns(2).show(ui, |ui| {
        let mut row = |name: &str, value: String| {
            ui.label(RichText::new(name).color(env.theme.ink.dim));
            copyable(ui, value, TextWrapMode::Extend);
            ui.end_row();
        };
        if let Some(tagger) = &tag.tagger {
            row(
                "Tagger",
                spell_controls(&tagger.identity.to_string()).into_owned(),
            );
            let format = DateFormat::try_from(env.preferences.commit.date_format.clone());
            let time = tagger.timestamp;
            let format = format.unwrap_or_default();
            row("Date", format.write(time.seconds, time.offset_seconds));
        }
        row("Object", tag.id.to_string());
    });
    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for text in [&tag.message.subject, &tag.message.body] {
            copyable(ui, text, TextWrapMode::Wrap);
        }
    });
}
