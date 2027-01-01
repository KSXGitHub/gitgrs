use crate::testing::{
    Stage,
    pictures::{BLUE, RED, png, svg},
};
use egui::{Key, Modifiers, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.write("README.md", "# A title\n");
    fixture.write("src/main.rs", "fn main() {\n    run();\n}\n");
    fixture.write("src/part2/deep.rs", "const DEEP: bool = true;\n");
    fixture.write("src/part10/other.rs", "");
    fixture.write("picture.bin", "\0\0\0");
    fixture.commit("Begin");
    fixture.commit_file(
        "src/main.rs",
        "fn main() {\n    run_again();\n}\n",
        "Change",
    );
    fixture
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Begin");
    stage.key(Modifiers::ALT, Key::F);
    stage.wait_for("README.md");
    stage
}

#[test]
fn directories_open_and_come_first() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    assert!(!stage.shows("main.rs"));
    stage.click("src");
    stage.wait_for("main.rs");
    let names = [
        "src",
        "part2",
        "part10",
        "main.rs",
        "picture.bin",
        "README.md",
    ];
    let tops = names.map(|name| stage.find(name).top());
    assert!(tops.is_sorted(), "{tops:?}");
    stage.click("README.md");
    stage.click("src");
    assert!(!stage.shows("main.rs"));
}

#[test]
fn a_file_is_shown_as_it_is_in_the_selected_commit() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("src");
    stage.wait_for("main.rs");
    stage.click("main.rs");
    stage.wait_for("run_again();");
    stage.picture("files");
    stage.click("Begin");
    stage.wait_for("run();");
    assert!(stage.shows("main.rs"));
}

#[test]
fn what_cannot_be_shown_is_explained() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("picture.bin");
    stage.wait_for("Binary file, 3 bytes");
    stage.click("src");
    stage.wait_for("part10");
    stage.click("part10");
    stage.wait_for("other.rs");
    stage.click("other.rs");
    stage.wait_for("Empty file");
}

#[test]
fn a_file_can_be_opened_in_another_program() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.double_click("README.md");
    stage.wait_until("the file", |stage| stage.opened_file().is_some());
    let path = stage.opened_file().expect("a file was opened").to_owned();
    assert_eq!(
        std::fs::read_to_string(&path).expect("read it"),
        "# A title\n",
    );
    drop(stage);
    assert!(!path.exists());
}

#[test]
fn a_picture_is_shown_instead_of_its_bytes() {
    let fixture = Fixture::new();
    fixture.write("a.png", png(200, 100, RED));
    fixture.write("b.png", "\0broken");
    fixture.write("c.svg", svg(200, 100, BLUE));
    fixture.write("README.md", "");
    fixture.commit("Begin");
    let mut stage = opened(&fixture);
    stage.click("a.png");
    stage.wait_for("200 x 100");
    stage.picture("files-image");
    let above = |stage: &Stage| stage.find("200 x 100").center_top() - vec2(0.0, 50.0);
    assert_eq!(stage.colour_at(above(&stage)), RED);
    stage.click("b.png");
    stage.wait_for("The picture cannot be decoded");
    stage.click("c.svg");
    stage.wait_for("<svg");
    stage.click("Image");
    stage.wait_for("200 x 100");
    stage.picture("files-svg");
    assert_eq!(stage.colour_at(above(&stage)), BLUE);
    stage.click("Text");
    stage.wait_for("<svg");
}

#[test]
fn the_keyboard_opens_directories() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::ALT, Key::ArrowRight);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::ArrowRight);
    stage.wait_for("main.rs");
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::ArrowLeft);
    stage.key(Modifiers::NONE, Key::ArrowLeft);
    assert!(!stage.shows("main.rs"));
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("main.rs"));
}

#[test]
fn two_clicks_open_a_directory_once() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.double_click("src");
    stage.wait_for("main.rs");
    stage.frame();
    assert!(stage.shows("main.rs"));
}

#[test]
fn a_text_has_a_menu_that_copies_what_is_selected() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("README.md");
    stage.wait_for("# A title");
    let text = stage.find("# A title");
    stage.drag(text.left_center(), text.right_center());
    stage.secondary_click("# A title");
    stage.click("Copy");
    stage.wait_until("the copy", |stage| {
        stage.copied.as_deref() == Some("# A title")
    });
}

#[test]
fn the_menu_of_an_entry_copies_its_path_and_opens_files_alone() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("src");
    stage.wait_for("part2");
    stage.secondary_click("part2");
    assert!(!stage.shows("Open externally"));
    stage.click("Copy path");
    assert_eq!(stage.copied.as_deref(), Some("src/part2"));
    stage.secondary_click("main.rs");
    stage.click("Copy path");
    assert_eq!(stage.copied.as_deref(), Some("src/main.rs"));
    stage.secondary_click("main.rs");
    stage.click("Open externally");
    stage.wait_until("the file", |stage| stage.opened_file().is_some());
}

#[test]
fn a_file_that_an_earlier_commit_does_not_have_is_gone_there() {
    let fixture = fixture();
    fixture.commit_file("later.txt", "not yet\n", "Add a note");
    let mut stage = opened(&fixture);
    stage.click("later.txt");
    stage.wait_for("not yet");
    stage.click("Begin");
    stage.wait_until("the older tree", |stage| !stage.shows("later.txt"));
    stage.wait_until("nothing in place of the file", |stage| {
        !stage.shows("not yet")
    });
    stage.click("Add a note");
    stage.wait_for("not yet");
}

#[test]
fn the_files_of_a_commit_say_that_one_can_be_chosen() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let hint = "Choose a file to see what is in it";
    assert!(stage.shows(hint));
    stage.click("README");
    stage.wait_until("the file", |stage| !stage.shows(hint));
}
