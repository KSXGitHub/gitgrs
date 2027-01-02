//! The fonts of the system: the ones that the user chooses, and the ones that stand in
//! where a chosen font lacks a character.
//!
//! A font file is untrusted data. One that cannot be used counts as not being there.

pub(crate) use background::BackgroundFonts;
pub use description::{FontDescription, FontWeight};
pub(crate) use marks::mark_rasterizer;

use derive_more::{Display, Error};
use egui::{
    FontData, FontDefinitions,
    epaint::text::{FallbackRequest, FontInsert, FontProvider},
};
use face::{has_all, pieces_covered, read_face};
use fontdb::{Database, Family, Query, Weight};
use marks::StandInSource;
use rank::{HanRegion, Script, Spacing, rank};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    env, io,
    path::Path,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

mod background;
mod description;
mod face;
mod marks;
mod rank;

#[cfg(test)]
mod tests;

/// Shared by all windows, because reading the font directories takes a while.
static OF_SYSTEM: LazyLock<Arc<InstalledFonts>> =
    LazyLock::new(|| Arc::new(InstalledFonts::new(Database::load_system_fonts)));

/// The fonts that the program brings along. Not every family has all of them.
static BUNDLED: LazyLock<BTreeMap<String, Arc<FontData>>> =
    LazyLock::new(|| FontDefinitions::default().font_data);

/// The fonts in the font directories.
///
/// As a [`FontProvider`], it looks for a font the moment that a character without one is
/// drawn. That suits a test or a screenshot. A window looks for it on another thread, and
/// shows a box until the font is there.
pub struct InstalledFonts {
    database: Database,
    region: HanRegion,
    stand_ins: Mutex<StandIns>,
}

/// What earlier searches found.
#[derive(Default)]
struct StandIns {
    proportional: SearchedFaces,
    monospace: SearchedFaces,
}

#[derive(Default)]
struct SearchedFaces {
    found: Vec<FontInsert>,
    /// The pieces of text that no font has.
    absent: HashSet<String>,
}

/// A character that the fonts of a family lack, or a letter that none of them has with all of
/// its marks.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct Wanted {
    spacing: Spacing,
    /// The first character of the text.
    first: char,
    text: String,
}

/// Why a chosen font cannot be used.
#[derive(Debug, Display, Error)]
#[non_exhaustive]
pub enum FontError {
    #[display("The font {family} is not installed.")]
    NotInstalled { family: String },
    #[display("Cannot read the font {family}: {source}")]
    Unreadable { family: String, source: io::Error },
    #[display("The font {family} is damaged.")]
    Damaged { family: String },
}

impl InstalledFonts {
    /// The fonts of the system. The first call reads the font directories, which takes
    /// too long for a frame.
    #[must_use]
    pub fn of_system() -> Arc<Self> {
        Arc::clone(&OF_SYSTEM)
    }

    /// The fonts in a directory and the directories in it.
    #[must_use]
    pub fn in_directory(directory: &Path) -> Self {
        Self::new(|database| database.load_fonts_dir(directory))
    }

    fn new(load: impl FnOnce(&mut Database)) -> Self {
        let mut database = Database::new();
        // A file that the parser panics on hides the fonts that come after it.
        let _ = crate::panics::caught(|| load(&mut database));
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .map(env::var)
            .filter_map(Result::ok)
            .find(|value| !value.is_empty());
        Self {
            database,
            region: HanRegion::of_locale(locale.as_deref().unwrap_or_default()),
            stand_ins: Mutex::default(),
        }
    }

    /// The names of the families whose characters are all of one width, sorted.
    #[must_use]
    pub fn monospace_families(&self) -> Vec<String> {
        let names: BTreeSet<_> = self
            .database
            .faces()
            .filter(|face| face.monospaced)
            .filter_map(|face| face.families.first())
            .map(|(name, _)| name)
            .collect();
        names.into_iter().cloned().collect()
    }

    /// Load the upright face of a family whose weight is the closest to the wanted one.
    ///
    /// `sans`, `serif` and `monospace` are the families that the system is set to.
    pub fn load(&self, family: &str, weight: FontWeight) -> Result<FontData, FontError> {
        let name = || family.to_owned();
        let families = [match family.to_lowercase().as_str() {
            "sans" | "sans-serif" | "sans serif" => Family::SansSerif,
            "serif" => Family::Serif,
            "mono" | "monospace" => Family::Monospace,
            _ => Family::Name(family),
        }];
        let query = Query {
            families: &families,
            weight: Weight(weight.0),
            ..Query::default()
        };
        let face = self
            .database
            .query(&query)
            .and_then(|id| self.database.face(id))
            .ok_or_else(|| FontError::NotInstalled { family: name() })?;
        let source_error = |source| FontError::Unreadable {
            family: name(),
            source,
        };
        read_face(face, weight, 'a')
            .map_err(source_error)?
            .ok_or_else(|| FontError::Damaged { family: name() })
    }

    /// Find fonts for characters and letters. Returns whether any of them has one now.
    fn search(&self, wanted: &BTreeSet<Wanted>) -> bool {
        let mut has_found = false;
        for spacing in [Spacing::Proportional, Spacing::Monospace] {
            for script in Script::ALL {
                let wanted = wanted
                    .iter()
                    .filter(|wanted| wanted.spacing == spacing)
                    .filter(|wanted| Script::of(wanted.first) == script)
                    .collect();
                has_found |= self.search_script(wanted, script, spacing);
            }
        }
        has_found
    }

    /// Go through the faces once, from the best to the worst.
    fn search_script(
        &self,
        mut wanted: BTreeSet<&Wanted>,
        script: Script,
        spacing: Spacing,
    ) -> bool {
        let mut faces: Vec<_> = self.database.faces().collect();
        faces.sort_by_cached_key(|face| rank(face, script, spacing, self.region));
        let mut has_found = false;
        for face in faces {
            if wanted.is_empty() {
                break;
            }
            let covered = pieces_covered(&self.database, face.id, &wanted);
            let Some(sample) = covered.first() else {
                continue;
            };
            let Ok(Some(data)) = read_face(face, FontWeight::REGULAR, sample.first) else {
                continue;
            };
            wanted.retain(|wanted| !covered.contains(wanted));
            let name = format!("{} {:?}", face.post_script_name, face.id);
            let found = FontInsert::new(&name, data, Vec::new());
            self.stand_ins().of_mut(spacing).found.push(found);
            has_found = true;
        }
        for (name, font) in &*BUNDLED {
            let count = wanted.len();
            wanted.retain(|wanted| !has_all(font, &wanted.text));
            if wanted.len() < count {
                let name = format!("bundled {name}");
                let found = FontInsert::new(&name, font.as_ref().clone(), Vec::new());
                self.stand_ins().of_mut(spacing).found.push(found);
                has_found = true;
            }
        }
        let absent = wanted.into_iter().map(|wanted| wanted.text.clone());
        self.stand_ins().of_mut(spacing).absent.extend(absent);
        has_found
    }

    /// What earlier searches say about a text. `None` if there was none for it, and
    /// `Some(None)` if it found nothing.
    fn known(&self, wanted: &Wanted) -> Option<Option<FontInsert>> {
        let mut stand_ins = self.stand_ins();
        let faces = stand_ins.of_mut(wanted.spacing);
        let has_text = |font: &&FontInsert| has_all(&font.data, &wanted.text);
        match faces.found.iter().find(has_text) {
            Some(font) => Some(Some(font.clone())),
            None => faces.absent.contains(&wanted.text).then_some(None),
        }
    }

    fn stand_ins(&self) -> MutexGuard<'_, StandIns> {
        self.stand_ins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl StandIns {
    fn of_mut(&mut self, spacing: Spacing) -> &mut SearchedFaces {
        match spacing {
            Spacing::Proportional => &mut self.proportional,
            Spacing::Monospace => &mut self.monospace,
        }
    }
}

impl Wanted {
    /// `None` for an empty text.
    fn new(text: &str, spacing: Spacing) -> Option<Self> {
        Some(Self {
            spacing,
            first: text.chars().next()?,
            text: text.to_owned(),
        })
    }

    fn character(request: &FallbackRequest<'_>) -> Option<Self> {
        let character = request.cluster.chars().next()?;
        Self::new(&String::from(character), Spacing::of(request.family))
    }
}

impl StandInSource for InstalledFonts {
    fn stand_in(&self, wanted: Wanted) -> Option<FontInsert> {
        self.known(&wanted).unwrap_or_else(|| {
            self.search(&BTreeSet::from([wanted.clone()]));
            self.known(&wanted).flatten()
        })
    }
}

impl FontProvider for InstalledFonts {
    fn font_for(&self, request: &FallbackRequest<'_>) -> Option<FontInsert> {
        self.stand_in(Wanted::character(request)?)
    }
}
