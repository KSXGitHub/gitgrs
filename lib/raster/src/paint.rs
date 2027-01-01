use crate::pixel::{Pixel, PixelBytes};

/// Draw one colour over a run of pixels.
pub(crate) fn fill(pixels: &mut [PixelBytes], color: Pixel) {
    if color.is_opaque() {
        pixels.fill(color.to_bytes());
        return;
    }
    for pixel in pixels {
        *pixel = color.over(Pixel::from_bytes(*pixel)).to_bytes();
    }
}

/// Draw texels over as many pixels, each multiplied by `tint`.
pub(crate) fn blit(pixels: &mut [PixelBytes], texels: &[PixelBytes], tint: Pixel) {
    for (pixel, texel) in pixels.iter_mut().zip(texels) {
        let texel = Pixel::from_bytes(*texel);
        if texel == Pixel::TRANSPARENT {
            continue;
        }
        let color = texel.modulate(tint);
        *pixel = color.over(Pixel::from_bytes(*pixel)).to_bytes();
    }
}

/// Draw a colour of its own over each pixel, with channels from 0 to 255.
pub(crate) fn shade(pixels: &mut [PixelBytes], colors: impl Iterator<Item = [f32; 4]>) {
    for (pixel, color) in pixels.iter_mut().zip(colors) {
        let [blue, green, red, alpha] = color;
        let transparency = 1.0 - alpha / 255.0;
        let backdrop = pixel.map(|channel| f32::from(channel) * transparency);
        let [backdrop_blue, backdrop_green, backdrop_red, backdrop_alpha] = backdrop;
        *pixel = Pixel::from_channels([
            blue + backdrop_blue,
            green + backdrop_green,
            red + backdrop_red,
            alpha + backdrop_alpha,
        ])
        .to_bytes();
    }
}
