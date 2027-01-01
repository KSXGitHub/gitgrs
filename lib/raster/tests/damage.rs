//! Whether repainting only what changed ends in the same picture.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

mod common;

use common::{
    BACKGROUND, differences, paint, rasterizer,
    scenes::{self, ATLAS, PHOTO, unclipped},
};
use egui::{
    Color32, Rect, TextureOptions, TexturesDelta,
    epaint::{ClippedPrimitive, ColorImage, ImageDelta, Mesh, Vertex},
    pos2, vec2,
};
use gitgrs_raster::{Frame, PixelRect, PixelSize, Rasterizer};
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use std::num::NonZeroUsize;

const SIZE: PixelSize = PixelSize {
    width: 200,
    height: 150,
};

fn linear_textures() -> TexturesDelta {
    scenes::textures(TextureOptions::LINEAR)
}

fn square(left: f32, top: f32, color: Color32) -> ClippedPrimitive {
    let mut mesh = Mesh::default();
    mesh.add_colored_rect(
        Rect::from_min_size(pos2(left, top), vec2(10.0, 10.0)),
        color,
    );
    unclipped(mesh)
}

fn is_damaged(damage: &[PixelRect], column: u16, row: u16) -> bool {
    damage
        .iter()
        .filter(|area| area.columns().contains(&column))
        .map(|area| area.rows())
        .any(|rows| rows.contains(&row))
}

proptest! {
    #[test]
    fn a_later_frame_looks_as_if_it_were_the_first(
        shared in scenes::primitives(0..4),
        before in scenes::primitives(0..4),
        after in scenes::primitives(0..4),
        change in scenes::change(),
    ) {
        let before = [shared.clone(), before].concat();
        let mut shared = shared;
        if let Some(first) = shared.first_mut() {
            change.apply(first);
        }
        let after = [shared, after].concat();
        let mut incremental = rasterizer(SIZE);
        paint(&mut incremental, linear_textures(), &before);
        let old = incremental.canvas().clone();
        let damage = paint(&mut incremental, TexturesDelta::default(), &after);
        let mut fresh = rasterizer(SIZE);
        paint(&mut fresh, linear_textures(), &after);

        prop_assert_eq!(differences(incremental.canvas(), fresh.canvas()), []);
        for (column, row) in differences(&old, incremental.canvas()) {
            prop_assert!(is_damaged(&damage, column, row), "({column}, {row}) changed unreported");
        }
    }

    #[test]
    fn the_number_of_threads_changes_nothing(primitives in scenes::primitives(1..8)) {
        let size = PixelSize::new(900, 700);
        let paint_with = |threads| {
            let threads = NonZeroUsize::new(threads).unwrap();
            let mut rasterizer = Rasterizer::new(size).with_threads(threads);
            let damage = paint(&mut rasterizer, linear_textures(), &primitives);
            (damage, rasterizer.canvas().clone())
        };
        prop_assert!(paint_with(1) == paint_with(5));
    }
}

#[test]
fn the_first_frame_changes_everything_and_the_same_one_again_nothing() {
    let mut rasterizer = rasterizer(SIZE);
    let primitives = [square(5.0, 5.0, Color32::RED)];
    let first = paint(&mut rasterizer, linear_textures(), &primitives);
    assert_eq!(first, [PixelRect::from(SIZE)]);
    let second = paint(&mut rasterizer, TexturesDelta::default(), &primitives);
    assert_eq!(second, []);
}

#[test]
fn a_change_reports_the_tiles_around_it() {
    let mut rasterizer = rasterizer(SIZE);
    let still = square(150.0, 100.0, Color32::GREEN);
    let moving = |left| square(left, 5.0, Color32::RED);
    paint(
        &mut rasterizer,
        linear_textures(),
        &[still.clone(), moving(5.0)],
    );
    let damage = paint(
        &mut rasterizer,
        TexturesDelta::default(),
        &[still, moving(6.0)],
    );
    let tile = PixelRect {
        left: 0,
        top: 0,
        right: 64,
        bottom: 64,
    };
    assert_eq!(damage, [tile]);
}

/// Both triangles fill one half of the same square.
#[test]
fn a_triangle_that_turns_within_its_bounds_is_painted_again() {
    let half = |corners: [[f32; 2]; 3]| {
        let mut mesh = Mesh::default();
        for [left, top] in corners {
            mesh.colored_vertex(pos2(left, top), Color32::RED);
        }
        mesh.add_triangle(0, 1, 2);
        unclipped(mesh)
    };
    let mut rasterizer = rasterizer(SIZE);
    let upper = half([[5.0, 5.0], [25.0, 5.0], [5.0, 25.0]]);
    paint(&mut rasterizer, linear_textures(), &[upper]);
    assert_eq!(rasterizer.canvas().pixel(20, 20), Some(BACKGROUND));
    let lower = half([[25.0, 25.0], [25.0, 5.0], [5.0, 25.0]]);
    paint(&mut rasterizer, TexturesDelta::default(), &[lower]);
    assert_eq!(rasterizer.canvas().pixel(20, 20), Some(Color32::RED));
    assert_eq!(rasterizer.canvas().pixel(7, 7), Some(BACKGROUND));
}

#[test]
fn one_corner_of_another_colour_is_seen() {
    for other in 0..3 {
        let mut mesh = Mesh::default();
        let corners = [[5.0, 5.0], [65.0, 5.0], [5.0, 65.0]];
        for (index, [left, top]) in corners.into_iter().enumerate() {
            let is_other = index == other;
            let colour = if is_other {
                Color32::RED
            } else {
                Color32::BLUE
            };
            mesh.colored_vertex(pos2(left, top), colour);
        }
        mesh.add_triangle(0, 1, 2);
        let mut rasterizer = rasterizer(SIZE);
        paint(&mut rasterizer, linear_textures(), &[unclipped(mesh)]);
        let near = [[6, 6], [62, 5], [5, 62]].map(|[column, row]| {
            let pixel = rasterizer.canvas().pixel(column, row).unwrap();
            pixel.r() > pixel.b()
        });
        assert_eq!(near, [0, 1, 2].map(|index| index == other));
    }
}

#[test]
fn a_new_scale_moves_everything() {
    let mut rasterizer = rasterizer(SIZE);
    let primitives = [square(5.0, 5.0, Color32::RED)];
    paint(&mut rasterizer, linear_textures(), &primitives);
    rasterizer.paint(Frame {
        textures: TexturesDelta::default(),
        primitives: &primitives,
        pixels_per_point: 2.0,
        background: BACKGROUND,
    });
    assert_eq!(rasterizer.canvas().pixel(5, 5), Some(BACKGROUND));
    assert_eq!(rasterizer.canvas().pixel(29, 29), Some(Color32::RED));
}

#[test]
fn a_new_background_changes_everything() {
    let mut rasterizer = rasterizer(SIZE);
    paint(&mut rasterizer, linear_textures(), &[]);
    let damage = rasterizer.paint(Frame {
        textures: TexturesDelta::default(),
        primitives: &[],
        pixels_per_point: 1.0,
        background: Color32::WHITE,
    });
    assert_eq!(damage, [PixelRect::from(SIZE)]);
    assert_eq!(rasterizer.canvas().pixel(199, 149), Some(Color32::WHITE));
}

#[test]
fn resizing_starts_over() {
    let mut rasterizer = rasterizer(SIZE);
    let primitives = [square(5.0, 5.0, Color32::RED)];
    paint(&mut rasterizer, linear_textures(), &primitives);
    let larger = PixelSize::new(300, 170);
    rasterizer.resize(larger);
    let damage = paint(&mut rasterizer, TexturesDelta::default(), &primitives);
    assert_eq!(damage, [PixelRect::from(larger)]);
    assert_eq!(rasterizer.canvas().size(), larger);
    assert_eq!(rasterizer.canvas().pixel(7, 7), Some(Color32::RED));
    assert_eq!(rasterizer.canvas().pixel(299, 169), Some(BACKGROUND));
    assert_eq!(rasterizer.canvas().bytes().len(), 4 * 300 * 170);
}

#[test]
fn resizing_to_the_same_size_keeps_the_picture() {
    let mut rasterizer = rasterizer(SIZE);
    paint(&mut rasterizer, linear_textures(), &[]);
    rasterizer.resize(SIZE);
    assert_eq!(paint(&mut rasterizer, TexturesDelta::default(), &[]), []);
}

const TOO_LARGE: PixelSize = PixelSize {
    width: u16::MAX,
    height: u16::MAX,
};

#[test]
fn a_size_that_cannot_be_had_keeps_the_picture() {
    let mut rasterizer = rasterizer(SIZE);
    paint(&mut rasterizer, linear_textures(), &[]);
    rasterizer.resize(TOO_LARGE);
    assert_eq!(rasterizer.canvas().size(), SIZE);
    assert_eq!(paint(&mut rasterizer, TexturesDelta::default(), &[]), []);
}

#[test]
fn a_rasterizer_that_begins_too_large_paints_once_it_is_smaller() {
    let mut rasterizer = rasterizer(TOO_LARGE);
    let primitives = [square(5.0, 5.0, Color32::RED)];
    assert_eq!(paint(&mut rasterizer, linear_textures(), &primitives), []);
    rasterizer.resize(SIZE);
    paint(&mut rasterizer, TexturesDelta::default(), &primitives);
    assert_eq!(rasterizer.canvas().pixel(7, 7), Some(Color32::RED));
}

#[test]
fn an_empty_canvas_has_nothing_to_paint() {
    for size in [
        PixelSize::new(0, 0),
        PixelSize::new(0, 9),
        PixelSize::new(9, 0),
    ] {
        let mut rasterizer = rasterizer(size);
        let primitives = [square(0.0, 0.0, Color32::RED)];
        assert_eq!(paint(&mut rasterizer, linear_textures(), &primitives), []);
        assert_eq!(rasterizer.canvas().bytes(), [0_u8; 0]);
    }
}

/// The whole photo at its own size, in a corner of the canvas.
fn photo_at(left: f32, top: f32) -> ClippedPrimitive {
    let mut mesh = Mesh::with_texture(PHOTO);
    let area = Rect::from_min_size(pos2(left, top), vec2(5.0, 7.0));
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    mesh.add_rect_with_uv(area, whole, Color32::WHITE);
    unclipped(mesh)
}

fn change(id: egui::TextureId, delta: ImageDelta) -> TexturesDelta {
    let mut textures = TexturesDelta::default();
    textures.push(id, delta);
    textures
}

#[test]
fn changing_part_of_a_texture_repaints_what_shows_it() {
    let mut rasterizer = rasterizer(SIZE);
    let primitives = [photo_at(10.0, 10.0), square(100.0, 100.0, Color32::RED)];
    paint(&mut rasterizer, linear_textures(), &primitives);
    let before = rasterizer.canvas().clone();
    let patch = ColorImage::filled([2, 1], Color32::GOLD);
    let delta = ImageDelta::partial([3, 6], patch, TextureOptions::LINEAR);
    let damage = paint(&mut rasterizer, change(PHOTO, delta), &primitives);
    assert_eq!(damage.len(), 1);
    assert!(!is_damaged(&damage, 100, 100));
    let canvas = rasterizer.canvas();
    assert_eq!(canvas.pixel(13, 16), Some(Color32::GOLD));
    assert_eq!(canvas.pixel(14, 16), Some(Color32::GOLD));
    assert_eq!(differences(&before, canvas), [(13, 16), (14, 16)]);
}

#[test]
fn changing_the_filters_of_a_texture_repaints_what_shows_it() {
    use egui::TextureFilter::{Linear, Nearest};
    let photo = |scale: f32| {
        let mut mesh = Mesh::with_texture(PHOTO);
        let area = Rect::from_min_size(pos2(3.0, 4.0), scale * vec2(5.0, 7.0));
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        mesh.add_rect_with_uv(area, whole, Color32::WHITE);
        [unclipped(mesh)]
    };
    let filters = |magnification, minification| TextureOptions {
        magnification,
        minification,
        ..TextureOptions::LINEAR
    };
    for (scale, changed) in [
        (4.0, filters(Nearest, Linear)),
        (0.6, filters(Linear, Nearest)),
    ] {
        let mut rasterizer = rasterizer(SIZE);
        paint(&mut rasterizer, linear_textures(), &photo(scale));
        let before = rasterizer.canvas().clone();
        // A patch brings its options along, however small it is.
        let patch = ColorImage::filled([0, 0], Color32::WHITE);
        let delta = ImageDelta::partial([0, 0], patch, changed);
        paint(&mut rasterizer, change(PHOTO, delta), &photo(scale));
        assert_ne!(differences(&before, rasterizer.canvas()), [], "{scale}");
    }
}

#[test]
fn a_change_elsewhere_in_the_atlas_repaints_nothing() {
    let mut rasterizer = rasterizer(SIZE);
    let large = ColorImage::filled([256, 256], Color32::WHITE);
    let textures = change(ATLAS, ImageDelta::full(large, TextureOptions::LINEAR));
    let primitives = [square(5.0, 5.0, Color32::RED)];
    paint(&mut rasterizer, textures, &primitives);
    let glyph = ColorImage::filled([9, 9], Color32::from_white_alpha(7));
    let delta = ImageDelta::partial([200, 200], glyph, TextureOptions::LINEAR);
    let damage = paint(&mut rasterizer, change(ATLAS, delta), &primitives);
    assert_eq!(damage, []);
}

/// A triangle that shows a texture from (0.5, 0.5) to (1, 1), one texel for each pixel. Its
/// right angle is the corner `right_angle`, so that each corner can be the extreme one.
fn half_of_a_picture(right_angle: usize) -> ClippedPrimitive {
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let mut mesh = Mesh::with_texture(PHOTO);
    for step in [3, 0, 1] {
        let (right, down) = corners[(right_angle + step) % 4];
        mesh.vertices.push(Vertex {
            pos: pos2(64.0 * right, 64.0 * down),
            uv: pos2(0.5 + right / 2.0, 0.5 + down / 2.0),
            color: Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    unclipped(mesh)
}

#[test]
fn a_triangle_is_painted_again_if_a_texel_in_it_changes_and_not_for_one_far_away() {
    for right_angle in 0..4 {
        let mut rasterizer = rasterizer(SIZE);
        let picture = ColorImage::filled([128, 128], Color32::WHITE);
        let whole = ImageDelta::full(picture, TextureOptions::NEAREST);
        let primitives = [half_of_a_picture(right_angle)];
        paint(&mut rasterizer, change(PHOTO, whole), &primitives);
        let mut dot = |position| {
            let dot = ColorImage::filled([3, 3], Color32::GOLD);
            let delta = ImageDelta::partial(position, dot, TextureOptions::NEAREST);
            paint(&mut rasterizer, change(PHOTO, delta), &primitives).len()
        };
        assert_eq!(dot([5, 5]), 0, "{right_angle}");
        let near = [[70, 70], [115, 70], [115, 115], [70, 115]];
        assert_eq!(dot(near[right_angle]), 1, "{right_angle}");
    }
}

#[test]
fn a_patch_that_sticks_out_of_its_texture_is_cut_off() {
    let mut rasterizer = rasterizer(SIZE);
    let primitives = [photo_at(0.0, 0.0)];
    paint(&mut rasterizer, linear_textures(), &primitives);
    for position in [[4, 6], [5, 0], [0, 7], [usize::MAX, usize::MAX]] {
        let patch = ColorImage::filled([3, 3], Color32::GOLD);
        let delta = ImageDelta::partial(position, patch, TextureOptions::LINEAR);
        paint(&mut rasterizer, change(PHOTO, delta), &primitives);
    }
    let canvas = rasterizer.canvas();
    assert_eq!(canvas.pixel(4, 6), Some(Color32::GOLD));
    assert_ne!(canvas.pixel(0, 0), Some(Color32::GOLD));
    assert_ne!(canvas.pixel(0, 6), Some(Color32::GOLD));
    assert_eq!(canvas.pixel(5, 6), Some(BACKGROUND));
}

#[test]
fn a_freed_texture_is_painted_once_more_and_then_gone() {
    let mut rasterizer = rasterizer(SIZE);
    let primitives = [photo_at(10.0, 10.0)];
    let mut textures = linear_textures();
    textures.free(PHOTO);
    paint(&mut rasterizer, textures, &primitives);
    assert_ne!(rasterizer.canvas().pixel(10, 10), Some(BACKGROUND));
    let moved = [photo_at(11.0, 10.0)];
    paint(&mut rasterizer, TexturesDelta::default(), &moved);
    assert_eq!(rasterizer.canvas().pixel(12, 12), Some(BACKGROUND));
}

#[test]
fn a_patch_for_an_unknown_texture_is_ignored() {
    let mut rasterizer = rasterizer(SIZE);
    let patch = ColorImage::filled([1, 1], Color32::GOLD);
    let delta = ImageDelta::partial([0, 0], patch, TextureOptions::LINEAR);
    paint(&mut rasterizer, change(PHOTO, delta), &[photo_at(0.0, 0.0)]);
    assert_eq!(rasterizer.canvas().pixel(0, 0), Some(BACKGROUND));
}
