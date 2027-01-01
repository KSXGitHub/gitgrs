use super::{content::Extent, file::FileBlock, selection::Role};
use crate::{
    icon::Icon,
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE, Theme},
    widget::{describe_choice, elide_middle, elided, outline_focus},
};
use egui::{
    Align2, CornerRadius, FontId, Id, Painter, Rect, Response, Sense, Stroke, Ui, pos2, vec2,
};
use gitgrs_diff::LineStat;
use gitgrs_settings::TextDiffMode;

/// The height of the header of a file, in points.
pub(super) const HEIGHT: u32 = 41;
const STAT_WIDTH: f32 = 74.0;
const TAB_WIDTH: f32 = 96.0;
/// In less than this a tab cannot be read.
const LEAST_TAB_WIDTH: f32 = 44.0;
/// Where the path of the file begins.
const PATH_START: f32 = 28.0 + STAT_WIDTH + 12.0;
/// The ways to show the lines, and nothing for a picture of what they describe.
const TABS: [(Option<TextDiffMode>, &str); 3] = [
    (Some(TextDiffMode::Unified), "Unif"),
    (Some(TextDiffMode::Split), "Split"),
    (None, "Image"),
];

/// Draw the header of a file, and return its response.
pub(super) fn show(
    ui: &Ui,
    rect: Rect,
    id: Id,
    file: &mut FileBlock,
    mode: TextDiffMode,
    theme: &Theme,
) -> Response {
    let response = ui.interact(rect.intersect(ui.clip_rect()), id, Sense::click());
    let path = path_text(file);
    describe_choice(&response, &path, file.is_open);
    let painter = ui.painter_at(rect);
    let surface = &theme.surface;
    let fill = if response.hovered() {
        surface.hovered
    } else {
        surface.pane
    };
    painter.rect_filled(rect, 0.0, fill);
    outline_focus(&painter, &response, 0.0, theme);
    let middle = rect.center().y;
    let icon = if file.is_open {
        Icon::Open
    } else {
        Icon::Closed
    };
    let arrow = Rect::from_center_size(pos2(rect.left() + 17.0, middle), vec2(14.0, 14.0));
    icon.paint(&painter, arrow, theme.ink.text);
    let corner = pos2(rect.left() + 28.0, middle - 10.0);
    paint_extent(
        &painter,
        Rect::from_min_size(corner, vec2(STAT_WIDTH, 20.0)),
        file.extent,
        theme,
    );
    let mut right = rect.right() - 12.0;
    if file.is_open && file.has_text() {
        right = show_tabs(ui, rect, id, file, mode, theme);
    }
    let left = rect.left() + PATH_START;
    let font = FontId::proportional(TEXT_SIZE);
    let path = path_within(&painter, file, &font, right - left);
    let galley = elided(&painter, &path, font, theme.ink.text, right - left);
    painter.galley(
        pos2(left, middle - galley.size().y / 2.0),
        galley,
        theme.ink.text,
    );
    response
}

fn path_text(file: &FileBlock) -> String {
    let (path, old, mode) = parts(file);
    format!("{path}{old}{mode}")
}

/// The path, the one that the file had before, and what else there is to know about it.
fn parts(file: &FileBlock) -> (String, String, String) {
    let change = &file.change;
    let path = change.path().map(ToString::to_string);
    let old = change.renamed_from().map(|old| format!("{BEFORE}{old}"));
    let mode = change.mode_change();
    let mode = mode.map(|(old, new)| format!(" ({} → {})", old.octal(), new.octal()));
    let deletion = (file.role == Role::DeletedHere).then(|| " (deleted on this side)".to_owned());
    (
        path.unwrap_or_default(),
        old.unwrap_or_default(),
        mode.or(deletion).unwrap_or_default(),
    )
}

/// What stands before the earlier path.
const BEFORE: &str = " <- ";

/// The text with what does not fit cut out of the middle of each path, because their ends say
/// the most.
fn path_within(painter: &Painter, file: &FileBlock, font: &FontId, width: f32) -> String {
    let (path, old, mode) = parts(file);
    let measure = |text: &str| -> f32 {
        let widths = |character| painter.fonts_mut(|fonts| fonts.glyph_width(font, character));
        text.chars().map(widths).sum()
    };
    let room = width - measure(&mode);
    let Some(old) = old.strip_prefix(BEFORE) else {
        let path = elide_middle(painter, &path, font, room);
        return format!("{path}{mode}");
    };
    let room = room - measure(BEFORE);
    // A short path leaves the rest to the other one.
    let (of_path, of_old, half) = (measure(&path), measure(old), room / 2.0);
    let first = if of_path < half {
        of_path
    } else {
        half.max(room - of_old)
    };
    let path = elide_middle(painter, &path, font, first);
    let old = elide_middle(painter, old, font, room - first);
    format!("{path}{BEFORE}{old}{mode}")
}

/// Write how many lines changed, and draw how many of them were added.
pub(super) fn paint_extent(painter: &Painter, rect: Rect, extent: Option<Extent>, theme: &Theme) {
    let ink = theme.ink.text;
    let font = FontId::proportional(TEXT_SIZE);
    let stat = match extent {
        None => return,
        Some(extent @ (Extent::Binary | Extent::Large)) => {
            let text = if extent == Extent::Binary {
                "binary"
            } else {
                "large"
            };
            let font = FontId::proportional(SMALL_TEXT_SIZE);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                font,
                theme.ink.dim,
            );
            return;
        }
        Some(Extent::Lines(stat)) => stat,
    };
    painter.rect_filled(rect, 5.0, theme.surface.content);
    let position = pos2(rect.left() + 4.0, rect.center().y);
    let text = painter.text(position, Align2::LEFT_CENTER, stat.total(), font, ink);
    let bar = Rect::from_x_y_ranges(
        text.right() + 4.0..=rect.right() - 4.0,
        rect.center().y - 2.5..=rect.center().y + 2.5,
    );
    if stat.total() > 0 && bar.is_positive() {
        paint_bar(painter, bar, stat, theme);
    }
}

fn paint_bar(painter: &Painter, bar: Rect, stat: LineStat, theme: &Theme) {
    let share = f64::from(stat.added) / f64::from(stat.total().max(1));
    #[expect(clippy::cast_possible_truncation, reason = "it is between 0 and 1")]
    let boundary = bar.left() + bar.width() * share as f32;
    let (added, removed) = (theme.diff.added_count, theme.diff.removed_count);
    let only = CornerRadius::same(3);
    let left = CornerRadius {
        nw: 3,
        sw: 3,
        ..CornerRadius::ZERO
    };
    let right = CornerRadius {
        ne: 3,
        se: 3,
        ..CornerRadius::ZERO
    };
    match (stat.added, stat.removed) {
        (_, 0) => drop(painter.rect_filled(bar, only, added)),
        (0, _) => drop(painter.rect_filled(bar, only, removed)),
        _ => {
            painter.rect_filled(bar.with_max_x(boundary), left, added);
            painter.rect_filled(bar.with_min_x(boundary), right, removed);
        }
    }
}

/// How wide each of so many tabs is in a header of that width. They leave half of the room to
/// the path, and are not there where that is too little for them.
fn tab_width(header: f32, count: usize) -> Option<f32> {
    let room = (header - PATH_START) / 2.0;
    let width = (room / count as f32).min(TAB_WIDTH);
    (width >= LEAST_TAB_WIDTH).then_some(width)
}

/// Draw the ways to show the file. Returns where they start.
fn show_tabs(
    ui: &Ui,
    header: Rect,
    id: Id,
    file: &mut FileBlock,
    mode: TextDiffMode,
    theme: &Theme,
) -> f32 {
    let image = file.shows_image();
    let current = (!image).then(|| file.wishes.mode.unwrap_or(mode));
    let has_image = file.has_drawing();
    let tabs = TABS.into_iter();
    let tabs = tabs.filter(|(mode, _)| mode.is_some() || has_image);
    let count = tabs.clone().count();
    let Some(width) = tab_width(header.width(), count) else {
        return header.right() - 12.0;
    };
    let start = header.right() - count as f32 * width;
    let mut left = start;
    for (mode, name) in tabs {
        let rect = Rect::from_min_size(pos2(left, header.top()), vec2(width, header.height()));
        left += width;
        let response = ui.interact(rect, id.with(name), Sense::click());
        describe_choice(&response, name, mode == current);
        paint_tab(ui, &response, name, mode == current, theme);
        if response.clicked() {
            file.choose(mode);
        }
    }
    start - 12.0
}

fn paint_tab(ui: &Ui, tab: &Response, name: &str, is_current: bool, theme: &Theme) {
    let (ink, line) = if is_current {
        (theme.ink.on_selected, Some(theme.ink.on_selected))
    } else {
        (theme.ink.dim, tab.hovered().then_some(theme.surface.border))
    };
    let rect = tab.rect;
    let painter = ui.painter_at(rect);
    outline_focus(&painter, tab, 0.0, theme);
    let font = FontId::proportional(TEXT_SIZE);
    painter.text(rect.center(), Align2::CENTER_CENTER, name, font, ink);
    if let Some(line) = line {
        painter.hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(2.0, line));
    }
}

#[cfg(test)]
mod tests;
