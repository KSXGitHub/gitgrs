use crate::{
    env::{Env, WindowCommand},
    icon::Icon,
    widget::{elided, header_button, header_toggle, switcher, window_button},
};
use egui::{
    Align, Align2, FontId, Id, Layout, PointerButton, Rect, Response, Sense, Ui, UiBuilder, pos2,
    vec2,
};
use gitgrs_settings::Activity;

pub(crate) const HEIGHT: f32 = 56.0;
const TITLE_SIZE: f32 = 15.0;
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
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Place {
    Projects,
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
    /// Between the buttons of the header bar and those of the window, drawn from right to
    /// left.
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
        if self.place != Place::Projects {
            let back = header_button(&mut left, Icon::Back, "Projects", "Alt+0", env.theme);
            action.goes_back = back.clicked();
        }
        extra(&mut left, env, Side::Start);
        let layout = Layout::right_to_left(Align::Center);
        let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(layout));
        window_buttons(&mut right, env);
        extra(&mut right, env, Side::End);
        if let Place::Activity(activity) = self.place {
            right.scope(|ui| {
                ui.set_width(84.0);
                let layout = Layout::left_to_right(Align::Center);
                ui.with_layout(layout, |ui| {
                    action.activity = switcher(ui, activity, &ACTIVITIES, env.theme);
                });
            });
        }
        if let Some(is_searching) = self.is_searching {
            let search = header_toggle(
                &mut right,
                Icon::Search,
                "Find",
                "Ctrl+F",
                is_searching,
                env.theme,
            );
            action.toggles_search = search.clicked();
        }
        let free = left.min_rect().right()..=right.min_rect().left();
        self.paint_title(ui, Rect::from_x_y_ranges(free, rect.y_range()), rect, env);
        action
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
    ui.add_space(8.0);
    ui.spacing_mut().item_spacing.x = 8.0;
}
