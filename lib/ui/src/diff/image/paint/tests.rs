use crate::{
    testing::{
        Stage,
        pictures::{RED, png, striped_png},
        rgb,
    },
    theme::Theme,
};
use egui::{TextureId, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// A window on the last commit.
fn opened(fixture: &Fixture, text: &str) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for(text);
    stage
}

/// A picture that is there on its own.
fn alone() -> (Fixture, Stage) {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", striped_png(300, 100), "Draw");
    let stage = opened(&fixture, "added (300 x 100)");
    (fixture, stage)
}

/// The brightness of the brightest point of a text.
fn brightness(stage: &Stage, text: &str) -> u8 {
    let rect = stage.find(text);
    let colours = stage.colours_between(rect.left_center(), rect.right_center());
    let greens = colours.iter().map(|[_, green, _]| *green);
    greens.max().unwrap_or_default()
}

#[test]
fn what_cannot_be_compared_has_pale_buttons() {
    let (_fixture, stage) = alone();
    let possible = brightness(&stage, "Side by side");
    for mode in ["Slider", "Overlay", "Difference"] {
        assert!(
            brightness(&stage, mode) < possible.saturating_sub(60),
            "{mode}",
        );
    }
    let beside = |mode: &str| {
        let button = stage.find(mode).left_center();
        stage.colour_at(button - vec2(4.0, 0.0))
    };
    let pane = rgb(Theme::dark().surface.pane);
    assert_eq!(beside("Slider"), pane);
    assert_ne!(beside("Side by side"), pane);
}

#[test]
fn the_buttons_stay_beside_the_list_in_a_narrow_window() {
    let (_fixture, mut stage) = alone();
    stage.screen.size.x = 760.0;
    stage.frame();
    stage.frame();
    stage.picture("narrow-image");
    let subjects = stage.find_all("Draw").into_iter();
    let list = subjects.map(|place| place.left()).fold(0.0, f32::max);
    let last = stage.find("Di");
    assert!(last.right() < list && last.width() > 8.0, "{last} {list}");
}

/// What is wrong is said in the middle of where the picture would be.
#[test]
fn a_reason_is_in_the_place_of_the_picture() {
    let fixture = Fixture::new();
    fixture.commit_file("a.png", png(200, 72, RED), "Draw");
    let whole = png(200, 100, RED);
    fixture.commit_file("a.png", &whole[..whole.len() / 2], "Break");
    let stage = opened(&fixture, "The picture cannot be decoded");
    let reason = stage.find("The picture cannot be decoded").center().y;
    let picture = stage.find("before (200 x 72)").top();
    let distance = picture - reason;
    assert!((36.0..48.0).contains(&distance), "{distance}");
}

#[test]
fn a_picture_that_stays_is_not_uploaded_again() {
    let (_fixture, mut stage) = alone();
    let textures = |stage: &Stage| {
        let manager = stage.context.tex_manager();
        let manager = manager.read();
        let mut ids: Vec<TextureId> = manager.allocated().map(|(id, _)| *id).collect();
        ids.sort();
        ids
    };
    stage.frame();
    let before = textures(&stage);
    stage.frame();
    assert_eq!(textures(&stage), before);
}
