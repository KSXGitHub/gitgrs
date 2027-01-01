use crate::{Colour, Scheme};
use gitgrs_worker::Cancel;
use std::{
    ffi::OsStr,
    mem,
    path::Path,
    sync::LazyLock,
    time::{Duration, Instant},
};
use syntect::{
    Error,
    highlighting::{FontStyle, HighlightIterator, HighlightState, Highlighter, Style},
    parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet},
};

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// How many bytes of a line to look at. Nobody reads a longer one for its colours, and it
/// would hold up the lines after it.
const LONGEST_LINE: usize = 4096;
/// How long to wait before the colours of the lines so far are sent.
const BATCH_TIME: Duration = Duration::from_millis(40);

/// What a syntax is recognised by.
#[derive(Clone, Copy, Debug)]
pub struct Source<'text> {
    pub path: &'text Path,
    pub first_line: &'text str,
}

/// The colours of a line, from its start on. What they do not reach has the colour of plain
/// text.
pub type Line = Box<[Span]>;

/// A part of a line in one colour.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    /// How many bytes it has.
    pub length: u32,
    pub colour: Colour,
    pub is_bold: bool,
    pub is_italic: bool,
}

impl Span {
    fn new((style, text): (Style, &str)) -> Self {
        Self {
            // A line is cut long before this matters.
            length: text.len() as u32,
            colour: style.foreground.into(),
            is_bold: style.font_style.contains(FontStyle::BOLD),
            is_italic: style.font_style.contains(FontStyle::ITALIC),
        }
    }
}

impl Source<'_> {
    /// The syntax of a file by its name, its extension or its first line.
    fn syntax(&self) -> Option<&'static SyntaxReference> {
        let names = [self.path.file_name(), self.path.extension()];
        let names = names.into_iter().flatten().filter_map(OsStr::to_str);
        names
            .filter_map(|name| SYNTAXES.find_syntax_by_extension(name))
            .next()
            .or_else(|| SYNTAXES.find_syntax_by_first_line(self.first_line))
            .filter(|syntax| syntax.name != "Plain Text")
    }
}

/// Send the colours of `lines`, which have no line ending, a few at a time and in order.
///
/// Nothing is sent for a file whose syntax is not known.
pub fn highlight<'text>(
    source: Source<'_>,
    lines: impl IntoIterator<Item = impl AsRef<str> + 'text>,
    scheme: Scheme,
    cancel: &Cancel,
    mut emit: impl FnMut(Vec<Line>),
) {
    let Some(syntax) = source.syntax() else {
        return;
    };
    let mut painter = Painter::new(syntax, scheme);
    let mut batch = Vec::new();
    let mut started = Instant::now();
    for line in lines {
        if cancel.is_cancelled() {
            return;
        }
        let Ok(spans) = painter.paint(line.as_ref()) else {
            break;
        };
        batch.push(spans);
        if started.elapsed() >= BATCH_TIME {
            emit(mem::take(&mut batch));
            started = Instant::now();
        }
    }
    if !batch.is_empty() {
        emit(batch);
    }
}

/// Goes through a file line by line.
struct Painter {
    highlighter: Highlighter<'static>,
    parser: ParseState,
    state: HighlightState,
    /// The line with its ending, which the syntaxes ask for.
    buffer: String,
}

impl Painter {
    fn new(syntax: &SyntaxReference, scheme: Scheme) -> Self {
        let highlighter = Highlighter::new(scheme.theme());
        Self {
            parser: ParseState::new(syntax),
            state: HighlightState::new(&highlighter, ScopeStack::new()),
            highlighter,
            buffer: String::new(),
        }
    }

    fn paint(&mut self, line: &str) -> Result<Line, Error> {
        let end = line.floor_char_boundary(LONGEST_LINE);
        let line = line.get(..end).unwrap_or_default();
        self.buffer.clear();
        self.buffer.push_str(line);
        self.buffer.push('\n');
        let operations = self.parser.parse_line(&self.buffer, &SYNTAXES)?;
        let parts = HighlightIterator::new(
            &mut self.state,
            &operations,
            &self.buffer,
            &self.highlighter,
        );
        let parts = parts.map(|(style, part)| (style, part.trim_end_matches('\n')));
        let parts = parts.filter(|(_, part)| !part.is_empty());
        Ok(joined(parts.map(Span::new)))
    }
}

/// Neighbours that look the same become one.
fn joined(spans: impl Iterator<Item = Span>) -> Line {
    let mut joined = Vec::<Span>::new();
    for span in spans {
        match joined.last_mut() {
            Some(last)
                if Span {
                    length: last.length,
                    ..span
                } == *last =>
            {
                last.length = last.length.saturating_add(span.length);
            }
            _ => joined.push(span),
        }
    }
    joined.into_boxed_slice()
}

#[cfg(test)]
mod tests;
