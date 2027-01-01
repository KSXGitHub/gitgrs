use gitgrs_settings::TabWidth;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Something that is drawn as one: a letter with its accents, or the gap of a tab.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Cell {
    /// Where it starts in the text.
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// The columns it takes up.
    pub(crate) column: usize,
    pub(crate) width: usize,
}

impl Cell {
    pub(crate) fn next_column(self) -> usize {
        self.column.saturating_add(self.width)
    }
}

fn is_plain(byte: u8) -> bool {
    matches!(byte, b' '..=b'~')
}

/// How many bytes at the start are one letter and one column each. Looks at no more than
/// `limit` bytes.
fn plain_start(text: &str, limit: usize) -> usize {
    let bytes = text.as_bytes().iter().take(limit);
    bytes.take_while(|byte| is_plain(**byte)).count()
}

/// The cells of a line from the one at byte `start` on, which is in `column`.
fn cells_from(
    text: &str,
    tab: TabWidth,
    start: usize,
    column: usize,
) -> impl Iterator<Item = Cell> + '_ {
    let rest = text.get(start..).unwrap_or_default();
    let tab = tab.get() as usize;
    let mut column = column;
    rest.grapheme_indices(true).map(move |(offset, grapheme)| {
        let start = start.saturating_add(offset);
        let width = match grapheme {
            "\t" => {
                let over = column.checked_rem(tab).unwrap_or_default();
                tab.saturating_sub(over).max(1)
            }
            _ => grapheme.width().max(1),
        };
        let cell = Cell {
            start,
            end: start.saturating_add(grapheme.len()),
            column,
            width,
        };
        column = cell.next_column();
        cell
    })
}

/// The cells of a line that reach into some columns.
pub(crate) fn cells_in(
    text: &str,
    tab: TabWidth,
    columns: Range<usize>,
) -> impl Iterator<Item = Cell> + '_ {
    // An accent after the last plain letter belongs to that letter.
    let plain = plain_start(text, columns.start).saturating_sub(1);
    let cells = cells_from(text, tab, plain, plain);
    let cells = cells.skip_while(move |cell| cell.next_column() <= columns.start);
    cells.take_while(move |cell| cell.column < columns.end)
}

/// How many columns a line takes up.
pub(crate) fn columns(text: &str, tab: TabWidth) -> usize {
    let plain = plain_start(text, usize::MAX);
    if plain == text.len() {
        return plain;
    }
    let plain = plain.saturating_sub(1);
    let last = cells_from(text, tab, plain, plain).last();
    last.map(Cell::next_column).unwrap_or(plain)
}

/// The boundary between two letters that is nearest to a place between two columns.
pub(crate) fn byte_at(text: &str, tab: TabWidth, column: f32) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a cast of a float saturates"
    )]
    let whole = column as usize;
    let Some(cell) = cells_in(text, tab, whole..whole.saturating_add(1)).next() else {
        return text.len();
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "a line that wide ends elsewhere"
    )]
    let middle = cell.column as f32 + cell.width as f32 / 2.0;
    if column < middle {
        cell.start
    } else {
        cell.end
    }
}

/// The column that a byte of the line is in, or `limit` if it is further to the right.
pub(crate) fn column_of(text: &str, tab: TabWidth, byte: usize, limit: usize) -> usize {
    if plain_start(text, byte.min(limit)) == byte {
        return byte;
    }
    let before = text.get(..byte).unwrap_or(text);
    end_column(before, tab, limit).unwrap_or(limit)
}

/// The column after the last one of a line, unless that is beyond `limit`. It looks at no more
/// of the line than that takes.
pub(crate) fn end_column(text: &str, tab: TabWidth, limit: usize) -> Option<usize> {
    let Some(last) = cells_in(text, tab, 0..limit).last() else {
        return text.is_empty().then_some(0);
    };
    let end = last.next_column();
    (last.end == text.len() && end <= limit).then_some(end)
}

/// Where a line goes on in the next row so that no row is wider than `limit`. It breaks after
/// a space if there is one.
pub(crate) fn breaks(text: &str, tab: TabWidth, limit: usize) -> Vec<usize> {
    let mut breaks = Vec::new();
    if limit == 0 || plain_start(text, limit.saturating_add(1)) == text.len() {
        return breaks;
    }
    let mut line_column = 0;
    let mut after_space = None;
    for cell in cells_from(text, tab, 0, 0) {
        let is_space = matches!(text.as_bytes().get(cell.start), Some(b' ' | b'\t'));
        let width = cell.next_column().saturating_sub(line_column);
        if width > limit && cell.column > line_column && !is_space {
            let (byte, column) = after_space.take().unwrap_or((cell.start, cell.column));
            breaks.push(byte);
            line_column = column;
        }
        if is_space {
            after_space = Some((cell.end, cell.next_column()));
        }
    }
    breaks
}

#[cfg(test)]
mod tests;
