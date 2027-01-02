use super::{opened, wait_for_status};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::os::unix::fs::symlink;

/// The next commit would otherwise publish a file from outside of the repository.
#[test]
fn a_line_of_an_announced_link_is_what_it_points_at() {
    let outside = Fixture::empty_directory();
    outside.write("secret", "PRIVATE\n");
    let target = outside.join("secret");
    let fixture = Fixture::new();
    symlink(&target, fixture.join("link")).expect("make a link");
    fixture.git(["add", "--intent-to-add", "link"]);
    let mut stage = opened(&fixture);
    let target = target.to_str().expect("a path that is a text");
    stage.click("link");
    stage.wait_for(target);
    stage.click(target);
    stage.click("Stage selection");
    wait_for_status(&mut stage, &fixture, &["A  link"]);
    assert_eq!(fixture.git(["show", ":link"]), target);
    let entry = fixture.git(["ls-files", "--format=%(objectmode)"]);
    assert_eq!(entry, "120000");
}
