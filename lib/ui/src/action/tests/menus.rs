use super::{choose_in_sidebar, fixture, in_sidebar, opened};
use crate::testing::Stage;
use egui::{Event, Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

const TAGS: usize = 1_000;

/// A fixture with many tags on the first commit, whose names count up.
fn with_tags() -> Fixture {
    let fixture = fixture();
    let commit = fixture.git(["rev-parse", "main~"]);
    let lines = (0..TAGS).map(|number| format!("{commit} refs/tags/v{number:03}\n"));
    let header = "# pack-refs with: peeled fully-peeled sorted \n";
    fixture.write(
        ".git/packed-refs",
        format!("{header}{}", lines.collect::<String>()),
    );
    fixture
}

fn open_tags(stage: &mut Stage) {
    stage.secondary_click_at(in_sidebar(stage, "feature"));
    stage.wait_for("Merge into “feature”");
    stage.click("Merge into “feature”");
    stage.frame();
    stage.click_last("Tags");
    stage.frame();
}

/// Press a key, and wait for the menu to scroll.
fn press(stage: &mut Stage, key: Key) {
    stage.key(Modifiers::NONE, key);
    for _ in 0..25 {
        stage.frame();
    }
}

#[test]
fn a_menu_lays_out_only_the_refs_on_screen() {
    let fixture = with_tags();
    let mut stage = opened(&fixture);
    open_tags(&mut stage);
    assert!(stage.shows("v009"));
    assert_few_widgets(&stage);
}

/// Each line that is laid out is a widget.
fn assert_few_widgets(stage: &Stage) {
    let count = stage.context.viewport(|viewport| {
        let widgets = &viewport.prev_pass.widgets;
        let layers = widgets.layer_ids();
        layers
            .map(|layer| widgets.get_layer(layer).count())
            .sum::<usize>()
    });
    assert!(count < TAGS, "{count} widgets");
}

#[test]
fn the_push_dialog_lays_out_only_the_refs_on_screen() {
    let fixture = with_tags();
    fixture.git(["remote", "add", "origin", "/nowhere"]);
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, "feature", "Push “feature”…");
    stage.wait_for("Remote reference");
    stage.click("Tag");
    stage.frame();
    stage.click("Choose");
    stage.wait_for("v009");
    assert_few_widgets(&stage);
}

#[test]
fn a_menu_scrolls_to_its_last_ref() {
    let fixture = with_tags();
    let mut stage = opened(&fixture);
    open_tags(&mut stage);
    let inside = stage.find_all("v009").pop().expect("a tag").center();
    stage.send(Event::PointerMoved(inside));
    stage.scroll_at(inside, -1e6);
    stage.wait_for("v999");
    stage.click_last("v999");
    stage.wait_for("“feature” already has all of “v999”.");
}

#[test]
fn the_arrow_keys_go_through_a_long_menu() {
    let fixture = with_tags();
    let mut stage = opened(&fixture);
    open_tags(&mut stage);
    assert!(!stage.shows("v020"));
    for _ in 0..=20 {
        press(&mut stage, Key::ArrowDown);
    }
    assert!(stage.shows("v020"));
    for _ in 0..20 {
        press(&mut stage, Key::ArrowUp);
    }
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("“feature” already has all of “v001”.");
}

/// A fixture with many branches of a remote on the first commit, and the window with the list of
/// them for the upstream of `feature`.
fn with_open_field() -> (Fixture, Stage) {
    let fixture = fixture();
    let commit = fixture.git(["rev-parse", "main~"]);
    let lines = (0..TAGS).map(|number| format!("{commit} refs/remotes/origin/topic{number:03}\n"));
    let header = "# pack-refs with: peeled fully-peeled sorted \n";
    fixture.write(
        ".git/packed-refs",
        format!("{header}{}", lines.collect::<String>()),
    );
    let refspec = "+refs/heads/*:refs/remotes/origin/*";
    fixture.git(["config", "remote.origin.fetch", refspec]);
    fixture.git(["config", "remote.origin.url", "/nowhere"]);
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, "feature", "Set upstream branch…");
    stage.wait_for("Remote branch");
    // The dialog has its place now.
    stage.frame();
    let label = stage.find("Remote branch").left_bottom();
    stage.click_at(label + egui::vec2(60.0, 20.0));
    stage.wait_for("origin/topic005");
    (fixture, stage)
}

#[test]
fn a_field_lays_out_only_the_refs_on_screen() {
    let (_fixture, stage) = with_open_field();
    stage.picture("upstream-field");
    assert_few_widgets(&stage);
}

#[test]
fn a_field_scrolls_to_its_last_ref() {
    let (fixture, mut stage) = with_open_field();
    let inside = stage.find("origin/topic005").center();
    stage.send(Event::PointerMoved(inside));
    stage.scroll_at(inside, -1e6);
    stage.wait_for("origin/topic999");
    stage.click("origin/topic999");
    stage.frame();
    assert!(!stage.shows("origin/topic998"));
    stage.click("Set upstream");
    stage.wait_until("the upstream", |_| {
        let upstream = ["for-each-ref", "--format=%(upstream)", "refs/heads/feature"];
        fixture.git(upstream) == "refs/remotes/origin/topic999"
    });
}

/// The menu is so long that it scrolls, and no name in it is longer than “Tags”.
#[test]
fn the_name_of_a_submenu_is_not_broken() {
    let fixture = fixture();
    fixture.git(["tag", "new", "main"]);
    for number in 1..20 {
        let refspec = format!("+refs/heads/*:refs/remotes/r{number}/*");
        fixture.git(["config", &format!("remote.r{number}.fetch"), &refspec]);
        fixture.git([
            "update-ref",
            &format!("refs/remotes/r{number}/topic"),
            "main",
        ]);
    }
    let mut stage = opened(&fixture);
    stage.secondary_click_at(in_sidebar(&stage, "feature"));
    stage.wait_for("Merge into “feature”");
    stage.click("Merge into “feature”");
    stage.frame();
    stage.scroll_at(stage.find("r12").center(), -1e6);
    stage.wait_until("the end of the menu", |stage| {
        stage.find_all("Tags").len() == 2
    });
    stage.wait_for_rest();
    stage.picture("menu-of-short-names");
    let titles = stage.find_all("Tags");
    let [in_sidebar, in_menu] = *titles else {
        panic!("{titles:?}");
    };
    assert_eq!(in_menu.height(), in_sidebar.height());
}

/// Another program makes the first tag while the menu is open.
#[test]
fn an_open_menu_of_refs_follows_the_repository() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click_at(in_sidebar(&stage, "feature"));
    stage.wait_for("Merge into “feature”");
    stage.click("Merge into “feature”");
    stage.frame();
    // The sidebar has a section with this title.
    assert_eq!(stage.find_all("Tags").len(), 1);
    fixture.git(["tag", "new", "main"]);
    stage.wait_until("the tag", |stage| stage.find_all("Tags").len() == 2);
    stage.click_last("Tags");
    stage.frame();
    stage.click_last("new");
    stage.wait_until("the merge", |_| {
        fixture
            .git(["log", "-1", "--format=%s", "feature"])
            .starts_with("Merge tag 'new'")
    });
}
