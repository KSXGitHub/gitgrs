use super::{Format, PictureError};
use crate::Bitmap;
use image::{ImageFormat, RgbaImage};
use pretty_assertions::assert_eq;
use std::{fs, io::Cursor, path::Path};

const PNG: Format = Format::Pixels(ImageFormat::Png);

fn encode(image: &RgbaImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

#[test]
fn the_format_is_guessed_from_the_name() {
    let format = |name: &str| Format::of(Path::new(name));
    assert_eq!(format("a/b.PNG"), Some(PNG));
    assert_eq!(format("drawing.svg"), Some(Format::Drawing));
    assert_eq!([format("png"), format("a.txt"), format("a.exr")], [None; 3]);
}

#[test]
fn colours_are_multiplied_with_their_alpha() {
    let image = RgbaImage::from_raw(2, 1, vec![255, 128, 0, 128, 9, 8, 7, 255]).unwrap();
    let bitmap = Bitmap::decode(&encode(&image, ImageFormat::Png), PNG).unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (2, 1));
    assert_eq!(bitmap.pixels(), [[128, 64, 0, 128], [9, 8, 7, 255]]);
}

#[test]
fn the_content_counts_more_than_the_name() {
    let image = RgbaImage::from_pixel(3, 2, [1, 2, 3, 255].into());
    let bitmap = Bitmap::decode(&encode(&image, ImageFormat::Bmp), PNG).unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (3, 2));
}

#[test]
fn every_format_that_is_offered_can_be_read() {
    let image = RgbaImage::from_pixel(8, 8, [200, 10, 10, 255].into());
    for name in ["a.bmp", "a.gif", "a.ico", "a.png", "a.webp", "a.ppm"] {
        let Some(Format::Pixels(format)) = Format::of(Path::new(name)) else {
            panic!("{name} is unknown");
        };
        let bytes = encode(&image, format);
        let bitmap = Bitmap::decode(&bytes, Format::Pixels(format)).unwrap();
        assert_eq!(bitmap.pixels().first(), Some(&[200, 10, 10, 255]), "{name}");
    }
}

#[test]
fn what_is_cut_short_is_an_error() {
    let image = RgbaImage::new(50, 50);
    let bytes = encode(&image, ImageFormat::Png);
    let result = Bitmap::decode(&bytes[..40], PNG);
    assert!(matches!(result, Err(PictureError::Broken(_))), "{result:?}");
}

#[test]
fn a_drawing_has_the_size_it_states() {
    let drawing = r##"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="2">
        <rect width="3" height="2" fill="#0000ff"/></svg>"##;
    let bitmap = Bitmap::decode(drawing.as_bytes(), Format::Drawing).unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (3, 2));
    assert_eq!(bitmap.pixels(), [[0, 0, 255, 255]; 6]);
}

#[test]
fn a_huge_drawing_is_refused() {
    let drawing = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="90000"/>"#;
    let expected = PictureError::TooLarge {
        width: 100_000,
        height: 90_000,
    };
    assert_eq!(
        Bitmap::decode(drawing.as_bytes(), Format::Drawing),
        Err(expected),
    );
}

#[test]
fn a_drawing_shows_no_other_file() {
    let image = RgbaImage::from_pixel(4, 4, [1, 2, 3, 255].into());
    let path = std::env::temp_dir().join(format!("gitgrs-picture-{}.png", std::process::id()));
    fs::write(&path, encode(&image, ImageFormat::Png)).unwrap();
    let drawing = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">
        <image width="4" height="4" href="{}"/></svg>"#,
        path.display(),
    );
    let bitmap = Bitmap::decode(drawing.as_bytes(), Format::Drawing).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(bitmap.pixels(), [[0; 4]; 16]);
}
