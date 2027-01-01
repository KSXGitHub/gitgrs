use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Stroke, Style, TextStyle, Vec2,
    Visuals, vec2,
};

/// The size of ordinary text, in points.
pub(crate) const TEXT_SIZE: f32 = 14.0;
pub(crate) const SMALL_TEXT_SIZE: f32 = 12.0;

/// The colours of the window, all of them chosen here, so that no theme of the desktop can
/// put light text on a light background.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub is_dark: bool,
    pub surface: Surfaces,
    pub ink: Inks,
    pub diff: DiffColours,
}

/// What is behind the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Surfaces {
    pub header_bar: Color32,
    /// Behind the sidebar and the details.
    pub pane: Color32,
    /// Behind lists and file contents.
    pub content: Color32,
    /// Behind menus and dialogs.
    pub raised: Color32,
    pub border: Color32,
    /// Around a button, a field and a box that can be ticked.
    pub outline: Color32,
    pub hovered: Color32,
    /// Behind a selected row of a list, and a button that is on.
    pub accent: Color32,
    /// Behind a selected row of the sidebar.
    pub selected: Color32,
    /// Behind the part of a line that is past the margin.
    pub excess: Color32,
}

/// The text and the icons.
#[derive(Clone, Debug, PartialEq)]
pub struct Inks {
    pub text: Color32,
    pub dim: Color32,
    pub on_accent: Color32,
    /// On [`Surfaces::selected`].
    pub on_selected: Color32,
    pub link: Color32,
    pub error: Color32,
    pub warning: Color32,
    pub success: Color32,
    /// On [`Surfaces::excess`].
    pub on_excess: Color32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiffColours {
    pub header: Color32,
    pub added: Color32,
    pub removed: Color32,
    /// Behind the part of an added line that is new.
    pub added_part: Color32,
    pub removed_part: Color32,
    pub gutter: Color32,
    pub gutter_text: Color32,
    /// In the bar that compares the two.
    pub added_count: Color32,
    pub removed_count: Color32,
}

impl Theme {
    #[must_use]
    pub fn dark() -> Self {
        let grey = Color32::from_gray;
        Self {
            is_dark: true,
            surface: Surfaces {
                header_bar: grey(10),
                pane: grey(28),
                content: grey(17),
                raised: grey(38),
                border: grey(52),
                outline: grey(118),
                hovered: grey(44),
                accent: Color32::from_rgb(63, 81, 181),
                selected: Color32::from_rgb(42, 46, 64),
                excess: Color32::from_rgb(245, 121, 0),
            },
            ink: Inks {
                text: grey(238),
                dim: grey(150),
                on_accent: Color32::WHITE,
                on_selected: Color32::from_rgb(140, 160, 255),
                link: Color32::from_rgb(98, 168, 234),
                error: Color32::from_rgb(255, 123, 99),
                warning: Color32::from_rgb(248, 228, 92),
                success: Color32::from_rgb(143, 240, 164),
                on_excess: Color32::BLACK,
            },
            diff: DiffColours {
                header: grey(64),
                added: Color32::from_rgb(32, 68, 21),
                removed: Color32::from_rgb(112, 46, 44),
                added_part: Color32::from_rgb(50, 110, 32),
                removed_part: Color32::from_rgb(168, 62, 58),
                gutter: grey(24),
                gutter_text: grey(130),
                added_count: Color32::from_rgb(78, 154, 6),
                removed_count: Color32::from_rgb(192, 28, 40),
            },
        }
    }

    #[must_use]
    pub fn light() -> Self {
        let grey = Color32::from_gray;
        Self {
            is_dark: false,
            surface: Surfaces {
                header_bar: grey(235),
                pane: grey(246),
                content: Color32::WHITE,
                raised: grey(252),
                border: grey(208),
                outline: grey(140),
                hovered: grey(228),
                accent: Color32::from_rgb(63, 81, 181),
                selected: Color32::from_rgb(220, 225, 246),
                excess: Color32::from_rgb(245, 121, 0),
            },
            ink: Inks {
                text: grey(32),
                dim: grey(105),
                on_accent: Color32::WHITE,
                on_selected: Color32::from_rgb(48, 63, 159),
                link: Color32::from_rgb(27, 106, 203),
                error: Color32::from_rgb(192, 28, 40),
                warning: Color32::from_rgb(144, 84, 0),
                success: Color32::from_rgb(27, 133, 83),
                on_excess: Color32::BLACK,
            },
            diff: DiffColours {
                header: Color32::from_rgb(228, 233, 242),
                added: Color32::from_rgb(220, 255, 220),
                removed: Color32::from_rgb(255, 220, 220),
                added_part: Color32::from_rgb(160, 235, 160),
                removed_part: Color32::from_rgb(255, 175, 175),
                gutter: grey(242),
                gutter_text: grey(115),
                added_count: Color32::from_rgb(27, 133, 83),
                removed_count: Color32::from_rgb(192, 28, 40),
            },
        }
    }

    /// Make egui's own widgets look the part.
    pub fn apply(&self, context: &Context, reduces_motion: bool) {
        let mut style = self.style();
        if reduces_motion {
            style.animation_time = 0.0;
        }
        context.all_styles_mut(|known| known.clone_from(&style));
    }

    fn style(&self) -> Style {
        let mut style = Style {
            visuals: self.visuals(),
            ..Style::default()
        };
        let proportional = |size| FontId::new(size, FontFamily::Proportional);
        style.text_styles = [
            (TextStyle::Small, proportional(SMALL_TEXT_SIZE)),
            (TextStyle::Body, proportional(TEXT_SIZE)),
            (TextStyle::Button, proportional(TEXT_SIZE)),
            (TextStyle::Heading, proportional(18.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 8.0);
        spacing.button_padding = vec2(12.0, 6.0);
        spacing.interact_size = vec2(40.0, 30.0);
        spacing.menu_margin = Margin::same(6);
        spacing.icon_width = 18.0;
        spacing.icon_width_inner = 10.0;
        style.interaction.selectable_labels = false;
        style
    }

    fn visuals(&self) -> Visuals {
        let base = if self.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let radius = CornerRadius::same(6);
        let mut visuals = Visuals {
            window_fill: self.surface.raised,
            window_stroke: Stroke::new(1.0, self.surface.border),
            window_corner_radius: CornerRadius::same(10),
            menu_corner_radius: CornerRadius::same(8),
            panel_fill: self.surface.pane,
            extreme_bg_color: self.surface.content,
            faint_bg_color: self.surface.hovered,
            hyperlink_color: self.ink.link,
            warn_fg_color: self.ink.warning,
            error_fg_color: self.ink.error,
            weak_text_color: Some(self.ink.dim),
            ..base
        };
        // egui draws the frame of a field that has the focus with this stroke as well, so that
        // it has to be seen on a page and on the colour behind it.
        let (fill, ink) = if self.is_dark {
            (self.surface.accent, self.ink.on_accent)
        } else {
            (self.surface.selected, self.ink.on_selected)
        };
        visuals.selection.bg_fill = fill;
        visuals.selection.stroke = Stroke::new(1.0, ink);
        let widgets = &mut visuals.widgets;
        let states = [
            (
                &mut widgets.noninteractive,
                self.surface.pane,
                self.surface.border,
            ),
            (
                &mut widgets.inactive,
                self.surface.hovered,
                self.surface.outline,
            ),
            (
                &mut widgets.hovered,
                self.surface.border,
                self.surface.outline,
            ),
            // egui writes bold text in the colour of this state, so that it has to be one that
            // can be read on a page.
            (
                &mut widgets.active,
                self.surface.border,
                self.surface.outline,
            ),
            (&mut widgets.open, self.surface.border, self.surface.outline),
        ];
        for (state, fill, outline) in states {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, outline);
            state.fg_stroke = Stroke::new(1.0, self.ink.text);
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
        visuals
    }
}

/// The height of a row of a list.
pub(crate) const ROW_HEIGHT: u32 = 25;
/// The size of a button in the header bar.
pub(crate) const HEADER_BUTTON: Vec2 = Vec2::new(36.0, 36.0);

#[cfg(test)]
mod tests;
