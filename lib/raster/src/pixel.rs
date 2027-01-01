use egui::Color32;

/// Blue, green, red and alpha, which is how an X server on a little-endian
/// machine stores a 32-bit pixel.
pub(crate) type PixelBytes = [u8; 4];

/// Two 8-bit channels, each with 8 bits of room above it for a product or a carry.
const LANES: u32 = 0x00FF_00FF;
const HALF: u32 = 0x0080_0080;
const CARRIES: u32 = 0x0100_0100;

/// A premultiplied colour, packed as `0xAARRGGBB`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Pixel(u32);

impl Pixel {
    pub(crate) const TRANSPARENT: Self = Self(0);
    const WHITE: Self = Self(u32::MAX);

    pub(crate) fn from_bytes(bytes: PixelBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }

    pub(crate) fn to_bytes(self) -> PixelBytes {
        self.0.to_le_bytes()
    }

    pub(crate) fn bits(self) -> u32 {
        self.0
    }

    pub(crate) fn alpha(self) -> u8 {
        let [_, _, _, alpha] = self.to_bytes();
        alpha
    }

    pub(crate) fn is_opaque(self) -> bool {
        self.alpha() == u8::MAX
    }

    /// The channels as floating-point numbers from 0 to 255.
    pub(crate) fn channels(self) -> [f32; 4] {
        self.to_bytes().map(f32::from)
    }

    /// Round each channel, which runs from 0 to 255, to the nearest integer.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a cast of a float saturates"
    )]
    pub(crate) fn from_channels(channels: [f32; 4]) -> Self {
        Self::from_bytes(channels.map(|channel| (channel + 0.5) as u8))
    }

    /// Multiply two colours channel by channel, as a texel tints a vertex colour.
    pub(crate) fn modulate(self, tint: Self) -> Self {
        if self == Self::WHITE {
            return tint;
        }
        let [blue, green, red, alpha] = self.to_bytes();
        if self.0 == u32::from_le_bytes([alpha; 4]) {
            return tint.scale(alpha);
        }
        let [tint_blue, tint_green, tint_red, tint_alpha] = tint.to_bytes();
        Self::from_bytes([
            multiply(blue, tint_blue),
            multiply(green, tint_green),
            multiply(red, tint_red),
            multiply(alpha, tint_alpha),
        ])
    }

    fn scale(self, factor: u8) -> Self {
        let (low, high) = self.lanes();
        Self::from_lanes(scale_lanes(low, factor), scale_lanes(high, factor))
    }

    /// Draw this colour on top of `backdrop`.
    pub(crate) fn over(self, backdrop: Self) -> Self {
        let transparency = u8::MAX.wrapping_sub(self.alpha());
        let (low, high) = self.lanes();
        let (backdrop_low, backdrop_high) = backdrop.lanes();
        Self::from_lanes(
            add_lanes(low, scale_lanes(backdrop_low, transparency)),
            add_lanes(high, scale_lanes(backdrop_high, transparency)),
        )
    }

    fn lanes(self) -> (u32, u32) {
        (self.0 & LANES, (self.0 >> 8) & LANES)
    }

    fn from_lanes(low: u32, high: u32) -> Self {
        Self(low | (high << 8))
    }
}

impl From<Color32> for Pixel {
    fn from(color: Color32) -> Self {
        let [red, green, blue, alpha] = color.to_array();
        Self::from_bytes([blue, green, red, alpha])
    }
}

impl From<Pixel> for Color32 {
    fn from(pixel: Pixel) -> Self {
        let [blue, green, red, alpha] = pixel.to_bytes();
        Self::from_rgba_premultiplied(red, green, blue, alpha)
    }
}

/// `left * right / 255`, rounded to the nearest integer.
fn multiply(left: u8, right: u8) -> u8 {
    let [product, ..] = scale_lanes(u32::from(left), right).to_le_bytes();
    product
}

/// Multiply each lane by `factor / 255`, rounded to the nearest integer.
fn scale_lanes(lanes: u32, factor: u8) -> u32 {
    let product = lanes.wrapping_mul(u32::from(factor)).wrapping_add(HALF);
    (product.wrapping_add((product >> 8) & LANES) >> 8) & LANES
}

/// Add lane by lane, stopping at 255. An additive colour, whose alpha is less
/// than its other channels, can exceed it.
fn add_lanes(left: u32, right: u32) -> u32 {
    let sum = left.wrapping_add(right);
    let carries = sum & CARRIES;
    (sum | carries.wrapping_sub(carries >> 8)) & LANES
}

#[cfg(test)]
mod tests;
