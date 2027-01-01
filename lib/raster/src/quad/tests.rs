use super::Quad;
use crate::{geometry::Subpixel, pixel::Pixel, triangle::Corner};
use pretty_assertions::assert_eq;

fn corner([x, y]: [f32; 2]) -> Corner {
    Corner {
        x: Subpixel::from_pixels(x).unwrap(),
        y: Subpixel::from_pixels(y).unwrap(),
        texel: [x / 2.0, y / 2.0],
        color: Pixel::from_bytes([1, 2, 3, 4]),
    }
}

/// Top left, top right, bottom left and bottom right.
fn corners() -> [Corner; 4] {
    [
        corner([2.0, 3.0]),
        corner([8.0, 3.0]),
        corner([2.0, 9.0]),
        corner([8.0, 9.0]),
    ]
}

#[test]
fn both_ways_to_cut_a_rectangle_in_two_are_recognized() {
    let [top_left, top_right, bottom_left, bottom_right] = corners();
    let quad = Some(Quad {
        top_left,
        bottom_right,
    });
    let cuts = [
        (
            [top_left, top_right, bottom_left],
            [bottom_left, top_right, bottom_right],
        ),
        (
            [top_left, top_right, bottom_right],
            [top_left, bottom_right, bottom_left],
        ),
    ];
    for (first, second) in cuts {
        assert_eq!(Quad::from_triangles(&first, &second), quad);
        assert_eq!(Quad::from_triangles(&second, &first), quad);
    }
}

#[test]
fn the_triangles_of_a_quad_make_it_again() {
    let [top_left, _, _, bottom_right] = corners();
    let quad = Quad {
        top_left,
        bottom_right,
    };
    let [first, second] = quad.triangles();
    assert_eq!(Quad::from_triangles(&first, &second), Some(quad));
}

#[test]
fn triangles_that_overlap_are_no_quad() {
    let [top_left, top_right, bottom_left, bottom_right] = corners();
    let first = [top_left, top_right, bottom_left];
    for second in [
        first,
        [top_left, top_right, bottom_right],
        [top_left, bottom_left, bottom_right],
        [top_left, bottom_right, bottom_right],
    ] {
        assert_eq!(Quad::from_triangles(&first, &second), None);
    }
}

#[test]
fn a_corner_that_is_out_of_line_makes_it_no_quad() {
    let [top_left, top_right, bottom_left, bottom_right] = corners();
    let first = [top_left, top_right, bottom_left];
    let moved = corner([8.5, 9.0]);
    let other_texel = Corner {
        texel: [0.0, 0.0],
        ..bottom_right
    };
    let other_color = Corner {
        color: Pixel::default(),
        ..bottom_right
    };
    for last in [moved, other_texel, other_color] {
        let second = [top_right, bottom_left, last];
        assert_eq!(Quad::from_triangles(&first, &second), None);
    }
}

/// The first triangle has the same corners where they belong.
#[test]
fn every_corner_has_to_be_in_line_both_on_the_canvas_and_in_the_texture() {
    let [top_left, top_right, bottom_left, bottom_right] = corners();
    let first = [top_left, top_right, bottom_left];
    let second = [top_right, bottom_left, bottom_right];
    let moved = Subpixel::from_pixels(5.0).unwrap();
    for changed in 0..3 {
        let changes: [fn(&mut Corner, Subpixel); 4] = [
            |corner, moved| corner.x = moved,
            |corner, moved| corner.y = moved,
            |corner, _| corner.texel[0] = 2.5,
            |corner, _| corner.texel[1] = 2.5,
        ];
        for change in changes {
            let mut second = second;
            change(&mut second[changed], moved);
            assert_eq!(Quad::from_triangles(&first, &second), None, "{second:?}");
        }
    }
}
