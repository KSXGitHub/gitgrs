use crate::{
    env::Env,
    icon::Icon,
    list::{Branch, Entry},
    notice::Notice,
    theme::{TEXT_SIZE, Theme},
    widget::line,
};
use bstr::ByteSlice;
use egui::{Color32, FontId, Rect, Ui, pos2, vec2};
use gitgrs_git::{
    CommitId, FileMode, FileVersion, GitError, RepoPath, Repository, TreeEntry, TreeId,
};
use gitgrs_worker::{JobFailure, Task};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
};

const INDENT: f32 = 16.0;
const FOLDER: Color32 = Color32::from_rgb(229, 138, 45);

/// A row of the tree.
#[derive(Clone, Debug)]
pub(super) struct Node {
    pub(super) entry: TreeEntry,
    depth: u16,
    is_open: bool,
}

/// The directories of a commit, each of which is read once it is opened.
#[derive(Default)]
pub(super) struct Tree {
    /// The rows that are not in a closed directory.
    nodes: Vec<Node>,
    open: HashSet<RepoPath>,
    read: HashMap<RepoPath, Vec<TreeEntry>>,
    jobs: Vec<(RepoPath, Task<Vec<TreeEntry>, GitError>)>,
}

impl Node {
    pub(super) fn is_directory(&self) -> bool {
        matches!(self.entry, TreeEntry::Directory { .. })
    }

    pub(super) fn file(&self) -> Option<&FileVersion> {
        match &self.entry {
            TreeEntry::File(version) => Some(version),
            TreeEntry::Directory { .. } => None,
        }
    }

    pub(super) fn name(&self) -> String {
        self.entry.path().file_name().to_str_lossy().into_owned()
    }

    pub(super) fn paint(&self, ui: &Ui, entry: &Entry, theme: &Theme) {
        let rect = entry.rect;
        let painter = ui.painter_at(rect);
        let (fill, ink) = if entry.is_selected {
            (Some(theme.surface.accent), theme.ink.on_accent)
        } else {
            let fill = entry.response.hovered().then_some(theme.surface.hovered);
            (fill, theme.ink.text)
        };
        if let Some(fill) = fill {
            painter.rect_filled(rect, 0.0, fill);
        }
        let left = rect.left() + 6.0 + INDENT * f32::from(self.depth);
        let square = |across: f32, size: f32| {
            Rect::from_center_size(pos2(left + across, rect.center().y), vec2(size, size))
        };
        if self.is_directory() {
            let arrow = if self.is_open {
                Icon::Open
            } else {
                Icon::Closed
            };
            arrow.paint(&painter, square(6.0, 14.0), ink);
        }
        let (icon, colour) = self.icon(theme);
        icon.paint(&painter, square(22.0, 14.0), colour);
        let rest = rect.with_min_x(left + 34.0);
        line(
            &painter,
            rest,
            &self.name(),
            FontId::proportional(TEXT_SIZE),
            ink,
        );
    }

    fn icon(&self, theme: &Theme) -> (Icon, Color32) {
        let TreeEntry::File(version) = &self.entry else {
            return (Icon::Folder, FOLDER);
        };
        match version.mode {
            FileMode::Submodule => return (Icon::Submodule, FOLDER),
            FileMode::Symlink => return (Icon::File, theme.ink.dim),
            FileMode::Executable => return (Icon::File, theme.ink.success),
            FileMode::Regular => {}
        }
        let extension = version.path.as_path().extension();
        let extension = extension.and_then(|extension| extension.to_str());
        match extension.unwrap_or_default() {
            "avif" | "bmp" | "gif" | "ico" | "jpeg" | "jpg" | "png" | "svg" | "webp" => {
                (Icon::Image, Color32::from_rgb(190, 110, 210))
            }
            "adoc" | "md" | "rst" | "txt" => (Icon::File, Color32::from_rgb(98, 160, 234)),
            "json" | "lock" | "toml" | "xml" | "yaml" | "yml" => {
                (Icon::File, Color32::from_rgb(205, 171, 70))
            }
            "" => (Icon::File, theme.ink.dim),
            _ => (Icon::File, Color32::from_rgb(222, 120, 80)),
        }
    }
}

impl Branch for Node {
    fn depth(&self) -> u16 {
        self.depth
    }

    fn is_open(&self) -> Option<bool> {
        self.is_directory().then_some(self.is_open)
    }
}

/// Order names so that `file2` comes before `file10`.
fn natural(left: &[u8], right: &[u8]) -> Ordering {
    let (mut left, mut right) = (left, right);
    loop {
        let digits = |text: &[u8]| text.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let (left_digits, right_digits) = (digits(left), digits(right));
        if left_digits > 0 && right_digits > 0 {
            let (left_number, left_rest) = left.split_at_checked(left_digits).unwrap_or_default();
            let (right_number, right_rest) =
                right.split_at_checked(right_digits).unwrap_or_default();
            let order = compare_numbers(left_number, right_number);
            if order.is_ne() {
                return order;
            }
            (left, right) = (left_rest, right_rest);
            continue;
        }
        let (Some((first, left_rest)), Some((second, right_rest))) =
            (left.split_first(), right.split_first())
        else {
            return left.len().cmp(&right.len());
        };
        let order = first.to_ascii_lowercase().cmp(&second.to_ascii_lowercase());
        if order.is_ne() {
            return order;
        }
        (left, right) = (left_rest, right_rest);
    }
}

/// Compare numbers of any length by their digits.
fn compare_numbers(left: &[u8], right: &[u8]) -> Ordering {
    let significant = |number: &[u8]| {
        let zeros = number.iter().take_while(|digit| **digit == b'0').count();
        number.get(zeros..).unwrap_or_default().to_vec()
    };
    let (left, right) = (significant(left), significant(right));
    left.len().cmp(&right.len()).then_with(|| left.cmp(&right))
}

/// Directories come first.
fn order(left: &TreeEntry, right: &TreeEntry) -> Ordering {
    let is_file = |entry: &TreeEntry| matches!(entry, TreeEntry::File(_));
    let (left_name, right_name) = (left.path().file_name(), right.path().file_name());
    is_file(left)
        .cmp(&is_file(right))
        .then_with(|| natural(left_name, right_name))
        .then_with(|| left_name.cmp(right_name))
}

impl Tree {
    /// The rows, from the top to the bottom.
    pub(super) fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub(super) fn position(&self, path: &RepoPath) -> Option<usize> {
        self.nodes.iter().position(|node| node.entry.path() == path)
    }

    pub(super) fn is_loading(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// Read the root of a commit.
    pub(super) fn load(
        &mut self,
        commit: Option<CommitId>,
        repository: &Repository,
        env: &Env<'_>,
    ) {
        self.read.clear();
        self.jobs.clear();
        let Some(commit) = commit else {
            self.nodes.clear();
            return;
        };
        let repository = repository.clone();
        let root = RepoPath::default();
        let job = env.spawner.spawn(move |_, _| {
            let tree = repository.commit(commit)?.tree;
            sorted(&repository, tree, &RepoPath::default())
        });
        self.jobs.push((root, job));
    }

    /// Open a directory, or close it.
    pub(super) fn toggle(&mut self, path: &RepoPath, repository: &Repository, env: &Env<'_>) {
        if !self.open.remove(path) {
            self.open.insert(path.clone());
            self.read_open(repository, env);
        }
        self.arrange();
    }

    /// Read the open directories that are known but have not been read.
    fn read_open(&mut self, repository: &Repository, env: &Env<'_>) {
        for entry in self.read.values().flatten() {
            let TreeEntry::Directory { path, tree } = entry else {
                continue;
            };
            let is_wanted = self.open.contains(path) && !self.read.contains_key(path);
            if is_wanted && !self.jobs.iter().any(|(known, _)| known == path) {
                let (repository, tree, path) = (repository.clone(), *tree, path.clone());
                let directory = path.clone();
                let job = move |_: &_, _: &_| sorted(&repository, tree, &directory);
                self.jobs.push((path, env.spawner.spawn(job)));
            }
        }
    }

    /// Take over what has been read. Returns whether the rows are others now.
    pub(super) fn poll(&mut self, repository: &Repository, env: &mut Env<'_>) -> bool {
        let mut finished = Vec::new();
        self.jobs.retain_mut(|(path, job)| {
            let result = job.poll();
            let is_running = result.is_none();
            finished.extend(result.map(|result| (path.clone(), result)));
            is_running
        });
        if finished.is_empty() {
            return false;
        }
        for (path, result) in finished {
            match result {
                Ok(entries) => drop(self.read.insert(path, entries)),
                Err(JobFailure::Failed(error)) => {
                    env.report(Notice::error("The directory could not be read", &error));
                }
                Err(_) => {}
            }
        }
        self.read_open(repository, env);
        self.arrange();
        true
    }

    fn arrange(&mut self) {
        let mut nodes = Vec::new();
        // What is still to be shown, the next one last.
        let mut pending: Vec<_> = self.children(&RepoPath::default(), 0).collect();
        while let Some(node) = pending.pop() {
            if node.is_open {
                let depth = node.depth.saturating_add(1);
                pending.extend(self.children(node.entry.path(), depth));
            }
            nodes.push(node);
        }
        self.nodes = nodes;
    }

    /// The rows of what is in a directory, from the last to the first.
    fn children(&self, path: &RepoPath, depth: u16) -> impl Iterator<Item = Node> {
        let entries = self.read.get(path).into_iter().flatten().rev();
        entries.map(move |entry| Node {
            is_open: self.open.contains(entry.path()),
            entry: entry.clone(),
            depth,
        })
    }
}

fn sorted(
    repository: &Repository,
    tree: TreeId,
    path: &RepoPath,
) -> Result<Vec<TreeEntry>, GitError> {
    let mut entries = repository.directory(tree, path)?;
    entries.sort_by(order);
    Ok(entries)
}

#[cfg(test)]
mod tests;
