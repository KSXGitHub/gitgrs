use super::{
    Offers, Subject,
    offers::{Offer, show_items},
};
use crate::{
    dialog::{Dialog, Step, show_close_button},
    env::{Effect, Env},
    repository::Opened,
};
use egui::{Align, Layout, ScrollArea, Ui};
use std::sync::Arc;

/// Lists the actions that are about the repository as a whole.
struct GlobalActions {
    opened: Arc<Opened>,
    offers: Offers,
}

pub(crate) fn show(opened: &Arc<Opened>, env: &mut Env<'_>) {
    let dialog = GlobalActions {
        opened: Arc::clone(opened),
        offers: Offers::new(env.spawner),
    };
    env.emit(Effect::Show(Box::new(dialog)));
}

impl Dialog for GlobalActions {
    fn title(&self) -> String {
        "Global Actions".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        let subject = Subject::Repository;
        let offers = self.offers.of(ui, &subject, &self.opened);
        if let Some(problem) = self.offers.take_problem() {
            env.report(problem);
        }
        let actions = self.opened.settings.actions.global.iter();
        let offered = actions.zip(offers);
        let offered: Vec<_> = offered
            .filter(|(_, offer)| *offer != Offer::Absent)
            .collect();
        if offered.is_empty() {
            ui.label("None of the actions is possible now.");
        }
        let height = ui.ctx().content_rect().height() - 220.0;
        let area = ScrollArea::vertical().max_height(height);
        let layout = Layout::top_down_justified(Align::Min);
        let chosen = area.show(ui, |ui| {
            ui.with_layout(layout, |ui| show_items(ui, &offered).cloned())
                .inner
        });
        if let Some(action) = chosen.inner {
            super::run(action, subject, &self.opened, env);
            return Step::Close;
        }
        if show_close_button(ui) {
            return Step::Close;
        }
        Step::Stay
    }
}
