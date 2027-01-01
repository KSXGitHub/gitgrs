use crate::{
    PixelRect,
    fingerprint::Fingerprint,
    geometry::Subpixel,
    mesh::{MeshBuilder, MeshSource},
    pixel::Pixel,
    texture::{Texture, TextureStore},
    triangle::Corner,
};
use egui::{
    ClippedPrimitive, Rect, TextureId,
    epaint::{Mesh, Primitive, Vertex},
};

/// Which of [`Scene::textures`] a command reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TextureIndex(u32);

impl TextureIndex {
    pub(crate) fn get(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shape {
    /// Draw a colour over the whole area.
    Fill(Pixel),
    /// Set the whole area to a colour, whatever was there.
    Replace(Pixel),
    /// Copy texels one to one.
    Blit {
        texture: TextureIndex,
        /// The texel that falls on the top left pixel of the canvas.
        origin: [i32; 2],
        tint: Pixel,
    },
    Triangle {
        texture: Option<TextureIndex>,
        corners: [Corner; 3],
    },
}

impl Shape {
    /// Whether painting it changes nothing, whatever it is painted on.
    pub(crate) fn is_invisible(&self) -> bool {
        match self {
            Self::Fill(color) => *color == Pixel::TRANSPARENT,
            Self::Replace(_) => false,
            Self::Blit { tint, .. } => *tint == Pixel::TRANSPARENT,
            Self::Triangle { corners, .. } => corners
                .iter()
                .all(|corner| corner.color == Pixel::TRANSPARENT),
        }
    }

    /// Add what the shape looks like, apart from its texels, to a fingerprint.
    pub(crate) fn add_to(&self, fingerprint: Fingerprint) -> Fingerprint {
        match self {
            Self::Fill(color) => fingerprint.with_pair(1, color.bits()),
            Self::Replace(color) => fingerprint.with_pair(2, color.bits()),
            Self::Blit {
                origin: [column, row],
                tint,
                ..
            } => fingerprint
                .with_pair(3, tint.bits())
                .with_pair(column.cast_unsigned(), row.cast_unsigned()),
            Self::Triangle { corners, .. } => corners
                .iter()
                .fold(fingerprint, |so_far, corner| corner.add_to(so_far)),
        }
    }
}

/// A shape and the pixels it can change.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Command {
    pub(crate) shape: Shape,
    pub(crate) area: PixelRect,
    pub(crate) fingerprint: Fingerprint,
}

impl Command {
    /// `texels` is the fingerprint of what the shape reads from its texture.
    pub(crate) fn new(shape: Shape, area: PixelRect, texels: Fingerprint) -> Self {
        let PixelRect {
            left,
            top,
            right,
            bottom,
        } = area;
        Self {
            shape,
            area,
            fingerprint: shape
                .add_to(texels)
                .with_pair(left.into(), top.into())
                .with_pair(right.into(), bottom.into()),
        }
    }
}

/// What to paint, in pixels and in painting order.
#[derive(Debug, Default)]
pub(crate) struct Scene {
    commands: Vec<Command>,
    textures: Vec<TextureId>,
    corners: Vec<Option<Corner>>,
}

/// Where egui's points are on the canvas.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Projection {
    pub(crate) pixels_per_point: f32,
    pub(crate) canvas: PixelRect,
}

impl Scene {
    pub(crate) fn commands(&self) -> &[Command] {
        &self.commands
    }

    pub(crate) fn textures(&self) -> &[TextureId] {
        &self.textures
    }

    /// Describe a new frame, reusing the memory of the last one.
    pub(crate) fn rebuild(
        &mut self,
        primitives: &[ClippedPrimitive],
        store: &TextureStore,
        projection: Projection,
    ) {
        self.commands.clear();
        self.textures.clear();
        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in primitives
        {
            let clip = projection.rect(*clip_rect);
            match primitive {
                Primitive::Mesh(mesh) => self.add_mesh(mesh, clip, store, projection),
                Primitive::Clear(rect) => self.add_clear(clip.intersect(projection.rect(*rect))),
                // A callback draws with a GPU, which there is none of.
                Primitive::Callback(_) => {}
            }
        }
    }

    fn add_clear(&mut self, area: PixelRect) {
        if area.is_empty() {
            return;
        }
        let shape = Shape::Replace(Pixel::TRANSPARENT);
        self.commands
            .push(Command::new(shape, area, Fingerprint::EMPTY));
    }

    fn add_mesh(
        &mut self,
        mesh: &Mesh,
        clip: PixelRect,
        store: &TextureStore,
        projection: Projection,
    ) {
        let Some(texture) = store.get(mesh.texture_id).filter(|_| !clip.is_empty()) else {
            return;
        };
        let Ok(index) = u32::try_from(self.textures.len()) else {
            return;
        };
        self.textures.push(mesh.texture_id);
        self.corners.clear();
        self.corners.extend(
            mesh.vertices
                .iter()
                .map(|vertex| projection.corner(vertex, texture)),
        );
        let source = MeshSource {
            corners: &self.corners,
            texture,
            index: TextureIndex(index),
            clip,
        };
        MeshBuilder::new(source, &mut self.commands).add_triangles(&mesh.indices);
    }
}

impl Projection {
    /// A rectangle that bounds where a primitive may paint, rounded to whole
    /// pixels as egui's own painters round it.
    fn rect(self, rect: Rect) -> PixelRect {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cast of a float saturates"
        )]
        let round = |position: f32| (position * self.pixels_per_point).round() as u16;
        PixelRect {
            left: round(rect.min.x),
            top: round(rect.min.y),
            right: round(rect.max.x),
            bottom: round(rect.max.y),
        }
        .intersect(self.canvas)
    }

    /// Nothing for a vertex whose position is infinite or not a number.
    fn corner(self, vertex: &Vertex, texture: &Texture) -> Option<Corner> {
        let [width, height] = texture.size();
        Some(Corner {
            x: Subpixel::from_pixels(vertex.pos.x * self.pixels_per_point)?,
            y: Subpixel::from_pixels(vertex.pos.y * self.pixels_per_point)?,
            texel: [vertex.uv.x * width, vertex.uv.y * height],
            color: vertex.color.into(),
        })
    }
}

/// Add all that a primitive shows, apart from its texels, to a fingerprint.
pub(crate) fn add_primitive(fingerprint: Fingerprint, primitive: &ClippedPrimitive) -> Fingerprint {
    let ClippedPrimitive {
        clip_rect,
        primitive,
    } = primitive;
    let clipped = add_rect(fingerprint, *clip_rect);
    match primitive {
        Primitive::Mesh(mesh) => add_mesh(clipped, mesh),
        Primitive::Clear(rect) => add_rect(clipped, *rect),
        Primitive::Callback(_) => clipped,
    }
}

fn add_rect(fingerprint: Fingerprint, rect: Rect) -> Fingerprint {
    fingerprint
        .with_point(rect.min.into())
        .with_point(rect.max.into())
}

fn add_mesh(fingerprint: Fingerprint, mesh: &Mesh) -> Fingerprint {
    let texture = match mesh.texture_id {
        TextureId::Managed(id) => fingerprint.with(0).with(id),
        TextureId::User(id) => fingerprint.with(1).with(id),
    };
    let lengths = texture
        .with(mesh.vertices.len() as u64)
        .with(mesh.indices.len() as u64);
    let vertices = mesh.vertices.iter().fold(lengths, |so_far, vertex| {
        so_far
            .with_point(vertex.pos.into())
            .with_point(vertex.uv.into())
            .with(u64::from(Pixel::from(vertex.color).bits()))
    });
    let (triangles, _) = mesh.indices.as_chunks();
    triangles
        .iter()
        .fold(vertices, |so_far, [first, second, third]| {
            so_far.with_pair(*first, *second).with(u64::from(*third))
        })
}
