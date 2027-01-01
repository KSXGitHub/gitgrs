use crate::{env::Env, widget::inside};
use egui::{Event, Id, Rect, TextEdit, Ui, vec2};
use gitgrs_text::Needle;

pub(super) const HEIGHT: f32 = 46.0;
const WIDTH: f32 = 500.0;

/// Looks for a text in the list of projects.
#[derive(Default)]
pub(super) struct Finder {
    is_open: bool,
    text: String,
    needle: Option<Needle>,
    has_changed: bool,
    wants_focus: bool,
}

impl Finder {
    fn field() -> Id {
        Id::unique("project search")
    }

    pub(super) fn is_open(&self) -> bool {
        self.is_open
    }

    pub(super) fn has_focus(&self, ui: &Ui) -> bool {
        self.is_open && ui.memory(|memory| memory.has_focus(Self::field()))
    }

    pub(super) fn toggle(&mut self) {
        if self.is_open {
            self.close();
        } else {
            self.open("");
        }
    }

    fn open(&mut self, typed: &str) {
        self.is_open = true;
        self.wants_focus = true;
        self.text.push_str(typed);
        self.edited();
    }

    pub(super) fn close(&mut self) {
        *self = Self {
            has_changed: true,
            ..Self::default()
        };
    }

    fn edited(&mut self) {
        self.needle = Needle::new(self.text.trim());
        self.has_changed = true;
    }

    /// Whether the search has changed since the last call.
    pub(super) fn take_change(&mut self) -> bool {
        std::mem::take(&mut self.has_changed)
    }

    pub(super) fn admits(&self, path: &str) -> bool {
        self.needle.as_ref().is_none_or(|needle| needle.is_in(path))
    }

    /// Start a search with what is typed while no field has the focus.
    pub(super) fn react_to_typing(&mut self, ui: &Ui) {
        if ui.ctx().text_edit_focused() {
            return;
        }
        let typed: String = ui.input_mut(|input| {
            let events = input
                .events
                .extract_if(.., |event| matches!(event, Event::Text(_)));
            let texts = events.filter_map(|event| match event {
                Event::Text(text) => Some(text),
                _ => None,
            });
            texts.collect()
        });
        if !typed.trim().is_empty() {
            self.open(&typed);
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &Env<'_>) {
        ui.painter().rect_filled(rect, 0.0, env.theme.surface.pane);
        let size = vec2(WIDTH.min(rect.width() - 24.0), rect.height() - 12.0);
        let field = TextEdit::singleline(&mut self.text)
            .id(Self::field())
            .hint_text("Name or path")
            .desired_width(f32::INFINITY);
        let middle = Rect::from_center_size(rect.center(), size);
        let field = inside(ui, middle).add(field);
        if std::mem::take(&mut self.wants_focus) {
            field.request_focus();
            crate::widget::put_cursor_at_end(ui, Self::field(), &self.text);
        }
        if field.changed() {
            self.edited();
        }
    }
}
