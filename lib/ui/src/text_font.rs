//! What the program knows about the font that the user chooses for the contents of files.

use egui::{Context, Id};
use std::sync::Arc;

#[derive(Clone, Default)]
pub(crate) struct TextFont {
    /// The installed families of a fixed width, once they are known.
    pub(crate) families: Option<Arc<[String]>>,
    /// Why the chosen one is not in use.
    pub(crate) problem: Option<Arc<str>>,
}

fn id() -> Id {
    Id::unique("font for the contents of files")
}

pub(crate) fn known(context: &Context) -> TextFont {
    let known = context.data(|data| data.get_temp(id()));
    known.unwrap_or_default()
}

fn change(context: &Context, change: impl FnOnce(&mut TextFont)) {
    context.data_mut(|data| change(data.get_temp_mut_or_default(id())));
    context.request_repaint();
}

pub(crate) fn offer(context: &Context, families: Vec<String>) {
    change(context, |font| font.families = Some(families.into()));
}

pub(crate) fn judge(context: &Context, problem: Option<String>) {
    change(context, |font| font.problem = problem.map(Arc::from));
}
