use super::{
    Base, Controls, Paragraph, has_rtl, lay_out,
    row::{caret, hit, over, places},
};
use egui::{
    Align, CursorIcon, Event, FontId, FontSelection, Galley, Id, Key, Label, Link, Painter, Pos2,
    Response, RichText, Role, Sense, TextBuffer, TextEdit, TextStyle, TextWrapMode, Ui, WidgetInfo,
    epaint::{Color32, Stroke, TextShape},
    text::{CCursorRange, LayoutJob, TextWrapping},
    text_edit::{TextEditOutput, TextEditState},
    text_selection::{TextCursorState, visuals::paint_text_cursor},
};
use std::sync::Arc;

/// Draw a field for one line. [`Aid`] helps it if its text needs that.
pub(crate) fn line_field(
    ui: &mut Ui,
    text: &mut impl TextBuffer,
    id: Id,
    adjust: impl FnOnce(TextEdit<'_>) -> TextEdit<'_>,
) -> Response {
    let aid = Aid::new(text.as_str());
    let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _: f32| {
        let (font, colour) = look(ui);
        let text = text.as_str().to_owned();
        lay_out(ui, LayoutJob::simple_singleline(text, font, colour))
    };
    let mut field = adjust(TextEdit::singleline(text)).id(id);
    if aid.is_some() {
        field = field.layouter(&mut layouter);
    }
    Aid::show(aid, ui, id, field).response.response
}

/// Draw a field for one line whose text can be selected and copied, but not changed.
pub(crate) fn fixed_field(
    ui: &mut Ui,
    text: &str,
    id: Id,
    adjust: impl FnOnce(TextEdit<'_>) -> TextEdit<'_>,
) -> Response {
    let before = TextEditState::load(ui.ctx(), id);
    let mut shown = text;
    let response = line_field(ui, &mut shown, id, adjust);
    // What is typed or pasted changes nothing, and what is selected stays selected.
    if let Some(before) = before.filter(|_| response.changed()) {
        before.store(ui.ctx(), id);
    }
    response
}

/// Draw a field for several lines like [`line_field`].
pub(crate) fn page_field(
    ui: &mut Ui,
    text: &mut String,
    id: Id,
    adjust: impl FnOnce(TextEdit<'_>) -> TextEdit<'_>,
) -> Response {
    let aid = Aid::new(text);
    let mut layouter = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
        let (font, colour) = look(ui);
        let text = text.as_str().to_owned();
        lay_out(ui, LayoutJob::simple(text, font, colour, width))
    };
    let mut field = adjust(TextEdit::multiline(text)).id(id);
    if aid.is_some() {
        field = field.layouter(&mut layouter);
    }
    Aid::show(aid, ui, id, field).response.response
}

/// The font and the colour that egui has for a field.
fn look(ui: &Ui) -> (FontId, Color32) {
    let font = TextStyle::Body.resolve(ui.style());
    (font, ui.visuals().widgets.inactive.text_color())
}

/// Does what egui does wrong in a field whose letters are not in the order of the text: it
/// finds the letter under the pointer, and draws the cursor and what is selected.
pub(crate) struct Aid {
    /// The text that the cursor is in.
    text: String,
}

impl Aid {
    /// Nothing for a text that needs no help.
    pub(crate) fn new(text: &str) -> Option<Self> {
        has_rtl(text).then(|| Self {
            text: text.to_owned(),
        })
    }

    pub(crate) fn show(
        aid: Option<Self>,
        ui: &mut Ui,
        id: Id,
        field: TextEdit<'_>,
    ) -> TextEditOutput {
        let Some(aid) = aid else {
            return field.show(ui);
        };
        let before = TextEditState::load(ui.ctx(), id).map(|state| state.cursor);
        let before = before.unwrap_or_default();
        let has_focus = ui.memory(|memory| memory.has_focus(id));
        if has_focus && aid.is_rtl_at(&before) {
            swap_arrows(ui);
        }
        let visuals = ui.visuals().clone();
        let hidden = ui.visuals_mut();
        hidden.selection.bg_fill = Color32::TRANSPARENT;
        hidden.selection.stroke.color = hidden.widgets.inactive.text_color();
        hidden.text_cursor.stroke = Stroke::NONE;
        let mut output = field.show(ui);
        *ui.visuals_mut() = visuals;
        let mut cursor = before;
        if point(
            ui,
            &output.response,
            &output.galley,
            output.galley_pos,
            &mut cursor,
        ) {
            output.state.cursor = cursor;
            output.cursor_range = cursor.char_range();
            output.state.clone().store(ui.ctx(), id);
        }
        let range = output.state.cursor.range(&output.galley);
        if let Some(range) = range.filter(|_| ui.memory(|memory| memory.has_focus(id))) {
            let painter = ui.painter_at(output.text_clip_rect.expand(1.0));
            paint_selected(&painter, ui, &output.galley, output.galley_pos, range);
            let place = caret(&output.galley, range.primary);
            let place = place.translate(output.galley_pos.to_vec2());
            if ui.input(|input| input.focused) {
                paint_text_cursor(ui, &painter, place, ui.input(|input| input.time));
            }
        }
        output
    }

    /// Whether the paragraph that the cursor is in begins at the right.
    fn is_rtl_at(&self, cursor: &TextCursorState) -> bool {
        let character = cursor.char_range().map(|range| range.primary.index.0);
        let mut left = character.unwrap_or_default();
        for paragraph in self.text.split('\n') {
            let length = paragraph.chars().count();
            if left <= length {
                return Paragraph::new(paragraph, Base::FirstLetter, Controls::Nothing).is_rtl();
            }
            left = left.saturating_sub(length).saturating_sub(1);
        }
        false
    }
}

/// Have the arrow keys go where they point, since egui takes the left one for the one that goes
/// back.
fn swap_arrows(ui: &Ui) {
    let swap = |event: &mut Event| match event {
        Event::Key { key, .. } if *key == Key::ArrowLeft => *key = Key::ArrowRight,
        Event::Key { key, .. } if *key == Key::ArrowRight => *key = Key::ArrowLeft,
        _ => {}
    };
    ui.input_mut(|input| input.events.iter_mut().for_each(swap));
}

/// Move a cursor to where the pointer clicks or drags. Returns whether it does.
fn point(
    ui: &Ui,
    response: &Response,
    galley: &Arc<Galley>,
    origin: Pos2,
    cursor: &mut TextCursorState,
) -> bool {
    let Some(pointer) = response.interact_pointer_pos() else {
        return false;
    };
    let nearest = hit(galley, pointer - origin);
    let is_dragged = ui.ctx().is_being_dragged(response.id);
    cursor.pointer_interaction(ui, response, nearest, galley, is_dragged)
}

/// Draw the selected letters once more, on the colour for that.
fn paint_selected(
    painter: &Painter,
    ui: &Ui,
    galley: &Arc<Galley>,
    origin: Pos2,
    range: CCursorRange,
) {
    let [start, end] = range.sorted_cursors();
    let selection = ui.visuals().selection;
    for place in places(galley, start.index.0..end.index.0) {
        let place = place.translate(origin.to_vec2());
        let clip = painter.clip_rect().intersect(place);
        let painter = painter.with_clip_rect(clip);
        painter.rect_filled(place, 0.0, selection.bg_fill);
        let ink = selection.stroke.color;
        let text = TextShape::new(origin, Arc::clone(galley), ink);
        painter.add(text.with_override_text_color(ink));
    }
}

/// Draw a text that can be selected and copied.
pub(crate) fn copyable(ui: &mut Ui, text: impl Into<RichText>, mode: TextWrapMode) -> Response {
    let text = text.into();
    if !has_rtl(text.text()) {
        return ui.add(Label::new(text).selectable(true).wrap_mode(mode));
    }
    let mut job = LayoutJob::default();
    text.append_to(&mut job, ui.style(), FontSelection::Default, Align::BOTTOM);
    if mode != TextWrapMode::Extend {
        job.wrap.max_width = ui.available_width();
    }
    if mode == TextWrapMode::Truncate {
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
    }
    let (response, _) = prose(ui, job);
    response
}

/// Draw a link on one line, whose end is left out if there is no room for it.
pub(crate) fn link(ui: &mut Ui, text: &str) -> Response {
    if !has_rtl(text) {
        return ui.add(Link::new(text));
    }
    let mut job = LayoutJob::default();
    RichText::new(text).append_to(&mut job, ui.style(), FontSelection::Default, Align::BOTTOM);
    job.wrap = TextWrapping::truncate_at_width(ui.available_width());
    let galley = lay_out(ui, job);
    ui.add(Link::new(galley))
}

/// Draw a text that can be selected and copied. Returns the character under the pointer as
/// well.
pub(crate) fn prose(ui: &mut Ui, job: LayoutJob) -> (Response, Option<usize>) {
    let galley = lay_out(ui, job);
    let content = galley.text();
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click_and_drag());
    let response = response.on_hover_cursor(CursorIcon::Text);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), content));
    let ink = ui.visuals().text_color();
    ui.painter().galley(rect.min, Arc::clone(&galley), ink);
    let id = response.id.with("selection");
    let mut cursor: TextCursorState = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    if ui.input(|input| input.pointer.any_pressed()) && !response.hovered() {
        cursor = TextCursorState::default();
    }
    point(ui, &response, &galley, rect.min, &mut cursor);
    ui.data_mut(|data| data.insert_temp(id, cursor));
    let range = cursor.range(&galley).filter(|range| !range.is_empty());
    if let Some(range) = range {
        paint_selected(ui.painter(), ui, &galley, rect.min, range);
        let is_copy = |event: &Event| matches!(event, Event::Copy);
        if ui.input(|input| input.events.iter().any(is_copy)) {
            ui.ctx().copy_text(range.slice_str(content).to_owned());
        }
    }
    let pointer = response.hover_pos();
    let character = pointer.and_then(|pointer| over(&galley, pointer - rect.min));
    if galley.elided {
        return (response.on_hover_text(content), character);
    }
    (response, character)
}
