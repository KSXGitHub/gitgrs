use super::{content::Extent, file::FileBlock};
use crate::{
    icon::Icon,
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE, Theme},
    widget::{describe_choice, elided},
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
    let left = rect.left() + 28.0 + STAT_WIDTH + 12.0;
    let font = FontId::proportional(TEXT_SIZE);
    let galley = elided(&painter, &path, font, theme.ink.text, right - left);
    painter.galley(
        pos2(left, middle - galley.size().y / 2.0),
        galley,
        theme.ink.text,
    );
    response
}

fn path_text(file: &FileBlock) -> String {
    let change = &file.change;
    let mut text = change.path().map(ToString::to_string).unwrap_or_default();
    if let Some(old) = change.renamed_from() {
        text = format!("{text} <- {old}");
    }
    if let Some((old, new)) = change.mode_change() {
        text = format!("{text} ({} → {})", old.octal(), new.octal());
    }
    text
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
    #[expect(clippy::cast_precision_loss, reason = "there are three at most")]
    let start = header.right() - tabs.clone().count() as f32 * TAB_WIDTH;
    let mut left = start;
    for (mode, name) in tabs {
        let rect = Rect::from_min_size(pos2(left, header.top()), vec2(TAB_WIDTH, header.height()));
        left += TAB_WIDTH;
        let response = ui.interact(rect, id.with(name), Sense::click());
        describe_choice(&response, name, mode == current);
        let (ink, line) = if mode == current {
            (theme.ink.on_selected, Some(theme.ink.on_selected))
        } else {
            (
                theme.ink.dim,
                response.hovered().then_some(theme.surface.border),
            )
        };
        let painter = ui.painter_at(rect);
        let font = FontId::proportional(TEXT_SIZE);
        painter.text(rect.center(), Align2::CENTER_CENTER, name, font, ink);
        if let Some(line) = line {
            painter.hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(2.0, line));
        }
        if response.clicked() {
            file.choose(mode);
        }
    }
    start - 12.0
}
