use super::{Appearance, ColorScheme, PortalSettings, ThemePreference};
use crate::xsettings::{Setting, XSettings};
use pretty_assertions::assert_eq;

fn theme_name(name: &str) -> XSettings {
    setting("Net/ThemeName", Setting::Text(name.to_owned()))
}

fn setting(name: &str, value: Setting) -> XSettings {
    XSettings {
        values: [(name.to_owned(), value)].into(),
    }
}

fn scheme(scheme: ColorScheme) -> PortalSettings {
    PortalSettings {
        color_scheme: Some(scheme),
        ..PortalSettings::default()
    }
}

fn theme(portal: &PortalSettings, settings: &XSettings) -> ThemePreference {
    Appearance::new(portal, settings).theme
}

#[test]
fn a_preference_of_the_portal_beats_the_name_of_the_theme() {
    let dark = theme(&scheme(ColorScheme::PreferDark), &theme_name("Adwaita"));
    assert_eq!(dark, ThemePreference::Dark);
    let light = theme(
        &scheme(ColorScheme::PreferLight),
        &theme_name("Adwaita-dark"),
    );
    assert_eq!(light, ThemePreference::Light);
}

#[test]
fn the_name_of_the_theme_decides_without_a_preference() {
    for portal in [PortalSettings::default(), scheme(ColorScheme::NoPreference)] {
        for name in ["Adwaita-dark", "Yaru-Dark", "Breeze-dark-gtk", "Dark"] {
            assert_eq!(
                theme(&portal, &theme_name(name)),
                ThemePreference::Dark,
                "{name}",
            );
        }
        for name in ["Adwaita", "Darkness"] {
            assert_eq!(
                theme(&portal, &theme_name(name)),
                ThemePreference::Light,
                "{name}",
            );
        }
    }
}

#[test]
fn a_desktop_without_a_portal_or_a_theme_leaves_the_theme_unknown() {
    let nothing = XSettings::default();
    assert_eq!(
        theme(&PortalSettings::default(), &nothing),
        ThemePreference::Unknown,
    );
    assert_eq!(
        theme(&scheme(ColorScheme::NoPreference), &nothing),
        ThemePreference::Light,
    );
}

#[test]
fn motion_is_reduced_when_animations_are_off() {
    let reduces = |portal: Option<bool>, setting_of_gtk: Option<i32>| {
        let portal = PortalSettings {
            enable_animations: portal,
            ..PortalSettings::default()
        };
        let settings = setting_of_gtk
            .map_or_default(|number| setting("Gtk/EnableAnimations", Setting::Integer(number)));
        Appearance::new(&portal, &settings).reduces_motion
    };
    assert!(!reduces(None, None));
    assert!(!reduces(None, Some(1)));
    assert!(reduces(None, Some(0)));
    assert!(reduces(Some(false), Some(1)));
    assert!(!reduces(Some(true), Some(0)));
}

#[test]
fn the_font_of_the_portal_beats_the_one_of_gtk() {
    let settings = setting("Gtk/FontName", Setting::Text("Cantarell 11".to_owned()));
    let font = |font_name: Option<&str>| {
        let portal = PortalSettings {
            font_name: font_name.map(str::to_owned),
            ..PortalSettings::default()
        };
        Appearance::new(&portal, &settings).interface_font.unwrap()
    };
    assert_eq!(font(None), "Cantarell 11");
    assert_eq!(font(Some("Adwaita Sans 11")), "Adwaita Sans 11");
}
