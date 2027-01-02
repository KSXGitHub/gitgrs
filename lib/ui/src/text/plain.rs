use super::{AreaStyle, Grid, LinkTarget, RowIndex, RowStyle, TextRows};
use crate::{bidi::Base, repository::links::MessageLinks, syntax::Syntax, theme::Theme};
use egui::{Align2, Color32, Painter, Rect, Stroke, pos2};
use gitgrs_diff::{Line, Text};
use gitgrs_git::TextEncoding;
use gitgrs_highlight::{Colour, Span};
use gitgrs_text::Link;
use std::{borrow::Cow, ops::Range, sync::Arc};

/// How many bytes of a row are searched for links, which happens in every frame.
const SEARCHED: usize = 4096;

pub(crate) struct PlainRows {
    pub(crate) text: Text,
    encoding: TextEncoding,
}

impl PlainRows {
    fn bytes(&self, row: RowIndex) -> &[u8] {
        let line = u32::try_from(row.0).map(Line).unwrap_or_default();
        self.text.line(line).0
    }
}

impl TextRows for PlainRows {
    fn count(&self) -> usize {
        Line(self.text.line_count()).index()
    }

    fn text(&self, row: RowIndex) -> Cow<'_, str> {
        self.encoding.decode(self.bytes(row))
    }
}

/// A person whose name is in a text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NamedPerson {
    pub(crate) row: RowIndex,
    /// The bytes of the row that are the name.
    pub(crate) range: Range<usize>,
    pub(crate) name: String,
    pub(crate) email: String,
}

/// A text with links in it.
pub(crate) struct ProseStyle<'frame> {
    pub(crate) rows: &'frame PlainRows,
    /// The people whose names are links.
    pub(crate) people: &'frame [NamedPerson],
    pub(crate) links: &'frame MessageLinks,
    pub(crate) theme: &'frame Theme,
}

impl ProseStyle<'_> {
    fn people_in(&self, row: RowIndex) -> impl Iterator<Item = &NamedPerson> {
        self.people.iter().filter(move |person| person.row == row)
    }

    fn links_in(&self, row: RowIndex) -> Vec<Link> {
        let text = self.rows.text(row);
        let searched = text.get(..text.floor_char_boundary(SEARCHED));
        self.links.find(searched.unwrap_or_default())
    }

    /// What of a row has another colour than the rest, and which one.
    fn links_and_names(&self, row: RowIndex) -> Vec<(Range<usize>, Color32)> {
        let links = self.links_in(row);
        let links = links.iter().map(|link| {
            let colour = self.links.colour(link).unwrap_or(self.theme.ink.link);
            (link.range.clone(), colour)
        });
        let people = self.people_in(row);
        let names = people.map(|person| (person.range.clone(), self.theme.ink.link));
        // A name comes first if a link that the user has configured is in it.
        let mut parts: Vec<_> = names.chain(links).collect();
        parts.sort_by_key(|(range, _)| range.start);
        parts
    }
}

impl AreaStyle for ProseStyle<'_> {
    fn base(&self) -> Base {
        Base::FirstLetter
    }

    fn row(&self, row: RowIndex) -> RowStyle<'_> {
        let span = |length: usize, colour: Color32| {
            let [red, green, blue, _] = colour.to_array();
            Span {
                length: u32::try_from(length).unwrap_or(u32::MAX),
                colour: Colour([red, green, blue]),
                is_bold: false,
                is_italic: false,
            }
        };
        let ink = &self.theme.ink;
        let mut end = 0;
        let mut spans = Vec::new();
        for (range, colour) in self.links_and_names(row) {
            let Some(between) = range.start.checked_sub(end) else {
                continue;
            };
            spans.push(span(between, ink.text));
            spans.push(span(range.len(), colour));
            end = range.end;
        }
        RowStyle {
            spans: spans.into(),
            ..RowStyle::plain(ink.text)
        }
    }

    fn link_at(&self, row: RowIndex, byte: usize) -> Option<LinkTarget> {
        let mut people = self.people_in(row);
        if let Some(person) = people.find(|person| person.range.contains(&byte)) {
            return Some(LinkTarget::Person {
                name: person.name.clone(),
                email: person.email.clone(),
            });
        }
        let mut links = self.links_in(row).into_iter();
        let link = links.find(|link| link.range.contains(&byte))?;
        Some(LinkTarget::Uri(link.target))
    }
}

/// The content of a file, with a number beside each line.
pub(crate) struct CodeStyle<'frame> {
    pub(crate) syntax: &'frame Syntax,
    pub(crate) line_count: usize,
    pub(crate) theme: &'frame Theme,
}

impl AreaStyle for CodeStyle<'_> {
    fn row(&self, row: RowIndex) -> RowStyle<'_> {
        RowStyle {
            spans: self.syntax.line(row.0).into(),
            ..RowStyle::plain(self.theme.ink.text)
        }
    }

    fn gutter(&self, grid: &Grid) -> f32 {
        let digits = self.line_count.to_string().len().max(3);
        grid.width(digits.saturating_add(2))
    }

    fn paint_gutter(&self, painter: &Painter, rect: Rect, row: RowIndex, grid: &Grid) {
        let colours = &self.theme.diff;
        painter.rect_filled(rect, 0.0, colours.gutter);
        let position = pos2(rect.right() - grid.cell.x, rect.center().y);
        let number = row.number();
        let font = grid.font.clone();
        painter.text(
            position,
            Align2::RIGHT_CENTER,
            number,
            font,
            colours.gutter_text,
        );
        let stroke = Stroke::new(1.0, self.theme.surface.border);
        painter.vline(rect.right() - 0.5, rect.y_range(), stroke);
    }
}

pub(crate) fn plain_area(text: Text, encoding: TextEncoding) -> (Arc<PlainRows>, super::TextArea) {
    let rows = Arc::new(PlainRows { text, encoding });
    let area = super::TextArea::new(Arc::clone(&rows) as Arc<_>);
    (rows, area)
}
