use super::{LIST_WIDTH, blocks::CODE_SIZE, notices::Notices};
use crate::{env::WindowCommand, testing::Stage};
use egui::{Event, FontId, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, Vec2, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

struct About {
    stage: Stage,
    _fixture: Fixture,
}

impl About {
    fn open() -> Self {
        Self::open_in(vec2(1280.0, 800.0))
    }

    fn open_in(window: Vec2) -> Self {
        let fixture = Fixture::new();
        let mut stage = Stage::open(&fixture);
        stage.screen.size = window;
        stage.act(super::show);
        stage.wait_for("Libraries");
        Self {
            stage,
            _fixture: fixture,
        }
    }

    fn scroll_list(&mut self, points: f32) {
        let list = self
            .stage
            .find("Under the MIT licence, with parts under others:");
        let position = list.left_bottom() + vec2(20.0, 100.0);
        self.stage.send(Event::PointerMoved(position));
        self.stage.send(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -points),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
    }

    /// Click the first part whose name begins with `name`.
    fn choose(&mut self, name: &str) {
        let is_it = |text: &&str| text.starts_with(name);
        for _ in 0..100 {
            if self.stage.texts().iter().any(is_it) {
                break;
            }
            self.scroll_list(400.0);
            self.stage.wait_for_rest();
        }
        let text = self.stage.texts().into_iter().find(is_it);
        let text = text.unwrap().to_owned();
        self.stage.click(&text);
        self.stage.settled_picture(&format!("about-{name}"));
    }
}

#[test]
fn everything_that_is_built_in_is_listed_with_a_text() {
    let notices = Notices::load().unwrap();
    let parts = notices.groups.iter().flat_map(|group| &group.parts);
    let mut names = Vec::new();
    for part in parts {
        assert!(notices.texts_of(part).count() > 0, "{}", part.name);
        names.push(part.name.as_str());
    }
    for name in ["gitgrs", "musl", "egui 0.", "Hack", "Noto Emoji", "TOML"] {
        assert!(names.iter().any(|one| one.starts_with(name)), "{name}");
    }
}

#[test]
fn the_licence_of_the_program_is_shown_first() {
    let about = About::open();
    assert!(about.stage.shows("Copyright © 2026 Hoàng Văn Khải"));
    let [title, row, heading] = about.stage.find_all("gitgrs")[..] else {
        panic!("not the title, the row and the heading");
    };
    assert!(title.bottom() < row.top());
    assert!(heading.left() > title.left() + LIST_WIDTH);
}

#[test]
fn everything_fits_in_a_small_window() {
    let about = About::open_in(vec2(800.0, 560.0));
    assert!(about.stage.find("Close").bottom() < 560.0);
}

#[test]
fn the_row_of_the_part_that_is_shown_is_marked() {
    let mut about = About::open();
    about.choose("musl");
    let colour = |name| {
        let row = about.stage.find_all(name)[0];
        about.stage.colour_at(row.left_center() - vec2(3.0, 0.0))
    };
    assert_ne!(colour("musl"), colour("gitgrs"));
    assert_eq!(colour("gitgrs"), colour("Standard library of Rust"));
}

#[test]
fn a_text_with_lines_of_its_own_is_monospaced_and_in_a_box() {
    let mut about = About::open();
    about.choose("md5");
    let stage = &about.stage;
    let is_notice = |text: &&str| text.contains("The md5 Developers\n\nLicensed");
    let notice = stage.texts().into_iter().find(is_notice).unwrap();
    let columns = notice.lines().map(str::chars).map(Iterator::count).max();
    let font = FontId::monospace(CODE_SIZE);
    let column = stage
        .context
        .fonts_mut(|fonts| fonts.glyph_width(&font, 'x'));
    let place = stage.find(notice);
    let expected = column * columns.unwrap() as f32;
    assert!((place.width() - expected).abs() < 1.0, "{place} {expected}");
    let paragraph = stage.find("The following two notices apply");
    assert!(place.left() > paragraph.left());
    let inside = place.left_center() - vec2(4.0, 0.0);
    let outside = place.left_center() - vec2(12.0, 0.0);
    assert_ne!(stage.colour_at(inside), stage.colour_at(outside));
}

#[test]
fn a_heading_is_larger_than_what_is_under_it() {
    let mut about = About::open();
    about.choose("md5");
    // None of them has a letter below the line.
    let [title, heading, text] =
        ["License", "The MIT License", "MIT"].map(|text| about.stage.find(text).height());
    assert!(title > heading && heading > text);
}

#[test]
fn a_part_shows_where_it_comes_from_and_its_text() {
    let mut about = About::open();
    about.choose("Standard library");
    let owner = "Copyright (c) The Rust Project Contributors";
    assert!(about.stage.shows(owner));
    let home = "https://github.com/rust-lang/rust";
    about.stage.click(home);
    let expected = WindowCommand::OpenUri(home.to_owned());
    assert!(about.stage.commands.contains(&expected));
}

#[test]
fn markdown_is_shown_without_its_markup() {
    let mut about = About::open();
    about.choose("bstr");
    let introduction = about.stage.find("This project is licensed under either of");
    let [marker, _] = about.stage.find_all("•")[..] else {
        panic!("not two items");
    };
    let item = about
        .stage
        .find("MIT license (LICENSE-MIT or https://opensource.org/licenses/MIT)");
    assert!(introduction.left() < marker.left());
    let gap = item.left() - marker.right();
    assert!((10.0..20.0).contains(&gap), "{gap}");
    about.choose("prodash");
    assert!(about.stage.shows("The MIT License (MIT)"));
    assert!(about.stage.shows("Copyright © 2020 Sebastian Thiel"));
}

#[test]
fn the_list_ends_with_the_last_part() {
    let mut about = About::open();
    about.scroll_list(1_000_000.0);
    about.choose("zenburn");
    assert_eq!(about.stage.find_all("zenburn").len(), 2);
}
