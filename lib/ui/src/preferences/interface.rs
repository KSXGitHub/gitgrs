use super::{Page, change, scheme::SchemeSample};
use crate::text_font::{TextFont, known};
use egui::ComboBox;
use gitgrs_highlight::Scheme;
use gitgrs_settings::{Activity, Orientation, Preferences, TextDiffMode, ThemeChoice};

pub(super) fn show(page: &mut Page<'_, '_>, sample: &mut SchemeSample) {
    let interface = &page.env.preferences.interface;
    page.section("Start with", |page| {
        let choices = [(Activity::History, "History"), (Activity::Commit, "Commit")];
        page.choice(&interface.start_with, &choices, |preferences, activity| {
            preferences.interface.start_with = activity;
        });
    });
    page.section("Theme", |page| {
        let choices = [
            (ThemeChoice::System, "As the desktop prefers"),
            (ThemeChoice::Light, "Light"),
            (ThemeChoice::Dark, "Dark"),
        ];
        page.choice(&interface.theme, &choices, |preferences, theme| {
            preferences.interface.theme = theme;
        });
    });
    page.section("Details of a commit", show_details);
    page.section("Other programs", |page| {
        page.check(
            "Notice what other programs do to the repository",
            interface.watch_repository,
            |preferences, is_on| preferences.interface.watch_repository = is_on,
        );
    });
    page.section("Font of file contents", show_font);
    page.section("Colours of the syntax", |page| {
        page.check(
            "Colour the syntax of files",
            interface.highlight_syntax,
            |preferences, is_on| preferences.interface.highlight_syntax = is_on,
        );
        page.only_if(interface.highlight_syntax, |page| {
            show_schemes(page);
            sample.show(page);
        });
    });
    page.section("Window system", |page| {
        page.check(
            "Use Wayland rather than X11 where the desktop offers both",
            page.env.preferences.general.prefer_wayland,
            |preferences, is_on| preferences.general.prefer_wayland = is_on,
        );
        page.note("This takes effect when gitgrs is restarted.");
    });
}

fn show_details(page: &mut Page<'_, '_>) {
    let interface = &page.env.preferences.interface;
    let choices = [
        (Orientation::Horizontal, "Beside the list of commits"),
        (Orientation::Vertical, "Under the list of commits"),
    ];
    page.choice(&interface.orientation, &choices, |preferences, place| {
        preferences.interface.orientation = place;
    });
    page.check(
        "Fetch the pictures of authors from Gravatar, GitHub, GitLab and Codeberg",
        interface.use_gravatar,
        |preferences, is_on| preferences.interface.use_gravatar = is_on,
    );
    page.note(
        "Gravatar learns whose commits you look at. Where an author commits with the private \
         address of their account at GitHub, GitLab or Codeberg, that server learns it \
         instead. GitLab refers to Gravatar for some of its users.",
    );
}

fn show_font(page: &mut Page<'_, '_>) {
    let env = page.env;
    let interface = &env.preferences.interface;
    let mut is_custom = interface.monospace_font.is_some();
    let label = "Use another font than the desktop does for text of a fixed width";
    if page.ui.checkbox(&mut is_custom, label).changed() {
        let font = is_custom.then(String::new);
        change(env, font, |preferences, font| {
            preferences.interface.monospace_font = font;
        });
    }
    if let Some(font) = &interface.monospace_font {
        show_families(page, font);
    }
    page.number(
        "Size in points",
        interface.monospace_size,
        |preferences, size| {
            preferences.interface.monospace_size = size;
        },
    );
}

/// Draw the installed fonts to choose from, and why the chosen one is not in use.
fn show_families(page: &mut Page<'_, '_>, current: &str) {
    let TextFont { families, problem } = known(page.ui.ctx());
    let Some(families) = families else {
        page.ui.spinner();
        return;
    };
    if families.is_empty() {
        page.note("No font is installed whose letters are all of the same width.");
    }
    let mut chosen = current;
    let shown = if current.is_empty() {
        "Choose a font"
    } else {
        current
    };
    ComboBox::from_id_salt("font of file contents")
        .width(360.0)
        .selected_text(shown)
        .show_ui(page.ui, |ui| {
            for family in &*families {
                ui.selectable_value(&mut chosen, family, family);
            }
        });
    if chosen != current {
        change(page.env, chosen.to_owned(), |preferences, font| {
            preferences.interface.monospace_font = Some(font);
        });
    }
    if let Some(problem) = problem.filter(|_| !current.is_empty()) {
        let ink = page.env.theme.ink.warning;
        page.ui.colored_label(ink, &*problem);
    }
}

fn show_schemes(page: &mut Page<'_, '_>) {
    let interface = &page.env.preferences.interface;
    // A dark scheme on a light page would hide some of the text.
    let (dark, light): (Vec<_>, Vec<_>) = Scheme::all().into_iter().partition(|one| one.is_dark());
    show_scheme(
        page,
        ("In the light theme", &light),
        &interface.light_scheme,
        |preferences, name| preferences.interface.light_scheme = name,
    );
    show_scheme(
        page,
        ("In the dark theme", &dark),
        &interface.dark_scheme,
        |preferences, name| preferences.interface.dark_scheme = name,
    );
}

fn show_scheme(
    page: &mut Page<'_, '_>,
    (label, schemes): (&str, &[Scheme]),
    current: &str,
    set: fn(&mut Preferences, String),
) {
    let mut chosen = current;
    ComboBox::from_label(label)
        .width(240.0)
        .selected_text(current)
        .show_ui(page.ui, |ui| {
            for name in schemes.iter().map(|scheme| scheme.name()) {
                ui.selectable_value(&mut chosen, name, name);
            }
        });
    if chosen != current {
        change(page.env, chosen.to_owned(), set);
    }
}

/// The modes of a diff, for the pages that let the user choose one.
pub(super) const DIFF_MODES: [(TextDiffMode, &str); 2] = [
    (TextDiffMode::Unified, "Unified"),
    (TextDiffMode::Split, "Side by side"),
];
