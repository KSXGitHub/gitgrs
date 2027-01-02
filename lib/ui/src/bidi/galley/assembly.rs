use super::{
    format_at,
    letters::{Letter, Word},
};
use egui::{
    Color32, Mesh, Stroke,
    emath::GuiRounding as _,
    epaint::text::{Row, RowVisuals},
    text::LayoutJob,
    vec2,
};

/// Puts words beside each other.
pub(super) struct Assembly<'job> {
    pub(super) job: &'job LayoutJob,
    /// A row without letters. egui lets nobody else make one.
    pub(super) blank: Row,
    pub(super) pixels_per_point: f32,
}

impl Assembly<'_> {
    /// Make a row of its words from left to right.
    pub(super) fn row(&self, words: Vec<Word>, start: f32, least_height: f32) -> Row {
        let height = words.iter().map(|word| word.size.y);
        let height = height.fold(least_height, f32::max);
        let mut left = start;
        let mut letters = Vec::new();
        for word in words {
            let align = format_at(self.job, word.letters.first().map_or(0, |first| first.byte));
            let down = align.valign.to_factor() * (height - word.size.y);
            let offset = vec2(left, down).round_to_pixels(self.pixels_per_point);
            left += word.size.x;
            letters.extend(word.letters.into_iter().map(|letter| letter.moved(offset)));
        }
        letters.sort_by_key(|letter| letter.byte);
        let mut row = self.blank.clone();
        row.size = vec2(left.max(0.0), height);
        row.visuals = self.tessellate(&mut letters, height);
        row.glyphs = letters.into_iter().map(|letter| letter.glyph).collect();
        row
    }

    /// Put the letters into a mesh, in the order in which they are read.
    fn tessellate(&self, letters: &mut [Letter], height: f32) -> RowVisuals {
        let mut mesh = Mesh::default();
        for letter in &*letters {
            let format = format_at(self.job, letter.byte);
            if format.background != Color32::TRANSPARENT {
                let rect = letter.place(0.0, height);
                mesh.add_colored_rect(rect.expand2(vec2(0.0, format.expand_bg)), format.background);
            }
        }
        let glyph_index_start = mesh.indices.len();
        let first = mesh.vertices.len();
        for letter in &mut *letters {
            letter.glyph.first_vertex = u32::try_from(mesh.vertices.len()).unwrap_or(u32::MAX);
            for quad in &letter.quads {
                let index = u32::try_from(mesh.vertices.len()).unwrap_or(u32::MAX);
                let corner = |number: u32| index.saturating_add(number);
                mesh.vertices.extend(quad);
                mesh.add_triangle(corner(0), corner(1), corner(2));
                mesh.add_triangle(corner(2), corner(1), corner(3));
            }
        }
        let glyph_vertex_range = first..mesh.vertices.len();
        for letter in &*letters {
            let format = format_at(self.job, letter.byte);
            for (stroke, y) in [(format.underline, 0.95), (format.strikethrough, 0.55)] {
                if stroke != Stroke::NONE {
                    let top = height * y - stroke.width / 2.0;
                    mesh.add_colored_rect(letter.place(top, top + stroke.width), stroke.color);
                }
            }
        }
        RowVisuals {
            mesh_bounds: mesh.calc_bounds(),
            mesh,
            glyph_index_start,
            glyph_vertex_range,
        }
    }
}
