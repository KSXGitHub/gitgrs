use derive_more::{Display, Error, From};
use egui::{
    Context, FontData, FontDefinitions, FontFamily, FontId,
    epaint::{self, text::TextOptions},
};
use gitgrs_platform::{
    WindowState,
    fonts::{FontDescription, FontError, FontWeight, InstalledFonts},
};
use gitgrs_worker::{Spawner, Task};
use std::{convert::Infallible, sync::Arc};

/// The fonts that a window shows, which are loaded in the background.
#[derive(Default)]
pub(crate) struct Fonts {
    wanted: Choice,
    loaded: Choice,
    loading: Option<Task<Loaded, Infallible>>,
    listing: Option<Task<Vec<String>, Infallible>>,
}

/// What the app has to know about fonts.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum FontNews {
    /// The installed families of a fixed width.
    Families(Vec<String>),
    /// Why the font that the user prefers is not in use, or that it is.
    Judged(Option<String>),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Choice {
    /// Of the desktop, such as `Cantarell 11`.
    interface: Option<String>,
    monospace: Option<String>,
    /// The family that the user prefers to the one of the desktop.
    text: Option<String>,
}

struct Loaded {
    choice: Choice,
    definitions: FontDefinitions,
    /// Why the font that the user prefers is not among them.
    failure: Option<Unusable>,
}

impl Fonts {
    /// Follow what the desktop says.
    pub(crate) fn follow(&mut self, state: &WindowState) {
        self.wanted.interface.clone_from(&state.interface_font);
        self.wanted.monospace.clone_from(&state.monospace_font);
    }

    pub(crate) fn prefer(&mut self, text: Option<String>) {
        self.wanted.text = text;
    }

    /// Find out which families of a fixed width are installed.
    pub(crate) fn list(&mut self, spawner: &Spawner) {
        let job = |_: &_, _: &_| Ok(InstalledFonts::of_system().monospace_families());
        self.listing = Some(spawner.spawn(job));
    }

    /// Load what is wanted, and use what has been loaded.
    pub(crate) fn poll(&mut self, context: &Context, spawner: &Spawner) -> Vec<FontNews> {
        let mut news = Vec::new();
        if let Some(listed) = self.listing.as_mut().and_then(Task::poll) {
            self.listing = None;
            news.extend(listed.ok().map(FontNews::Families));
        }
        if let Some(result) = self.loading.as_mut().and_then(Task::poll) {
            self.loading = None;
            if let Ok(loaded) = result {
                self.loaded = loaded.choice;
                context.set_fonts(loaded.definitions);
                context.request_repaint();
                let problem = loaded.failure.map(|failure| failure.to_string());
                news.push(FontNews::Judged(problem));
            }
        }
        if self.loading.is_none() && self.loaded != self.wanted {
            let choice = self.wanted.clone();
            let job = move || load(choice, &InstalledFonts::of_system());
            self.loading = Some(spawner.spawn(move |_, _| Ok(job())));
        }
        news
    }
}

/// Why the font that the user prefers is not in use.
#[derive(Debug, Display, Error, From)]
enum Unusable {
    Font(FontError),
    #[display("The letters of {_0} are not all of the same width.")]
    #[from(skip)]
    #[error(ignore)]
    Uneven(String),
}

/// Load a font for the contents of files, which are laid out in cells of one width.
fn load_even(family: &str, installed: &InstalledFonts) -> Result<FontData, Unusable> {
    let font = installed.load(family, FontWeight::REGULAR)?;
    if has_even_width(&font) {
        Ok(font)
    } else {
        Err(Unusable::Uneven(family.to_owned()))
    }
}

fn has_even_width(font: &FontData) -> bool {
    let mut definitions = FontDefinitions::empty();
    put_first(
        &mut definitions,
        FontFamily::Monospace,
        "text",
        font.clone(),
    );
    let mut fonts = epaint::text::Fonts::new(TextOptions::default(), definitions);
    let mut fonts = fonts.with_pixels_per_point(1.0);
    let id = FontId::monospace(100.0);
    let [narrow, wide] = ['i', 'M'].map(|letter| fonts.glyph_width(&id, letter));
    (narrow - wide).abs() < 1.0
}

fn load(choice: Choice, installed: &InstalledFonts) -> Loaded {
    let described = |description: &Option<String>| {
        let font = FontDescription::parse(description.as_deref()?);
        installed.load(&font.family, font.weight).ok()
    };
    let preferred = choice.text.as_deref();
    let preferred = preferred.map(|family| load_even(family, installed));
    let (preferred, failure) = match preferred {
        Some(Ok(font)) => (Some(font), None),
        Some(Err(failure)) => (None, Some(failure)),
        None => (None, None),
    };
    let text = preferred.or_else(|| described(&choice.monospace));
    let mut definitions = FontDefinitions::default();
    for (family, name, font) in [
        (
            FontFamily::Proportional,
            "interface",
            described(&choice.interface),
        ),
        (FontFamily::Monospace, "text", text),
    ] {
        if let Some(font) = font {
            put_first(&mut definitions, family, name, font);
        }
    }
    Loaded {
        choice,
        definitions,
        failure,
    }
}

/// Use a font before the others of a family, which stand in for the letters that it lacks.
fn put_first(definitions: &mut FontDefinitions, family: FontFamily, name: &str, font: FontData) {
    definitions
        .font_data
        .insert(name.to_owned(), Arc::new(font));
    let names = definitions.families.entry(family).or_default();
    let others = std::mem::take(names);
    names.push(name.to_owned());
    names.extend(others);
}

#[cfg(test)]
mod tests;
