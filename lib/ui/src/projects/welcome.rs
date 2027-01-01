use super::{add, ask_to_clone, choose_to_add};
use crate::{
    env::{Effect, Env},
    icon::Icon,
    theme::TEXT_SIZE,
    widget::inside,
};
use egui::{Align, Label, Layout, Rect, RichText, Sense, Ui, vec2};
use gitgrs_change::ChangeError;
use gitgrs_worker::Task;
use std::sync::Arc;

const SIZE: egui::Vec2 = vec2(520.0, 300.0);

/// What the list of projects shows while it is empty.
#[derive(Default)]
pub(super) struct Welcome {
    /// Finds out whether the user has a name and an e-mail address.
    job: Option<Task<bool, ChangeError>>,
    lacks_identity: Option<bool>,
}

impl Welcome {
    /// Look at the configuration of git again.
    pub(super) fn refresh(&mut self) {
        *self = Self::default();
    }

    fn poll(&mut self, env: &Env<'_>) {
        if self.job.is_none() && self.lacks_identity.is_none() {
            let user = Arc::clone(env.user);
            self.job = Some(env.spawner.spawn(move |_, _| {
                let values = user.config()?.values(["user.name", "user.email"])?;
                Ok(values.iter().any(Option::is_none))
            }));
        }
        if let Some(result) = self.job.as_mut().and_then(Task::poll) {
            self.job = None;
            // The dialog behind the link says what is wrong with a file that cannot be read.
            self.lacks_identity = Some(result.unwrap_or(true));
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        self.poll(env);
        let size = SIZE.min(rect.size());
        let mut ui = inside(ui, Rect::from_center_size(rect.center(), size));
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let (icon, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
            Icon::Folder.paint(ui.painter(), icon, env.theme.ink.dim);
            ui.heading("There are no projects yet");
            let explain = |ui: &mut Ui, text: &str| {
                let text = RichText::new(text).size(TEXT_SIZE);
                ui.add(Label::new(text.color(env.theme.ink.dim)).wrap());
            };
            explain(ui, "Every repository that you open is listed here.");
            if ui.link("Clone a repository").clicked() {
                ask_to_clone(env);
            }
            if ui.link("Add a repository of this computer").clicked() {
                choose_to_add(env);
            }
            if ui
                .link("Scan the home directory for repositories")
                .clicked()
            {
                add::scan(env.user.home.clone(), env);
            }
            if self.lacks_identity.unwrap_or(false) {
                ui.add_space(8.0);
                explain(
                    ui,
                    "Git does not know who you are, which it needs for a commit.",
                );
                if ui.link("Enter your name and e-mail address").clicked() {
                    env.emit(Effect::ShowAuthorDetails);
                }
            }
        });
    }
}
