use crate::testing::{
    Stage,
    pictures::{BLUE, RED, png, striped_png, svg},
};
use egui::{Key, Modifiers, Pos2, Vec2, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::fs;

/// Where both pictures are the same.
const BLACK: [u8; 3] = [0, 0, 0];

/// A picture that the last commit made wider and blue.
fn changed() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(200, 100, RED), "Draw");
    fixture.commit_file("a.png", png(300, 80, BLUE), "Draw again");
    fixture
}

fn opened(fixture: &Fixture, text: &str) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for(text);
    stage
}

/// Choose how the two pictures are compared.
fn choose(stage: &mut Stage, mode: &str) {
    stage.click(mode);
    stage.frame();
}

/// The middle of a picture whose caption is known.
fn above(stage: &Stage, caption: &str) -> Pos2 {
    stage.find(caption).center_top() - vec2(0.0, 50.0)
}

/// A place in the pictures when they are on top of each other, from their top left corner. The
/// wider of them has 300 pixels.
fn inside(stage: &Stage, has_slider: bool, across: f32, down: f32) -> Pos2 {
    let slider = if has_slider { 32.0 } else { 0.0 };
    let top = stage.find("Difference").center().y + 24.0 + slider;
    let middle = (stage.find("Slider").center().x + stage.find("Overlay").center().x) / 2.0;
    Pos2::new(middle - 150.0 + across, top + down)
}

#[test]
fn both_versions_are_beside_each_other() {
    let fixture = changed();
    let mut stage = opened(&fixture, "before (200 x 100)");
    stage.picture("image-side-by-side");
    assert_eq!(stage.colour_at(above(&stage, "before (200 x 100)")), RED);
    assert_eq!(stage.colour_at(above(&stage, "after (300 x 80)")), BLUE);
    let height = stage.find("after (300 x 80)").top() - stage.find("Slider").bottom();
    assert!((100.0..150.0).contains(&height), "{height}");
    stage.screen.window.prefers_dark = Some(false);
    stage.frame();
    stage.frame();
    stage.picture("image-light");
}

#[test]
fn the_slider_divides_the_old_from_the_new() {
    let fixture = changed();
    let mut stage = opened(&fixture, "before (200 x 100)");
    choose(&mut stage, "Slider");
    stage.picture("image-slider");
    let colour = |stage: &Stage, across, down| stage.colour_at(inside(stage, true, across, down));
    assert_eq!(colour(&stage, 20.0, 50.0), RED);
    assert_eq!(colour(&stage, 145.0, 50.0), RED);
    assert_eq!(colour(&stage, 155.0, 50.0), BLUE);
    // The old picture is higher, and the new one wider.
    assert_eq!(colour(&stage, 20.0, 95.0), RED);
    assert!(![RED, BLUE].contains(&colour(&stage, 250.0, 95.0)));
    let start = inside(&stage, true, 150.0, -16.0);
    stage.drag(start, start - vec2(50.0, 0.0));
    assert_eq!(colour(&stage, 145.0, 50.0), BLUE);
    assert_eq!(colour(&stage, 20.0, 50.0), RED);
}

#[test]
fn the_overlay_mixes_both() {
    let fixture = changed();
    let mut stage = opened(&fixture, "before (200 x 100)");
    choose(&mut stage, "Overlay");
    stage.picture("image-overlay");
    let [red, _, blue] = stage.colour_at(inside(&stage, true, 100.0, 50.0));
    assert!((40..=80).contains(&red), "{red}");
    assert!((90..=130).contains(&blue), "{blue}");
    let [red, _, blue] = stage.colour_at(inside(&stage, true, 250.0, 50.0));
    assert!(
        blue > 90 && red < 30,
        "only the new one is there: {red}, {blue}",
    );
}

#[test]
fn the_difference_is_black_where_nothing_has_changed() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(300, 100, RED), "Draw");
    fixture.commit_file("a.png", png(300, 50, RED), "Cut");
    let mut stage = opened(&fixture, "before (300 x 100)");
    choose(&mut stage, "Difference");
    stage.wait_until("the difference", |stage| !stage.shows("Loading…"));
    stage.picture("image-difference");
    let colour = |down| stage.colour_at(inside(&stage, false, 100.0, down));
    assert_eq!(colour(25.0), BLACK);
    assert_ne!(colour(75.0), BLACK);
}

#[test]
fn a_picture_alone_cannot_be_compared() {
    for (is_added, caption) in [(true, "added (200 x 100)"), (false, "removed (200 x 100)")] {
        let fixture = Fixture::new();
        fixture.commit_file("a.png", png(200, 100, RED), "Draw");
        if !is_added {
            fs::remove_file(fixture.join("a.png")).expect("remove the picture");
            fixture.commit("Remove");
        }
        let mut stage = opened(&fixture, caption);
        stage.picture(if is_added {
            "image-added"
        } else {
            "image-removed"
        });
        for mode in ["Slider", "Overlay", "Difference"] {
            choose(&mut stage, mode);
            assert!(stage.shows(caption), "{mode} is available");
        }
        assert_eq!(stage.colour_at(above(&stage, caption)), RED);
    }
}

#[test]
fn a_broken_picture_says_so_in_its_place() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(200, 100, RED), "Draw");
    let whole = png(200, 100, BLUE);
    fixture.commit_file("a.png", &whole[..whole.len() / 2], "Break");
    let mut stage = opened(&fixture, "The picture cannot be decoded");
    stage.picture("image-broken");
    assert!(stage.shows("before (200 x 100)"));
    choose(&mut stage, "Difference");
    assert!(stage.shows("before (200 x 100)"));
}

/// The size is in the first bytes of the file, and the pixels are missing.
#[test]
fn a_huge_picture_is_refused() {
    let fixture = Fixture::new();
    let mut gif = b"GIF89a".to_vec();
    gif.extend(60_000_u16.to_le_bytes());
    gif.extend(50_000_u16.to_le_bytes());
    gif.extend([0; 20]);
    fixture.commit_file("a.gif", gif, "Draw");
    let stage = opened(&fixture, "too large to be shown: 60000 x 50000");
    stage.picture("image-huge");
}

#[test]
fn another_binary_file_is_still_only_named() {
    let fixture = Fixture::new();
    fixture.commit_file("a.bin", [0, 1, 2], "Add");
    let stage = opened(&fixture, "Binary file");
    assert!(!stage.shows("Side by side"));
}

#[test]
fn nothing_is_shown_before_it_is_decoded() {
    let fixture = changed();
    fixture.commit_file("b.txt", "1\n", "Write");
    let mut stage = opened(&fixture, "Draw again");
    let held = stage.hold_jobs();
    stage.click("Draw again");
    for _ in 0..3 {
        stage.frame();
    }
    assert!(!stage.shows("before"));
    drop(held);
    stage.wait_for("before (200 x 100)");
}

#[test]
fn a_drawing_has_its_text_and_its_picture() {
    let fixture = Fixture::new();
    fixture.commit_file("a.svg", svg(200, 100, RED), "Draw");
    fixture.commit_file("a.svg", svg(200, 100, BLUE), "Draw again");
    let mut stage = opened(&fixture, "@@");
    assert!(!stage.shows("Side by side"));
    stage.click("Image");
    stage.wait_for("after (200 x 100)");
    stage.picture("image-svg");
    assert!(!stage.shows("@@"));
    assert_eq!(stage.colour_at(above(&stage, "after (200 x 100)")), BLUE);
    stage.click("Split");
    stage.wait_for("@@");
    assert!(!stage.shows("Side by side"));
}

#[test]
fn a_text_has_no_tab_for_a_picture() {
    let fixture = Fixture::new();
    fixture.commit_file("a.txt", "1\n", "Write");
    let stage = opened(&fixture, "Split");
    assert!(!stage.shows("Image"));
}

/// The pictures would otherwise take more memory with each file that was ever on screen.
#[test]
fn a_picture_far_from_the_screen_is_released() {
    let fixture = Fixture::new();
    fixture.write("a.png", png(200, 100, RED));
    fixture.write("b.txt", "line\n".repeat(1000));
    fixture.commit("Add both");
    let mut stage = opened(&fixture, "a.png");
    let only_letters = stage.texture_count();
    stage.click("Expand all");
    stage.wait_for("added (200 x 100)");
    assert_eq!(stage.texture_count(), only_letters + 1);
    let pointer = stage.find("added (200 x 100)").center();
    stage.send(egui::Event::PointerMoved(pointer));
    stage.scroll(-10_000.0);
    stage.wait_until("the picture to be released", |stage| {
        stage.texture_count() == only_letters
    });
    stage.picture("image-scrolled-past");
    assert!(!stage.shows("added (200 x 100)"));
    stage.scroll(10_000.0);
    stage.wait_for("added (200 x 100)");
    let caption = "added (200 x 100)";
    stage.wait_until("the picture again", |stage| {
        stage.colour_at(above(stage, caption)) == RED
    });
}

#[test]
fn a_closed_file_keeps_no_texture() {
    let fixture = changed();
    let mut stage = opened(&fixture, "before (200 x 100)");
    let count = stage.texture_count();
    stage.click("a.png");
    stage.wait_until("the textures to go", |stage| stage.texture_count() < count);
    stage.click("a.png");
    stage.wait_for("before (200 x 100)");
}

fn to_commit(fixture: &Fixture, text: &str) -> Stage {
    let mut stage = Stage::open_to_commit(fixture);
    stage.wait_for(text);
    stage
}

#[test]
fn an_edited_picture_is_compared_with_what_is_staged() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(100, 100, RED), "Draw");
    fixture.write("a.png", png(120, 100, RED));
    fixture.git(["add", "a.png"]);
    fixture.write("a.png", png(140, 100, BLUE));
    let mut stage = to_commit(&fixture, "before (120 x 100)");
    stage.picture("image-unstaged");
    assert!(stage.shows("after (140 x 100)"));
    assert_eq!(stage.colour_at(above(&stage, "after (140 x 100)")), BLUE);
    stage.click("Staged (1)");
    stage.wait_for("before (100 x 100)");
    assert!(stage.shows("after (120 x 100)"));
}

#[test]
fn a_picture_follows_what_other_programs_do_to_it() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(100, 100, RED), "Draw");
    fixture.write("a.png", png(140, 100, BLUE));
    let mut stage = to_commit(&fixture, "after (140 x 100)");
    fixture.write("a.png", png(160, 100, RED));
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("after (160 x 100)");
    assert_eq!(stage.colour_at(above(&stage, "after (160 x 100)")), RED);
}

#[test]
fn an_untracked_picture_is_shown() {
    let fixture = Fixture::new();
    fixture.commit_file("text", "1\n", "Write");
    fixture.write("new.png", png(200, 100, RED));
    let mut stage = to_commit(&fixture, "new.png");
    stage.click("new.png");
    stage.wait_for("added (200 x 100)");
    assert_eq!(stage.colour_at(above(&stage, "added (200 x 100)")), RED);
}

/// Git leaves our picture in the working directory when it cannot merge two of them.
#[test]
fn a_picture_with_a_conflict_is_shown() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(100, 100, RED), "Draw");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("a.png", png(110, 100, RED), "Draw there");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("a.png", png(120, 100, RED), "Draw here");
    let merge = ["merge", "--quiet", "side"];
    assert!(!fixture.try_git_in(fixture.path(), merge).status.success());
    fixture.write("a.png", png(130, 100, BLUE));
    let stage = to_commit(&fixture, "before (120 x 100)");
    assert!(stage.shows("after (130 x 100)"));
}

#[test]
fn a_picture_hides_no_selected_lines() {
    let fixture = Fixture::new();
    fixture.commit_file("a.svg", svg(200, 100, RED), "Draw");
    fixture.write("a.svg", svg(200, 100, BLUE));
    let mut stage = to_commit(&fixture, "@@");
    stage.click("@@ -1,3 +1,3 @@");
    stage.click("Image");
    stage.wait_for("after (200 x 100)");
    stage.click("Stage selection");
    stage.click("Unif");
    stage.wait_for("@@");
    stage.send(egui::Event::Copy);
    stage.frame();
    assert_eq!(stage.copied, None);
    assert_eq!(fixture.git(["diff", "--cached", "--name-only"]), "");
}

/// The mode was chosen while there were two pictures.
#[test]
fn a_picture_that_breaks_later_is_shown_beside_the_old_one() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(100, 100, RED), "Draw");
    fixture.write("a.png", png(140, 100, BLUE));
    let mut stage = to_commit(&fixture, "after (140 x 100)");
    choose(&mut stage, "Overlay");
    assert!(!stage.shows("before (100 x 100)"));
    fixture.write("a.png", "\0broken");
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("The picture cannot be decoded");
    assert!(stage.shows("before (100 x 100)"));
}

#[test]
fn a_drawing_that_is_not_ready_is_loading() {
    let fixture = Fixture::new();
    fixture.commit_file("a.svg", svg(200, 100, RED), "Draw");
    let mut stage = opened(&fixture, "@@");
    let held = stage.hold_jobs();
    stage.click("Image");
    stage.frame();
    assert!(stage.shows("Loading…"));
    drop(held);
    stage.wait_for("added (200 x 100)");
    assert!(!stage.shows("Loading…"));
}

/// One picture is very wide and the other very high, so that what has room for both is huge.
#[test]
fn a_difference_that_would_be_huge_is_refused() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(8000, 1, RED), "Draw");
    fixture.commit_file("a.png", png(1, 8000, RED), "Turn");
    let mut stage = opened(&fixture, "before (8000 x 1)");
    choose(&mut stage, "Difference");
    stage.wait_for("too large to be shown: 8000 x 8000");
    stage.picture("image-no-difference");
}

#[test]
fn both_versions_are_in_the_middle_with_their_captions_under_them() {
    let fixture = changed();
    let mut stage = opened(&fixture, "before (200 x 100)");
    let [old, new] = ["before (200 x 100)", "after (300 x 80)"].map(|text| stage.find(text));
    let (left, right) = (old.center().x - 100.0, new.center().x + 150.0);
    let buttons = (stage.find("Slider").center().x + stage.find("Overlay").center().x) / 2.0;
    let middle = (left + right) / 2.0;
    assert!((middle - buttons).abs() < 2.0, "{middle} {buttons}");
    let between = (right - 300.0) - (left + 200.0);
    assert!((8.0..40.0).contains(&between), "{between}");
    assert_eq!(stage.colour_at(old.center_top() - vec2(0.0, 12.0)), RED);
    assert_ne!(stage.colour_at(old.left_top()), RED);
    let beside = |distance: f32| vec2(-100.0 - distance, -50.0);
    let frame = stage.colour_at(old.center_top() + beside(1.0));
    assert_ne!(frame, stage.colour_at(old.center_top() + beside(6.0)));
    choose(&mut stage, "Slider");
    let button =
        |stage: &Stage, mode| stage.colour_at(stage.find(mode).left_center() - vec2(4.0, 0.0));
    assert_ne!(button(&stage, "Slider"), button(&stage, "Overlay"));
    assert_eq!(button(&stage, "Side by side"), button(&stage, "Overlay"));
}

#[test]
fn a_difference_follows_the_file_and_stays_while_nothing_changes() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(300, 100, RED), "Draw");
    fixture.write("a.png", png(300, 100, BLUE));
    let mut stage = to_commit(&fixture, "before (300 x 100)");
    choose(&mut stage, "Difference");
    let is_black = |stage: &Stage| stage.colour_at(inside(stage, false, 100.0, 25.0)) == BLACK;
    stage.wait_until("the difference", |stage| !stage.shows("Loading…"));
    stage.wait_for_rest();
    assert!(!is_black(&stage));
    stage.key(Modifiers::NONE, Key::F5);
    for _ in 0..5 {
        stage.finish_jobs();
        assert!(!stage.shows("Loading…"));
    }
    fixture.write("a.png", striped_png(300, 100));
    fixture.write("a.png", png(300, 90, RED));
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_until("the new difference", is_black);
}

/// Whether each pixel of a striped picture is one of the screen.
fn is_sharp(stage: &Stage, caption: &str, pixels_per_point: f32) -> bool {
    let inside = stage.find(caption).center_top() - vec2(0.0, 20.0);
    let start = inside * pixels_per_point;
    let colours: Vec<_> = (0..8_u8)
        .map(|column| stage.colour_at(start + vec2(column.into(), 0.0)))
        .collect();
    let (pairs, _) = colours.as_chunks();
    let first = pairs[0];
    [[RED, BLUE], [BLUE, RED]].contains(&first) && pairs.iter().all(|pair| *pair == first)
}

fn resize(stage: &mut Stage, size: Vec2) {
    stage.screen.size = size;
    stage.frame();
    stage.frame();
}

#[test]
fn a_picture_is_sharp_again_once_there_is_room_for_it() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", striped_png(601, 100), "Draw");
    let caption = "added (601 x 100)";
    let mut stage = opened(&fixture, caption);
    assert!(is_sharp(&stage, caption, 1.0));
    let size = stage.screen.size;
    resize(&mut stage, vec2(700.0, size.y));
    assert!(!is_sharp(&stage, caption, 1.0));
    resize(&mut stage, size);
    assert!(is_sharp(&stage, caption, 1.0));
}

#[test]
fn a_picture_is_sharp_where_a_point_has_several_pixels() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", striped_png(301, 100), "Draw");
    let caption = "added (301 x 100)";
    let mut stage = opened(&fixture, caption);
    let size = stage.screen.size;
    for pixels in [2.0, 2.5] {
        stage.context.set_zoom_factor(pixels);
        resize(&mut stage, size / pixels);
        stage.picture("image-fine");
        assert!(is_sharp(&stage, caption, pixels), "{pixels}");
    }
}
