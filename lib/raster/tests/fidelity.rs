//! Whether the pixels are the ones that egui's own painters would show.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

mod common;

use common::{
    BACKGROUND, paint, rasterizer,
    reference::Reference,
    scenes::{self, unclipped},
};
use egui::{
    Color32, Context, RawInput, Rect, TextureOptions,
    epaint::{ClippedPrimitive, Mesh, PaintCallback, Primitive, Vertex},
    pos2, vec2,
};
use gitgrs_raster::{Frame, PixelRect, PixelSize, Rasterizer};
use pretty_assertions::assert_eq;
use proptest::{prelude::*, strategy::Union};
use std::sync::Arc;

proptest! {
    #[test]
    fn a_frame_looks_as_the_definition_says(
        primitives in scenes::primitives(1..8),
        options in scenes::options(),
        pixels_per_point in scenes::pixels_per_point(),
        width in 1..90_u16,
        height in 1..90_u16,
    ) {
        let size = PixelSize::new(width, height);
        let mut rasterizer = rasterizer(size);
        rasterizer.paint(Frame {
            textures: scenes::textures(options),
            primitives: &primitives,
            pixels_per_point,
            background: BACKGROUND,
        });
        let textures = scenes::textures(options);
        Reference::paint(size, textures, &primitives, pixels_per_point, BACKGROUND)
            .assert_matches(rasterizer.canvas());
    }

    /// Triangles around a shared point, as the fill of a convex shape is cut up.
    #[test]
    fn triangles_that_share_edges_leave_no_gap_and_no_overlap(
        x in 8.0..56.0_f32,
        y in 8.0..56.0_f32,
        cuts in proptest::collection::vec((0..4_u8, 0.0..1.0_f32), 0..12),
        color in scenes::color(),
    ) {
        let size = PixelSize::new(64, 64);
        let mut rim: Vec<f32> = cuts
            .into_iter()
            .map(|(side, along)| f32::from(side) + along)
            .chain([0.0, 1.0, 2.0, 3.0])
            .collect();
        rim.sort_by(f32::total_cmp);
        let mut mesh = Mesh::default();
        mesh.colored_vertex(pos2(x, y), color);
        for position in &rim {
            mesh.colored_vertex(on_the_rim(*position, 64.0), color);
        }
        let corners = u32::try_from(rim.len()).unwrap();
        for corner in 0..corners {
            mesh.add_triangle(0, corner + 1, (corner + 1) % corners + 1);
        }
        let mut whole = Mesh::default();
        whole.add_colored_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(64.0, 64.0)), color);

        let mut in_pieces = rasterizer(size);
        let textures = scenes::textures(TextureOptions::LINEAR);
        paint(&mut in_pieces, textures, &[unclipped(mesh)]);
        let mut at_once = rasterizer(size);
        let textures = scenes::textures(TextureOptions::LINEAR);
        paint(&mut at_once, textures, &[unclipped(whole)]);
        prop_assert_eq!(common::differences(in_pieces.canvas(), at_once.canvas()), []);
    }

    #[test]
    fn no_coordinate_is_too_strange(
        numbers in proptest::collection::vec(scenes::any_number(), 12..60),
        clip in [scenes::any_number(), scenes::any_number(), scenes::any_number(), scenes::any_number()],
        pixels_per_point in Union::new([Just(1.0).boxed(), scenes::any_number().boxed()]),
        color in scenes::color(),
    ) {
        let (vertices, _) = numbers.as_chunks::<4>();
        let vertices: Vec<_> = vertices
            .iter()
            .map(|[x, y, u, v]| Vertex { pos: pos2(*x, *y), uv: pos2(*u, *v), color })
            .collect();
        let count = u32::try_from(vertices.len()).unwrap();
        let mesh = Mesh {
            // The last two triangles refer to a vertex that does not exist.
            indices: (0..count * 2 + 2).map(|index| index * 7 % (count + 1)).collect(),
            vertices,
            texture_id: scenes::PHOTO,
        };
        let [left, top, right, bottom] = clip;
        let clip = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
        rasterizer(PixelSize::new(33, 21)).paint(Frame {
            textures: scenes::textures(TextureOptions::LINEAR_REPEAT),
            primitives: &[scenes::clipped(clip, mesh.clone()), unclipped(mesh)],
            pixels_per_point,
            background: BACKGROUND,
        });
    }
}

/// A point on the outline of a square, given by a side and how far along it is.
fn on_the_rim(position: f32, length: f32) -> egui::Pos2 {
    let along = position.fract() * length;
    match position {
        ..1.0 => pos2(along, 0.0),
        ..2.0 => pos2(length, along),
        ..3.0 => pos2(length - along, length),
        _ => pos2(0.0, length - along),
    }
}

#[test]
fn a_rectangle_far_larger_than_the_canvas_covers_it() {
    for color in [
        Color32::RED,
        Color32::from_rgba_unmultiplied(9, 200, 30, 77),
    ] {
        let mut mesh = Mesh::default();
        let everything = Rect::from_min_max(pos2(-1e7, -1e7), pos2(1e7, 1e7));
        mesh.add_colored_rect(everything, color);
        let mut rasterizer = rasterizer(PixelSize::new(70, 70));
        let textures = scenes::textures(TextureOptions::LINEAR);
        paint(&mut rasterizer, textures, &[unclipped(mesh)]);
        let expected = BACKGROUND.blend(color);
        let canvas = rasterizer.canvas();
        let colors = (0..70).flat_map(|row| (0..70).map(move |column| canvas.pixel(column, row)));
        let uncovered = colors.filter(|color| *color != Some(expected)).count();
        assert_eq!(uncovered, 0, "{color:?}");
    }
}

#[test]
fn a_cleared_area_becomes_transparent() {
    let mut rasterizer = rasterizer(PixelSize::new(10, 10));
    let clear = ClippedPrimitive {
        clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(5.0, 10.0)),
        primitive: Primitive::Clear(Rect::from_min_max(pos2(2.0, 3.0), pos2(9.0, 7.0))),
    };
    let textures = scenes::textures(TextureOptions::LINEAR);
    paint(&mut rasterizer, textures, &[clear]);
    let canvas = rasterizer.canvas();
    assert_eq!(canvas.pixel(2, 3), Some(Color32::TRANSPARENT));
    assert_eq!(canvas.pixel(4, 6), Some(Color32::TRANSPARENT));
    for (column, row) in [(1, 3), (2, 2), (5, 3), (4, 7)] {
        assert_eq!(canvas.pixel(column, row), Some(BACKGROUND));
    }
}

/// A callback draws with a GPU, and there is none.
#[test]
fn a_callback_paints_nothing_and_the_rest_is_painted() {
    let everywhere = Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0));
    let callback = ClippedPrimitive {
        clip_rect: everywhere,
        primitive: Primitive::Callback(PaintCallback {
            rect: everywhere,
            callback: Arc::new(()),
        }),
    };
    let mut mesh = Mesh::default();
    mesh.add_colored_rect(everywhere.with_max_x(5.0), Color32::RED);
    let mut rasterizer = rasterizer(PixelSize::new(10, 10));
    let textures = scenes::textures(TextureOptions::LINEAR);
    paint(&mut rasterizer, textures, &[callback, unclipped(mesh)]);
    let canvas = rasterizer.canvas();
    assert_eq!(canvas.pixel(2, 5), Some(Color32::RED));
    assert_eq!(canvas.pixel(7, 5), Some(BACKGROUND));
}

#[test]
fn a_mesh_whose_texture_is_unknown_paints_nothing() {
    let mut rasterizer = rasterizer(PixelSize::new(10, 10));
    let mut mesh = Mesh::with_texture(egui::TextureId::User(99));
    let everywhere = Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0));
    mesh.add_rect_with_uv(everywhere, everywhere, Color32::RED);
    let textures = scenes::textures(TextureOptions::LINEAR);
    paint(&mut rasterizer, textures, &[unclipped(mesh)]);
    assert_eq!(rasterizer.canvas().pixel(5, 5), Some(BACKGROUND));
}

/// The widgets of egui itself, with its text and its anti-aliased edges, at a scale
/// that puts no point on a whole pixel.
#[test]
fn a_window_of_widgets_looks_as_the_definition_says() {
    let size = PixelSize::new(300, 200);
    let context = Context::default();
    let pixels_per_point = 1.25;
    context.set_pixels_per_point(pixels_per_point);
    let input = || RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 160.0))),
        ..RawInput::default()
    };
    // The scale takes effect after the first frame.
    let mut output = context.run_ui(input(), |_| {});
    output.append(context.run_ui(input(), |ui| {
        ui.heading("Fidelity");
        ui.checkbox(&mut true, "Anti-aliased");
        ui.add(egui::Slider::new(&mut 4.0, 0.0..=9.0));
        ui.hyperlink("https://example.com");
        ui.painter().circle(
            pos2(200.0, 100.0),
            22.3,
            Color32::from_rgba_unmultiplied(200, 20, 60, 90),
            egui::Stroke::new(3.1, Color32::GREEN),
        );
    }));
    let primitives = context.tessellate(output.shapes, output.pixels_per_point);
    let expected = Reference::paint(
        size,
        output.textures_delta.clone(),
        &primitives,
        pixels_per_point,
        BACKGROUND,
    );
    let mut rasterizer = Rasterizer::new(size);
    let damage = rasterizer.paint(Frame {
        textures: output.textures_delta,
        primitives: &primitives,
        pixels_per_point,
        background: BACKGROUND,
    });
    assert_eq!(damage, [PixelRect::from(size)]);
    expected.assert_matches(rasterizer.canvas());
}
