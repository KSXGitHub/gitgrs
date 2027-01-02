use egui::Color32;
use image::{ImageFormat, Rgb, RgbImage};
use std::io::Cursor;

pub(crate) const RED: [u8; 3] = [200, 0, 0];
pub(crate) const BLUE: [u8; 3] = [0, 0, 200];

pub(crate) fn png(width: u32, height: u32, colour: [u8; 3]) -> Vec<u8> {
    encoded(&RgbImage::from_pixel(width, height, Rgb(colour)))
}

/// A drawing of one colour, as several lines of text.
pub(crate) fn svg(width: u32, height: u32, colour: [u8; 3]) -> String {
    let [red, green, blue] = colour;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"rgb({red}, {green}, {blue})\"/>\n\
         </svg>\n",
    )
}

/// A picture whose columns are red and blue in turn, and of another colour when it is blurred.
pub(crate) fn striped_png(width: u32, height: u32) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |column, _| {
        Rgb(if column % 2 == 0 { RED } else { BLUE })
    });
    encoded(&image)
}

fn encoded(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("encode a picture");
    bytes.into_inner()
}

/// A colour of the theme as it is on screen.
pub(crate) fn rgb(colour: Color32) -> [u8; 3] {
    let [red, green, blue, _] = colour.to_array();
    [red, green, blue]
}
