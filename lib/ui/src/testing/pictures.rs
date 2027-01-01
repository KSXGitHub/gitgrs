use image::{ImageFormat, Rgb, RgbImage};
use std::io::Cursor;

pub(crate) const RED: [u8; 3] = [200, 0, 0];
pub(crate) const BLUE: [u8; 3] = [0, 0, 200];

/// A PNG of one colour.
pub(crate) fn png(width: u32, height: u32, colour: [u8; 3]) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb(colour));
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("encode a picture");
    bytes.into_inner()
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
