//! Themes of the pointer, for tests that must not depend on those of the computer.

use command_extra::CommandExtra;
use std::{env, path::Path, process::Command};

/// Run a test that is ignored otherwise in a process of its own, which finds the themes in a
/// directory and nowhere else. The libraries read the variables for it from the process.
pub(super) fn run_with_themes(test: &str, themes: &Path) {
    let output = Command::new(env::current_exe().unwrap())
        .with_args(["--exact", test, "--ignored"])
        .with_env("XCURSOR_PATH", themes)
        .without_env("XCURSOR_THEME")
        .without_env("XCURSOR_SIZE")
        .output()
        .unwrap();
    let [text, errors] =
        [output.stdout, output.stderr].map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let is_passed = output.status.success() && text.contains("1 passed");
    assert!(is_passed, "{text}{errors}");
}

/// The file of a pointer with one picture of 48 by 36 pixels for each height, whose bytes are
/// all the same. The pixel at 9, 6 points.
pub(super) fn cursor_file(pictures: [(u32, u8); 2]) -> Vec<u8> {
    const KIND: u32 = 0xfffd_0002;
    let mut numbers = vec![16, 0x1_0000, 2];
    let mut body = Vec::new();
    for (height, byte) in pictures {
        let start = u32::try_from(40 + body.len()).unwrap();
        numbers.extend([KIND, height, start]);
        let header = [36, KIND, height, 1, 48, 36, 9, 6, 0];
        body.extend(header.into_iter().flat_map(u32::to_le_bytes));
        body.extend([byte; 48 * 36 * 4]);
    }
    let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
    b"Xcur".iter().copied().chain(numbers).chain(body).collect()
}
