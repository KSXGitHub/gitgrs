use crate::{
    PixelRect, PixelSize,
    pixel::Pixel,
    scene::{Command, Projection, Scene, Shape},
    texture::TextureStore,
};
use egui::{
    ClippedPrimitive, Color32, Rect, TextureOptions, TexturesDelta,
    epaint::{ColorImage, ImageDelta, Mesh, Primitive, Vertex},
    pos2, vec2,
};
use pretty_assertions::assert_eq;

const ATLAS: [usize; 2] = [32, 64];

fn commands(mesh: Mesh) -> Vec<Command> {
    let mut store = TextureStore::default();
    let mut textures = TexturesDelta::default();
    let atlas = ColorImage::filled(ATLAS, Color32::WHITE);
    let delta = ImageDelta::full(atlas, TextureOptions::LINEAR);
    textures.push(mesh.texture_id, delta);
    store.apply(&mut textures);
    let primitive = ClippedPrimitive {
        clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(50.0, 50.0)),
        primitive: Primitive::Mesh(mesh),
    };
    let mut scene = Scene::default();
    let projection = Projection {
        pixels_per_point: 2.0,
        canvas: PixelSize::new(90, 200).into(),
    };
    scene.rebuild(&[primitive], &store, projection);
    scene.commands().to_vec()
}

fn glyph(position: egui::Pos2, size: egui::Vec2) -> Mesh {
    let uv = Rect::from_min_max(pos2(0.25, 0.25), pos2(0.5, 0.5));
    let mut mesh = Mesh::default();
    mesh.add_rect_with_uv(Rect::from_min_size(position, size), uv, Color32::GREEN);
    mesh
}

#[test]
fn a_rectangle_of_one_color_is_one_fill() {
    let mut mesh = Mesh::default();
    let rect = Rect::from_min_max(pos2(-3.0, 1.0), pos2(4.0, 300.0));
    mesh.add_colored_rect(rect, Color32::GREEN);
    let commands = commands(mesh);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].shape, Shape::Fill(Pixel::from(Color32::GREEN)));
    let clipped = PixelRect {
        left: 0,
        top: 2,
        right: 8,
        bottom: 100,
    };
    assert_eq!(commands[0].area, clipped);
}

#[test]
fn a_glyph_at_its_own_size_is_copied() {
    let commands = commands(glyph(pos2(10.0, 3.0), vec2(4.0, 8.0)));
    assert_eq!(commands.len(), 1);
    let Shape::Blit { origin, tint, .. } = commands[0].shape else {
        panic!("{:?} is no copy", commands[0]);
    };
    assert_eq!(origin, [8 - 20, 16 - 6]);
    assert_eq!(tint, Pixel::from(Color32::GREEN));
}

#[test]
fn a_glyph_that_is_stretched_or_off_the_grid_is_filtered() {
    for (position, size) in [
        (pos2(10.0, 3.0), vec2(5.0, 8.0)),
        (pos2(10.0, 3.0), vec2(4.0, 7.0)),
        (pos2(10.2, 3.0), vec2(4.0, 8.0)),
    ] {
        let shapes = commands(glyph(position, size));
        let are_triangles = shapes
            .iter()
            .all(|command| matches!(command.shape, Shape::Triangle { .. }));
        assert_eq!((shapes.len(), are_triangles), (2, true));
    }
}

#[test]
fn a_glyph_between_texels_or_outside_of_the_atlas_is_filtered() {
    for left in [0.25 + 0.5 / 32.0, 1.0, -0.25] {
        let mut mesh = glyph(pos2(10.0, 3.0), vec2(4.0, 8.0));
        for vertex in &mut mesh.vertices {
            vertex.uv.x += left - 0.25;
        }
        let shapes = commands(mesh);
        let is_triangle = |command: &Command| matches!(command.shape, Shape::Triangle { .. });
        assert!(shapes.iter().all(is_triangle), "{left}: {shapes:?}");
    }
}

/// It needs no texture then, which is faster.
#[test]
fn a_triangle_that_shows_one_texel_has_one_colour() {
    let (one, other) = (pos2(0.25, 0.25), pos2(0.5, 0.5));
    for (texels, has_texture) in [
        ([one, one, one], false),
        ([other, one, one], true),
        ([one, other, one], true),
        ([one, one, other], true),
    ] {
        let mut mesh = Mesh::default();
        let corners = [pos2(1.0, 1.0), pos2(9.0, 1.0), pos2(1.0, 9.0)];
        for (pos, uv) in corners.into_iter().zip(texels) {
            let color = Color32::RED;
            mesh.vertices.push(Vertex { pos, uv, color });
        }
        mesh.add_triangle(0, 1, 2);
        let shapes = commands(mesh);
        let Shape::Triangle { texture, .. } = &shapes[0].shape else {
            panic!("{shapes:?}");
        };
        assert_eq!(texture.is_some(), has_texture, "{texels:?}");
    }
}

#[test]
fn what_cannot_be_seen_is_left_out() {
    let mut mesh = Mesh::default();
    let in_sight = Rect::from_min_max(pos2(1.0, 1.0), pos2(9.0, 9.0));
    let out_of_sight = in_sight.translate(vec2(50.0, 0.0));
    let between_centres = Rect::from_min_max(pos2(1.3, 1.0), pos2(1.7, 9.0));
    mesh.add_colored_rect(in_sight, Color32::TRANSPARENT);
    mesh.add_colored_rect(out_of_sight, Color32::RED);
    mesh.add_colored_rect(between_centres, Color32::RED);
    mesh.append(glyph(pos2(60.0, 3.0), vec2(4.0, 8.0)));
    assert_eq!(commands(mesh).len(), 0);
}

#[test]
fn a_triangle_with_a_vertex_at_infinity_is_left_out() {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(pos2(1.0, 1.0), Color32::RED);
    mesh.colored_vertex(pos2(f32::INFINITY, 1.0), Color32::RED);
    mesh.colored_vertex(pos2(1.0, 9.0), Color32::RED);
    mesh.colored_vertex(pos2(9.0, 9.0), Color32::RED);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    assert_eq!(commands(mesh).len(), 1);
}
