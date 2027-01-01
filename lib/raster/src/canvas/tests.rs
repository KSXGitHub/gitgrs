use super::Canvas;
use crate::PixelSize;
use egui::Color32;
use pretty_assertions::assert_eq;

fn numbered() -> Canvas {
    let mut canvas = Canvas::new(PixelSize::new(3, 2)).unwrap();
    canvas.pixels = (0..6_u8).map(|index| [index, 10, 20, 255]).collect();
    canvas
}

#[test]
fn a_row_is_cut_out_by_its_columns() {
    let canvas = numbered();
    assert_eq!(canvas.row_bytes(1, 1..3), [4, 10, 20, 255, 5, 10, 20, 255]);
    assert_eq!(canvas.row_bytes(1, 1..4), [0_u8; 0]);
    assert_eq!(canvas.row_bytes(2, 0..1), [0_u8; 0]);
}

#[test]
fn a_pixel_outside_the_canvas_has_no_color() {
    let canvas = numbered();
    assert_eq!(canvas.pixel(2, 1), Some(Color32::from_rgb(20, 10, 5)));
    assert_eq!(canvas.pixel(3, 1), None);
    assert_eq!(canvas.pixel(0, 2), None);
    assert_eq!(canvas.pixel(u16::MAX, 0), None);
}

#[test]
fn an_image_file_gets_straight_alpha_with_red_first() {
    let mut canvas = Canvas::new(PixelSize::new(2, 1)).unwrap();
    canvas.pixels = vec![[1, 2, 3, 255], [0, 51, 102, 102]];
    assert_eq!(canvas.to_rgba(), [3, 2, 1, 255, 255, 128, 0, 102]);
}

#[test]
fn a_band_is_addressed_by_rows_of_the_canvas() {
    let mut canvas = Canvas::new(PixelSize::new(4, 5)).unwrap();
    for mut band in canvas.bands(2) {
        for row in 0..5 {
            band.row(row, 1..3)
                .fill([u8::try_from(row).unwrap(), 0, 0, 1]);
        }
    }
    let first_bytes = (0..5).map(|row| canvas.row_bytes(row, 2..3)[0]);
    assert_eq!(first_bytes.collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    assert_eq!(canvas.row_bytes(3, 3..4), [0; 4]);
}

#[test]
fn a_canvas_that_would_be_too_large_is_refused() {
    let largest_size_of_x = PixelSize::new(u16::MAX, u16::MAX);
    assert_eq!(Canvas::new(largest_size_of_x), None);
}
