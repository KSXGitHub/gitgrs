use super::{Appearance, ColorScheme, OtherSettings, PortalSettings, ThemePreference};
use pretty_assertions::assert_eq;

fn theme_name(name: &str) -> OtherSettings<'_> {
    OtherSettings {
        theme_name: Some(name),
        ..OtherSettings::default()
    }
}

fn scheme(scheme: ColorScheme) -> PortalSettings {
    PortalSettings {
        color_scheme: Some(scheme),
        ..PortalSettings::default()
    }
}

fn theme(portal: &PortalSettings, others: OtherSettings<'_>) -> ThemePreference {
    Appearance::new(portal, others).theme
}

#[test]
fn a_preference_of_the_portal_beats_the_name_of_the_theme() {
    let dark = theme(&scheme(ColorScheme::PreferDark), theme_name("Adwaita"));
    assert_eq!(dark, ThemePreference::Dark);
    let light = theme(
        &scheme(ColorScheme::PreferLight),
        theme_name("Adwaita-dark"),
    );
    assert_eq!(light, ThemePreference::Light);
}

#[test]
fn the_name_of_the_theme_decides_without_a_preference() {
    for portal in [PortalSettings::default(), scheme(ColorScheme::NoPreference)] {
        for name in ["Adwaita-dark", "Yaru-Dark", "Breeze-dark-gtk", "Dark"] {
            assert_eq!(
                theme(&portal, theme_name(name)),
                ThemePreference::Dark,
                "{name}",
            );
        }
        for name in ["Adwaita", "Darkness"] {
            assert_eq!(
                theme(&portal, theme_name(name)),
                ThemePreference::Light,
                "{name}",
            );
        }
    }
}

#[test]
fn a_desktop_without_a_portal_or_a_theme_leaves_the_theme_unknown() {
    let nothing = OtherSettings::default();
    assert_eq!(
        theme(&PortalSettings::default(), nothing),
        ThemePreference::Unknown,
    );
    assert_eq!(
        theme(&scheme(ColorScheme::NoPreference), nothing),
        ThemePreference::Light,
    );
}

#[test]
fn motion_is_reduced_when_animations_are_off() {
    let reduces = |portal: Option<bool>, other: Option<bool>| {
        let portal = PortalSettings {
            enable_animations: portal,
            ..PortalSettings::default()
        };
        let others = OtherSettings {
            enable_animations: other,
            ..OtherSettings::default()
        };
        Appearance::new(&portal, others).reduces_motion
    };
    assert!(!reduces(None, None));
    assert!(!reduces(None, Some(true)));
    assert!(reduces(None, Some(false)));
    assert!(reduces(Some(false), Some(true)));
    assert!(!reduces(Some(true), Some(false)));
}

#[test]
fn the_font_of_the_portal_beats_another() {
    let others = OtherSettings {
        font_name: Some("Cantarell 11"),
        ..OtherSettings::default()
    };
    let font = |font_name: Option<&str>| {
        let portal = PortalSettings {
            font_name: font_name.map(str::to_owned),
            ..PortalSettings::default()
        };
        Appearance::new(&portal, others).interface_font.unwrap()
    };
    assert_eq!(font(None), "Cantarell 11");
    assert_eq!(font(Some("Adwaita Sans 11")), "Adwaita Sans 11");
}
