use super::{PointerTheme, closest_picture, names};
use crate::appearance::PortalSettings;
use egui::CursorIcon;
use pretty_assertions::assert_eq;
use std::{
    fs::{create_dir_all, write},
    path::Path,
};
use tempfile::tempdir;

/// Every shape of the X cursor font that the table falls back to, and the names that
/// any theme has.
const LAST_RESORTS: [&str; 24] = [
    "X_cursor",
    "bottom_left_corner",
    "bottom_right_corner",
    "bottom_side",
    "cross",
    "crossed_circle",
    "fleur",
    "hand1",
    "hand2",
    "left_ptr",
    "left_side",
    "plus",
    "question_arrow",
    "right_side",
    "sb_h_double_arrow",
    "sb_v_double_arrow",
    "sizing",
    "target",
    "top_left_corner",
    "top_right_corner",
    "top_side",
    "watch",
    "xterm",
    "arrow",
];

#[test]
fn every_icon_ends_in_a_name_that_old_themes_have() {
    for icon in CursorIcon::ALL {
        let last = names(icon).last().unwrap();
        assert!(LAST_RESORTS.contains(last), "{icon:?} ends in {last}");
    }
}

/// Write a file with pictures of two by two pixels, each with its height in the theme and the
/// value of every byte.
fn file(pictures: &[(u32, u8)]) -> Vec<u8> {
    const PICTURE: u32 = 0xfffd_0002;
    let count = u32::try_from(pictures.len()).unwrap();
    let mut numbers = vec![16, 0x1_0000, count];
    let mut body = Vec::new();
    for (height, byte) in pictures {
        let start = pictures
            .len()
            .strict_mul(12)
            .strict_add(16)
            .strict_add(body.len());
        numbers.extend([PICTURE, *height, u32::try_from(start).unwrap()]);
        let header = [36, PICTURE, *height, 1, 2, 2, 1, 1, 0];
        body.extend(header.into_iter().flat_map(u32::to_le_bytes));
        body.extend([*byte; 16]);
    }
    let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
    b"Xcur".iter().copied().chain(numbers).chain(body).collect()
}

#[test]
fn the_picture_with_the_closest_height_is_taken() {
    let file = file(&[(0, 9), (24, 1), (32, 2), (32, 3), (48, 4)]);
    let wanted = [1, 24, 27, 28, 30, 40, 41, 99];
    let heights = wanted.map(|wanted| closest_picture(&file, wanted).unwrap().size);
    assert_eq!(heights, [24, 24, 24, 32, 32, 48, 48, 48]);
    let first = closest_picture(&file, 32).unwrap();
    assert_eq!(first.pixels_rgba, [2; 16]);
}

#[test]
fn a_damaged_file_has_no_picture() {
    let whole = file(&[(24, 1)]);
    for length in 0..whole.len() {
        assert_eq!(closest_picture(&whole[..length], 24), None);
    }
    assert_eq!(closest_picture(&file(&[]), 24), None);
}

#[test]
fn only_the_picture_that_is_wanted_is_looked_at() {
    let mut file = file(&[(24, 1), (48, 2)]);
    // The second picture is cut off.
    file.truncate(file.len() - 1);
    assert_eq!(closest_picture(&file, 24).unwrap().pixels_rgba, [1; 16]);
    assert_eq!(closest_picture(&file, 48), None);
}

/// A path finds a theme as well as a name does.
fn theme(directory: &Path) -> PointerTheme {
    PointerTheme {
        name: Some(directory.to_str().unwrap().to_owned()),
        size: None,
    }
}

#[test]
fn a_shape_is_found_by_any_of_its_names() {
    let directory = tempdir().unwrap();
    let cursors = directory.path().join("cursors");
    create_dir_all(&cursors).unwrap();
    write(cursors.join("text"), "nonsense").unwrap();
    write(cursors.join("xterm"), file(&[(24, 1)])).unwrap();
    let picture = theme(directory.path()).picture(CursorIcon::Text, 24);
    assert_eq!(picture.unwrap().pixels_rgba, [1; 16]);
}

#[test]
fn the_environment_beats_the_desktop() {
    let portal = PortalSettings {
        cursor_theme: Some("Breeze".to_owned()),
        cursor_size: Some(48),
        ..PortalSettings::default()
    };
    let desktop = PointerTheme::default().or_desktop(&portal);
    assert_eq!(desktop.name.as_deref(), Some("Breeze"));
    assert_eq!(desktop.height(), 48);
    let own = PointerTheme {
        name: Some("Own".to_owned()),
        size: Some(32),
    };
    assert_eq!(own.or_desktop(&portal), own);
}

#[test]
fn a_height_is_always_usable() {
    let heights = [None, Some(0), Some(1), Some(32), Some(9999)].map(|size| {
        let theme = PointerTheme {
            size,
            ..PointerTheme::default()
        };
        theme.height()
    });
    assert_eq!(heights, [24, 24, 8, 32, 512]);
}
