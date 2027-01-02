use super::{
    Grid, RowIndex,
    measures::{Limits, Measures, Part},
    selection::{Place, Selection, Unit},
    sheet::{Line, Sheet},
};
use crate::{bidi::Base, env::Env, scroll::View, widget::dragged_by};
use egui::{Color32, CursorIcon, Id, Painter, Pos2, Rect, Response, Sense, Ui, pos2, vec2};
use gitgrs_highlight::Span;
use gitgrs_worker::{Cancel, Task};
use std::{borrow::Cow, convert::Infallible, ops::Range, sync::Arc};

const PADDING: f32 = 6.0;
const BAR: f32 = 6.0;

/// The rows of a text. They do not change, so that a job can measure them while they are on
/// screen.
pub(crate) trait TextRows: Send + Sync {
    fn count(&self) -> usize;

    fn text(&self, row: RowIndex) -> Cow<'_, str>;

    /// Whether the row shows a line, which may be empty. Nothing is copied from one that only
    /// fills the room beside another.
    fn has_line(&self, _row: RowIndex) -> bool {
        true
    }

    /// What is beside the row, and has to stay beside it when either of them is broken up.
    fn neighbour(&self, _row: RowIndex) -> Option<Cow<'_, str>> {
        None
    }
}

/// What a row looks like.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowStyle<'row> {
    pub(crate) ink: Color32,
    pub(crate) fill: Option<Color32>,
    /// The colours of the syntax.
    pub(crate) spans: Cow<'row, [Span]>,
    /// Some bytes that stand out, and the colour behind them.
    pub(crate) part: Option<(Range<usize>, Color32)>,
    pub(crate) underlined: Vec<Range<usize>>,
    /// A remark after the text.
    pub(crate) remark: Option<Cow<'static, str>>,
}

impl RowStyle<'_> {
    /// Text in one colour.
    pub(crate) fn plain(ink: Color32) -> Self {
        Self {
            ink,
            fill: None,
            spans: Cow::default(),
            part: None,
            underlined: Vec::new(),
            remark: None,
        }
    }
}

/// What happened to an area.
pub(crate) struct AreaResponse {
    pub(crate) response: Response,
    /// The link that the pointer is over.
    pub(crate) link: Option<LinkTarget>,
    /// The row whose button in the gutter is under the pointer.
    pub(crate) button: Option<RowIndex>,
}

/// Where a part of a text leads to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum LinkTarget {
    Uri(String),
    /// The accounts of somebody.
    Person {
        name: String,
        email: String,
    },
}

/// How an area draws what is not its text.
pub(crate) trait AreaStyle {
    fn row(&self, row: RowIndex) -> RowStyle<'_>;

    /// On which side a row begins.
    fn base(&self) -> Base {
        Base::Left
    }

    /// How much room there is at the left for what [`Self::paint_gutter`] draws.
    fn gutter(&self, _grid: &Grid) -> f32 {
        0.0
    }

    fn paint_gutter(&self, _painter: &Painter, _rect: Rect, _row: RowIndex, _grid: &Grid) {}

    /// Whether the gutter of a row can be clicked.
    fn is_button(&self, _row: RowIndex) -> bool {
        false
    }

    /// Where a byte of a row leads to, if it belongs to a link.
    fn link_at(&self, _row: RowIndex, _byte: usize) -> Option<LinkTarget> {
        None
    }
}

/// Where an area is.
pub(crate) struct Area<'frame> {
    pub(crate) id: Id,
    pub(crate) view: &'frame View,
    /// The point of the scrolled content that the area starts at.
    pub(crate) top: u64,
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) grid: &'frame Grid,
    /// Continue a line that is too long in the next row.
    pub(crate) wraps: bool,
    /// Whether the mouse selects text. It may select whole lines instead, which the owner does.
    pub(crate) selects_text: bool,
}

/// A text on screen, with what the user has done to it.
pub(crate) struct TextArea {
    rows: Arc<dyn TextRows>,
    measuring: Option<(Limits, Task<Measures, Infallible>)>,
    /// What the rows have been measured for, and the result.
    limits: Option<Limits>,
    measures: Measures,
    /// How far it is scrolled to the right.
    scrolled: f32,
    selection: Option<Selection>,
    unit: Unit,
    press: Press,
    base: Base,
    /// How many lines are shown at most.
    most_lines: Option<u64>,
}

impl TextArea {
    pub(crate) fn new(rows: Arc<dyn TextRows>) -> Self {
        Self {
            rows,
            measuring: None,
            limits: None,
            measures: Measures::default(),
            scrolled: 0.0,
            selection: None,
            unit: Unit::default(),
            press: Press::default(),
            base: Base::default(),
            most_lines: None,
        }
    }

    /// Leave out all but the first lines, which still count.
    pub(crate) fn show_at_most(&mut self, lines: Option<u64>) {
        self.most_lines = lines;
    }

    /// How many lines there are for all of the rows.
    pub(crate) fn line_count(&self) -> u64 {
        self.measures.line_count(&*self.rows)
    }

    fn shown_lines(&self) -> u64 {
        let count = self.line_count();
        self.most_lines.map(|most| most.min(count)).unwrap_or(count)
    }

    /// Whether nothing can be seen on a line.
    pub(crate) fn is_blank(&self, line: u64) -> bool {
        let Some(part) = self.measures.part(line) else {
            return true;
        };
        let row = self.rows.text(part.row);
        part.of(&row).unwrap_or_default().trim().is_empty()
    }

    /// The line that a byte of a row is on.
    pub(crate) fn line_of(&self, row: RowIndex, byte: usize) -> u64 {
        self.measures.line_of(row, byte)
    }

    pub(crate) fn height(&self, grid: &Grid) -> u64 {
        self.shown_lines().saturating_mul(grid.row_height().into())
    }

    /// Where a row starts, in points from the top.
    pub(crate) fn top_of(&self, row: RowIndex, grid: &Grid) -> u64 {
        let line = self.measures.start_of(row);
        line.saturating_mul(grid.row_height().into())
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// The selected text, if there is any.
    pub(crate) fn selected_text(&self) -> Option<String> {
        let selection = self
            .selection
            .as_ref()
            .filter(|selection| !selection.is_empty())?;
        let text = selection.text(|row| self.rows.has_line(row).then(|| self.rows.text(row)));
        Some(text).filter(|text| !text.is_empty())
    }

    /// Draw what is on screen, and react to the mouse.
    pub(crate) fn show(
        &mut self,
        ui: &Ui,
        env: &Env<'_>,
        area: &Area<'_>,
        style: &impl AreaStyle,
    ) -> AreaResponse {
        self.base = style.base();
        let visible = area.visible(self.height(area.grid));
        let gutter = area.left + style.gutter(area.grid);
        let text = visible.with_min_x(gutter.min(visible.right()));
        let response = ui.interact(visible, area.id, Sense::CLICK | Sense::DRAG);
        self.measure(env, area, text.width() - 2.0 * PADDING);
        let bar = self.scroll_sideways(ui, area, text);
        let sheet = Sheet {
            painter: ui.painter_at(text),
            left: gutter + PADDING - self.scrolled,
            scrolled: self.scrolled,
            grid: area.grid,
            theme: env.theme,
        };
        if area.selects_text {
            self.select(ui, area, sheet.left, &response);
        }
        let painter = ui.painter_at(visible);
        self.paint_lines(&painter, &sheet, area, style);
        if let Some((thumb, colour)) = bar {
            painter.rect_filled(thumb, BAR / 2.0, colour);
        }
        let place = response.hover_pos().map(|position| {
            let (place, _) = self.place_at(area, sheet.left, position);
            (place, position.x < gutter)
        });
        react_to_pointer(response, place, style)
    }

    /// Draw the lines on screen, and what is in front of them. `painter` may draw everywhere.
    fn paint_lines(
        &self,
        painter: &Painter,
        sheet: &Sheet<'_>,
        area: &Area<'_>,
        style: &impl AreaStyle,
    ) {
        let lines = area.lines(painter.clip_rect(), self.shown_lines());
        let parts = lines.filter_map(|line| Some((area.line(line), self.measures.part(line)?)));
        let parts: Vec<_> = parts.collect();
        // A row may be long, so that it is only looked at once.
        for lines in parts.chunk_by(|(_, part), (_, next)| part.row == next.row) {
            let Some((_, Part { row, .. })) = lines.first() else {
                continue;
            };
            let text = self.rows.text(*row);
            let row_style = style.row(*row);
            let selected = self.selected_in(*row, text.len());
            for (rect, part) in lines {
                if let Some(fill) = row_style.fill {
                    painter.rect_filled(*rect, 0.0, fill);
                }
                if part.is_first() {
                    let gutter = rect.with_max_x(area.left + style.gutter(area.grid));
                    style.paint_gutter(painter, gutter, *row, area.grid);
                }
                if let Some(line) = Line::new(&text, part, area.grid.tab, self.base) {
                    sheet.paint(rect.top(), &line, &row_style, selected.clone());
                }
            }
        }
    }

    fn selected_in(&self, row: RowIndex, length: usize) -> Option<Range<usize>> {
        self.selection.as_ref()?.in_row(row, length)
    }

    /// Have the rows measured, if what was measured is about something else.
    fn measure(&mut self, env: &Env<'_>, area: &Area<'_>, width: f32) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cast of a float saturates"
        )]
        let fitting = (width / area.grid.cell.x) as usize;
        let limits = Limits {
            tab: area.grid.tab,
            columns: area.wraps.then(|| fitting.max(10)),
        };
        if let Some((limits, task)) = &mut self.measuring
            && let Some(result) = task.poll()
        {
            self.limits = Some(*limits);
            self.measures = result.unwrap_or_default();
            self.measuring = None;
        }
        let running = self.measuring.as_ref().map(|(limits, _)| *limits);
        if running.or(self.limits) != Some(limits) {
            let rows = Arc::clone(&self.rows);
            let job = move |cancel: &Cancel, _: &_| Ok(Measures::new(&*rows, limits, cancel));
            self.measuring = Some((limits, env.spawner.spawn(job)));
        }
    }

    fn select(&mut self, ui: &Ui, area: &Area<'_>, origin: f32, response: &Response) {
        let Some(position) = response.interact_pointer_pos() else {
            return;
        };
        // A quick click is pressed and released within one frame.
        let (is_down, is_pressed) = ui.input(|input| {
            (
                input.pointer.primary_down(),
                input.pointer.primary_pressed(),
            )
        });
        let is_tap = is_pressed && response.clicked();
        let is_held = is_down && response.is_pointer_button_down_on();
        if !(is_held || is_tap) {
            return;
        }
        if is_pressed {
            let now = ui.input(|input| input.time);
            self.unit = self.press.again(now, position);
            self.selection = None;
        }
        let place = self.place_at(area, origin, position);
        match &mut self.selection {
            Some(selection) => selection.extend(place),
            None => self.selection = Some(Selection::new(place)),
        }
    }

    fn place_at(&self, area: &Area<'_>, origin: f32, position: Pos2) -> (Place, Place) {
        let line = area
            .line_at(position.y)
            .min(self.shown_lines().saturating_sub(1));
        let Some(part) = self.measures.part(line) else {
            return Default::default();
        };
        let row = part.row;
        let text = self.rows.text(row);
        let Some(line) = Line::new(&text, &part, area.grid.tab, self.base) else {
            return Default::default();
        };
        let grid = area.grid;
        let column = ((position.x - origin) / grid.cell.x).max(0.0);
        let column = line
            .order
            .as_ref()
            .map(|order| order.unordered(column))
            .unwrap_or(column);
        if self.unit == Unit::Row {
            return self.unit.at(&text, row, grid.tab, column);
        }
        let (start, end) = self.unit.at(line.text, row, grid.tab, column);
        let in_row = |place: Place| Place {
            byte: place.byte.saturating_add(line.start),
            ..place
        };
        (in_row(start), in_row(end))
    }

    /// The row at a height on screen, or the nearest one.
    pub(crate) fn row_at(&self, area: &Area<'_>, height: f32) -> RowIndex {
        let last = self.shown_lines().saturating_sub(1);
        let part = self.measures.part(area.line_at(height).min(last));
        part.map(|part| part.row).unwrap_or_default()
    }

    /// React to what moves the text to the left or to the right. Returns the thumb of the
    /// scroll bar and its colour, if the text is wider than its room.
    fn scroll_sideways(&mut self, ui: &Ui, area: &Area<'_>, text: Rect) -> Option<(Rect, Color32)> {
        let content = area.grid.width(self.measures.widest) + 2.0 * PADDING;
        let furthest = (content - text.width()).max(0.0);
        if ui.rect_contains_pointer(text) {
            self.scrolled -= ui.input(egui::InputState::smooth_scroll_delta).x;
        }
        self.scrolled = self.scrolled.clamp(0.0, furthest);
        if furthest <= 0.0 {
            return None;
        }
        let share = text.width() / content;
        let track = text.with_min_y(text.bottom() - BAR - 4.0);
        let response = ui.interact(track, area.id.with("bar"), Sense::DRAG);
        self.scrolled += dragged_by(&response).x / share;
        self.scrolled = self.scrolled.clamp(0.0, furthest);
        let corner = track.min + vec2(self.scrolled * share, 2.0);
        let thumb = Rect::from_min_size(corner, vec2(text.width() * share, BAR));
        let is_active = response.hovered() || response.dragged();
        let opacity = if is_active { 0.6 } else { 0.25 };
        let colour = ui.visuals().text_color().gamma_multiply(opacity);
        Some((thumb, colour))
    }
}

/// Find out what the pointer is over. `place` says where it is, and whether that is in the
/// gutter.
fn react_to_pointer(
    response: Response,
    place: Option<(Place, bool)>,
    style: &impl AreaStyle,
) -> AreaResponse {
    let (link, button) = match place {
        Some((place, false)) => (style.link_at(place.row, place.byte), None),
        Some((place, true)) => (None, style.is_button(place.row).then_some(place.row)),
        None => (None, None),
    };
    let cursor = if link.is_some() || button.is_some() {
        CursorIcon::PointingHand
    } else {
        CursorIcon::Text
    };
    AreaResponse {
        response: response.on_hover_cursor(cursor),
        link,
        button,
    }
}

/// The last press of the mouse, to tell a double-click.
#[derive(Clone, Copy, Debug, Default)]
struct Press {
    time: f64,
    position: Pos2,
    count: u8,
}

impl Press {
    /// Take note of another press, and say what it selects.
    fn again(&mut self, time: f64, position: Pos2) -> Unit {
        let is_repeated = time - self.time < 0.4 && self.position.distance(position) < 4.0;
        *self = Self {
            time,
            position,
            count: if is_repeated {
                self.count.wrapping_add(1)
            } else {
                0
            },
        };
        match self.count.checked_rem(3) {
            Some(1) => Unit::Word,
            Some(2) => Unit::Row,
            _ => Unit::Letter,
        }
    }
}

impl Area<'_> {
    /// The part of the area that is on screen.
    fn visible(&self, height: u64) -> Rect {
        let screen = self.view.rect;
        let top = self.view.y(self.top).max(screen.top());
        let bottom = self
            .view
            .y(self.top.saturating_add(height))
            .min(screen.bottom());
        let corner = pos2(self.left, top);
        Rect::from_min_max(corner, pos2(self.right, bottom.max(top)))
    }

    fn line_height(&self) -> u64 {
        u64::from(self.grid.row_height()).max(1)
    }

    fn line(&self, line: u64) -> Rect {
        let top = self
            .top
            .saturating_add(line.saturating_mul(self.line_height()));
        let corner = pos2(self.left, self.view.y(top));
        Rect::from_min_size(corner, vec2(self.right - self.left, self.grid.cell.y))
    }

    fn line_at(&self, height: f32) -> u64 {
        let point = self.view.point_at(height).saturating_sub(self.top);
        point.checked_div(self.line_height()).unwrap_or_default()
    }

    /// The lines that are on screen.
    fn lines(&self, visible: Rect, count: u64) -> Range<u64> {
        if !visible.is_positive() {
            return 0..0;
        }
        let first = self.line_at(visible.top());
        let last = self.line_at(visible.bottom());
        first..last.saturating_add(1).min(count)
    }
}

#[cfg(test)]
mod tests;
