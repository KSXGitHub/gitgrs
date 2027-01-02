use super::{Choice, FontNews, Fonts, load};
use egui::{FontData, FontDefinitions, FontFamily};
use gitgrs_platform::{Window, WindowRequest, WindowState, fonts::InstalledFonts};
use gitgrs_worker::{Spawner, Waker};
use pretty_assertions::assert_eq;
use std::{
    fs,
    num::NonZeroUsize,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

/// Install the fonts that egui brings along.
fn installed() -> (TempDir, InstalledFonts) {
    let directory = tempdir().unwrap();
    for name in ["Hack", "Ubuntu-Light"] {
        let data = bundled(name);
        let file = directory.path().join(name).with_extension("ttf");
        fs::write(file, data.bytes()).unwrap();
    }
    let fonts = InstalledFonts::in_directory(directory.path());
    (directory, fonts)
}

/// A font that egui brings along.
fn bundled(name: &str) -> Arc<FontData> {
    Arc::clone(&FontDefinitions::default().font_data[name])
}

/// The names of the fonts of a family, the one that is tried first at the start.
fn names(definitions: &FontDefinitions, family: &FontFamily) -> Vec<String> {
    definitions.families[family].clone()
}

fn some(name: &str) -> Option<String> {
    Some(name.to_owned())
}

#[test]
fn the_fonts_of_the_desktop_come_before_the_others() {
    let (_directory, installed) = installed();
    let choice = Choice {
        interface: some("Ubuntu Light 11"),
        monospace: some("Hack 10"),
        text: None,
    };
    let loaded = load(choice, &installed);
    assert!(loaded.failure.is_none());
    let usual = FontDefinitions::default();
    for (family, name, source) in [
        (FontFamily::Proportional, "interface", "Ubuntu-Light"),
        (FontFamily::Monospace, "text", "Hack"),
    ] {
        let expected = [vec![name.to_owned()], names(&usual, &family)].concat();
        assert_eq!(names(&loaded.definitions, &family), expected);
        let bytes = |data: &FontData| data.bytes().to_vec();
        let found = bytes(&loaded.definitions.font_data[name]);
        assert!(found == bytes(&usual.font_data[source]), "{name}");
    }
}

#[test]
fn the_font_that_the_user_prefers_replaces_the_one_of_the_desktop() {
    let (_directory, installed) = installed();
    let text = |desktop, preferred| {
        let choice = Choice {
            interface: None,
            monospace: some(desktop),
            text: some(preferred),
        };
        let loaded = load(choice, &installed);
        let bytes = loaded.definitions.font_data["text"].bytes().to_vec();
        let problem = loaded.failure.map(|failure| failure.to_string());
        (bytes, problem)
    };
    let [hack, ubuntu] = ["Hack", "Ubuntu-Light"].map(|name| bundled(name).bytes().to_vec());
    assert!(text("Ubuntu Light 10", "Hack") == (hack.clone(), None));
    let (bytes, problem) = text("Ubuntu Light 10", "Comic");
    assert!(bytes == ubuntu);
    assert_eq!(problem.as_deref(), Some("The font Comic is not installed."));
    // The letters would not be where a click looks for them.
    let (bytes, problem) = text("Hack 10", "Ubuntu");
    assert!(bytes == hack);
    let expected = "The letters of Ubuntu are not all of the same width.";
    assert_eq!(problem.as_deref(), Some(expected));
}

#[test]
fn a_desktop_without_fonts_leaves_the_usual_ones() {
    let (_directory, installed) = installed();
    let choice = Choice {
        interface: some("Nowhere 11"),
        ..Choice::default()
    };
    let loaded = load(choice, &installed);
    assert!(loaded.failure.is_none());
    assert_eq!(
        loaded.definitions.families,
        FontDefinitions::default().families,
    );
}

/// Wait until nothing is being loaded, and return what there is to know.
fn settle(fonts: &mut Fonts, window: &mut Window, spawner: &Spawner) -> Vec<FontNews> {
    let start = Instant::now();
    let mut news = Vec::new();
    loop {
        news.extend(fonts.poll(window, spawner));
        if fonts.loading.is_none() && fonts.listing.is_none() {
            return news;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "it takes forever",
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_font_is_loaded_once_and_again_when_another_is_wanted() {
    let mut window = Window::new(WindowState::default());
    let spawner = Spawner::new(NonZeroUsize::MIN, Waker::new(|| {})).unwrap();
    let mut fonts = Fonts::default();
    assert_eq!(settle(&mut fonts, &mut window, &spawner), []);
    assert_eq!(fonts.loaded, Choice::default());
    fonts.follow(&WindowState {
        interface_font: some("gitgrs has no such font 11"),
        monospace_font: some("gitgrs has no such font 10"),
        ..WindowState::default()
    });
    fonts.prefer(some("gitgrs has no such font either"));
    let news = settle(&mut fonts, &mut window, &spawner);
    let problem = "The font gitgrs has no such font either is not installed.";
    assert_eq!(news, [FontNews::Judged(some(problem))]);
    let wanted = Choice {
        interface: some("gitgrs has no such font 11"),
        monospace: some("gitgrs has no such font 10"),
        text: some("gitgrs has no such font either"),
    };
    assert_eq!(fonts.loaded, wanted);
    assert_eq!(settle(&mut fonts, &mut window, &spawner), []);
    fonts.prefer(None);
    let news = settle(&mut fonts, &mut window, &spawner);
    assert_eq!(news, [FontNews::Judged(None)]);
    let usual = FontDefinitions::default();
    let requests = [usual.clone(), usual].map(WindowRequest::SetFonts);
    assert_eq!(window.take_requests(), requests);
}

#[test]
fn the_installed_families_are_listed_on_demand() {
    let mut window = Window::new(WindowState::default());
    let spawner = Spawner::new(NonZeroUsize::MIN, Waker::new(|| {})).unwrap();
    let mut fonts = Fonts::default();
    fonts.list(&spawner);
    let families = InstalledFonts::of_system().monospace_families();
    let news = settle(&mut fonts, &mut window, &spawner);
    assert_eq!(news, [FontNews::Families(families)]);
}
