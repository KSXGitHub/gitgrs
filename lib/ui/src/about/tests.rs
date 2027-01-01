use super::notices::Notices;
use crate::{env::WindowCommand, testing::Stage};
use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

struct About {
    stage: Stage,
    _fixture: Fixture,
}

impl About {
    fn open() -> Self {
        let fixture = Fixture::new();
        let mut stage = Stage::open(&fixture);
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
        for _ in 0..200 {
            if self.stage.texts().iter().any(is_it) {
                break;
            }
            self.scroll_list(200.0);
            self.stage.frame();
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
}

#[test]
fn a_part_shows_where_it_comes_from_and_its_text() {
    let mut about = About::open();
    about.choose("Standard library");
    assert!(
        about
            .stage
            .shows("Copyright (c) The Rust Project Contributors")
    );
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
    assert!(marker.right() < item.left());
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
