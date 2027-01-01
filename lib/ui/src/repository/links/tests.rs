use super::{MessageLinks, parse_colour};
use crate::{env::WindowCommand, testing::Stage};
use egui::Color32;
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use pretty_assertions::assert_eq;

fn fixture(links: &[[&str; 2]]) -> Fixture {
    let fixture = Fixture::new();
    for [key, value] in links {
        fixture.git(["config", &format!("gitg.custom-link.{key}"), value]);
    }
    fixture
}

fn read(fixture: &Fixture) -> MessageLinks {
    MessageLinks::read(&Repository::open(fixture.path()).unwrap())
}

#[test]
fn a_link_has_its_own_colour_or_none() {
    let links = read(&fixture(&[
        ["issue.regexp", "#([0-9]+)"],
        ["issue.replacement", r"https://example.com/\1"],
        ["issue.color", "tomato"],
        ["ticket.regex", "T[0-9]+"],
        ["ticket.replacement", r"https://example.com/t/\0"],
    ]));
    let found = links.find("see #12 and T3");
    let targets: Vec<_> = found.iter().map(|link| link.target.as_str()).collect();
    assert_eq!(
        targets,
        ["https://example.com/12", "https://example.com/t/T3"],
    );
    let colours: Vec<_> = found.iter().map(|link| links.colour(link)).collect();
    assert_eq!(colours, [Some(Color32::from_rgb(255, 99, 71)), None]);
}

#[test]
fn a_colour_is_written_as_in_css() {
    assert_eq!(parse_colour("#102030"), Some(Color32::from_rgb(16, 32, 48)));
    assert_eq!(parse_colour("no colour"), None);
}

#[test]
fn an_invalid_pattern_is_reported_and_the_others_work() {
    let fixture = fixture(&[
        ["broken.regexp", "("],
        ["broken.replacement", "x"],
        ["half.regexp", "x"],
        ["issue.regexp", "#([0-9]+)"],
        ["issue.replacement", r"https://example.com/\1"],
    ]);
    fixture.commit_file("file", "1", "Fix #12 at last");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("The custom link “broken” is left out");
    stage.wait_for("#12");
    stage.click("#12");
    let expected = WindowCommand::OpenUri("https://example.com/12".to_owned());
    assert!(stage.commands.contains(&expected), "{:?}", stage.commands);
}
