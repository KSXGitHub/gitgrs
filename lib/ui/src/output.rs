//! Shows what a program has printed.

use crate::{
    dialog::{Dialog, Step},
    env::{Effect, Env},
    mail,
    scroll::Scroll,
    text::{
        Area, AreaStyle, Grid, LinkTarget, PlainRows, RowIndex, RowStyle, TextArea, TextRows,
        copy_menu, plain_area,
    },
    theme::Theme,
    widget::inside,
};
use ansi::{Ink, Look, Run, Styled};
use egui::{
    Align, Color32, Event, Id, Key, Label, Layout, Modifiers, Rect, Sense, StrokeKind, Ui, vec2,
};
use gitgrs_diff::Text;
use gitgrs_git::TextEncoding;
use gitgrs_highlight::{Colour, Span};
use gitgrs_settings::TabWidth;
use gitgrs_text::{Link, find_links};
use std::{
    collections::{BTreeSet, HashSet},
    iter::Peekable,
    ops::Range,
    slice::Iter,
    sync::Arc,
};

mod ansi;

const HEIGHT: f32 = 340.0;
const WIDTH: f32 = 720.0;
/// In typographic points.
const FONT_SIZE: f32 = 11.0;
/// That of a terminal.
const TAB: TabWidth = TabWidth::new(8);

/// A text that a program has printed, with its colours and its links.
pub(crate) struct OutputDialog {
    title: String,
    label: String,
    output: Styled,
    rows: Arc<PlainRows>,
    area: TextArea,
    scroll: Scroll,
    has_colours: bool,
    /// The links that were opened.
    visited: HashSet<String>,
}

impl OutputDialog {
    pub(crate) fn new(title: String, label: String, output: &str) -> Self {
        let output = Styled::parse(output);
        // What a program may print is limited to far less than a text can hold.
        let text = Text::try_from(output.text.clone().into_bytes()).unwrap_or_default();
        let (rows, area) = plain_area(text, TextEncoding::default());
        Self {
            title,
            label,
            output,
            rows,
            area,
            scroll: Scroll::default(),
            has_colours: true,
            visited: HashSet::new(),
        }
    }

    /// Whether there is anything to read.
    pub(crate) fn is_blank(&self) -> bool {
        self.output.text.trim().is_empty()
    }

    fn show_text(&mut self, ui: &mut Ui, env: &mut Env<'_>) {
        let size = vec2(ui.available_width(), HEIGHT);
        let (frame, _) = ui.allocate_exact_size(size, Sense::hover());
        let stroke = (1.0, env.theme.surface.border);
        let fill = env.theme.surface.content;
        ui.painter()
            .rect(frame, 4.0, fill, stroke, StrokeKind::Inside);
        self.show_rows(ui, frame.shrink(4.0), env);
    }

    fn show_rows(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        let grid = Grid::new(ui.painter(), FONT_SIZE * 4.0 / 3.0, TAB);
        let height = self.area.height(&grid);
        let view = self.scroll.view(ui, rect, height);
        let ui = &inside(ui, rect);
        let id = Id::unique("program output");
        let area = Area {
            id,
            view: &view,
            top: 0,
            left: rect.left(),
            right: rect.right(),
            grid: &grid,
            wraps: false,
            selects_text: true,
        };
        let style = OutputStyle {
            output: &self.output,
            rows: &self.rows,
            visited: &self.visited,
            has_colours: self.has_colours,
            theme: env.theme,
        };
        let shown = self.area.show(ui, env, &area, &style);
        self.scroll.follow(ui, &shown.response, &view);
        self.scroll.bar(ui, id, &view, height, env.theme);
        if let Some(LinkTarget::Uri(link)) = shown.link.filter(|_| shown.response.clicked()) {
            self.visited.insert(link.clone());
            mail::follow(link, env);
        }
        copy_menu(&shown.response, || self.area.selected_text(), env);
        let is_copy = |event: &Event| matches!(event, Event::Copy);
        if ui.input(|input| input.events.iter().any(is_copy))
            && let Some(text) = self.area.selected_text()
        {
            env.emit(Effect::CopyText(text));
        }
    }
}

impl Dialog for OutputDialog {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(WIDTH.min(ui.ctx().content_rect().width() - 120.0));
        if !self.label.is_empty() {
            ui.add(Label::new(&self.label).wrap());
        }
        // Before the text, which would take it for the shortcut without Shift.
        let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let mut copies = ui.input_mut(|input| input.consume_key(command_shift, Key::C));
        self.show_text(ui, env);
        let mut is_closed = false;
        ui.horizontal(|ui| {
            if self.output.has_looks() {
                ui.checkbox(&mut self.has_colours, "Show the colours");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                is_closed = ui.button("Close").clicked();
                let copy = ui.button("Copy").on_hover_text("Copy (Ctrl+Shift+C)");
                copies |= copy.clicked();
            });
        });
        if copies {
            env.emit(Effect::CopyText(self.output.text.clone()));
        }
        if is_closed { Step::Close } else { Step::Stay }
    }
}

/// How the output looks.
struct OutputStyle<'frame> {
    output: &'frame Styled,
    rows: &'frame PlainRows,
    visited: &'frame HashSet<String>,
    has_colours: bool,
    theme: &'frame Theme,
}

/// How many bytes of a row are searched for links, which happens in every frame.
const SEARCHED: usize = 4096;

/// The eight colours of a terminal that can be read on the background of a theme, and the
/// eight brighter ones.
const ON_DARK: [Color32; 16] = [
    Color32::from_gray(140),
    Color32::from_rgb(240, 100, 90),
    Color32::from_rgb(110, 200, 100),
    Color32::from_rgb(220, 190, 80),
    Color32::from_rgb(100, 160, 240),
    Color32::from_rgb(210, 130, 220),
    Color32::from_rgb(80, 200, 210),
    Color32::from_gray(210),
    Color32::from_gray(165),
    Color32::from_rgb(255, 140, 130),
    Color32::from_rgb(150, 235, 140),
    Color32::from_rgb(250, 225, 120),
    Color32::from_rgb(150, 195, 255),
    Color32::from_rgb(235, 170, 245),
    Color32::from_rgb(130, 235, 240),
    Color32::WHITE,
];
const ON_LIGHT: [Color32; 16] = [
    Color32::BLACK,
    Color32::from_rgb(180, 30, 30),
    Color32::from_rgb(30, 110, 40),
    Color32::from_rgb(130, 90, 0),
    Color32::from_rgb(30, 80, 180),
    Color32::from_rgb(140, 40, 150),
    Color32::from_rgb(0, 105, 120),
    Color32::from_gray(95),
    Color32::from_gray(80),
    Color32::from_rgb(200, 40, 40),
    Color32::from_rgb(40, 125, 50),
    Color32::from_rgb(145, 100, 0),
    Color32::from_rgb(40, 95, 205),
    Color32::from_rgb(160, 50, 170),
    Color32::from_rgb(0, 115, 130),
    Color32::from_gray(60),
];
/// How much a colour that a program chose has to differ from the background.
const CONTRAST: u32 = 90;

/// How bright a colour is to the eye, up to 255.
fn brightness(colour: Color32) -> u32 {
    let [red, green, blue, _] = colour.to_array().map(u32::from);
    let sum = red
        .saturating_mul(3)
        .saturating_add(green.saturating_mul(6))
        .saturating_add(blue);
    sum / 10
}

fn colour_of(look: Look, theme: &Theme) -> Color32 {
    let named = if theme.is_dark { ON_DARK } else { ON_LIGHT };
    let strongest = if theme.is_dark {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    match look.ink {
        Ink::Plain if look.is_bold => strongest,
        Ink::Plain => theme.ink.text,
        Ink::Named(number) => {
            let brighter = if look.is_bold && number < 8 { 8 } else { 0 };
            let number = usize::from(number.saturating_add(brighter));
            named.get(number).copied().unwrap_or(theme.ink.text)
        }
        Ink::Exact([red, green, blue]) => {
            let colour = Color32::from_rgb(red, green, blue);
            let background = brightness(theme.surface.content);
            let is_readable = brightness(colour).abs_diff(background) >= CONTRAST;
            if is_readable { colour } else { theme.ink.text }
        }
    }
}

impl OutputStyle<'_> {
    fn links(&self, row: RowIndex) -> Vec<Link> {
        let text = self.rows.text(row);
        let end = text.floor_char_boundary(SEARCHED);
        find_links(text.get(..end).unwrap_or_default(), &[])
    }

    fn runs(&self, row: RowIndex) -> &[Run] {
        if self.has_colours {
            self.output.runs(row.0)
        } else {
            &[]
        }
    }

    fn link_colour(&self, link: &Link) -> Color32 {
        if self.visited.contains(&link.target) {
            let named = if self.theme.is_dark {
                ON_DARK
            } else {
                ON_LIGHT
            };
            let [_, _, _, _, _, magenta, ..] = named;
            magenta
        } else {
            self.theme.ink.link
        }
    }
}

/// Some bytes of a row, and what colour they have.
#[derive(Clone, Debug)]
struct Paint {
    range: Range<usize>,
    colour: Color32,
}

/// The part that covers a byte. Those that end before it are gone afterwards.
fn take_covering<'row>(
    parts: &mut Peekable<Iter<'row, Paint>>,
    byte: usize,
) -> Option<&'row Paint> {
    while parts.next_if(|part| part.range.end <= byte).is_some() {}
    let next = parts.peek().copied();
    next.filter(|part| part.range.contains(&byte))
}

/// The colours of a row from its start on. `links` are on top of `runs`, and both are in
/// order.
fn spans(runs: &[Paint], links: &[Paint], plain: Color32) -> Vec<Span> {
    let parts = runs.iter().chain(links);
    let edges = parts.flat_map(|part| [part.range.start, part.range.end]);
    let edges: BTreeSet<usize> = edges.chain([0]).collect();
    let after = edges.iter().skip(1);
    // A row may have a hundred thousand runs, so that each is only looked at once.
    let (mut runs, mut links) = (runs.iter().peekable(), links.iter().peekable());
    let parts = edges.iter().zip(after).map(|(&start, end)| {
        let run = take_covering(&mut runs, start);
        let paint = take_covering(&mut links, start).or(run);
        let colour = paint.map(|paint| paint.colour).unwrap_or(plain);
        let [red, green, blue, _] = colour.to_array();
        Span {
            length: u32::try_from(end.saturating_sub(start)).unwrap_or(u32::MAX),
            colour: Colour([red, green, blue]),
            is_bold: false,
            is_italic: false,
        }
    });
    parts.collect()
}

impl AreaStyle for OutputStyle<'_> {
    fn row(&self, row: RowIndex) -> RowStyle<'_> {
        let mut underlined = Vec::new();
        let mut runs = Vec::new();
        let mut end = 0_usize;
        for run in self.runs(row) {
            let range = end..end.saturating_add(run.length);
            end = range.end;
            if run.look.is_underlined {
                underlined.push(range.clone());
            }
            let colour = colour_of(run.look, self.theme);
            runs.push(Paint { range, colour });
        }
        let links = self.links(row);
        let links = links.iter().map(|link| Paint {
            range: link.range.clone(),
            colour: self.link_colour(link),
        });
        let links: Vec<_> = links.collect();
        underlined.extend(links.iter().map(|link| link.range.clone()));
        let plain = self.theme.ink.text;
        RowStyle {
            spans: spans(&runs, &links, plain).into(),
            underlined,
            ..RowStyle::plain(plain)
        }
    }

    fn link_at(&self, row: RowIndex, byte: usize) -> Option<LinkTarget> {
        let mut links = self.links(row).into_iter();
        let link = links.find(|link| link.range.contains(&byte))?;
        Some(LinkTarget::Uri(link.target))
    }
}

#[cfg(test)]
mod tests;
