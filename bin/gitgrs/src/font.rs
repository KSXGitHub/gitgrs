use egui::{Context, FontData, FontDefinitions, FontFamily};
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
    failure: Option<FontError>,
}

impl Fonts {
    /// Follow what the desktop says.
    pub(crate) fn follow(&mut self, state: &WindowState) {
        let wanted = &mut self.wanted;
        if wanted.interface != state.interface_font || wanted.monospace != state.monospace_font {
            wanted.interface.clone_from(&state.interface_font);
            wanted.monospace.clone_from(&state.monospace_font);
        }
    }

    pub(crate) fn prefer(&mut self, text: Option<String>) {
        self.wanted.text = text;
    }

    /// Load what is wanted, and use what has been loaded.
    pub(crate) fn poll(&mut self, context: &Context, spawner: &Spawner) -> Option<FontError> {
        let result = self.loading.as_mut().and_then(Task::poll);
        let failure = result.and_then(|result| {
            self.loading = None;
            let loaded = result.ok()?;
            self.loaded = loaded.choice;
            context.set_fonts(loaded.definitions);
            context.request_repaint();
            loaded.failure
        });
        if self.loading.is_none() && self.loaded != self.wanted {
            let choice = self.wanted.clone();
            let job = move || load(choice, &InstalledFonts::of_system());
            self.loading = Some(spawner.spawn(move |_, _| Ok(job())));
        }
        failure
    }
}

fn load(choice: Choice, installed: &InstalledFonts) -> Loaded {
    let described = |description: &Option<String>| {
        let font = FontDescription::parse(description.as_deref()?);
        installed.load(&font.family, font.weight).ok()
    };
    let preferred = choice.text.as_deref();
    let preferred = preferred.map(|family| installed.load(family, FontWeight::REGULAR));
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
