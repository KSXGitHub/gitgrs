use crate::env::Env;
use gitgrs_diff::{Line, Text};
use gitgrs_git::{RepoPath, TextEncoding};
use gitgrs_highlight::{Line as Spans, Scheme, Source, Span, highlight};
use gitgrs_worker::{Cancel, Outbox, Stream};
use std::convert::Infallible;

/// The colours of some lines that follow each other.
type Chunk = Vec<Spans>;

/// The colours of the syntax of a text, as far as they are known.
#[derive(Default)]
pub(crate) struct Syntax {
    scheme: Option<Scheme>,
    lines: Vec<Spans>,
    job: Option<Stream<Chunk, Infallible>>,
}

/// The colours that the preferences ask for, if any.
pub(crate) fn preferred_scheme(env: &Env<'_>) -> Option<Scheme> {
    let interface = &env.preferences.interface;
    let name = if env.theme.is_dark {
        &interface.dark_scheme
    } else {
        &interface.light_scheme
    };
    Scheme::named(name).filter(|_| interface.highlight_syntax)
}

/// A file whose syntax can be coloured.
#[derive(Clone, Copy)]
pub(crate) struct Code<'file> {
    pub(crate) path: &'file RepoPath,
    pub(crate) text: &'file Text,
    pub(crate) encoding: TextEncoding,
}

fn colour(code: Code<'_>, scheme: Scheme, cancel: &Cancel, outbox: &Outbox<Chunk>) {
    let line = |line: Line| code.encoding.decode(code.text.line(line).0);
    let source = Source {
        path: code.path.as_path(),
        first_line: &line(Line(0)),
    };
    let lines = code.text.all_lines().iter().map(line);
    highlight(source, lines, scheme, cancel, |lines| outbox.send(lines));
}

impl Syntax {
    /// Have the text coloured, and take over what has been so far.
    pub(crate) fn update(&mut self, env: &Env<'_>, scheme: Option<Scheme>, code: Code<'_>) {
        if self.scheme != scheme {
            self.scheme = scheme;
            self.lines = Vec::new();
            self.job = scheme.map(|scheme| {
                let (path, text) = (code.path.clone(), code.text.clone());
                let encoding = code.encoding;
                let job = move |cancel: &Cancel, outbox: &Outbox<Chunk>| {
                    let code = Code {
                        path: &path,
                        text: &text,
                        encoding,
                    };
                    colour(code, scheme, cancel, outbox);
                    Ok(())
                };
                env.background.stream(job)
            });
        }
        if let Some(job) = &mut self.job {
            self.lines.extend(job.drain().flatten());
            if job.poll_end().is_some() {
                self.job = None;
            }
        }
    }

    pub(crate) fn line(&self, line: usize) -> &[Span] {
        self.lines
            .get(line)
            .map(|spans| &**spans)
            .unwrap_or_default()
    }
}
