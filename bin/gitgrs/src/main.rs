//! gitgrs, a graphical git repository viewer.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

use arguments::Arguments;
use clap::Parser;
use gitgrs_settings::Files;
use gitgrs_ui::Start;
use mimalloc::MiMalloc;
use startup::Place;
use std::{
    env,
    error::Error,
    fmt::Display,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    sync::Arc,
};
use windows::{Desktop, Windows};

mod arguments;
mod edge;
mod file_uri;
mod font;
mod startup;
mod window;
mod windows;

/// Colouring a large file on four threads takes more than twice as long with the allocator of
/// musl, on which the threads wait for each other.
#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let place = Place {
        directory: Path::new("."),
        git_dir: env::var_os("GIT_DIR").filter(|value| !value.is_empty()),
    };
    let startup = startup::prepare(&arguments, &place);
    for path in &startup.created {
        // Somebody who closed the output does not want to read it.
        drop(writeln!(
            io::stdout(),
            "Created an empty repository in {}",
            path.display(),
        ));
    }
    let failures = startup.failures.iter().map(complain).count();
    if startup.windows.is_empty() {
        return ExitCode::FAILURE;
    }
    match show(startup.windows) {
        Ok(more) if failures.saturating_add(more) == 0 => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(failure) => {
            complain(&failure);
            ExitCode::FAILURE
        }
    }
}

fn complain(failure: &(impl Display + ?Sized)) {
    drop(writeln!(io::stderr(), "gitgrs: {failure}"));
}

/// Show windows until the last one has closed, and count what went wrong.
fn show(starts: Vec<Start>) -> Result<usize, Box<dyn Error>> {
    let (files, broken) = Files::of_user()?;
    broken.iter().for_each(complain);
    let problems = broken.iter().map(ToString::to_string).collect();
    let files = Arc::new(files);
    let failures = Windows::<Desktop>::new(Arc::clone(&files), problems).run(starts);
    failures.iter().for_each(complain);
    files.save()?;
    Ok(failures.len())
}
