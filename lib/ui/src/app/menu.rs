use crate::{
    Start, about, custom,
    env::{Effect, Env, WindowCommand},
    icon::Icon,
    preferences,
    repository::Opened,
    shortcuts,
    widget::header_button,
};
use egui::{Button, Event, InputState, Key, Modifiers, Popup, Ui};
use std::sync::Arc;

/// Something that the menu of the window offers.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Item {
    NewWindow,
    OpenExternally,
    Reload,
    GlobalActions,
    Preferences,
    AuthorDetails,
    Shortcuts,
    About,
}

/// Lines in the menu are between the groups.
const FOR_PROJECTS: &[&[Item]] = &[
    &[Item::NewWindow],
    &[Item::AuthorDetails],
    &[Item::Preferences],
    &[Item::Shortcuts, Item::About],
];
const FOR_REPOSITORY: &[&[Item]] = &[
    &[Item::NewWindow, Item::OpenExternally],
    &[Item::Reload, Item::GlobalActions],
    &[Item::Preferences, Item::AuthorDetails],
    &[Item::Shortcuts, Item::About],
];

impl Item {
    /// What the menu says, and the keys that do the same.
    fn label(&self) -> (&'static str, &'static str) {
        match self {
            Self::NewWindow => ("New Window", "Ctrl+N"),
            Self::OpenExternally => ("Open Externally", ""),
            Self::Reload => ("Reload", "Ctrl+R"),
            Self::GlobalActions => ("Global Actions", "Ctrl+Shift+A"),
            Self::Preferences => ("Preferences", "Ctrl+,"),
            Self::AuthorDetails => ("Author Details", ""),
            Self::Shortcuts => ("Keyboard Shortcuts", "Ctrl+?"),
            Self::About => ("About gitgrs", ""),
        }
    }

    /// Whether the menu has the item.
    fn is_offered(&self, opened: Option<&Arc<Opened>>) -> bool {
        let has_actions = opened.is_some_and(|opened| !opened.settings.actions.global.is_empty());
        *self != Self::GlobalActions || has_actions
    }

    fn perform(&self, opened: Option<&Arc<Opened>>, env: &mut Env<'_>) {
        match self {
            Self::NewWindow => env.command(WindowCommand::Open(Start::default())),
            Self::OpenExternally => {
                if let Some(opened) = opened {
                    let root = opened.repository.location().root().to_owned();
                    env.command(WindowCommand::OpenFile(root));
                }
            }
            Self::Reload => env.emit(Effect::Reload),
            Self::GlobalActions => {
                if let Some(opened) = opened {
                    custom::show_global(opened, env);
                }
            }
            Self::Preferences => preferences::show(env),
            Self::AuthorDetails => env.emit(Effect::ShowAuthorDetails),
            Self::Shortcuts => shortcuts::show(env),
            Self::About => about::show(env),
        }
    }
}

pub(super) fn show_for_projects(ui: &mut Ui, env: &mut Env<'_>) {
    show(ui, FOR_PROJECTS, None, env);
}

pub(super) fn show_for_repository(ui: &mut Ui, opened: &Arc<Opened>, env: &mut Env<'_>) {
    show(ui, FOR_REPOSITORY, Some(opened), env);
}

/// Draw the button of the menu, and the menu while it is open.
fn show(ui: &mut Ui, groups: &[&[Item]], opened: Option<&Arc<Opened>>, env: &mut Env<'_>) {
    let button = header_button(ui, Icon::Dots, "Menu", "F10", env.theme);
    // With Shift, the key is for the menu of a row.
    let is_key = |event: &mut Event| {
        matches!(
            event,
            Event::Key {
                key: Key::F10,
                pressed: true,
                modifiers: Modifiers::NONE,
                ..
            },
        )
    };
    let take_key = |input: &mut InputState| input.events.extract_if(.., is_key).next().is_some();
    if !env.is_blocked && ui.input_mut(take_key) {
        Popup::toggle_id(ui.ctx(), Popup::default_response_id(&button));
    }
    Popup::menu(&button).show(|ui| {
        ui.set_min_width(230.0);
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            show_group(ui, group, opened, env);
        }
    });
}

fn show_group(ui: &mut Ui, group: &[Item], opened: Option<&Arc<Opened>>, env: &mut Env<'_>) {
    for item in group.iter().filter(|item| item.is_offered(opened)) {
        let (label, keys) = item.label();
        if ui.add(Button::new(label).shortcut_text(keys)).clicked() {
            item.perform(opened, env);
        }
    }
}
