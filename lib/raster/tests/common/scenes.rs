//! Random things to paint.

use egui::{
    ClippedPrimitive, Color32, Rect, TextureFilter, TextureId, TextureOptions, TextureWrapMode,
    TexturesDelta,
    epaint::{ColorImage, ImageDelta, Mesh, Primitive, Vertex, WHITE_UV},
    pos2,
};
use proptest::{collection::vec, prelude::*, sample::select, strategy::Union};

/// The texture that shapes without a texture of their own refer to.
pub const ATLAS: TextureId = TextureId::Managed(0);
pub const PHOTO: TextureId = TextureId::User(1);

pub const ATLAS_SIZE: usize = 16;

/// White at the top left, and a ramp of coverage below the first row.
pub fn atlas() -> ColorImage {
    let texels = (0..ATLAS_SIZE * ATLAS_SIZE).map(|index| {
        let coverage = match index {
            0 => 255,
            1..ATLAS_SIZE => 0,
            _ => u8::try_from(index).unwrap(),
        };
        Color32::from_white_alpha(coverage)
    });
    ColorImage::new([ATLAS_SIZE; 2], texels.collect())
}

pub fn photo(options: TextureOptions) -> ImageDelta {
    let texels = (0..5 * 7_u8).map(|index| {
        let alpha = 255 - index.wrapping_mul(97) % 128;
        Color32::from_rgba_unmultiplied(
            index.wrapping_mul(53),
            index.wrapping_mul(151),
            index.wrapping_mul(199),
            alpha,
        )
    });
    ImageDelta::full(ColorImage::new([5, 7], texels.collect()), options)
}

pub fn textures(options: TextureOptions) -> TexturesDelta {
    let mut textures = TexturesDelta::default();
    textures.push(ATLAS, ImageDelta::full(atlas(), TextureOptions::LINEAR));
    textures.push(PHOTO, photo(options));
    textures
}

pub fn clipped(clip_rect: Rect, mesh: Mesh) -> ClippedPrimitive {
    ClippedPrimitive {
        clip_rect,
        primitive: Primitive::Mesh(mesh),
    }
}

pub fn unclipped(mesh: Mesh) -> ClippedPrimitive {
    clipped(Rect::EVERYTHING, mesh)
}

pub fn triangle(corners: [Vertex; 3], texture: TextureId) -> Mesh {
    Mesh {
        indices: vec![0, 1, 2],
        vertices: corners.to_vec(),
        texture_id: texture,
    }
}

pub fn pixels_per_point() -> impl Strategy<Value = f32> {
    select(vec![1.0, 1.25, 2.0])
}

pub fn options() -> impl Strategy<Value = TextureOptions> {
    let filter = select(vec![TextureFilter::Nearest, TextureFilter::Linear]);
    let wrap_mode = select(vec![
        TextureWrapMode::ClampToEdge,
        TextureWrapMode::Repeat,
        TextureWrapMode::MirroredRepeat,
    ]);
    (filter.clone(), filter, wrap_mode).prop_map(|(magnification, minification, wrap_mode)| {
        TextureOptions {
            magnification,
            minification,
            wrap_mode,
            mipmap_mode: None,
        }
    })
}

/// A premultiplied colour, often opaque, and additive when its alpha is the least
/// of its channels.
pub fn color() -> impl Strategy<Value = Color32> {
    let opaque = |[red, green, blue, _]: [u8; 4]| Color32::from_rgb(red, green, blue);
    let translucent = |[red, green, blue, alpha]: [u8; 4]| {
        Color32::from_rgba_unmultiplied(red, green, blue, alpha)
    };
    let additive = |[red, green, blue, alpha]: [u8; 4]| {
        Color32::from_rgba_premultiplied(red, green, blue, alpha.min(40))
    };
    Union::new([
        any::<[u8; 4]>().prop_map(opaque).boxed(),
        any::<[u8; 4]>().prop_map(translucent).boxed(),
        any::<[u8; 4]>().prop_map(additive).boxed(),
    ])
}

/// A coordinate around a canvas, on a grid that puts many of them on the centres
/// and the sides of pixels.
pub fn coordinate() -> impl Strategy<Value = f32> {
    let on_the_grid = (-80..480_i16).prop_map(|quarters| f32::from(quarters) / 4.0);
    let anywhere = -20.0..120.0_f32;
    Union::new([on_the_grid.boxed(), anywhere.boxed()])
}

pub fn rect() -> impl Strategy<Value = Rect> {
    [coordinate(), coordinate(), coordinate(), coordinate()].prop_map(
        |[left, top, right, bottom]| Rect::from_two_pos(pos2(left, top), pos2(right, bottom)),
    )
}

fn clip() -> impl Strategy<Value = Rect> {
    Union::new([Just(Rect::EVERYTHING).boxed(), rect().boxed()])
}

fn vertex() -> impl Strategy<Value = Vertex> {
    let uv = (-1.5..2.5_f32, -1.5..2.5_f32);
    (coordinate(), coordinate(), uv, color()).prop_map(|(x, y, (u, v), color)| Vertex {
        pos: pos2(x, y),
        uv: pos2(u, v),
        color,
    })
}

/// A triangle whose corners have a colour and a texture coordinate each.
fn textured_triangle() -> impl Strategy<Value = Mesh> {
    [vertex(), vertex(), vertex()].prop_map(|corners| triangle(corners, PHOTO))
}

fn solid_triangle() -> impl Strategy<Value = Mesh> {
    [vertex(), vertex(), vertex()].prop_map(|corners| {
        let corners = corners.map(|corner| Vertex {
            uv: WHITE_UV,
            ..corner
        });
        triangle(corners, ATLAS)
    })
}

fn solid_rect() -> impl Strategy<Value = Mesh> {
    (rect(), color()).prop_map(|(rect, color)| {
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(rect, color);
        mesh
    })
}

fn stretched_photo() -> impl Strategy<Value = Mesh> {
    let uv = [-0.5..1.5_f32, -0.5..1.5_f32, -0.5..1.5_f32, -0.5..1.5_f32];
    (rect(), uv, color()).prop_map(|(rect, [left, top, right, bottom], color)| {
        let mut mesh = Mesh::with_texture(PHOTO);
        let uv = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
        mesh.add_rect_with_uv(rect, uv, color);
        mesh
    })
}

/// A piece of the atlas at its own size, as text is drawn.
pub fn glyph() -> impl Strategy<Value = Mesh> {
    let texels = (1..8_u8, 1..8_u8, 1..9_u8, 1..9_u8);
    (-10..100_i16, -10..100_i16, texels, color()).prop_map(|(x, y, texels, color)| {
        let (left, top, width, height) = texels;
        let size = egui::vec2(f32::from(width), f32::from(height));
        let texel = pos2(f32::from(left), f32::from(top));
        let uv = Rect::from_min_size(texel, size) / ATLAS_SIZE as f32;
        let rect = Rect::from_min_size(pos2(f32::from(x), f32::from(y)), size);
        let mut mesh = Mesh::default();
        mesh.add_rect_with_uv(rect, uv, color);
        mesh
    })
}

pub fn primitives(
    count: impl Into<proptest::collection::SizeRange>,
) -> impl Strategy<Value = Vec<ClippedPrimitive>> {
    let mesh = Union::new([
        textured_triangle().boxed(),
        solid_triangle().boxed(),
        solid_rect().boxed(),
        stretched_photo().boxed(),
        glyph().boxed(),
    ]);
    vec((clip(), mesh), count).prop_map(|primitives| {
        primitives
            .into_iter()
            .map(|(clip, mesh)| clipped(clip, mesh))
            .collect()
    })
}
