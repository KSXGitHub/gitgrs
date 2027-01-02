use gitgrs_raster::{PixelRect, PixelSize};

#[cfg(test)]
mod tests;

/// Cut an area into pieces of at most `most_pixels` each, so that the pixels of
/// each fit into one request.
pub(super) fn pieces(area: PixelRect, most_pixels: usize) -> impl Iterator<Item = PixelRect> {
    let PixelSize { width, .. } = area.size();
    let columns = at_most(width, most_pixels);
    let rows = at_most(
        area.size().height,
        most_pixels
            .checked_div(usize::from(columns))
            .unwrap_or_default(),
    );
    steps(area.top, area.bottom, rows).flat_map(move |(top, bottom)| {
        steps(area.left, area.right, columns).map(move |(left, right)| PixelRect {
            left,
            top,
            right,
            bottom,
        })
    })
}

/// A length that is at least one, so that cutting by it comes to an end.
fn at_most(length: u16, limit: usize) -> u16 {
    u16::try_from(limit).unwrap_or(u16::MAX).min(length).max(1)
}

fn steps(start: u16, end: u16, step: u16) -> impl Iterator<Item = (u16, u16)> {
    (start..end)
        .step_by(usize::from(step))
        .map(move |from| (from, from.saturating_add(step).min(end)))
}
