//! Drawing a licence text.

use super::notices::{Block, Span};
use crate::theme::{SMALL_TEXT_SIZE, TEXT_SIZE, Theme};
use egui::{
    FontId, Frame, Label, Margin, RichText, Ui,
    text::{LayoutJob, TextFormat},
};

/// A line of 80 columns fits in the dialog at this size. A longer one is wrapped.
pub(super) const CODE_SIZE: f32 = 10.5;
/// How far the paragraphs of a list are from the edge, and those of a list in it from them.
const INDENTATION: f32 = 22.0;

pub(super) fn show(ui: &mut Ui, theme: &Theme, block: &Block) {
    match block {
        Block::Heading { level, text } => show_heading(ui, theme, *level, text),
        Block::Paragraph(spans) => show_paragraph(ui, theme, spans),
        Block::Item {
            depth,
            marker,
            spans,
        } => {
            ui.horizontal_top(|ui| {
                let indentation = INDENTATION * f32::from(*depth);
                let (_, rect) = ui.allocate_space([indentation, 0.0].into());
                let font = FontId::proportional(SMALL_TEXT_SIZE);
                let position = rect.right_top() - egui::vec2(6.0, 0.0);
                let align = egui::Align2::RIGHT_TOP;
                ui.painter()
                    .text(position, align, marker, font, theme.ink.dim);
                show_paragraph(ui, theme, spans);
            });
        }
        Block::Preformatted(text) => show_preformatted(ui, theme, text),
    }
}

fn show_heading(ui: &mut Ui, theme: &Theme, level: u8, text: &str) {
    let size = match level {
        1 => TEXT_SIZE + 2.0,
        _ => TEXT_SIZE,
    };
    let text = RichText::new(text).size(size).color(theme.ink.text);
    ui.add(Label::new(text).selectable(true).wrap());
}

fn show_paragraph(ui: &mut Ui, theme: &Theme, spans: &[Span]) {
    let mut job = LayoutJob::default();
    for span in spans {
        let (text, font, background) = match span {
            Span::Text(text) => (text, FontId::proportional(SMALL_TEXT_SIZE), None),
            Span::Code(text) => {
                let background = Some(theme.surface.content);
                (text, FontId::monospace(SMALL_TEXT_SIZE), background)
            }
        };
        let format = TextFormat {
            background: background.unwrap_or_default(),
            ..TextFormat::simple(font, theme.ink.text)
        };
        job.append(text, 0.0, format);
    }
    ui.add(Label::new(job).selectable(true).wrap());
}

fn show_preformatted(ui: &mut Ui, theme: &Theme, text: &str) {
    let text = RichText::new(text)
        .font(FontId::monospace(CODE_SIZE))
        .color(theme.ink.text);
    Frame::new()
        .fill(theme.surface.content)
        .stroke((1.0, theme.surface.border))
        .corner_radius(4.0)
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(text).selectable(true).wrap());
        });
}
