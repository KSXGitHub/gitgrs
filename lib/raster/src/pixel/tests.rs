use super::Pixel;
use egui::Color32;
use pretty_assertions::assert_eq;

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a product of two bytes, by 255, is a byte"
)]
fn divided_by_255(product: u32) -> u8 {
    (f64::from(product) / 255.0).round() as u8
}

#[test]
fn a_pixel_is_blue_green_red_and_alpha_in_memory() {
    let color = Color32::from_rgba_premultiplied(1, 2, 3, 4);
    assert_eq!(Pixel::from(color).to_bytes(), [3, 2, 1, 4]);
    assert_eq!(Color32::from(Pixel::from(color)), color);
}

#[test]
fn modulating_rounds_to_the_nearest() {
    for left in 0..=u8::MAX {
        for right in 0..=u8::MAX {
            // Equal channels take a path of their own.
            let gray = Pixel::from_bytes([left; 4]);
            let colorful = Pixel::from_bytes([left, 0, left, 9]);
            let tint = Pixel::from_bytes([right, 255, 7, right]);
            let product = divided_by_255(u32::from(left) * u32::from(right));
            let scaled = [product, left, divided_by_255(u32::from(left) * 7), product];
            assert_eq!(gray.modulate(tint).to_bytes(), scaled);
            let [blue, green, red, _] = colorful.modulate(tint).to_bytes();
            assert_eq!([blue, green, red], [product, 0, scaled[2]]);
        }
    }
}

#[test]
fn a_translucent_color_lets_the_backdrop_through() {
    for alpha in 0..=u8::MAX {
        for backdrop in [0, 1, 100, 127, 128, 254, 255] {
            let color = Pixel::from_bytes([alpha / 2, 0, alpha, alpha]);
            let through = divided_by_255(u32::from(255 - alpha) * u32::from(backdrop));
            let expected = [
                alpha / 2 + through,
                through,
                alpha + through,
                alpha + through,
            ];
            let actual = color.over(Pixel::from_bytes([backdrop; 4]));
            assert_eq!(actual.to_bytes(), expected);
        }
    }
}

#[test]
fn an_additive_color_stops_at_white() {
    let glow = Pixel::from_bytes([200, 10, 255, 0]);
    let sum = glow.over(Pixel::from_bytes([100, 20, 1, 255]));
    assert_eq!(sum.to_bytes(), [255, 30, 255, 255]);
}
