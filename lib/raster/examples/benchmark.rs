//! Prints how long it takes to paint a window full of text.

use egui::{Color32, Context, FontId, RawInput, Rect, Stroke, pos2, vec2};
use gitgrs_raster::{Frame, PixelSize, Rasterizer};
use std::{
    io::{self, Write},
    num::NonZeroUsize,
    time::{Duration, Instant},
};

const SIZE: PixelSize = PixelSize {
    width: 1366,
    height: 960,
};
const ROUNDS: u32 = 50;
const ROW_HEIGHT: f32 = 16.0;

fn main() -> io::Result<()> {
    let most = std::thread::available_parallelism()?;
    for threads in [NonZeroUsize::MIN, most] {
        let mut window = Window::new(threads);
        window.show(0);
        report(threads, "full repaint", || window.repaint())?;
        report(threads, "unchanged frame", || window.show(0))?;
        report(threads, "one row changed", || window.select_next())?;
        let mut line = 0;
        report(threads, "scroll by a line", || {
            line = u32::wrapping_add(line, 1);
            window.show(line)
        })?;
    }
    Ok(())
}

/// Print the mean and the best time of a step that measures itself.
fn report(threads: NonZeroUsize, name: &str, mut step: impl FnMut() -> Duration) -> io::Result<()> {
    let times: Vec<_> = (0..ROUNDS).map(|_| step()).collect();
    let total: Duration = times.iter().sum();
    let mean = total.checked_div(ROUNDS).unwrap_or_default();
    let best = times.iter().min().copied().unwrap_or_default();
    writeln!(
        io::stdout().lock(),
        "{threads} thread(s), {name}: mean {mean:.2?}, best {best:.2?}",
    )
}

struct Window {
    context: Context,
    rasterizer: Rasterizer,
    selected: u32,
}

impl Window {
    fn new(threads: NonZeroUsize) -> Self {
        Self {
            context: Context::default(),
            rasterizer: Rasterizer::new(SIZE).with_threads(threads),
            selected: 7,
        }
    }

    fn select_next(&mut self) -> Duration {
        self.selected = (self.selected % 40).wrapping_add(1);
        self.show(0)
    }

    fn repaint(&mut self) -> Duration {
        let other_size = PixelSize::new(1, 1);
        self.rasterizer.resize(other_size);
        self.rasterizer.resize(SIZE);
        self.show(0)
    }

    /// Show the window scrolled to `first_line`, and time the painting alone.
    fn show(&mut self, first_line: u32) -> Duration {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                pos2(0.0, 0.0),
                vec2(f32::from(SIZE.width), f32::from(SIZE.height)),
            )),
            ..RawInput::default()
        };
        let selected = self.selected;
        let output = self
            .context
            .run_ui(input, |ui| draw(ui, first_line, selected));
        let primitives = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        let frame = Frame {
            textures: output.textures_delta,
            primitives: &primitives,
            pixels_per_point: output.pixels_per_point,
            background: Color32::from_gray(27),
        };
        let start = Instant::now();
        self.rasterizer.paint(frame);
        start.elapsed()
    }
}

fn draw(ui: &egui::Ui, first_line: u32, selected: u32) {
    let painter = ui.painter();
    let width = f32::from(SIZE.width);
    for (row, line) in (0..60_u16).zip(first_line..) {
        let top = f32::from(row) * ROW_HEIGHT;
        let area = Rect::from_min_size(pos2(0.0, top), vec2(width, ROW_HEIGHT));
        if u32::from(row) == selected {
            painter.rect_filled(area, 4.0, Color32::from_rgb(40, 80, 140));
        } else if row % 2 == 0 {
            painter.rect_filled(area, 0.0, Color32::from_gray(32));
        }
        let centre = pos2(12.0, top + 8.0);
        let stroke = Stroke::new(2.0, Color32::LIGHT_BLUE);
        painter.line_segment([centre, pos2(26.0, top + 24.0)], stroke);
        painter.circle(centre, 4.0, Color32::GOLD, stroke);
        painter.text(
            pos2(40.0, top + 1.0),
            egui::Align2::LEFT_TOP,
            format!("{line:>6} {}", source_line(line)),
            FontId::monospace(12.0),
            Color32::from_gray(210),
        );
    }
}

fn source_line(line: u32) -> String {
    let words = [
        "fn", "let", "match", "tile", "=", "(self)", "->", "{}", "frame", "0x1F", "&mut", "for",
    ];
    let first = line.wrapping_mul(7) % 12;
    let words: Vec<_> = words
        .into_iter()
        .cycle()
        .skip(first as usize)
        .step_by(5)
        .take(38)
        .collect();
    words.join(" ")
}
