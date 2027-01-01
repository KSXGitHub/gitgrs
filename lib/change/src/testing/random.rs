//! Small histories that look random and are the same in every run.

use super::{Dice, new_fixture};
use gitgrs_fixture::Fixture;
use std::{
    fs::{self, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

pub(crate) const PATHS: [&str; 8] = ["a", "b", "c", "d/e", "d/f", "g/h", "g/h/i", "k"];

/// Files at two paths have no line in common, so that none looks like a renamed one.
/// The lines that vary are far apart, because git alone joins conflicts that are close.
fn random_text(dice: &mut Dice, path: &str) -> String {
    (0..11)
        .map(|line| {
            let varies = line % 5 == 0 && dice.roll(2) == 0;
            let variant = if varies { dice.roll(3) } else { 9 };
            format!("{path} {line} {variant}\n")
        })
        .collect()
}

/// Change some files of the working directory.
pub(crate) fn random_edits(fixture: &Fixture, dice: &mut Dice) {
    for _ in 0..=dice.roll(4) {
        let path = *dice.pick(&PATHS);
        let file = fixture.join(path);
        match dice.roll(8) {
            0 => {
                fs::remove_file(&file).ok();
            }
            1 => {
                let mode = Permissions::from_mode(if dice.roll(2) == 0 { 0o755 } else { 0o644 });
                if file.is_file() {
                    fs::set_permissions(&file, mode).unwrap();
                }
            }
            2 => {
                fs::remove_file(&file).ok();
                symlink(format!("{path} {}", dice.roll(2)), &file).ok();
            }
            3 => {
                fs::remove_dir_all(&file).ok();
                fs::create_dir_all(file.parent().unwrap()).ok();
                fs::write(&file, random_text(dice, path)).ok();
            }
            _ => {
                fs::create_dir_all(file.parent().unwrap()).ok();
                fs::write(&file, random_text(dice, path)).ok();
            }
        }
    }
}

/// A `main` and a branch `theirs` that come from the same commit.
pub(crate) fn random_branches(dice: &mut Dice) -> Fixture {
    let fixture = new_fixture();
    for name in ["a", "b", "d/e", "d/f", "k"] {
        fixture.write(name, random_text(dice, name));
    }
    fixture.commit("first");
    fixture.git(["branch", "theirs"]);
    random_edits(&fixture, dice);
    fixture.commit("random");
    fixture.git(["switch", "--quiet", "theirs"]);
    random_edits(&fixture, dice);
    fixture.commit("random");
    fixture.git(["switch", "--quiet", "main"]);
    fixture
}
