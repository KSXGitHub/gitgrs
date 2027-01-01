/// A hash of what affects a tile. Two tiles with equal fingerprints hold the same
/// pixels, short of a collision between 64-bit hashes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Fingerprint(u64);

const SEED: u64 = 0x243F_6A88_85A3_08D3;
const MULTIPLIER: u64 = 0x9E37_79B9_7F4A_7C15;

impl Fingerprint {
    pub(crate) const EMPTY: Self = Self(SEED);

    #[must_use]
    pub(crate) fn with(self, word: u64) -> Self {
        let product = u128::from(self.0 ^ word).wrapping_mul(u128::from(MULTIPLIER));
        Self((product as u64) ^ ((product >> 64) as u64))
    }

    #[must_use]
    pub(crate) fn with_pair(self, high: u32, low: u32) -> Self {
        self.with((u64::from(high) << 32) | u64::from(low))
    }

    #[must_use]
    pub(crate) fn with_point(self, [x, y]: [f32; 2]) -> Self {
        self.with_pair(x.to_bits(), y.to_bits())
    }

    #[must_use]
    pub(crate) fn with_fingerprint(self, other: Self) -> Self {
        self.with(other.0)
    }
}
