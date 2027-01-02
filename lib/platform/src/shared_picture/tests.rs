use super::SharedPicture;
use gitgrs_raster::PixelSize;

/// Each step of a window that is pulled larger would otherwise take memory anew.
#[test]
fn there_is_room_for_a_picture_that_is_half_as_large_again() {
    let mut picture = SharedPicture::new().unwrap();
    assert!(!picture.has_room(PixelSize::new(1, 1)));
    picture.grow(PixelSize::new(100, 100)).unwrap();
    assert!(picture.has_room(PixelSize::new(100, 150)));
    assert!(!picture.has_room(PixelSize::new(100, 151)));
}
