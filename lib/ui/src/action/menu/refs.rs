//! Menus of refs, of which a repository can have many thousands.

use crate::widget::shortened;
use bstr::BStr;
use egui::{Response, ScrollArea, TextStyle, Ui, Vec2, WidgetText};
use gitgrs_git::{Ref, RefKind, RefName, RefSnapshot, RemoteName};
use std::collections::BTreeMap;

/// How high a menu of refs can be before it scrolls.
const LONGEST_MENU: f32 = 420.0;

/// A line in the menu of what can be merged.
#[derive(Debug)]
pub(super) enum Source<'snapshot> {
    Ref(&'snapshot RefName),
    /// A menu of its own.
    Group(&'snapshot BStr, Vec<Self>),
}

impl Source<'_> {
    pub(super) fn name(&self) -> &BStr {
        match self {
            Self::Ref(name) => name.short(),
            Self::Group(name, _) => name,
        }
    }
}

/// Whether `other` is offered. A ref to the commit that `into` has already is not.
fn is_source(snapshot: &RefSnapshot, other: &Ref, into: &Ref) -> bool {
    let name = &other.name;
    other.commit != into.commit
        && match name.kind() {
            RefKind::Branch | RefKind::Tag => true,
            RefKind::RemoteBranch => {
                into.upstream.as_ref() == Some(name) || snapshot.split_remote(name).is_some()
            }
            RefKind::Stash | RefKind::Other => false,
        }
}

/// Whether [`sources`] has anything, which is asked in every frame of the menu around it.
pub(super) fn can_merge(snapshot: &RefSnapshot, into: &Ref) -> bool {
    let mut refs = snapshot.refs.iter();
    refs.any(|other| is_source(snapshot, other, into))
}

/// The upstream, the branches, and a group for each remote and for the tags.
pub(super) fn sources<'snapshot>(
    snapshot: &'snapshot RefSnapshot,
    into: &Ref,
) -> Vec<Source<'snapshot>> {
    let (mut upstream, mut branches, mut tags) = (None, Vec::new(), Vec::new());
    let mut remotes = BTreeMap::<&RemoteName, Vec<_>>::new();
    for Ref { name, commit, .. } in &snapshot.refs {
        if *commit == into.commit {
            continue;
        }
        let source = Source::Ref(name);
        if into.upstream.as_ref() == Some(name) {
            upstream = Some(source);
            continue;
        }
        match name.kind() {
            RefKind::Branch => branches.push(source),
            RefKind::Tag => tags.push(source),
            RefKind::RemoteBranch => {
                if let Some((remote, _)) = snapshot.split_remote(name) {
                    remotes.entry(remote).or_default().push(source);
                }
            }
            RefKind::Stash | RefKind::Other => {}
        }
    }
    let remotes = remotes
        .into_iter()
        .map(|(remote, branches)| Source::Group(remote.as_bstr(), branches));
    let tags = (!tags.is_empty()).then(|| Source::Group("Tags".into(), tags));
    upstream
        .into_iter()
        .chain(branches)
        .chain(remotes)
        .chain(tags)
        .collect()
}

/// Draw the lines that are on screen. Each has to be one item as high as a button.
pub(in crate::action) fn show_lines<Line>(
    ui: &mut Ui,
    lines: &[Line],
    name: impl Fn(&Line) -> &BStr,
    mut show: impl FnMut(&mut Ui, &str, &Line),
) {
    let label = |line| shortened(&name(line).to_string());
    let padding = ui.spacing().button_padding * 2.0;
    let text_height = ui.text_style_height(&TextStyle::Button);
    let height = (text_height + padding.y).max(ui.spacing().interact_size.y);
    let longest = lines.iter().max_by_key(|line| name(line).len());
    let area = ScrollArea::vertical().max_height(LONGEST_MENU);
    area.show_rows(ui, height, lines.len(), |ui, shown| {
        // The lines that are not drawn would widen the menu once they are scrolled to.
        if let Some(longest) = longest {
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
