use super::{
    RowIndex,
    area::TextRows,
    cells::{breaks, columns},
};
use gitgrs_settings::TabWidth;
use gitgrs_viewport::{block_at, start_of};
use gitgrs_worker::Cancel;
use std::ops::Range;

/// How many rows are measured between two looks at whether to go on.
const MEASURED_AT_ONCE: usize = 1024;

/// What the measures of a text depend on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Limits {
    pub(super) tab: TabWidth,
    /// How many columns a line may have.
    pub(super) columns: Option<usize>,
}

/// How much room the rows take. Without measures, each row is one line.
#[derive(Debug, Default)]
pub(super) struct Measures {
    /// How many columns the longest row has.
    pub(super) widest: usize,
    wrapped: Option<Wrapped>,
}

/// Rows that may take more than one line.
#[derive(Debug, Default)]
struct Wrapped {
    /// The line after each row.
    ends: Vec<u64>,
    /// The byte of its row that each line starts with.
    starts: Vec<usize>,
}

/// The part of a row that is on a line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Part {
    pub(super) row: RowIndex,
    /// Nothing for a line that only the neighbour of the row fills. The last part reaches to
    /// the end of the row, or beyond it.
    pub(super) bytes: Option<Range<usize>>,
}

/// Where a line starts that only the neighbour fills.
const NOWHERE: usize = usize::MAX;

impl Part {
    pub(super) fn is_first(&self) -> bool {
        self.bytes.as_ref().is_some_and(|bytes| bytes.start == 0)
    }

    pub(super) fn is_last(&self) -> bool {
        self.bytes
            .as_ref()
            .is_some_and(|bytes| bytes.end == NOWHERE)
    }

    pub(super) fn of<'text>(&self, row: &'text str) -> Option<&'text str> {
        let bytes = self.bytes.as_ref()?;
        row.get(bytes.start..bytes.end.min(row.len()))
    }
}

impl Wrapped {
    fn new(rows: &dyn TextRows, tab: TabWidth, limit: usize, cancel: &Cancel) -> Self {
        let mut wrapped = Self::default();
        for row in 0..rows.count() {
            if row.is_multiple_of(MEASURED_AT_ONCE) && cancel.is_cancelled() {
                break;
            }
            let before = wrapped.starts.len();
            wrapped.starts.push(0);
            wrapped
                .starts
                .extend(breaks(&rows.text(RowIndex(row)), tab, limit));
            let neighbour = rows.neighbour(RowIndex(row)).unwrap_or_default();
            let lines = breaks(&neighbour, tab, limit).len().saturating_add(1);
            let end = before.saturating_add(lines).max(wrapped.starts.len());
            wrapped.starts.resize(end, NOWHERE);
            wrapped.ends.push(end as u64);
        }
        wrapped
    }

    fn part(&self, line: u64) -> Option<Part> {
        let row = block_at(&self.ends, line);
        let end = *self.ends.get(row)?;
        let start = *self.starts.get(usize::try_from(line).ok()?)?;
        let next = line.checked_add(1).filter(|next| *next < end);
        let next = next.and_then(|next| self.starts.get(usize::try_from(next).ok()?));
        let end = next.copied().unwrap_or(NOWHERE);
        Some(Part {
            row: RowIndex(row),
            bytes: (start != NOWHERE).then_some(start..end),
        })
    }
}

impl Measures {
    pub(super) fn new(rows: &dyn TextRows, limits: Limits, cancel: &Cancel) -> Self {
        if let Some(limit) = limits.columns {
            return Self {
                widest: 0,
                wrapped: Some(Wrapped::new(rows, limits.tab, limit, cancel)),
            };
        }
        let mut widest = 0;
        for row in 0..rows.count() {
            if row.is_multiple_of(MEASURED_AT_ONCE) && cancel.is_cancelled() {
                break;
            }
            widest = columns(&rows.text(RowIndex(row)), limits.tab).max(widest);
        }
        Self {
            widest,
            wrapped: None,
        }
    }

    pub(super) fn line_count(&self, rows: &dyn TextRows) -> u64 {
        match &self.wrapped {
            Some(wrapped) => wrapped.starts.len() as u64,
            None => rows.count() as u64,
        }
    }

    /// The first line of a row.
    pub(super) fn start_of(&self, row: RowIndex) -> u64 {
        match &self.wrapped {
            Some(wrapped) => start_of(&wrapped.ends, row.0),
            None => row.0 as u64,
        }
    }

    /// The line that a byte of a row is on.
    pub(super) fn line_of(&self, row: RowIndex, byte: usize) -> u64 {
        let first = self.start_of(row);
        let starts = self.wrapped.as_ref().and_then(|wrapped| {
            let end = usize::try_from(*wrapped.ends.get(row.0)?).ok()?;
            wrapped.starts.get(usize::try_from(first).ok()?..end)
        });
        let starts = starts.unwrap_or_default();
        let before = starts.partition_point(|start| *start <= byte);
        first.saturating_add(before.saturating_sub(1) as u64)
    }

    pub(super) fn part(&self, line: u64) -> Option<Part> {
        match &self.wrapped {
            Some(wrapped) => wrapped.part(line),
            None => Some(Part {
                row: RowIndex(usize::try_from(line).ok()?),
                bytes: Some(0..NOWHERE),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
