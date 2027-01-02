//! The files of a commit, and the content of one of them.

use crate::{
    env::Env,
    list::List,
    repository::Opened,
    scroll::Scroll,
    split::{Axis, Divider},
    widget::{context_menu, inside, paint_remark},
};
use egui::{Id, Rect, Response, Ui};
use gitgrs_git::{CommitId, RepoPath, TreeEntry};
use gitgrs_viewport::Rows;
use std::sync::LazyLock;
use tree::{Node, Tree};
use viewer::Viewer;

mod exhibit;
mod tree;
mod viewer;

const HEIGHT: u32 = 25;
static TREE: LazyLock<Id> = LazyLock::new(|| Id::unique("file tree"));

/// The files of a commit as a tree, beside the content of the selected one.
#[derive(Default)]
pub(crate) struct FilesPanel {
    commit: Option<CommitId>,
    tree: Tree,
    scroll: Scroll,
    selected: Option<RepoPath>,
    viewer: Viewer,
}

/// What a context menu of the tree asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MenuAction {
    OpenExternally,
    CopyPath,
}

impl FilesPanel {
    /// Show the files of another commit. What is open stays open where it still exists.
    pub(crate) fn select(&mut self, commit: Option<CommitId>, opened: &Opened, env: &Env<'_>) {
        if self.commit != commit {
            self.commit = commit;
            self.tree.load(commit, &opened.repository, env);
        }
    }

    /// Have the keys move in the tree.
    pub(crate) fn take_focus(ui: &Ui) {
        ui.memory_mut(|memory| memory.request_focus(*TREE));
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, rect: Rect, opened: &Opened, env: &mut Env<'_>) {
        if self.tree.poll(&opened.repository, env) {
            self.find_selected(opened, env);
        }
        let mut sizes = *env.files.window.get();
        let before = sizes;
        let divider = Divider {
            id: Id::unique("files"),
            axis: Axis::Horizontal,
            least: [120.0, 120.0],
        };
        let (tree, content) = divider.split(ui, rect, &mut sizes.file_tree, env.theme);
        if sizes != before {
            env.files.window.update(move |window| *window = sizes);
        }
        self.show_tree(ui, tree, opened, env);
        self.viewer.show(ui, content, env);
        if self.viewer.is_empty() && !self.tree.nodes().is_empty() {
            paint_remark(ui, content, "Choose a file to see what is in it", env.theme);
        }
    }

    /// Show the selected file as it is in this commit.
    fn find_selected(&mut self, opened: &Opened, env: &Env<'_>) {
        let selected = self.selected.as_ref();
        let row = selected.and_then(|path| self.tree.position(path));
        match row.and_then(|row| self.tree.nodes().get(row)) {
            Some(node) => self.viewer.load(node.file(), &opened.repository, env),
            // It may be in a directory that has not been read yet.
            None if self.tree.is_loading() => {}
            None => self.viewer.load(None, &opened.repository, env),
        }
    }

    fn show_tree(&mut self, ui: &mut Ui, rect: Rect, opened: &Opened, env: &mut Env<'_>) {
        ui.painter().rect_filled(rect, 0.0, env.theme.surface.pane);
        let selected = self.selected.as_ref();
        let list = List {
            id: *TREE,
            rect,
            rows: Rows {
                count: self.tree.nodes().len(),
                height: HEIGHT,
            },
            selected: selected.and_then(|path| self.tree.position(path)),
            theme: env.theme,
        };
        let mut toggled = None;
        let mut asked = None;
        let mut is_clicked_twice = false;
        let path = |row: usize| self.tree.nodes().get(row).map(|node| node.entry.path());
        let mut action = list.show(&inside(ui, rect), &mut self.scroll, path, |ui, entry| {
            let Some(node) = self.tree.nodes().get(entry.index) else {
                return;
            };
            entry.describe(&node.name());
            node.paint(ui, entry, env.theme);
            is_clicked_twice |= entry.response.double_clicked();
            if node.is_directory() && entry.response.clicked() && !entry.response.double_clicked() {
                toggled = Some(entry.index);
            }
            let chosen = show_menu(&entry.response, node);
            asked = asked.or(chosen.map(|action| (entry.index, action)));
        });
        let node = |row: usize| self.tree.nodes().get(row).cloned();
        let turned = action.turn(list.selected, self.tree.nodes());
        // The first click of two has opened or closed the directory.
        let entered = action.activated.filter(|_| !is_clicked_twice);
        let entered = entered.filter(|row| node(*row).is_some_and(|node| node.is_directory()));
        let toggled = toggled.or(turned).or(entered);
        if let Some(row) = action.selected {
            self.scroll.reveal_row(list.rows, row);
        }
        if let Some(node) = action.selected.and_then(node) {
            self.viewer.load(node.file(), &opened.repository, env);
            self.selected = Some(node.entry.path().clone());
        }
        let activated = action.activated.and_then(node);
        let activated = activated.map(|node| (node, MenuAction::OpenExternally));
        let asked = asked.and_then(|(row, action)| Some((node(row)?, action)));
        if let Some((node, action)) = asked.or(activated) {
            self.react(&node, action, opened, env);
        }
        if let Some(node) = toggled.and_then(node) {
            self.tree.toggle(node.entry.path(), &opened.repository, env);
        }
    }

    fn react(&self, node: &Node, action: MenuAction, opened: &Opened, env: &mut Env<'_>) {
        match (action, &node.entry) {
            (MenuAction::CopyPath, entry) => {
                env.emit(crate::env::Effect::CopyText(
                    entry.path().as_bstr().to_string(),
                ));
            }
            (MenuAction::OpenExternally, TreeEntry::File(version)) => {
                env.emit(crate::env::Effect::OpenVersion(
                    opened.repository.clone(),
                    version.clone(),
                ));
            }
            (MenuAction::OpenExternally, TreeEntry::Directory { .. }) => {}
        }
    }
}

fn show_menu(response: &Response, node: &Node) -> Option<MenuAction> {
    let mut action = None;
    context_menu(response, |ui| {
        if !node.is_directory() && ui.button("Open externally").clicked() {
            action = Some(MenuAction::OpenExternally);
        }
        if ui.button("Copy path").clicked() {
            action = Some(MenuAction::CopyPath);
        }
    });
    action
}

#[cfg(test)]
mod tests;
