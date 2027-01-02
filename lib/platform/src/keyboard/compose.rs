use kbvm::{
    Keysym,
    xkb::{
        Context,
        compose::{ComposeTable, FeedResult, State},
        diagnostic::{Diagnostic, DiagnosticHandler, DiagnosticKind},
    },
};
use std::{panic::catch_unwind, sync::OnceLock, thread};

#[cfg(test)]
mod tests;

/// The compose file of the locale, shared by every window.
static TABLE: OnceLock<Option<ComposeTable>> = OnceLock::new();

/// Read the compose file, which has thousands of lines, without delaying the
/// window. Dead keys compose nothing until then.
pub(crate) fn load_in_background() {
    // Without the thread, the keyboard works as if there were no compose file.
    let _ = thread::Builder::new()
        .name("compose".to_owned())
        .spawn(|| TABLE.get_or_init(|| catch_unwind(load).ok().flatten()));
}

fn load() -> Option<ComposeTable> {
    let mut builder = Context::builder();
    builder.enable_environment(true);
    let context = builder.build();
    context
        .compose_table_builder()
        .build(IgnoreProblems)
        .or_else(|| {
            let mut builder = context.compose_table_builder();
            builder.locale("en_US.UTF-8");
            builder.build(IgnoreProblems)
        })
}

/// A file with mistakes still has sequences or keys that work.
pub(crate) struct IgnoreProblems;

impl DiagnosticHandler for IgnoreProblems {
    fn filter(&self, _: DiagnosticKind, _: bool) -> bool {
        false
    }

    fn handle(&mut self, _: Diagnostic) {}
}

/// What became of a keysym.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Composed {
    /// It takes no part in a sequence.
    Unchanged,
    /// It started, continued or spoiled a sequence, and writes nothing.
    Swallowed,
    /// It ended a sequence that writes this text.
    Text(String),
}

/// The sequence of dead keys that is being typed.
#[derive(Default)]
pub(super) struct Composer {
    state: Option<State>,
}

impl Composer {
    pub(super) fn feed(&mut self, keysym: Keysym) -> Composed {
        match TABLE.get() {
            Some(Some(table)) => self.feed_from(table, keysym),
            _ => Composed::Unchanged,
        }
    }

    pub(super) fn reset(&mut self) {
        self.state = None;
    }

    fn feed_from(&mut self, table: &ComposeTable, keysym: Keysym) -> Composed {
        let state = self.state.get_or_insert_with(|| table.create_state());
        match table.feed(state, keysym) {
            None => Composed::Unchanged,
            Some(FeedResult::Pending | FeedResult::Aborted) => Composed::Swallowed,
            Some(FeedResult::Composed { string, keysym }) => {
                let text = string
                    .map(str::to_owned)
                    .or_else(|| keysym.and_then(Keysym::char).map(String::from));
                Composed::Text(text.unwrap_or_default())
            }
        }
    }
}
