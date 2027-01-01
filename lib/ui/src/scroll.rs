use crate::theme::Theme;
use egui::{EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Ui, pos2, vec2};
use gitgrs_viewport::{Rows, ScrollBar, Viewport};
use std::ops::Range;

const BAR_WIDTH: f32 = 8.0;
const SHORTEST_THUMB: u32 = 24;
/// How far an arrow key scrolls.
const LINE: f32 = 40.0;

/// How far some content is scrolled.
///
/// The positions are whole points in a `u64`, because the offsets of an `egui::ScrollArea` are
/// too coarse for a list of a million rows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Scroll {
    top: u64,
    /// The part of a point that the wheel has moved further.
    remainder: f32,
    /// What to bring on screen once the height of the view is known.
    target: Option<Target>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    start: u64,
    end: u64,
}

/// The part of the content that is on screen, and where.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    pub(crate) rect: Rect,
    port: Viewport,
}

impl View {
    /// Where on screen a point of the content is.
    #[expect(
        clippy::cast_precision_loss,
        reason = "what is far enough from the screen for that is not drawn"
    )]
    pub(crate) fn y(&self, point: u64) -> f32 {
        let down = point.saturating_sub(self.port.top) as f32;
        let up = self.port.top.saturating_sub(point) as f32;
        self.rect.top() + down - up
    }

    /// Which point of the content is at a height on screen.
    pub(crate) fn point_at(&self, height: f32) -> u64 {
        let below = (height - self.rect.top()).max(0.0);
        self.port.top.saturating_add(whole(below))
    }

    pub(crate) fn visible(&self, rows: Rows) -> Range<usize> {
        rows.visible(self.port)
    }

    /// The points of the content that are on screen.
    pub(crate) fn range(&self) -> Range<u64> {
        self.port.top..self.port.top.saturating_add(self.port.height)
    }

    /// Where a row is, over the whole width.
    pub(crate) fn row(&self, rows: Rows, row: usize) -> Rect {
        let top = self.y(row_top(rows, row));
        #[expect(clippy::cast_precision_loss, reason = "a row is not that high")]
        let height = rows.height as f32;
        let corner = pos2(self.rect.left(), top);
        Rect::from_min_size(corner, vec2(self.rect.width(), height))
    }
}

fn row_top(rows: Rows, row: usize) -> u64 {
    u64::try_from(row)
        .unwrap_or(u64::MAX)
        .saturating_mul(rows.height.into())
}

/// The whole part of a size on screen.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast of a float saturates, and a size is not negative"
)]
fn whole(size: f32) -> u64 {
    size as u64
}

/// Give `whole` the focus once the user presses or clicks a part of it.
pub(crate) fn focus_on_touch(ui: &Ui, part: &Response, whole: Id) {
    // A click takes the focus from everything else when it ends.
    let is_clicked = part.clicked() || part.secondary_clicked();
    if is_clicked || part.is_pointer_button_down_on() {
        ui.memory_mut(|memory| memory.request_focus(whole));
    }
}

impl Scroll {
    /// Bring a part of the content on screen, moving as little as possible.
    pub(crate) fn reveal(&mut self, part: Range<u64>) {
        self.target = Some(Target {
            start: part.start,
            end: part.end,
        });
    }

    pub(crate) fn reveal_row(&mut self, rows: Rows, row: usize) {
        let top = row_top(rows, row);
        self.reveal(top..top.saturating_add(rows.height.into()));
    }

    pub(crate) fn top(&self) -> u64 {
        self.top
    }

    /// Scroll so that a point is at the top.
    pub(crate) fn jump(&mut self, top: u64) {
        *self = Self {
            top,
            ..Self::default()
        };
    }

    /// Scroll down by some points, or up if they are negative.
    pub(crate) fn move_by(&mut self, points: f32) {
        self.top = self.moved(self.top, -points);
    }

    /// Scroll while the pointer drags something beyond the edge.
    pub(crate) fn follow(&mut self, ui: &Ui, dragged: &Response, view: &View) {
        let pointer = dragged.interact_pointer_pos();
        let pointer = pointer.filter(|_| dragged.is_pointer_button_down_on());
        let Some(pointer) = pointer else {
            return;
        };
        let under = (pointer.y - view.rect.bottom()).max(0.0);
        let over = (view.rect.top() - pointer.y).max(0.0);
        if under > 0.0 || over > 0.0 {
            self.move_by((under - over) / 4.0);
            ui.ctx().request_repaint();
        }
    }

    /// Scroll with the keys while what fills `rect` has the focus, which Tab gives it too.
    pub(crate) fn react_to_keys(&mut self, ui: &Ui, rect: Rect, id: Id) {
        let whole = ui.interact(rect, id, Sense::focusable_noninteractive());
        if !whole.has_focus() {
            return;
        }
        let filter = EventFilter {
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        let page = (rect.height() - LINE).max(LINE);
        let moves = [
            (Key::ArrowUp, -LINE),
            (Key::ArrowDown, LINE),
            (Key::PageUp, -page),
            (Key::PageDown, page),
        ];
        let pressed = |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key));
        for (key, points) in moves {
            (0..pressed(key)).for_each(|_| self.move_by(points));
        }
        if pressed(Key::Home) > 0 {
            self.jump(0);
        }
        if pressed(Key::End) > 0 {
            self.jump(u64::MAX);
        }
    }

    /// React to the wheel over `rect` and return what is on screen. [`Scroll::bar`] has to
    /// follow once the content is drawn.
    pub(crate) fn view(&mut self, ui: &Ui, rect: Rect, content: u64) -> View {
        let mut port = Viewport {
            top: self.top,
            height: whole(rect.height()),
        };
        if let Some(target) = self.target.take() {
            port = port.reveal(target.start..target.end);
        }
        if ui.rect_contains_pointer(rect) {
            let wheel = ui.input(egui::InputState::smooth_scroll_delta).y;
            port.top = self.moved(port.top, wheel);
        }
        let port = port.within(content);
        self.top = port.top;
        View { rect, port }
    }

    fn moved(&mut self, top: u64, wheel: f32) -> u64 {
        let distance = self.remainder - wheel;
        let points = distance.trunc();
        self.remainder = distance - points;
        if points < 0.0 {
            top.saturating_sub(whole(-points))
        } else {
            top.saturating_add(whole(points))
        }
    }

    /// Draw the scroll bar over the right edge of the view, and react to it.
    pub(crate) fn bar(&mut self, ui: &Ui, id: Id, view: &View, content: u64, theme: &Theme) {
        let bar = ScrollBar {
            track: u32::try_from(whole(view.rect.height())).unwrap_or(u32::MAX),
            content,
            shortest_thumb: SHORTEST_THUMB,
        };
        let Some(thumb) = bar.thumb(view.port) else {
            return;
        };
        let left = view.rect.right() - BAR_WIDTH - 2.0;
        let track = view.rect.with_min_x(left);
        let response = ui.interact(track, id.with("bar"), Sense::click_and_drag());
        #[expect(
            clippy::cast_precision_loss,
            reason = "a track is no longer than a screen"
        )]
        let (start, length) = (thumb.start as f32, thumb.length as f32);
        if let Some(start) = grabbed(ui, id, &response, track, start, length) {
            let start = u32::try_from(whole(start)).unwrap_or(u32::MAX);
            self.jump(bar.drag(view.port, start).within(content).top);
            ui.ctx().request_repaint();
        }
        let is_active = response.hovered() || response.dragged();
        let width = if is_active {
            BAR_WIDTH
        } else {
            BAR_WIDTH / 2.0
        };
        let corner = pos2(view.rect.right() - width - 2.0, track.top() + start);
        let shape = Rect::from_min_size(corner, vec2(width, length));
        let opacity = if is_active { 0.9 } else { 0.5 };
        let colour = theme.ink.dim.gamma_multiply(opacity);
        ui.painter().rect_filled(shape, width / 2.0, colour);
    }
}

/// Where the thumb starts now, if the pointer holds it. A press beside the thumb moves its
/// middle there.
fn grabbed(
    ui: &Ui,
    id: Id,
    response: &Response,
    track: Rect,
    start: f32,
    length: f32,
) -> Option<f32> {
    if !response.is_pointer_button_down_on() {
        return None;
    }
    let pointer = response.interact_pointer_pos()?.y - track.top();
    let id = id.with("grip");
    let is_press = ui.input(|input| input.pointer.primary_pressed());
    if is_press {
        let inside = pointer - start;
        let grip = if (0.0..length).contains(&inside) {
            inside
        } else {
            length / 2.0
        };
        ui.data_mut(|data| data.insert_temp(id, grip));
    }
    let grip: f32 = ui.data(|data| data.get_temp(id))?;
    Some((pointer - grip).max(0.0))
}

#[cfg(test)]
mod tests;
