//! The two versions of a picture.

use crate::{
    env::Env,
    picture::{ShownPicture, decode, format_of, load},
};
use egui::{Rect, Slider, Ui, pos2, vec2};
use gitgrs_git::{FileChange, FileVersion, Repository};
use gitgrs_picture::{Bitmap, Format, Picture};
use gitgrs_worker::{Cancel, Task};
use layout::{CONTROLS, Extents, SLIDER, Side};
use std::{
    convert::Infallible,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

mod layout;
mod paint;

const BUTTON_WIDTH: f32 = 112.0;
const SLIDER_WIDTH: f32 = 200.0;

/// How two pictures are compared.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Mode {
    #[default]
    SideBySide,
    /// The old one left of a line, and the new one right of it.
    Slider,
    /// One through the other.
    Overlay,
    Difference,
}

const MODES: [(Mode, &str); 4] = [
    (Mode::SideBySide, "Side by side"),
    (Mode::Slider, "Slider"),
    (Mode::Overlay, "Overlay"),
    (Mode::Difference, "Difference"),
];

/// How wide the room for the pictures is, in points, and how fine the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pane {
    pub(super) width: f32,
    pub(super) pixels_per_point: f32,
}

/// What is shown of a file that holds a picture.
pub(super) struct ImageDiff {
    /// Whether the user prefers the picture to the text that describes it.
    pub(super) is_chosen: bool,
    mode: Mode,
    /// Where the slider is, from 0 to 1.
    share: f32,
    versions: Option<Versions>,
    reading: Option<Task<Option<Versions>, Infallible>>,
    /// Whether the file may have changed since it was read.
    is_outdated: bool,
    difference: Difference,
}

struct Versions {
    old: Option<Version>,
    new: Option<Version>,
    /// Tells these bytes from others.
    fingerprint: u64,
}

/// One of the pictures.
enum Version {
    Shown(Box<ShownPicture>),
    /// It was decoded once and has to be again. This is its size.
    Released(u32, u32),
    /// Why it cannot be shown.
    Failed(String),
}

/// What differs between the two pictures, once the user has asked for it.
enum Difference {
    Unread,
    Reading(Task<Picture, String>),
    Shown(Box<ShownPicture>),
    Failed(String),
}

impl Default for ImageDiff {
    fn default() -> Self {
        Self {
            is_chosen: false,
            mode: Mode::default(),
            share: 0.5,
            versions: None,
            reading: None,
            is_outdated: false,
            difference: Difference::Unread,
        }
    }
}

impl Version {
    fn new(bytes: Result<Vec<u8>, String>, format: Format) -> Self {
        let bitmap = bytes.and_then(|bytes| decode(&bytes, format));
        match bitmap {
            Ok(bitmap) => Self::Shown(Box::new(ShownPicture::new(bitmap.into()))),
            Err(reason) => Self::Failed(reason),
        }
    }

    fn release(&mut self) {
        if let Self::Shown(shown) = self {
            let (width, height) = shown.size();
            *self = Self::Released(width, height);
        }
    }

    fn side(&self) -> Side {
        match self {
            Self::Shown(shown) => {
                let (width, height) = shown.size();
                Side::Picture(width, height)
            }
            Self::Released(width, height) => Side::Picture(*width, *height),
            Self::Failed(_) => Side::Failure,
        }
    }
}

impl Versions {
    /// Read and decode both versions. There is nothing to return if they are the `known` ones.
    fn read(
        repository: &Repository,
        change: &FileChange,
        known: Option<u64>,
        cancel: &Cancel,
    ) -> Option<Self> {
        let format = format_of(change)?;
        let load = |version: &Option<FileVersion>| {
            let version = version.as_ref().filter(|_| !cancel.is_cancelled())?;
            Some(load(repository, version))
        };
        let (old, new) = (load(&change.old), load(&change.new));
        let mut hasher = DefaultHasher::new();
        (&old, &new).hash(&mut hasher);
        let fingerprint = hasher.finish();
        if known == Some(fingerprint) || cancel.is_cancelled() {
            return None;
        }
        let decode = |bytes| Version::new(bytes, format);
        Some(Self {
            old: old.map(decode),
            new: new.map(decode),
            fingerprint,
        })
    }

    fn both(&self) -> impl Iterator<Item = &Version> {
        self.old.iter().chain(&self.new)
    }

    fn is_released(&self) -> bool {
        self.both()
            .any(|version| matches!(version, Version::Released(..)))
    }

    fn extents(&self) -> Extents {
        Extents {
            old: self.old.as_ref().map(Version::side),
            new: self.new.as_ref().map(Version::side),
        }
    }
}

/// Compare the pixels of both versions.
fn subtract(
    repository: &Repository,
    change: &FileChange,
    cancel: &Cancel,
) -> Result<Picture, String> {
    let read = |version: &Option<FileVersion>| -> Result<Bitmap, String> {
        let gone = || "There is only one picture.".to_owned();
        let version = version.as_ref().ok_or_else(gone)?;
        let format = format_of(change).ok_or_else(gone)?;
        decode(&load(repository, version)?, format)
    };
    let old = read(&change.old)?;
    if cancel.is_cancelled() {
        return Err("Cancelled.".to_owned());
    }
    let difference = old.difference(&read(&change.new)?);
    difference
        .map(Picture::from)
        .map_err(|error| error.to_string())
}

impl ImageDiff {
    /// Look whether the file is another one by now, the next time that it is seen.
    pub(super) fn doubt(&mut self) {
        self.is_outdated = true;
    }

    /// Give back the memory of the pictures, which are decoded again when they are next seen.
    pub(super) fn release(&mut self) {
        self.difference = Difference::Unread;
        let Some(versions) = &mut self.versions else {
            return;
        };
        for version in versions.old.iter_mut().chain(&mut versions.new) {
            version.release();
        }
    }

    /// Whether it is known what there is to show.
    pub(super) fn is_known(&self) -> bool {
        self.versions.is_some()
    }

    pub(super) fn is_loaded(&self) -> bool {
        let versions = self.versions.as_ref();
        versions.is_some_and(|versions| !versions.is_released())
    }

    /// Start to read what is missing, and take over what has been read.
    pub(super) fn poll(
        &mut self,
        env: &Env<'_>,
        repository: &Repository,
        change: &Arc<FileChange>,
    ) {
        if let Some(result) = self.reading.as_mut().and_then(Task::poll) {
            self.reading = None;
            self.take_over(result.map_err(|failure| failure.to_string()));
        }
        let is_loaded = self.is_loaded();
        if self.reading.is_none() && (self.is_outdated || !is_loaded) {
            self.is_outdated = false;
            let known = self.versions.as_ref().filter(|_| is_loaded);
            let known = known.map(|versions| versions.fingerprint);
            let (repository, change) = (repository.clone(), Arc::clone(change));
            let job = move |cancel: &Cancel, _: &_| {
                Ok(Versions::read(&repository, &change, known, cancel))
            };
            self.reading = Some(env.spawner.spawn(job));
        }
        if self.mode() == Mode::Difference {
            self.poll_difference(env, repository, change);
        }
    }

    fn take_over(&mut self, result: Result<Option<Versions>, String>) {
        match result {
            Ok(None) => return,
            Ok(Some(versions)) => self.versions = Some(versions),
            Err(reason) => {
                self.versions = Some(Versions {
                    old: None,
                    new: Some(Version::Failed(reason)),
                    fingerprint: 0,
                });
            }
        }
        self.difference = Difference::Unread;
    }

    fn poll_difference(
        &mut self,
        env: &Env<'_>,
        repository: &Repository,
        change: &Arc<FileChange>,
    ) {
        match &mut self.difference {
            Difference::Unread => {
                let (repository, change) = (repository.clone(), Arc::clone(change));
                let job = move |cancel: &Cancel, _: &_| subtract(&repository, &change, cancel);
                self.difference = Difference::Reading(env.spawner.spawn(job));
            }
            Difference::Reading(task) => match task.poll() {
                None => {}
                Some(Ok(picture)) => {
                    let shown = ShownPicture::new(picture);
                    self.difference = Difference::Shown(Box::new(shown));
                }
                Some(Err(failure)) => self.difference = Difference::Failed(failure.to_string()),
            },
            Difference::Shown(_) | Difference::Failed(_) => {}
        }
    }

    fn extents(&self) -> Extents {
        let versions = self.versions.as_ref();
        versions.map(Versions::extents).unwrap_or_default()
    }

    /// The mode that is shown, which is the only possible one if there are no two pictures.
    fn mode(&self) -> Mode {
        if self.extents().can_compare() {
            self.mode
        } else {
            Mode::SideBySide
        }
    }

    /// The height of everything, or nothing until the pictures have been read.
    pub(super) fn height(&self, pane: Pane) -> Option<u64> {
        self.versions.as_ref()?;
        Some(self.extents().height(self.mode(), pane))
    }

    /// Draw the pictures under the controls in `rect`.
    pub(super) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &Env<'_>) {
        if self.versions.is_none() {
            return;
        }
        let (controls, mut rest) = rect.split_top_bottom_at_y(rect.top() + CONTROLS);
        self.show_modes(ui, controls);
        if self.mode().has_slider() {
            let (slider, below) = rest.split_top_bottom_at_y(rest.top() + SLIDER);
            self.show_slider(ui, slider);
            rest = below;
        }
        self.paint(ui, rest, env.theme);
    }

    fn show_modes(&mut self, ui: &mut Ui, rect: Rect) {
        let can_compare = self.extents().can_compare();
        let current = self.mode();
        #[expect(clippy::cast_precision_loss, reason = "there are only a few modes")]
        let count = MODES.len() as f32;
        let width = BUTTON_WIDTH.min(rect.width() / count);
        let mut left = rect.center().x - width * count / 2.0;
        for (mode, name) in MODES {
            let corner = pos2(left + 2.0, rect.center().y - 14.0);
            let button = Rect::from_min_size(corner, vec2(width - 4.0, 28.0));
            left += width;
            let is_possible = can_compare || mode == Mode::SideBySide;
            let clicked = ui.scope(|ui| {
                if !is_possible {
                    ui.disable();
                }
                let label = egui::Button::selectable(mode == current, name).truncate();
                ui.put(button, label).clicked()
            });
            if clicked.inner {
                self.mode = mode;
            }
        }
    }

    fn show_slider(&mut self, ui: &mut Ui, rect: Rect) {
        let size = vec2(SLIDER_WIDTH.min(rect.width()), rect.height());
        let place = Rect::from_center_size(rect.center(), size);
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = size.x;
            let slider = Slider::new(&mut self.share, 0.0..=1.0).show_value(false);
            ui.put(place, slider);
        });
    }
}

#[cfg(test)]
mod tests;
