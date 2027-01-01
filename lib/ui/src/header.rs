use crate::{
    env::{Env, WindowCommand},
    icon::Icon,
    theme::HEADER_BUTTON,
    widget::{elided, header_button, header_toggle, switcher, window_button},
};
use egui::{
    Align, Align2, FontId, Id, Layout, PointerButton, Rect, Response, Sense, Ui, UiBuilder, pos2,
    vec2,
};
use gitgrs_settings::Activity;

pub(crate) const HEIGHT: f32 = 56.0;
const TITLE_SIZE: f32 = 15.0;
/// The space between two buttons that have nothing to do with each other.
pub(crate) const GAP: f32 = 8.0;
const SWITCHER_WIDTH: f32 = 84.0;
const ACTIVITIES: [(Activity, Icon, &str, &str); 2] = [
    (Activity::History, Icon::List, "History", "Alt+1"),
    (Activity::Commit, Icon::Save, "Commit", "Alt+2"),
];

/// What the header bar shows.
pub(crate) struct Header<'text> {
    pub(crate) title: &'text str,
    pub(crate) subtitle: &'text str,
    pub(crate) place: Place,
    /// Whether the search bar is there, or nothing where there is nothing to search.
    pub(crate) is_searching: Option<bool>,
}

/// What is under the header bar.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
    Projects {
        /// How wide the buttons of the screen are at the end.
        end_width: f32,
    },
    /// It only has a history.
    BareRepository,
    Activity(Activity),
}

/// What the user did to the header bar.
#[derive(Default)]
pub(crate) struct HeaderAction {
    pub(crate) goes_back: bool,
    pub(crate) toggles_search: bool,
    pub(crate) activity: Option<Activity>,
}

/// Where the header bar has room for the buttons of a screen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Side {
    /// At the left.
    Start,
    /// Between the buttons of the header bar and those of the window.
    End,
}

/// Draws the buttons of a screen on one side.
type Extra<'extra> = &'extra mut dyn FnMut(&mut Ui, &mut Env<'_>, Side);

impl Header<'_> {
    /// Draw the bar. `extra` is called for each side.
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        rect: Rect,
        env: &mut Env<'_>,
        extra: Extra<'_>,
    ) -> HeaderAction {
        let surface = &env.theme.surface;
        ui.painter().rect_filled(rect, 0.0, surface.header_bar);
        let bar = ui.interact(rect, Id::unique("header"), Sense::CLICK | Sense::DRAG);
        move_window(&bar, env);
        let mut action = HeaderAction::default();
        let inner = rect.shrink2(vec2(10.0, 0.0));
        let layout = Layout::left_to_right(Align::Center);
        let mut left = ui.new_child(UiBuilder::new().max_rect(inner).layout(layout));
        if !matches!(self.place, Place::Projects { .. }) {
            let back = header_button(&mut left, Icon::Back, "Projects", "Alt+0", env.theme);
            action.goes_back = back.clicked();
        }
        extra(&mut left, env, Side::Start);
        let layout = Layout::right_to_left(Align::Center);
        let mut end = ui.new_child(UiBuilder::new().max_rect(inner).layout(layout));
        window_buttons(&mut end, env);
        let room = inner.with_max_x(end.min_rect().left() - GAP / 2.0);
        let mut right = self.right_side(ui, room);
        self.show_right(&mut right, env, &mut action);
        extra(&mut right, env, Side::End);
        let free = left.min_rect().right()..=right.min_rect().left();
        self.paint_title(ui, Rect::from_x_y_ranges(free, rect.y_range()), rect, env);
        action
    }

    /// Where the buttons go that end at the right of `room`. They are drawn from left to right, so
    /// that Tab goes through them in that order.
    fn right_side(&self, ui: &mut Ui, room: Rect) -> Ui {
        let search = self.is_searching.map(|_| HEADER_BUTTON.x);
        let activities = matches!(self.place, Place::Activity(_)).then_some(SWITCHER_WIDTH);
        let end_width = match self.place {
            Place::Projects { end_width } => end_width,
            Place::BareRepository | Place::Activity(_) => HEADER_BUTTON.x,
        };
        let widths = [search, activities, Some(end_width)];
        let widths = widths.into_iter().flatten();
        let width: f32 = widths.map(|width| width + GAP).sum();
        let layout = Layout::left_to_right(Align::Center);
        let rect = room.with_min_x(room.right() - width);
        let mut right = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
        right.spacing_mut().item_spacing.x = GAP;
        right
    }

    fn show_right(&self, ui: &mut Ui, env: &Env<'_>, action: &mut HeaderAction) {
        if let Some(is_searching) = self.is_searching {
            let search = header_toggle(ui, Icon::Search, "Find", "Ctrl+F", is_searching, env.theme);
            action.toggles_search = search.clicked();
        }
        if let Place::Activity(activity) = self.place {
            ui.scope(|ui| {
                action.activity = switcher(ui, activity, &ACTIVITIES, env.theme);
            });
        }
    }

    /// Write the title in the middle of the bar, or of `free` where that is too narrow.
    fn paint_title(&self, ui: &Ui, free: Rect, bar: Rect, env: &Env<'_>) {
        let free = free.shrink2(vec2(12.0, 0.0));
        let ink = &env.theme.ink;
        let painter = ui.painter_at(free);
        let paint = |text: &str, size: f32, colour, height: f32, align: Align2| {
            let font = FontId::proportional(size);
            let galley = elided(&painter, text, font, colour, free.width());
            let half = galley.size().x / 2.0;
            let middle = bar
                .center()
                .x
                .min(free.right() - half)
                .max(free.left() + half);
            let rect = align.anchor_size(pos2(middle, height), galley.size());
            painter.galley(rect.min, galley, colour);
        };
        let middle = bar.center().y;
        if self.subtitle.is_empty() {
            paint(
                self.title,
                TITLE_SIZE,
                ink.text,
                middle,
                Align2::CENTER_CENTER,
            );
        } else {
            paint(
                self.title,
                TITLE_SIZE,
                ink.text,
                middle + 1.0,
                Align2::CENTER_BOTTOM,
            );
            paint(
                self.subtitle,
                12.5,
                ink.dim,
                middle + 2.0,
                Align2::CENTER_TOP,
            );
        }
    }
}

/// The bar stands for the title bar that the window system would draw.
fn move_window(bar: &Response, env: &mut Env<'_>) {
    if bar.drag_started_by(PointerButton::Primary) {
        env.command(WindowCommand::BeginMove);
    }
    if bar.double_clicked() {
        env.command(WindowCommand::ToggleMaximize);
    }
    if bar.secondary_clicked() {
        env.command(WindowCommand::ShowMenu);
    }
}

fn window_buttons(ui: &mut Ui, env: &mut Env<'_>) {
    let (maximize, name) = if env.window.is_maximized {
        (Icon::Restore, "Restore")
    } else {
        (Icon::Maximize, "Maximize")
    };
    let buttons = [
        (Icon::Close, "Close window", WindowCommand::Close),
        (maximize, name, WindowCommand::ToggleMaximize),
        (Icon::Minimize, "Minimize", WindowCommand::Minimize),
    ];
    ui.spacing_mut().item_spacing.x = 4.0;
    for (icon, name, command) in buttons {
        if window_button(ui, icon, name, env.theme).clicked() {
            env.command(command);
        }
    }
}
