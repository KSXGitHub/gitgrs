use super::details;
use crate::{
    env::Env,
    split::{Axis, Divider},
};
use egui::{Id, Rect, Ui};
use gitgrs_settings::Orientation;

/// Where the parts of the history are.
pub(super) struct Areas {
    pub(super) sidebar: Rect,
    pub(super) list: Rect,
    pub(super) details: Rect,
}

impl Areas {
    /// Cut `rect` in three as the user has chosen, and draw the dividers that change it.
    pub(super) fn within(rect: Rect, ui: &Ui, env: &Env<'_>) -> Self {
        let mut sizes = *env.files.window.get();
        let before = sizes;
        let theme = env.theme;
        let beside_sidebar = divider("sidebar", Axis::Horizontal, [120.0, 240.0]);
        let (sidebar, rest) = beside_sidebar.split(ui, rect, &mut sizes.history_sidebar, theme);
        let (list, details) = match env.preferences.interface.orientation {
            Orientation::Horizontal => {
                let beside_details = divider("details", Axis::Horizontal, [240.0, 240.0]);
                let (details, list) = beside_details.split(ui, rest, &mut sizes.details, theme);
                (list, details)
            }
            Orientation::Vertical => {
                let under_list = divider("list", Axis::Vertical, [120.0, details::LEAST_HEIGHT]);
                under_list.split(ui, rest, &mut sizes.list, theme)
            }
        };
        if sizes != before {
            env.files.window.update(move |window| *window = sizes);
        }
        Self {
            sidebar,
            list,
            details,
        }
    }
}

fn divider(name: &str, axis: Axis, least: [f32; 2]) -> Divider {
    Divider {
        id: Id::unique("history").with(name),
        axis,
        least,
    }
}
