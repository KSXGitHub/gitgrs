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
use gitgrs_process::{are_programs_printing, wait_for_programs};
use gitgrs_settings::Files;
use gitgrs_ui::Start;
use mimalloc::MiMalloc;
use startup::Place;
use std::{
    env,
    error::Error,
    fmt::Display,
    io::{self, IsTerminal, Write},
    path::Path,
    process::ExitCode,
    sync::Arc,
};
use windows::{Desktop, Problem, Windows};

mod appimage;
mod arguments;
mod edge;
mod file_uri;
mod font;
mod restart;
mod startup;
mod window;
mod windows;
mod work_tree;

/// Colouring a large file on four threads takes more than twice as long with the allocator of
/// musl, on which the threads wait for each other.
#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> ExitCode {
    appimage::keep_to_itself();
    work_tree::take_out_of_environment();
    let arguments = match Arguments::try_parse() {
        Ok(arguments) => arguments,
        Err(answer) => {
            drop(answer.print());
            // The help and the version are answers of this kind too.
            return ExitCode::from(u8::from(answer.use_stderr()));
        }
    };
    let place = Place {
        directory: Path::new("."),
        git_dir: env::var_os("GIT_DIR").filter(|value| !value.is_empty()),
        has_terminal: io::stderr().is_terminal(),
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
    let mut problems: Vec<_> = startup.problem().into_iter().collect();
    if let Some(name) = arguments.unknown_activity() {
        let problem = Problem {
            title: format!("There is no activity called {name}"),
            text: "There are “history” and “commit”.".to_owned(),
        };
        complain(&problem.title);
        problems.push(problem);
    }
    match show(startup.windows, problems) {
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
fn show(starts: Vec<Start>, mut problems: Vec<Problem>) -> Result<usize, Box<dyn Error>> {
    let (files, broken) = Files::of_user()?;
    broken.iter().for_each(complain);
    if !broken.is_empty() {
        let reasons: Vec<_> = broken.iter().map(ToString::to_string).collect();
        problems.push(Problem {
            title: "Some settings could not be read".to_owned(),
            text: reasons.join("\n"),
        });
    }
    let files = Arc::new(files);
    let failures = Windows::<Desktop>::new(Arc::clone(&files), problems).run(starts);
    failures.iter().for_each(complain);
    let saved = files.save();
    if are_programs_printing() {
        complain("a program that was started here is still running, and this ends with it");
        wait_for_programs();
    }
    saved?;
    Ok(failures.len())
}
