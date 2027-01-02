use super::Page;
use crate::syntax::{Code, Syntax, preferred_scheme};
use egui::{Color32, FontId, Frame, Margin, TextFormat, text::LayoutJob};
use gitgrs_diff::Text;
use gitgrs_git::{RepoPath, TextEncoding};
use gitgrs_highlight::{Colour, Scheme, Span};
use std::sync::LazyLock;

const SAMPLE: &str = "/// Say hello to somebody.\n\
    fn greet(name: &str) -> String {\n    \
        let times = 3;\n    \
        format!(\"Hello, {name}! \").repeat(times)\n\
    }\n";

static TEXT: LazyLock<Option<Text>> =
    LazyLock::new(|| Text::try_from(SAMPLE.as_bytes().to_owned()).ok());
static PATH: LazyLock<RepoPath> = LazyLock::new(|| "greet.rs".into());

/// A few lines in the colours of the scheme that is in use.
#[derive(Default)]
pub(super) struct SchemeSample {
    syntax: Syntax,
}

fn colour(Colour([red, green, blue]): Colour) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

impl SchemeSample {
    pub(super) fn show(&mut self, page: &mut Page<'_, '_>) {
        let Some(scheme) = preferred_scheme(page.env) else {
            return page.note("There is no scheme of this name.");
        };
        if let Some(text) = &*TEXT {
            let code = Code {
                path: &PATH,
                text,
                encoding: TextEncoding::default(),
            };
            self.syntax.update(page.env, Some(scheme), code);
        }
        let size = page.env.preferences.interface.monospace_size.get();
        let mut job = LayoutJob::default();
        for (index, line) in SAMPLE.lines().enumerate() {
            append(&mut job, line, self.syntax.line(index), scheme, size);
        }
        let frame = Frame::new()
            .fill(colour(scheme.background()))
            .corner_radius(4)
            .inner_margin(Margin::same(10));
        frame.show(page.ui, |ui| ui.label(job));
    }
}

/// Add a line, of which `spans` say the colours.
fn append(job: &mut LayoutJob, line: &str, spans: &[Span], scheme: Scheme, size: u32) {
    let format = |ink: Colour| {
        let size = size as f32 * 4.0 / 3.0;
        TextFormat::simple(FontId::monospace(size), colour(ink))
    };
    let mut rest = line;
    for span in spans {
        let length = usize::try_from(span.length).unwrap_or(usize::MAX);
        if let Some((text, after)) = rest.split_at_checked(length) {
            job.append(text, 0.0, format(span.colour));
            rest = after;
        }
    }
    job.append(&format!("{rest}\n"), 0.0, format(scheme.foreground()));
}
