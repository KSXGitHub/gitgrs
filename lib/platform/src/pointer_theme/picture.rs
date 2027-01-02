use xcursor::parser::Image;

#[cfg(test)]
mod tests;

/// The longest side of a picture, which no theme comes near.
const LONGEST: u32 = 8192;

/// How many times the height of the pointer a side of a picture may have. Themes leave some
/// room around a shape, and a small file could ask for a picture that fills the memory.
const MOST_HEIGHTS: u32 = 4;

/// A shape of the pointer as large as it is shown.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct PointerPicture {
    /// In pixels. Each side is a multiple of the scale, as the compositor wants it.
    pub(crate) size: [i32; 2],
    /// The place that points, in logical pixels.
    pub(crate) hotspot: [i32; 2],
    /// Blue, green, red and alpha, with the colours multiplied by alpha.
    pub(crate) pixels: Vec<u8>,
}

/// Bring a picture of a theme to a height in logical pixels, each of which takes `scale`
/// pixels. `None` if the picture makes no sense or is much larger than its shape.
pub(crate) fn resize(picture: &Image, height: u32, scale: u32) -> Option<PointerPicture> {
    let wanted = height.checked_mul(scale).filter(|_| picture.size > 0)?;
    let longest = wanted.saturating_mul(MOST_HEIGHTS).min(LONGEST);
    let shown = |length: u32| length.checked_mul(height)?.checked_div(picture.size);
    let enlarged = |length: u32| {
        let pixels = length.checked_mul(wanted)?.div_ceil(picture.size);
        let side = pixels.checked_next_multiple_of(scale)?;
        (1..=longest).contains(&side).then_some(side)
    };
    let hotspot = [shown(picture.xhot)?, shown(picture.yhot)?];
    let size = [enlarged(picture.width)?, enlarged(picture.height)?];
    Some(PointerPicture {
        size: size.map(u32::cast_signed),
        hotspot: hotspot.map(u32::cast_signed),
        pixels: enlarge(picture, size, wanted),
    })
}

/// Bring the pixels to a height. Where the picture ends, nothing is seen.
fn enlarge(picture: &Image, [columns, rows]: [u32; 2], wanted: u32) -> Vec<u8> {
    // Whatever their name says, the bytes are as in the file, which begins with blue.
    let (source, _) = picture.pixels_rgba.as_chunks::<4>();
    let origin = |length: u32| length.checked_mul(picture.size)?.checked_div(wanted);
    let pixel = |column, row| {
        let column = origin(column).filter(|column| *column < picture.width)?;
        let index = origin(row)?
            .checked_mul(picture.width)?
            .checked_add(column)?;
        source.get(usize::try_from(index).ok()?).copied()
    };
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .flat_map(|(column, row)| pixel(column, row).unwrap_or_default())
        .collect()
}
