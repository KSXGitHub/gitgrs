use super::{WindowVisual, find_visual};
use pretty_assertions::assert_eq;
use x11rb::protocol::xproto::{Depth, Format, ImageOrder, Screen, Setup, VisualClass, Visualtype};

const ROOT: u32 = 0x21;

fn visual(visual_id: u32, class: VisualClass, red_mask: u32) -> Visualtype {
    Visualtype {
        visual_id,
        class,
        bits_per_rgb_value: 8,
        colormap_entries: 256,
        red_mask,
        green_mask: 0xff00,
        blue_mask: if red_mask == 0xff { 0xff_0000 } else { 0xff },
    }
}

fn usable(visual_id: u32) -> Visualtype {
    visual(visual_id, VisualClass::TRUE_COLOR, 0xff_0000)
}

fn screen(depths: &[(u8, &[Visualtype])]) -> Screen {
    Screen {
        root_visual: ROOT,
        allowed_depths: depths
            .iter()
            .map(|(depth, visuals)| Depth {
                depth: *depth,
                visuals: visuals.to_vec(),
            })
            .collect(),
        ..Screen::default()
    }
}

fn setup(bits_per_pixel: u8) -> Setup {
    let format = |depth| Format {
        depth,
        bits_per_pixel,
        scanline_pad: 32,
    };
    Setup {
        image_byte_order: ImageOrder::LSB_FIRST,
        pixmap_formats: vec![format(24), format(32)],
        ..Setup::default()
    }
}

#[test]
fn the_visual_of_the_root_window_is_preferred() {
    let screen = screen(&[(32, &[usable(0x40)]), (24, &[usable(0x20), usable(ROOT)])]);
    let found = WindowVisual {
        id: ROOT,
        depth: 24,
    };
    assert_eq!(find_visual(&setup(32), &screen), Some(found));
}

/// The root window of a server may have a visual that cannot be drawn on, such as one
/// of ten bits for each colour.
#[test]
fn another_visual_stands_in_for_one_that_does_not_do() {
    let screen = screen(&[(30, &[usable(ROOT)]), (32, &[usable(0x40)])]);
    let found = WindowVisual {
        id: 0x40,
        depth: 32,
    };
    assert_eq!(find_visual(&setup(32), &screen), Some(found));
}

#[test]
fn pixels_that_the_canvas_does_not_have_are_refused() {
    let usable = [usable(ROOT)];
    let good = screen(&[(24, &usable)]);
    assert!(find_visual(&setup(32), &good).is_some());
    assert_eq!(find_visual(&setup(24), &good), None, "packed pixels");

    let most_significant_first = Setup {
        image_byte_order: ImageOrder::MSB_FIRST,
        ..setup(32)
    };
    assert_eq!(
        find_visual(&most_significant_first, &good),
        None,
        "byte order",
    );

    let palette = [visual(ROOT, VisualClass::PSEUDO_COLOR, 0xff_0000)];
    assert_eq!(
        find_visual(&setup(32), &screen(&[(24, &palette)])),
        None,
        "palette",
    );

    let red_first = [visual(ROOT, VisualClass::TRUE_COLOR, 0xff)];
    assert_eq!(
        find_visual(&setup(32), &screen(&[(24, &red_first)])),
        None,
        "red first",
    );

    assert_eq!(
        find_visual(&setup(32), &screen(&[(16, &usable)])),
        None,
        "depth 16",
    );
}
