use super::{Overlay, Screen};
use crate::{
    Start, custom,
    env::{Effect, Env, WindowCommand},
    operation, preferences, projects, shortcuts,
    workspace::Workspace,
};
use egui::{Key, KeyboardShortcut, Modifiers, Popup, Ui};
use gitgrs_settings::Activity;

/// Handle the shortcuts that work everywhere in a window.
pub(super) fn react(ui: &Ui, screen: &mut Screen, overlay: &mut Overlay, env: &mut Env<'_>) {
    command_windows(ui, env);
    if env.is_blocked {
        return;
    }
    show_dialogs(ui, env);
    if pressed(ui, Modifiers::COMMAND, Key::R) || pressed(ui, Modifiers::NONE, Key::F5) {
        env.emit(Effect::Reload);
    }
    // Escape closes a menu before it closes a message.
    let has_menu = Popup::is_any_open(ui.ctx());
    let is_escaped = |ui: &Ui| !has_menu && pressed(ui, Modifiers::NONE, Key::Escape);
    if overlay.notices.top().is_some() {
        if is_escaped(ui) {
            overlay.notices.close();
        }
    } else if operation::has_failure(&overlay.operations) && is_escaped(ui) {
        operation::close_failure(&mut overlay.operations);
    }
    if let Screen::Workspace(workspace) = screen {
        switch_screen(ui, workspace, env);
    }
}

fn pressed(ui: &Ui, modifiers: Modifiers, key: Key) -> bool {
    let shortcut = KeyboardShortcut::new(modifiers, key);
    ui.input_mut(|input| input.consume_shortcut(&shortcut))
}

fn command_windows(ui: &Ui, env: &mut Env<'_>) {
    let windows = [
        (Key::N, WindowCommand::Open(Start::default())),
        (Key::Q, WindowCommand::Quit),
    ];
    for (key, command) in windows {
        if pressed(ui, Modifiers::COMMAND, key) {
            env.command(command);
        }
    }
    // Many programs delete a word with this key, and a dialog has fields.
    if !env.is_blocked && pressed(ui, Modifiers::COMMAND, Key::W) {
        env.command(WindowCommand::Close);
    }
}

fn show_dialogs(ui: &Ui, env: &mut Env<'_>) {
    if pressed(ui, Modifiers::COMMAND, Key::O) {
        projects::choose_to_open(env);
    }
    if pressed(ui, Modifiers::COMMAND, Key::Comma) {
        preferences::show(env);
    }
    // Where the question mark needs Shift, some systems report the key beneath it.
    let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let is_beneath = pressed(ui, command_shift, Key::Slash);
    if is_beneath || pressed(ui, Modifiers::COMMAND, Key::Questionmark) {
        shortcuts::show(env);
    }
}

fn switch_screen(ui: &Ui, workspace: &mut Workspace, env: &mut Env<'_>) {
    let opened = workspace.opened();
    let has_actions = !opened.settings.actions.global.is_empty();
    if has_actions && pressed(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::A) {
        custom::show_global(opened, env);
    }
    if pressed(ui, Modifiers::ALT, Key::Num0) {
        env.emit(Effect::ShowProjects);
    }
    for (key, activity) in [
        (Key::Num1, Activity::History),
        (Key::Num2, Activity::Commit),
    ] {
        if pressed(ui, Modifiers::ALT, key) {
            workspace.show_activity(activity);
        }
    }
}
