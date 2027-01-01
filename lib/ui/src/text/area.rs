use super::{
    Grid,
    cells::{breaks, columns},
    selection::{Place, Selection, Unit},
    sheet::{Line, Sheet},
};
use crate::{env::Env, scroll::View};
use egui::{Color32, CursorIcon, Id, Painter, Pos2, Rect, Response, Sense, Ui, pos2, vec2};
use gitgrs_highlight::Span;
use gitgrs_viewport::block_at;
use gitgrs_worker::{Cancel, Task};
use std::{borrow::Cow, convert::Infallible, ops::Range, sync::Arc};

const PADDING: f32 = 6.0;
const BAR: f32 = 6.0;
/// How many rows are measured between two looks at whether to go on.
const MEASURED_AT_ONCE: usize = 1024;

/// The rows of a text. They do not change, so that a job can measure them while they are on
/// screen.
pub(crate) trait TextRows: Send + Sync {
    fn count(&self) -> usize;

    fn text(&self, row: usize) -> Cow<'_, str>;

    /// What is beside the row, and has to stay beside it when either of them is broken up.
    fn neighbour(&self, _row: usize) -> Option<Cow<'_, str>> {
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
            remark: None,
        }
    }
}

/// What happened to an area.
pub(crate) struct AreaResponse {
    pub(crate) response: Response,
    /// The link that the pointer is over.
    pub(crate) link: Option<String>,
    /// The row whose button in the gutter is under the pointer.
    pub(crate) button: Option<usize>,
}

/// How an area draws what is not its text.
pub(crate) trait AreaStyle {
    fn row(&self, row: usize) -> RowStyle<'_>;

    /// How much room there is at the left for what [`Self::paint_gutter`] draws.
    fn gutter(&self, _grid: &Grid) -> f32 {
        0.0
    }

    fn paint_gutter(&self, _painter: &Painter, _rect: Rect, _row: usize, _grid: &Grid) {}

    /// Whether the gutter of a row can be clicked.
    fn is_button(&self, _row: usize) -> bool {
        false
    }

    /// Where a byte of a row leads to, if it belongs to a link.
    fn link_at(&self, _row: usize, _byte: usize) -> Option<String> {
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
    /// Whether the mouse selects text, rather than something that the owner knows of.
    pub(crate) selects_text: bool,
}

/// A text on screen, with what the user has done to it.
pub(crate) struct TextArea {
    rows: Arc<dyn TextRows>,
    measuring: Option<(Limits, Task<Measures, Infallible>)>,
    measured: Option<(Limits, Measures)>,
    /// How far it is scrolled to the right.
    scrolled: f32,
    selection: Option<Selection>,
    unit: Unit,
    press: Press,
}

/// What the measures of a text depend on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Limits {
    tab: usize,
    /// How many columns a line may have.
    columns: Option<usize>,
}

#[derive(Debug, Default)]
struct Measures {
    /// How many columns the longest row has.
    widest: usize,
    /// The line after each row, if rows may take more than one.
    ends: Option<Vec<u64>>,
}

impl Measures {
    fn new(rows: &dyn TextRows, limits: Limits, cancel: &Cancel) -> Self {
        let mut measures = Self::default();
        let mut ends = Vec::new();
        let mut end = 0_u64;
        for row in 0..rows.count() {
            if row.is_multiple_of(MEASURED_AT_ONCE) && cancel.is_cancelled() {
                break;
            }
            let text = rows.text(row);
            if let Some(limit) = limits.columns {
                let breaks = |text: &str| breaks(text, limits.tab, limit).len();
                let neighbour = rows.neighbour(row).unwrap_or_default();
                let lines = breaks(&text).max(breaks(&neighbour)).saturating_add(1);
                end = end.saturating_add(lines as u64);
                ends.push(end);
            } else {
                measures.widest = measures.widest.max(columns(&text, limits.tab));
            }
        }
        measures.ends = limits.columns.map(|_| ends);
        measures
    }
}

impl TextArea {
    pub(crate) fn new(rows: Arc<dyn TextRows>) -> Self {
        Self {
            rows,
            measuring: None,
            measured: None,
            scrolled: 0.0,
            selection: None,
            unit: Unit::default(),
            press: Press::default(),
        }
    }

    /// How many lines there are on screen for all of the rows.
    fn line_count(&self) -> u64 {
        let ends = self
            .measured
            .as_ref()
            .and_then(|(_, measures)| measures.ends.as_ref());
        match ends {
            Some(ends) => ends.last().copied().unwrap_or_default(),
            None => self.rows.count() as u64,
        }
    }

    pub(crate) fn height(&self, grid: &Grid) -> u64 {
        self.line_count().saturating_mul(grid.row_height().into())
    }

    /// Where a row starts, in points from the top.
    pub(crate) fn top_of(&self, row: usize, grid: &Grid) -> u64 {
        let ends = self
            .measured
            .as_ref()
            .and_then(|(_, measures)| measures.ends.as_ref());
        let line = match ends {
            Some(ends) => {
                let before = row.checked_sub(1).and_then(|before| ends.get(before));
                before.copied().unwrap_or_default()
            }
            None => row as u64,
        };
        line.saturating_mul(grid.row_height().into())
    }

    /// Forget what is selected.
    pub(crate) fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// The selected text, if there is any.
    pub(crate) fn selected_text(&self) -> Option<String> {
        let selection = self
            .selection
            .as_ref()
            .filter(|selection| !selection.is_empty())?;
        Some(selection.text(|row| self.rows.text(row)))
    }

    /// Draw what is on screen, and react to the mouse.
    pub(crate) fn show(
        &mut self,
        ui: &Ui,
        env: &Env<'_>,
        area: &Area<'_>,
        style: &impl AreaStyle,
    ) -> AreaResponse {
        let visible = area.visible(self.height(area.grid));
        let gutter = area.left + style.gutter(area.grid);
        let text = visible.with_min_x(gutter.min(visible.right()));
        let response = ui.interact(visible, area.id, Sense::click_and_drag());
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
        for number in area.lines(visible, self.line_count()) {
            self.paint_line(&painter, &sheet, area, number, style);
        }
        if let Some((thumb, colour)) = bar {
            painter.rect_filled(thumb, BAR / 2.0, colour);
        }
        let place = response.hover_pos().map(|position| {
            let (place, _) = self.place_at(area, sheet.left, position);
            (place, position.x < gutter)
        });
        react_to_pointer(response, place, style)
    }

    /// Draw one line, and what is in front of it. `painter` may draw everywhere.
    fn paint_line(
        &self,
        painter: &Painter,
        sheet: &Sheet<'_>,
        area: &Area<'_>,
        number: u64,
        style: &impl AreaStyle,
    ) {
        let Some((row, part)) = self.locate(number) else {
            return;
        };
        let rect = area.line(number);
        let style_of_row = style.row(row);
        if let Some(fill) = style_of_row.fill {
            painter.rect_filled(rect, 0.0, fill);
        }
        if part == 0 {
            let gutter = rect.with_max_x(area.left + style.gutter(area.grid));
            style.paint_gutter(painter, gutter, row, area.grid);
        }
        let content = self.rows.text(row);
        if let Some(line) = self.line(&content, part) {
            let selected = self.selected_in(row, content.len());
            sheet.paint(rect.top(), &line, &style_of_row, selected);
        }
    }

    fn selected_in(&self, row: usize, length: usize) -> Option<Range<usize>> {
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
            self.measured = Some((*limits, result.unwrap_or_default()));
            self.measuring = None;
        }
        let running = self.measuring.as_ref().map(|(limits, _)| *limits);
        let latest = running.or_else(|| self.measured.as_ref().map(|(limits, _)| *limits));
        if latest != Some(limits) {
            let rows = Arc::clone(&self.rows);
            let job = move |cancel: &Cancel, _: &_| Ok(Measures::new(&*rows, limits, cancel));
            self.measuring = Some((limits, env.spawner.spawn(job)));
        }
    }

    /// The row that a line belongs to, and how many lines of the row come before it.
    fn locate(&self, line: u64) -> Option<(usize, usize)> {
        let ends = self
            .measured
            .as_ref()
            .and_then(|(_, measures)| measures.ends.as_ref());
        let Some(ends) = ends else {
            let row = usize::try_from(line).ok()?;
            return (row < self.rows.count()).then_some((row, 0));
        };
        let row = block_at(ends, line);
        let start = row
            .checked_sub(1)
            .and_then(|before| ends.get(before))
            .copied();
        let part = line.checked_sub(start.unwrap_or_default())?;
        (row < ends.len()).then_some((row, usize::try_from(part).ok()?))
    }

    /// The part of a row that one of its lines shows.
    fn line<'text>(&self, text: &'text str, part: usize) -> Option<Line<'text>> {
        let limits = self.measured.as_ref().map(|(limits, _)| *limits);
        let limits = limits.and_then(|limits| Some((limits.tab, limits.columns?)));
        // What has not been measured yet is not broken up.
        let Some((tab, limit)) = limits else {
            return Some(Line { text, start: 0 });
        };
        let breaks = breaks(text, tab, limit);
        let start = match part.checked_sub(1) {
            None => 0,
            Some(before) => *breaks.get(before)?,
        };
        let end = breaks.get(part).copied().unwrap_or(text.len());
        let text = text.get(start..end)?;
        Some(Line { text, start })
    }

    fn select(&mut self, ui: &Ui, area: &Area<'_>, origin: f32, response: &Response) {
        let Some(position) = response.interact_pointer_pos() else {
            return;
        };
        if !response.is_pointer_button_down_on() {
            return;
        }
        if ui.input(|input| input.pointer.primary_pressed()) {
            let now = ui.input(|input| input.time);
            self.unit = self.press.again(now, position);
            self.selection = None;
            response.request_focus();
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
            .min(self.line_count().saturating_sub(1));
        let (row, part) = self.locate(line).unwrap_or_default();
        let text = self.rows.text(row);
        let Some(line) = self.line(&text, part) else {
            return Default::default();
        };
        let grid = area.grid;
        let column = ((position.x - origin) / grid.cell.x).max(0.0);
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

    /// React to what moves the text to the left or to the right. Returns the thumb of the
    /// scroll bar and its colour, if the text is wider than its room.
    fn scroll_sideways(&mut self, ui: &Ui, area: &Area<'_>, text: Rect) -> Option<(Rect, Color32)> {
        let widest = self.measured.as_ref().map(|(_, measures)| measures.widest);
        let content = area.grid.width(widest.unwrap_or_default()) + 2.0 * PADDING;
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
        let response = ui.interact(track, area.id.with("bar"), Sense::drag());
        self.scrolled += response.drag_delta().x / share;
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
