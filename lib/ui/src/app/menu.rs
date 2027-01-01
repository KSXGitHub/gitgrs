use crate::{
    about,
    env::{Effect, Env, WindowCommand},
    icon::Icon,
    preferences,
    repository::Opened,
    shortcuts,
    widget::header_button,
};
use egui::{Button, Key, Modifiers, Popup, Ui};

/// Something that the menu of the window offers.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Item {
    NewWindow,
    OpenExternally,
    Reload,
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
    &[Item::Reload],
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
            Self::Preferences => ("Preferences", "Ctrl+,"),
            Self::AuthorDetails => ("Author Details", ""),
            Self::Shortcuts => ("Keyboard Shortcuts", "Ctrl+?"),
            Self::About => ("About gitgrs", ""),
        }
    }

    fn perform(&self, opened: Option<&Opened>, env: &mut Env<'_>) {
        match self {
            Self::NewWindow => env.command(WindowCommand::Open(None)),
            Self::OpenExternally => {
                if let Some(opened) = opened {
                    let root = opened.repository.location().root().to_owned();
                    env.command(WindowCommand::OpenFile(root));
                }
            }
            Self::Reload => env.emit(Effect::Reload),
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

pub(super) fn show_for_repository(ui: &mut Ui, opened: &Opened, env: &mut Env<'_>) {
    show(ui, FOR_REPOSITORY, Some(opened), env);
}

/// Draw the button of the menu, and the menu while it is open.
fn show(ui: &mut Ui, groups: &[&[Item]], opened: Option<&Opened>, env: &mut Env<'_>) {
    let button = header_button(ui, Icon::Dots, "Menu", env.theme);
    if !env.is_blocked && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F10)) {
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

fn show_group(ui: &mut Ui, group: &[Item], opened: Option<&Opened>, env: &mut Env<'_>) {
    for item in group {
        let (label, keys) = item.label();
        if ui.add(Button::new(label).shortcut_text(keys)).clicked() {
            item.perform(opened, env);
        }
    }
}
