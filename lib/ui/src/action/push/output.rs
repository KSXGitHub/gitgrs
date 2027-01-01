use crate::{
    dialog::{Dialog, Step},
    env::Env,
};
use bstr::{BStr, ByteSlice};
use egui::{Label, RichText, ScrollArea, Ui};

/// What a server wrote during a push.
#[derive(Debug)]
pub(super) struct Output(String);

impl Output {
    /// Nothing if the server wrote nothing that is worth reading.
    pub(super) fn new(messages: &BStr) -> Option<Self> {
        let text = plain(&messages.to_str_lossy());
        (!text.trim().is_empty()).then_some(Self(text))
    }
}

impl Dialog for Output {
    fn title(&self) -> String {
        "Push Output".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> Step {
        ScrollArea::both().max_height(400.0).show(ui, |ui| {
            let text = RichText::new(&self.0).monospace();
            ui.add(Label::new(text).selectable(true).extend());
        });
        if ui.button("Close").clicked() {
            return Step::Close;
        }
        Step::Stay
    }
}

/// The text as a terminal would show it in the end, without the colours.
pub(super) fn plain(text: &str) -> String {
    let mut plain = String::new();
    for line in text.split_inclusive('\n') {
        // A carriage return starts the line again.
        let content = line.trim_end_matches(['\r', '\n']);
        let last = content.rsplit('\r').next().unwrap_or_default();
        push_without_escapes(&mut plain, last);
        if line.ends_with('\n') {
            plain.push('\n');
        }
    }
    plain
}

fn push_without_escapes(plain: &mut String, line: &str) {
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('\u{1b}') {
        plain.push_str(before);
        rest = take_escape(after);
    }
    let visible = rest
        .chars()
        .filter(|letter| *letter == '\t' || !letter.is_control());
    plain.extend(visible);
}

/// What follows the escape sequence whose first letter, the escape, is gone.
fn take_escape(input: &str) -> &str {
    let Some(parameters) = input.strip_prefix('[') else {
        return input;
    };
    let is_final = |letter: char| ('@'..='~').contains(&letter);
    let end = parameters.split_once(is_final);
    end.map(|(_, rest)| rest).unwrap_or_default()
}
