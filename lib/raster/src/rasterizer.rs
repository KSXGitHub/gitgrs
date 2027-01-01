use crate::{
    Canvas, PixelRect, PixelSize,
    fingerprint::Fingerprint,
    painting::Painting,
    pixel::Pixel,
    scene::{self, Projection, Scene},
    texture::TextureStore,
    tiles::TileGrid,
};
use egui::{ClippedPrimitive, Color32, TexturesDelta};
use std::{num::NonZeroUsize, thread};

/// More threads than this wait for memory rather than paint faster.
const MOST_THREADS: NonZeroUsize = NonZeroUsize::MIN.saturating_add(3);

/// What a frame of egui consists of.
#[derive(Debug)]
pub struct Frame<'output> {
    /// The change since the last frame, which egui reports once.
    pub textures: TexturesDelta,
    pub primitives: &'output [ClippedPrimitive],
    pub pixels_per_point: f32,
    /// The colour under everything else.
    pub background: Color32,
}

/// A canvas and what it takes to paint egui's next frame on it.
///
/// Painting callbacks are ignored, and so is the mipmap mode of a texture.
#[derive(Debug)]
pub struct Rasterizer {
    canvas: Canvas,
    textures: TextureStore,
    scene: Scene,
    tiles: TileGrid,
    threads: NonZeroUsize,
    /// What the canvas shows. Nothing if it has to be painted anew.
    shown: Option<Fingerprint>,
}

impl Frame<'_> {
    /// A hash of everything but the textures.
    fn fingerprint(&self) -> Fingerprint {
        let settings = Fingerprint::EMPTY
            .with(u64::from(self.pixels_per_point.to_bits()))
            .with(u64::from(Pixel::from(self.background).bits()));
        self.primitives.iter().fold(settings, |so_far, primitive| {
            scene::add_primitive(so_far, primitive)
        })
    }
}

impl Rasterizer {
    /// The canvas is empty if none of this size can be had.
    #[must_use]
    pub fn new(size: PixelSize) -> Self {
        let threads = thread::available_parallelism()
            .unwrap_or(NonZeroUsize::MIN)
            .min(MOST_THREADS);
        let canvas = Canvas::new(size).unwrap_or_default();
        Self {
            tiles: TileGrid::new(canvas.size()),
            canvas,
            textures: TextureStore::default(),
            scene: Scene::default(),
            threads,
            shown: None,
        }
    }

    /// Paint with this many threads instead of as many as the machine suggests.
    #[must_use]
    pub fn with_threads(mut self, threads: NonZeroUsize) -> Self {
        self.threads = threads;
        self
    }

    #[must_use]
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    /// Change the size of the canvas, and lose what it shows, until the next frame. The
    /// canvas stays as it is if none of this size can be had.
    pub fn resize(&mut self, size: PixelSize) {
        if size == self.canvas.size() {
            return;
        }
        if let Some(canvas) = Canvas::new(size) {
            self.canvas = canvas;
            self.tiles = TileGrid::new(size);
            self.shown = None;
        }
    }

    /// Paint a frame and return the areas of the canvas that it changed.
    ///
    /// The areas do not overlap. The first frame on a canvas changes all of it.
    pub fn paint(&mut self, mut frame: Frame<'_>) -> Vec<PixelRect> {
        let fingerprint = Some(frame.fingerprint());
        if frame.textures.is_empty() && fingerprint == self.shown {
            return Vec::new();
        }
        self.textures.apply(&mut frame.textures);
        let projection = Projection {
            pixels_per_point: frame.pixels_per_point,
            canvas: self.canvas.size().into(),
        };
        self.scene
            .rebuild(frame.primitives, &self.textures, projection);
        let textures: Vec<_> = self
            .scene
            .textures()
            .iter()
            .filter_map(|id| self.textures.get(*id))
            .collect();
        let painting = Painting {
            background: frame.background.into(),
            commands: self.scene.commands(),
            textures: &textures,
        };
        let damage = self.tiles.repaint(&mut self.canvas, painting, self.threads);
        self.textures.free(&mut frame.textures);
        self.shown = fingerprint;
        damage
    }
}
