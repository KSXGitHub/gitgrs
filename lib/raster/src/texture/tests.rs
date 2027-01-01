use super::{Texture, wrap};
use egui::{Color32, TextureOptions, TextureWrapMode, epaint::ColorImage};
use pretty_assertions::assert_eq;

fn wrapped(mode: TextureWrapMode) -> Vec<usize> {
    (-4..7)
        .map(|position| wrap(position, 3, mode).unwrap())
        .collect()
}

#[test]
fn a_texture_goes_on_beyond_its_sides() {
    assert_eq!(
        wrapped(TextureWrapMode::ClampToEdge),
        [0, 0, 0, 0, 0, 1, 2, 2, 2, 2, 2],
    );
    assert_eq!(
        wrapped(TextureWrapMode::Repeat),
        [2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0],
    );
    assert_eq!(
        wrapped(TextureWrapMode::MirroredRepeat),
        [2, 2, 1, 0, 0, 1, 2, 2, 1, 0, 0],
    );
}

#[test]
fn an_empty_texture_has_no_texel_to_wrap_to() {
    for mode in [
        TextureWrapMode::ClampToEdge,
        TextureWrapMode::Repeat,
        TextureWrapMode::MirroredRepeat,
    ] {
        assert_eq!(wrap(0, 0, mode), None);
    }
}

#[test]
fn a_fingerprint_follows_the_texels_that_can_be_read() {
    let image = ColorImage::filled([100, 100], Color32::WHITE);
    let mut texture = Texture::new(&image, TextureOptions::LINEAR);
    let fingerprints = |texture: &Texture| {
        let near = texture.fingerprint([40.0, 40.0], [50.0, 50.0]);
        let far = texture.fingerprint([70.0, 70.0], [500.0, 500.0]);
        (near, far)
    };
    let (near, far) = fingerprints(&texture);
    texture.update([99, 99], &ColorImage::filled([1, 1], Color32::RED));
    let (near_later, far_later) = fingerprints(&texture);
    assert_eq!(near_later, near);
    assert_ne!(far_later, far);
    texture.update([99, 99], &ColorImage::filled([1, 1], Color32::WHITE));
    assert_eq!(fingerprints(&texture), (near, far));
}

/// A linear filter near the side of a block reads the block next to it.
#[test]
fn a_fingerprint_includes_the_neighbors_that_a_filter_reads() {
    let image = ColorImage::filled([100, 100], Color32::WHITE);
    let mut texture = Texture::new(&image, TextureOptions::LINEAR);
    let before = texture.fingerprint([64.0, 64.0], [70.0, 70.0]);
    texture.update([63, 64], &ColorImage::filled([1, 1], Color32::RED));
    assert_ne!(texture.fingerprint([64.0, 64.0], [70.0, 70.0]), before);

    let before = texture.fingerprint([40.0, 40.0], [63.6, 63.6]);
    texture.update([64, 64], &ColorImage::filled([1, 1], Color32::RED));
    assert_ne!(texture.fingerprint([40.0, 40.0], [63.6, 63.6]), before);
}

#[test]
fn a_repeated_texture_can_be_read_anywhere() {
    let image = ColorImage::filled([100, 100], Color32::WHITE);
    let mut texture = Texture::new(&image, TextureOptions::LINEAR_REPEAT);
    let before = texture.fingerprint([99.0, 99.0], [101.0, 101.0]);
    texture.update([0, 0], &ColorImage::filled([1, 1], Color32::RED));
    assert_ne!(texture.fingerprint([99.0, 99.0], [101.0, 101.0]), before);
}
