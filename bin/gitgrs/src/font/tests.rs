use super::{Choice, Fonts, load};
use egui::{Context, FontData, FontDefinitions, FontFamily};
use gitgrs_platform::{
    WindowState,
    fonts::{FontError, InstalledFonts},
};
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
    let choice = |text| Choice {
        interface: None,
        monospace: some("Hack 10"),
        text: some(text),
    };
    let ubuntu = load(choice("Ubuntu"), &installed);
    assert!(ubuntu.failure.is_none());
    let usual = bundled("Ubuntu-Light");
    let found = &ubuntu.definitions.font_data["text"];
    assert!(found.bytes() == usual.bytes());
    let absent = load(choice("Comic"), &installed);
    assert!(
        matches!(&absent.failure, Some(FontError::NotInstalled { family }) if family == "Comic"),
        "{:?}",
        absent.failure,
    );
    let usual = bundled("Hack");
    let found = &absent.definitions.font_data["text"];
    assert!(found.bytes() == usual.bytes());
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

/// Wait until the fonts have been loaded, and return what went wrong.
fn settle(fonts: &mut Fonts, context: &Context, spawner: &Spawner) -> Option<FontError> {
    let start = Instant::now();
    let mut failure = None;
    loop {
        failure = failure.or(fonts.poll(context, spawner));
        if fonts.loading.is_none() {
            return failure;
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
    let context = Context::default();
    let spawner = Spawner::new(NonZeroUsize::MIN, Waker::new(|| {})).unwrap();
    let mut fonts = Fonts::default();
    assert!(settle(&mut fonts, &context, &spawner).is_none());
    assert_eq!(fonts.loaded, Choice::default());
    fonts.follow(&WindowState {
        interface_font: some("gitgrs has no such font 11"),
        monospace_font: some("gitgrs has no such font 10"),
        ..WindowState::default()
    });
    fonts.prefer(some("gitgrs has no such font either"));
    let wanted = Choice {
        interface: some("gitgrs has no such font 11"),
        monospace: some("gitgrs has no such font 10"),
        text: some("gitgrs has no such font either"),
    };
    let failure = settle(&mut fonts, &context, &spawner).expect("there is none");
    assert!(failure.to_string().contains("either"), "{failure}");
    assert_eq!(fonts.loaded, wanted);
    assert!(fonts.poll(&context, &spawner).is_none());
    assert!(fonts.loading.is_none(), "it loads the same fonts again");
}
