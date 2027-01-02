//! Menus of refs, of which a repository can have many thousands.

use crate::{action::Action, widget::shortened};
use bstr::BStr;
use egui::{Response, ScrollArea, TextStyle, TextWrapMode, Ui, Vec2, WidgetText};
use gitgrs_git::{CommitId, Ref, RefKind, RefName, RefSnapshot, RemoteName};
use std::{
    collections::BTreeMap,
    rc::Rc,
    sync::{Arc, Weak},
};

/// How high a menu of refs can be before it scrolls.
const LONGEST_MENU: f32 = 420.0;

/// The lines of a menu. Which one is the widest is looked up only once.
#[derive(Debug)]
pub(in crate::action) struct Lines<Line> {
    lines: Vec<Line>,
    /// The index of the line with the longest name.
    longest: usize,
}

impl<Line> Lines<Line> {
    pub(in crate::action) fn new(lines: Vec<Line>, length: impl Fn(&Line) -> usize) -> Self {
        let indexed = lines.iter().enumerate();
        let longest = indexed.max_by_key(|(_, line)| length(line));
        Self {
            longest: longest.map(|(index, _)| index).unwrap_or_default(),
            lines,
        }
    }

    pub(in crate::action) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// A line in the menu of what can be merged, or of what can be picked onto.
#[derive(Debug)]
pub(super) enum Source {
    /// The index of a ref in the snapshot.
    Ref(usize),
    /// A menu of its own.
    Group(String, Lines<Self>),
}

impl Source {
    pub(super) fn name(&self, snapshot: &RefSnapshot) -> String {
        match self {
            Self::Ref(index) => name_at(snapshot, *index).to_string(),
            Self::Group(name, _) => name.clone(),
        }
    }

    fn group(name: impl ToString, refs: Vec<usize>, snapshot: &RefSnapshot) -> Self {
        let refs = refs.into_iter().map(Self::Ref).collect();
        Self::Group(name.to_string(), lines(refs, snapshot))
    }
}

fn name_at(snapshot: &RefSnapshot, index: usize) -> &BStr {
    let found = snapshot.refs.get(index);
    found.map(|found| found.name.short()).unwrap_or_default()
}

fn lines(sources: Vec<Source>, snapshot: &RefSnapshot) -> Lines<Source> {
    Lines::new(sources, |source| match source {
        Source::Ref(index) => name_at(snapshot, *index).len(),
        Source::Group(name, _) => name.len(),
    })
}

/// What a ref is chosen for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Purpose {
    /// Merge it into this branch.
    Merge(Ref),
    /// Pick this commit onto it.
    CherryPick(CommitId),
}

impl Purpose {
    /// Whether a ref is offered. One that leads to the same commit is not.
    fn suits(&self, snapshot: &RefSnapshot, other: &Ref) -> bool {
        let name = &other.name;
        match self {
            Self::Merge(into) => {
                other.commit != into.commit
                    && match name.kind() {
                        RefKind::Branch | RefKind::Tag => true,
                        RefKind::RemoteBranch => {
                            into.upstream.as_ref() == Some(name)
                                || snapshot.split_remote(name).is_some()
                        }
                        RefKind::Stash | RefKind::Other => false,
                    }
            }
            Self::CherryPick(commit) => other.commit != *commit && name.kind() == RefKind::Branch,
        }
    }

    fn upstream(&self) -> Option<&RefName> {
        match self {
            Self::Merge(into) => into.upstream.as_ref(),
            Self::CherryPick(_) => None,
        }
    }

    /// What to do once a ref is chosen.
    pub(super) fn action(&self, chosen: &RefName) -> Option<Action> {
        Some(match self {
            Self::Merge(into) => Action::Merge {
                source: chosen.clone(),
                into: into.name.branch()?,
            },
            Self::CherryPick(commit) => Action::CherryPick {
                commit: *commit,
                onto: chosen.branch()?,
            },
        })
    }

    /// The upstream, the branches, and a group for each remote and for the tags.
    fn sources(&self, snapshot: &RefSnapshot) -> Lines<Source> {
        let (mut upstream, mut branches, mut tags) = (None, Vec::new(), Vec::new());
        let mut remotes = BTreeMap::<&RemoteName, Vec<_>>::new();
        for (index, other) in snapshot.refs.iter().enumerate() {
            let name = &other.name;
            if !self.suits(snapshot, other) {
                continue;
            }
            if self.upstream() == Some(name) {
                upstream = Some(Source::Ref(index));
                continue;
            }
            match name.kind() {
                RefKind::Branch => branches.push(Source::Ref(index)),
                RefKind::Tag => tags.push(index),
                _ => {
                    if let Some((remote, _)) = snapshot.split_remote(name) {
                        remotes.entry(remote).or_default().push(index);
                    }
                }
            }
        }
        let remotes = remotes
            .into_iter()
            .map(|(remote, branches)| Source::group(remote, branches, snapshot));
        let tags = (!tags.is_empty()).then(|| Source::group("Tags", tags, snapshot));
        let sources = upstream.into_iter().chain(branches).chain(remotes);
        lines(sources.chain(tags).collect(), snapshot)
    }
}

/// The refs that the latest menu offered. They are looked for again only if the menu is another
/// one, or if the refs were read again.
#[derive(Debug, Default)]
pub(crate) struct Sources {
    /// What the indices refer to.
    snapshot: Weak<RefSnapshot>,
    purpose: Option<Purpose>,
    /// Whether there is any.
    has_any: bool,
    /// All of them, once their menu was open.
    lines: Option<Rc<Lines<Source>>>,
}

impl Sources {
    /// Whether there is a ref for this purpose.
    pub(super) fn has_any(&mut self, snapshot: &Arc<RefSnapshot>, purpose: &Purpose) -> bool {
        let is_same = self.snapshot.as_ptr() == Arc::as_ptr(snapshot);
        if !is_same || self.purpose.as_ref() != Some(purpose) {
            let mut refs = snapshot.refs.iter();
            *self = Self {
                snapshot: Arc::downgrade(snapshot),
                has_any: refs.any(|other| purpose.suits(snapshot, other)),
                purpose: Some(purpose.clone()),
                lines: None,
            };
        }
        self.has_any
    }

    pub(super) fn lines(
        &mut self,
        snapshot: &Arc<RefSnapshot>,
        purpose: &Purpose,
    ) -> Rc<Lines<Source>> {
        // This drops the lines that are out of date.
        self.has_any(snapshot, purpose);
        let make = || Rc::new(purpose.sources(snapshot));
        Rc::clone(self.lines.get_or_insert_with(make))
    }
}

/// Draw the lines that are on screen. Each has to be one item as high as a button.
pub(in crate::action) fn show_lines<Line>(
    ui: &mut Ui,
    lines: &Lines<Line>,
    name: impl Fn(&Line) -> String,
    mut show: impl FnMut(&mut Ui, &str, &Line),
) {
    let label = |line| shortened(&name(line));
    let Lines { lines, longest } = lines;
    let padding = ui.spacing().button_padding * 2.0;
    let text_height = ui.text_style_height(&TextStyle::Button);
    let height = (text_height + padding.y).max(ui.spacing().interact_size.y);
    let area = ScrollArea::vertical().max_height(LONGEST_MENU);
    area.show_rows(ui, height, lines.len(), |ui, shown| {
        // The width that is set here leaves no room for the arrow of a submenu.
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        // The lines that are not drawn would widen the menu once they are scrolled to.
        if let Some(longest) = lines.get(*longest) {
            let text = WidgetText::from(label(longest));
            let text = text.into_galley(ui, None, f32::INFINITY, TextStyle::Button);
            ui.set_min_width(text.size().x + padding.x);
        }
        for line in lines.iter().skip(shown.start).take(shown.len()) {
            let id = ui.next_auto_id();
            show(ui, &label(line), line);
            // The arrow keys reach only what is drawn, so the next line is as well.
            let item = ui.ctx().read_response(id);
            if let Some(item) = item.filter(Response::gained_focus) {
                let around = item.rect.expand2(Vec2::new(0.0, height));
                ui.scroll_to_rect(around, None);
            }
        }
    });
}

#[cfg(test)]
mod tests;
