use crate::{
    icon::Icon,
    theme::{HEADER_BUTTON, TEXT_SIZE, Theme},
};
use egui::{
    Align, Button as TextButton, Color32, CornerRadius, Event, FontId, Id, Key, Modifiers, Painter,
    Popup, Rect, Response, RichText, Role, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder, Vec2, WidgetInfo, WidgetText,
    epaint::ClippedShape,
    layers::PaintList,
    pos2,
    text::{CCursor, CCursorRange, LayoutJob},
    vec2,
};
use gitgrs_text::{spell_controls, spell_controls_in_lines};

pub(crate) fn icon_button(ui: &mut Ui, icon: Icon, name: &str, theme: &Theme) -> Response {
    sized_icon_button(ui, icon, name, vec2(24.0, 24.0), theme)
}

pub(crate) fn header_button(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    keys: &str,
    theme: &Theme,
) -> Response {
    let button = Button {
        icon,
        name,
        keys,
        size: HEADER_BUTTON,
        is_on: false,
    };
    button.show(ui, theme)
}

/// How far the pointer has dragged something since the last frame. The first step starts at the
/// press, and not where the pointer was before it.
pub(crate) fn dragged_by(response: &Response) -> Vec2 {
    if response.drag_started() {
        response.total_drag_delta().unwrap_or_default()
    } else {
        response.drag_delta()
    }
}

/// A button that stands for one of the window system. Tab passes it by.
pub(crate) fn window_button(ui: &mut Ui, icon: Icon, name: &str, theme: &Theme) -> Response {
    let button = Button {
        icon,
        name,
        keys: "",
        size: HEADER_BUTTON,
        is_on: false,
    };
    button.show_with(ui, Sense::CLICK, theme)
}

/// A button of the header bar that shows whether something is on.
pub(crate) fn header_toggle(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    keys: &str,
    is_on: bool,
    theme: &Theme,
) -> Response {
    let button = Button {
        icon,
        name,
        keys,
        size: HEADER_BUTTON,
        is_on,
    };
    button.show(ui, theme)
}

fn sized_icon_button(ui: &mut Ui, icon: Icon, name: &str, size: Vec2, theme: &Theme) -> Response {
    let button = Button {
        icon,
        name,
        keys: "",
        size,
        is_on: false,
    };
    button.show(ui, theme)
}

/// A round button.
struct Button<'name> {
    icon: Icon,
    name: &'name str,
    /// The keys that do the same, or nothing if there are none.
    keys: &'name str,
    size: Vec2,
    is_on: bool,
}

impl Button<'_> {
    fn show(&self, ui: &mut Ui, theme: &Theme) -> Response {
        self.show_with(ui, Sense::click(), theme)
    }

    fn show_with(&self, ui: &mut Ui, sense: Sense, theme: &Theme) -> Response {
        let Self { size, name, .. } = *self;
        let (rect, response) = ui.allocate_exact_size(size, sense);
        describe(&response, name);
        let (fill, colour) = if self.is_on {
            (theme.surface.accent, theme.ink.on_accent)
        } else {
            let fill = background(&response, Color32::TRANSPARENT, theme);
            (fill, theme.ink.text)
        };
        ui.painter().rect_filled(rect, size.y / 2.0, fill);
        outline_focus(ui.painter(), &response, size.y / 2.0, theme);
        let colour = ink(ui, colour);
        let inside = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        self.icon.paint(ui.painter(), inside, colour);
        with_tooltip(response, hint(name, self.keys))
    }
}

/// Explain something while the pointer is over it, and no dialog over that. egui itself leaves the
/// tooltip open as long as the pointer stays, whatever a key has opened in front of it.
pub(crate) fn with_tooltip(response: Response, text: impl Into<WidgetText>) -> Response {
    let layer = response.layer_id;
    let is_covered = !response
        .ctx
        .memory(|memory| memory.allows_interaction(layer));
    if is_covered {
        response
    } else {
        response.on_hover_text(text)
    }
}

/// What a tooltip says about something that keys do as well.
pub(crate) fn hint(name: &str, keys: &str) -> String {
    if keys.is_empty() {
        name.to_owned()
    } else {
        format!("{name} ({keys})")
    }
}

/// Buttons side by side of which one is on, each with its name and its keys. Returns the one
/// that was clicked.
pub(crate) fn switcher<Choice: Copy + PartialEq>(
    ui: &mut Ui,
    current: Choice,
    choices: &[(Choice, Icon, &str, &str)],
    theme: &Theme,
) -> Option<Choice> {
    let mut clicked = None;
    let last = choices.len().saturating_sub(1);
    ui.spacing_mut().item_spacing.x = 0.0;
    for (index, &(choice, icon, name, keys)) in choices.iter().enumerate() {
        let round = |is_outer: bool| if is_outer { 4 } else { 0 };
        let (left, right) = (round(index == 0), round(index == last));
        let radius = CornerRadius {
            nw: left,
            sw: left,
            ne: right,
            se: right,
        };
        let response = switch(ui, icon, name, choice == current, radius, theme);
        if with_tooltip(response, hint(name, keys)).clicked() {
            clicked = Some(choice);
        }
    }
    clicked
}

fn switch(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    is_on: bool,
    radius: CornerRadius,
    theme: &Theme,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click());
    describe_choice(&response, name, is_on);
    let (fill, colour) = if is_on {
        (theme.surface.accent, theme.ink.on_accent)
    } else {
        let fill = background(&response, theme.surface.content, theme);
        (fill, theme.ink.text)
    };
    let stroke = Stroke::new(1.0, theme.surface.border);
    let painter = ui.painter();
    painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);
    outline_focus(painter, &response, 4.0, theme);
    let inside = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
    icon.paint(painter, inside, ink(ui, colour));
    response
}

/// Something that draws in `rect` and nowhere else.
pub(crate) fn inside(ui: &mut Ui, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    child.shrink_clip_rect(rect);
    child
}

/// Tell tests and assistive technology what a button does.
pub(crate) fn describe(response: &Response, name: &str) {
    let is_enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, name));
}

/// Tell tests and assistive technology what can be selected here, and whether it is.
pub(crate) fn describe_choice(response: &Response, name: &str, is_on: bool) {
    let is_enabled = response.enabled();
    let role = Role::ListBoxOption;
    response.widget_info(|| WidgetInfo::selected(role, is_enabled, is_on, name));
}

fn background(response: &Response, idle: Color32, theme: &Theme) -> Color32 {
    if response.is_pointer_button_down_on() {
        theme.surface.border
    } else if response.hovered() {
        theme.surface.hovered
    } else {
        idle
    }
}

/// The colour of something in `ui`, which is paler when it cannot be used.
fn ink(ui: &Ui, colour: Color32) -> Color32 {
    if ui.is_enabled() {
        colour
    } else {
        colour.gamma_multiply(0.4)
    }
}

pub(crate) fn outline_focus(painter: &Painter, response: &Response, radius: f32, theme: &Theme) {
    if response.has_focus() {
        let stroke = Stroke::new(1.5, theme.ink.link);
        painter.rect_stroke(response.rect, radius, stroke, StrokeKind::Inside);
    }
}

/// Draw a button for what the user most likely wants, in a colour of its own.
pub(crate) fn accent_button(ui: &mut Ui, label: &str, fill: Color32, theme: &Theme) -> Response {
    let ink = theme.ink.on_accent;
    let button = TextButton::new(RichText::new(label).color(ink)).fill(fill);
    let response = ui.add(button);
    if response.has_focus() {
        let rect = response.rect.shrink(2.0);
        let stroke = Stroke::new(1.5, ink);
        ui.painter()
            .rect_stroke(rect, 2.0, stroke, StrokeKind::Inside);
    }
    response
}

/// Write one line in the middle of the height of `rect`, and cut what does not fit. Returns
/// where it ends.
pub(crate) fn line(
    painter: &Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    colour: Color32,
) -> f32 {
    let galley = elided(painter, text, font, colour, rect.width());
    let top = rect.center().y - galley.size().y / 2.0;
    let end = rect.left() + galley.size().x;
    painter.galley(pos2(rect.left(), top), galley, colour);
    end
}

/// Lay out one line of at most `width`, with an ellipsis if something is cut.
pub(crate) fn elided(
    painter: &Painter,
    text: &str,
    font: FontId,
    colour: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    // No line on a screen shows more than this, and laying out a long text takes time.
    let end = text.floor_char_boundary(2000);
    let text = text.get(..end).unwrap_or_default();
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    painter.layout_job(job)
}

/// Kept while a menu that the keyboard has opened has the focus of what it belongs to.
#[derive(Clone, Default)]
struct HasLentFocus;

/// Whether the key for the menu of something has been pressed.
pub(crate) fn is_menu_wanted(ui: &Ui) -> bool {
    ui.input_mut(|input| {
        input.consume_key(Modifiers::NONE, Key::Menu)
            || input.consume_key(Modifiers::SHIFT, Key::F10)
    })
}

/// Open the menu of something for the keyboard, if it has one. `owner` has the focus.
pub(crate) fn open_context_menu(ui: &Ui, owner: Id, response: &Response) {
    Popup::open_id(ui.ctx(), Popup::default_response_id(response));
    ui.memory_mut(|memory| memory.surrender_focus(owner));
    ui.data_mut(|data| data.insert_temp(owner, HasLentFocus));
}

/// Have the focus again once a menu has closed that the keyboard had opened.
pub(crate) fn take_focus_back(ui: &Ui, owner: Id) {
    let has_lent = ui.data(|data| data.get_temp::<HasLentFocus>(owner).is_some());
    if has_lent && !Popup::is_any_open(ui.ctx()) {
        ui.data_mut(|data| data.remove_temp::<HasLentFocus>(owner));
        ui.memory_mut(|memory| memory.request_focus(owner));
    }
}

/// Show the menu of something that was clicked with the secondary button, or under it if the
/// keyboard has opened the menu.
pub(crate) fn context_menu(response: &Response, add_contents: impl FnOnce(&mut Ui)) {
    context_menu_under(response, response.rect, add_contents);
}

/// Show the menu of something like [`context_menu`], but under a part of it.
pub(crate) fn context_menu_under(
    response: &Response,
    part: Rect,
    add_contents: impl FnOnce(&mut Ui),
) {
    let (context, id) = (&response.ctx, Popup::default_response_id(response));
    let is_by_key = Popup::is_id_open(context, id) && Popup::position_of_id(context, id).is_none();
    if !is_by_key {
        Popup::context_menu(response).show(add_contents);
        return;
    }
    Popup::context_menu(response).anchor(part).show(|ui| {
        let first = ui.next_auto_id();
        add_contents(ui);
        if ui.memory(|memory| memory.focused().is_none()) {
            ui.memory_mut(|memory| memory.request_focus(first));
        }
    });
}

/// Take what is typed while no field has the focus, unless it is only a space.
pub(crate) fn typed_text(ui: &Ui) -> String {
    if ui.ctx().text_edit_focused() || Popup::is_any_open(ui.ctx()) {
        return String::new();
    }
    ui.input_mut(|input| {
        let is_typed = |event: &mut Event| match event {
            Event::Text(text) => !text.trim().is_empty(),
            _ => false,
        };
        let events = input.events.extract_if(.., is_typed);
        let texts = events.filter_map(|event| match event {
            Event::Text(text) => Some(text),
            _ => None,
        });
        texts.collect()
    })
}

/// Select everything in a field.
pub(crate) fn select_whole(ui: &Ui, field: Id, text: &str) {
    let mut state = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    let whole = CCursorRange::two(CCursor::new(0), end);
    state.cursor.set_char_range(Some(whole));
    state.store(ui.ctx(), field);
}

/// Move the cursor of a field behind a text that the user has not typed.
pub(crate) fn put_cursor_at_end(ui: &Ui, field: Id, text: &str) {
    let mut state = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    state.cursor.set_char_range(Some(CCursorRange::one(end)));
    state.store(ui.ctx(), field);
}

/// How far to the right of itself a text is drawn again to look bold, as there is no bold font.
///
/// It is a whole number of pixels, because a text that is drawn between two pixels moves to one
/// of them, which may be the one that it was drawn on first.
pub(crate) fn boldness(pixels_per_point: f32) -> f32 {
    (0.6 * pixels_per_point).round().max(1.0) / pixels_per_point
}

/// Draw the boxes that can be ticked in a menu as elsewhere. egui leaves out their outlines
/// there.
pub(crate) fn outline_boxes(ui: &mut Ui) {
    let usual = ui.ctx().global_style().visuals.widgets.clone();
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_stroke = usual.inactive.bg_stroke;
    widgets.hovered.bg_stroke = usual.hovered.bg_stroke;
    widgets.active.bg_stroke = usual.active.bg_stroke;
}

/// Draw the texts that `add_contents` adds in bold.
pub(crate) fn bold(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let (context, layer) = (ui.ctx().clone(), ui.layer_id());
    let before = context.graphics(|layers| {
        let shapes = layers.get(layer).map(PaintList::all_entries);
        shapes.map(|shapes| shapes.len()).unwrap_or_default()
    });
    add_contents(ui);
    let shift = vec2(boldness(ui.pixels_per_point()), 0.0);
    let texts: Vec<ClippedShape> = context.graphics(|layers| {
        let shapes = layers.get(layer).map(PaintList::all_entries);
        let added = shapes.into_iter().flatten().skip(before);
        let texts = added.filter(|shape| matches!(shape.shape, Shape::Text(_)));
        texts.cloned().collect()
    });
    for mut text in texts {
        text.shape.translate(shift);
        let painter = ui.painter().with_clip_rect(text.clip_rect);
        painter.add(text.shape);
    }
}

/// Cut the middle out of a text that is wider than `width`.
pub(crate) fn elide_middle(painter: &Painter, text: &str, font: &FontId, width: f32) -> String {
    let widths: Vec<f32> = painter.fonts_mut(|fonts| {
        let characters = text.chars();
        characters
            .map(|character| fonts.glyph_width(font, character))
            .collect()
    });
    if widths.iter().sum::<f32>() <= width {
        return text.to_owned();
    }
    let ellipsis = painter.fonts_mut(|fonts| fonts.glyph_width(font, '…'));
    let half = (width - ellipsis).max(0.0) / 2.0;
    let fitting = |widths: &mut dyn Iterator<Item = &f32>| {
        let sums = widths.scan(0.0, |sum, width| {
            *sum += width;
            Some(*sum)
        });
        sums.take_while(|sum| *sum <= half).count()
    };
    let head = fitting(&mut widths.iter());
    let tail = fitting(&mut widths.iter().rev());
    let skipped = widths.len().saturating_sub(tail);
    let head = text.chars().take(head);
    head.chain(['…'])
        .chain(text.chars().skip(skipped))
        .collect()
}

/// Say in the middle of an area why there is nothing in it.
pub(crate) fn paint_remark(ui: &Ui, rect: Rect, text: impl Into<String>, theme: &Theme) {
    let text = spell_controls_in_lines(&text.into()).into_owned();
    let font = FontId::proportional(TEXT_SIZE);
    let painter = ui.painter_at(rect);
    let mut job = LayoutJob::simple(text, font, theme.ink.dim, rect.width() - 24.0);
    job.halign = Align::Center;
    let galley = painter.layout_job(job);
    let top = rect.center().y - galley.size().y / 2.0;
    painter.galley(pos2(rect.center().x, top), galley, theme.ink.dim);
}

/// A name for a menu, which is as wide as its widest item. A long one is cut in the middle.
pub(crate) fn shortened(name: &str) -> String {
    let name = spell_controls(name);
    const MOST: usize = 48;
    let count = name.chars().count();
    if count <= MOST {
        return name.into_owned();
    }
    let half = MOST / 2;
    let head = name.chars().take(half);
    let tail = name.chars().skip(count.saturating_sub(half));
    head.chain(['…']).chain(tail).collect()
}

#[cfg(test)]
mod tests;
