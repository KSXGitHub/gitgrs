#[cfg(test)]
mod tests;

/// Whether the desktop is set to light or dark windows.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ThemePreference {
    Light,
    Dark,
    /// The desktop does not say.
    #[default]
    Unknown,
}

/// The `color-scheme` of the desktop portal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ColorScheme {
    NoPreference,
    PreferDark,
    PreferLight,
}

/// What the settings portal says. A field is `None` until the portal has answered.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct PortalSettings {
    pub(crate) color_scheme: Option<ColorScheme>,
    pub(crate) enable_animations: Option<bool>,
    pub(crate) font_name: Option<String>,
    pub(crate) monospace_font_name: Option<String>,
    pub(crate) cursor_theme: Option<String>,
    /// The height of the pointer in logical pixels.
    pub(crate) cursor_size: Option<u32>,
}

/// What the desktop says in another way than through the portal, which beats it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct OtherSettings<'text> {
    pub(crate) theme_name: Option<&'text str>,
    pub(crate) enable_animations: Option<bool>,
    pub(crate) font_name: Option<&'text str>,
}

/// What the desktop says about how windows look.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Appearance {
    pub(crate) theme: ThemePreference,
    pub(crate) reduces_motion: bool,
    pub(crate) interface_font: Option<String>,
    pub(crate) monospace_font: Option<String>,
}

impl Appearance {
    pub(crate) fn new(portal: &PortalSettings, others: OtherSettings<'_>) -> Self {
        let animations = portal.enable_animations.or(others.enable_animations);
        let interface_font = portal
            .font_name
            .clone()
            .or_else(|| others.font_name.map(str::to_owned));
        Self {
            theme: theme_preference(portal.color_scheme, others.theme_name),
            reduces_motion: !animations.unwrap_or(true),
            interface_font,
            monospace_font: portal.monospace_font_name.clone(),
        }
    }
}

/// A theme such as `Adwaita-dark` decides where the portal has no preference.
fn theme_preference(scheme: Option<ColorScheme>, theme: Option<&str>) -> ThemePreference {
    match (scheme, theme) {
        (Some(ColorScheme::PreferDark), _) => ThemePreference::Dark,
        (Some(ColorScheme::PreferLight), _) => ThemePreference::Light,
        (_, Some(name)) if is_dark_theme(name) => ThemePreference::Dark,
        (None, None) => ThemePreference::Unknown,
        _ => ThemePreference::Light,
    }
}

fn is_dark_theme(name: &str) -> bool {
    name.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .any(|word| word == "dark")
}
