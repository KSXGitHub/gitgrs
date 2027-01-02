use crate::{Arrangement, Hunk, Layout, Line, Row, Text};
use std::io::{Result, Write};

const OPEN_END: &[u8] = b"\n\\ No newline at end of file\n";

/// Write hunks like `git diff` does.
///
/// # Errors
///
/// Whatever `output` fails with.
pub fn write_hunks(
    output: &mut impl Write,
    (old, new): (&Text, &Text),
    hunks: &[Hunk],
    blocks: &[crate::Block],
) -> Result<()> {
    let layout = Layout::new(hunks, blocks, Arrangement::Unified);
    let rows = (0..layout.row_count()).filter_map(|index| layout.row(index));
    for row in rows {
        match row {
            Row::Header(hunk) => {
                if let Some(hunk) = hunks.get(hunk) {
                    write_header(output, hunk)?;
                }
            }
            Row::Unchanged { new: line, .. } | Row::Fold { new: line, .. } => {
                write_line(output, b' ', new, Some(line))?
            }
            Row::Changed {
                old: removed,
                new: added,
                ..
            } => {
                write_line(output, b'-', old, removed)?;
                write_line(output, b'+', new, added)?;
            }
        }
    }
    Ok(())
}

fn write_header(output: &mut impl Write, hunk: &Hunk) -> Result<()> {
    write!(output, "{hunk}")?;
    if !hunk.heading.is_empty() {
        output.write_all(b" ")?;
        output.write_all(&hunk.heading)?;
    }
    writeln!(output)
}

fn write_line(output: &mut impl Write, mark: u8, text: &Text, line: Option<Line>) -> Result<()> {
    let Some(line) = line else {
        return Ok(());
    };
    let bytes = text.raw_line(line);
    output.write_all(&[mark])?;
    output.write_all(bytes)?;
    if !bytes.ends_with(b"\n") {
        output.write_all(OPEN_END)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
