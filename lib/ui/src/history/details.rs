use crate::{
    avatar,
    bidi::{copyable, has_rtl, prose},
    diff::{DiffSettings, DiffView, show_options},
    env::{Env, WindowCommand},
    icon::Icon,
    notice::Notice,
    repository::{Opened, links::MessageLinks},
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE},
    widget::{bold, describe_choice, outline_focus},
};
use egui::{
    Align, CursorIcon, FontId, Label, Layout, Margin, Rect, RichText, ScrollArea, Sense, TextStyle,
    TextWrapMode, Ui, UiBuilder, WidgetText,
    text::{LayoutJob, TextFormat},
    vec2,
};
use gitgrs_git::{Commit, CommitId, FileChange, GitError, Repository, Signature};
use gitgrs_history::SearchQuery;
use gitgrs_text::{DateFormat, spell_controls};
use gitgrs_worker::{Cancel, JobFailure, Stream};
use std::sync::Arc;

/// How much of the first line of a message is shown above the rest.
const LONGEST_SUBJECT: usize = 400;
const AVATAR: f32 = 50.0;
/// The height that stays for the files and what is right above them.
const ROOM_FOR_FILES: f32 = 110.0;
/// The lowest pane that has room for who made a commit, its subject and a file.
pub(super) const LEAST_HEIGHT: f32 = 190.0;
/// The local parts of addresses that nobody reads.
const DEAF: [&str; 5] = ["noreply", "no-reply", "gnome-sysadmin", "root", "localhost"];

/// What a commit says and changes.
#[derive(Default)]
pub(crate) struct Details {
    wanted: Option<Wanted>,
    shown: Option<Shown>,
    job: Option<Stream<Detail, GitError>>,
}

/// A commit, and the parent that it is compared with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Wanted {
    commit: CommitId,
    parent: usize,
    /// Whether the history of a shallow clone ends here. The commit gets parents once the
    /// clone is deepened.
    is_cut: bool,
}

struct Shown {
    wanted: Wanted,
    commit: Commit,
    parents: Vec<Parent>,
    diff: DiffView,
}

/// A parent of a merge.
struct Parent {
    id: CommitId,
    /// None if the parent cannot be read.
    subject: Option<String>,
}

enum Detail {
    Commit {
        commit: Box<Commit>,
        parents: Vec<Parent>,
    },
    Files(Vec<FileChange>),
}

fn read(
    repository: &Repository,
    wanted: Wanted,
    cancel: &Cancel,
    emit: impl Fn(Detail),
) -> Result<(), GitError> {
    let commit = repository.commit(wanted.commit)?;
    let mut parents = Vec::new();
    if commit.parents.len() > 1 {
        parents.extend(commit.parents.iter().map(|parent| Parent {
            id: *parent,
            subject: subject_of(repository, *parent),
        }));
    }
    let (tree, parent) = (commit.tree, commit.parents.get(wanted.parent).copied());
    let commit = Box::new(commit);
    emit(Detail::Commit { commit, parents });
    let old = match parent {
        Some(parent) => repository.tree_of(parent)?,
        None => repository.empty_tree(),
    };
    emit(Detail::Files(repository.tree_changes(old, tree, cancel)?));
    Ok(())
}

fn subject_of(repository: &Repository, commit: CommitId) -> Option<String> {
    let commit = repository.commit(commit).ok()?;
    Some(commit.message.subject)
}

impl Details {
    /// Show another commit, as soon as it has been read.
    pub(crate) fn select(&mut self, commit: Option<CommitId>, opened: &Opened, env: &Env<'_>) {
        let wanted = commit.map(|commit| Wanted {
            commit,
            parent: self.wanted.map(|wanted| wanted.parent).unwrap_or_default(),
            is_cut: opened.snapshot.boundary.contains(&commit),
        });
        if self.wanted != wanted {
            let first = wanted.map(|wanted| Wanted {
                parent: 0,
                ..wanted
            });
            self.want(first, opened, env);
        }
    }

    fn want(&mut self, wanted: Option<Wanted>, opened: &Opened, env: &Env<'_>) {
        self.wanted = wanted;
        self.job = wanted.map(|wanted| {
            let repository = opened.repository.clone();
            env.spawner.stream(move |cancel, outbox| {
                read(&repository, wanted, cancel, |detail| outbox.send(detail))
            })
        });
        if wanted.is_none() {
            self.shown = None;
        }
    }

    fn poll(&mut self, opened: &Opened, env: &mut Env<'_>) {
        let (Some(job), Some(wanted)) = (&mut self.job, self.wanted) else {
            return;
        };
        for detail in job.drain() {
            match detail {
                Detail::Commit { commit, parents } => {
                    let mut diff = DiffView::new(opened.repository.clone());
                    diff.set_message(&body(&commit));
                    self.shown = Some(Shown {
                        wanted,
                        commit: *commit,
                        parents,
                        diff,
                    });
                }
                Detail::Files(files) => {
                    if let Some(shown) = &mut self.shown {
                        let is_open = files.len() == 1;
                        shown.diff.set_files(files, is_open, env);
                    }
                }
            }
        }
        if let Some(end) = job.poll_end() {
            self.job = None;
            if let Err(failure) = end {
                self.explain(&failure, wanted, env);
            }
        }
    }

    /// Say what could not be read, and leave nothing that is about another commit.
    fn explain(&mut self, failure: &JobFailure<GitError>, wanted: Wanted, env: &mut Env<'_>) {
        self.shown.take_if(|shown| shown.wanted != wanted);
        let title = match self.shown {
            Some(_) => "The changes of the commit could not be read",
            None => "The commit could not be read",
        };
        if let JobFailure::Failed(error) = failure {
            env.report(Notice::error(title, error));
        }
    }

    pub(crate) fn react_to_keys(&mut self, ui: &Ui) {
        if let Some(shown) = &mut self.shown {
            shown.diff.react_to_keys(ui);
        }
    }

    /// Have the keys scroll the diff.
    pub(crate) fn take_focus(&self, ui: &Ui) {
        if let Some(shown) = &self.shown {
            shown.diff.take_focus(ui);
        }
    }

    /// Draw the details. `query` is what the user looks for in the history.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        opened: &Opened,
        query: Option<&Arc<SearchQuery>>,
        env: &mut Env<'_>,
    ) {
        self.poll(opened, env);
        let Some(shown) = &mut self.shown else {
            return;
        };
        let top = UiBuilder::new().max_rect(rect);
        let header = ui.scope_builder(top, |ui| {
            ui.shrink_clip_rect(rect);
            let margin = Margin::symmetric(12, 10);
            egui::Frame::new()
                .inner_margin(margin)
                .show(ui, |ui| {
                    shown.show_header(ui, env, &opened.settings.links, most_of_commit(rect))
                })
                .inner
        });
        let preferences = &env.preferences.diff;
        let settings = DiffSettings {
            text: preferences.text,
            mode: preferences.mode,
            ignores_whitespace: preferences.ignore_whitespace,
            marks_parts: preferences.mark_within_lines,
            shows_whole_file: preferences.show_whole_file,
            shows_whole_message: preferences.show_whole_message,
            query,
            links: &opened.settings.links,
        };
        let rest = rect.with_min_y(header.response.rect.bottom());
        shown.diff.show(ui, rest, env, &settings);
        if let Some(parent) = header.inner {
            let wanted = Wanted {
                parent,
                ..shown.wanted
            };
            self.want(Some(wanted), opened, env);
        }
    }
}

/// The height that the author, the message and the parents get at most.
fn most_of_commit(pane: Rect) -> f32 {
    let half = pane.height() / 2.0;
    half.min(pane.height() - ROOM_FOR_FILES).max(0.0)
}

/// What of the message is under the header.
fn body(commit: &Commit) -> String {
    let message = &commit.message;
    if message.subject.len() > LONGEST_SUBJECT {
        return format!("{}\n\n{}", message.subject, message.body);
    }
    message.body.clone()
}

impl Shown {
    /// Draw what is above the files. What the commit says scrolls if it is higher than `most`,
    /// as with many parents or a long subject. Returns the parent to compare the commit with if
    /// the user chose another one.
    fn show_header(
        &mut self,
        ui: &mut Ui,
        env: &mut Env<'_>,
        links: &MessageLinks,
        most: f32,
    ) -> Option<usize> {
        ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
        // Otherwise nothing says that there are parents below.
        ui.spacing_mut().scroll.dormant_handle_opacity = 0.6;
        let area = ScrollArea::vertical()
            .id_salt(self.commit.id)
            .max_height(most)
            .auto_shrink([false, true]);
        let chosen = area.show(ui, |ui| self.show_commit(ui, env, links)).inner;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            self.show_expander(ui, env);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                show_options(ui, env);
                let id = RichText::new(self.commit.id.to_string()).color(env.theme.ink.dim);
                ui.add(Label::new(id).selectable(true).truncate());
            });
        });
        chosen
    }

    /// Draw who made the commit, and when, and what it is about.
    fn show_commit(&self, ui: &mut Ui, env: &mut Env<'_>, links: &MessageLinks) -> Option<usize> {
        let Commit {
            author, committer, ..
        } = &self.commit;
        ui.horizontal_top(|ui| {
            avatar::show(ui, &author.identity, AVATAR, env);
            ui.vertical(|ui| {
                show_person(ui, env, "", author);
                if committer != author {
                    show_person(ui, env, "Committed by ", committer);
                }
            });
        });
        ui.add_space(6.0);
        bold(ui, |ui| self.show_subject(ui, env, links));
        self.show_parents(ui)
    }

    fn show_subject(&self, ui: &mut Ui, env: &mut Env<'_>, links: &MessageLinks) {
        let subject = &self.commit.message.subject;
        let end = subject.floor_char_boundary(LONGEST_SUBJECT);
        let shown = subject.get(..end).unwrap_or(subject);
        if has_rtl(shown) {
            ui.horizontal_wrapped(|ui| show_reordered(ui, env, links, shown));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut done = 0;
            for link in links.find(shown) {
                ui.add(Label::new(
                    shown.get(done..link.range.start).unwrap_or_default(),
                ));
                let text = shown.get(link.range.clone()).unwrap_or_default();
                let text = RichText::new(text);
                let text = match links.colour(&link) {
                    Some(colour) => text.color(colour),
                    None => text,
                };
                if ui.link(text).on_hover_text(&link.target).clicked() {
                    env.command(WindowCommand::OpenUri(link.target));
                }
                done = link.range.end;
            }
            let rest = shown.get(done..).unwrap_or_default();
            let dots = if end < subject.len() { "…" } else { "" };
            ui.add(Label::new(format!("{rest}{dots}")).selectable(true));
        });
    }

    fn show_parents(&self, ui: &mut Ui) -> Option<usize> {
        let mut chosen = None;
        if !self.parents.is_empty() {
            ui.label("Parents");
        }
        for (index, parent) in self.parents.iter().enumerate() {
            let id: String = parent.id.to_string().chars().take(6).collect();
            let text = match &parent.subject {
                Some(subject) => format!("{id}: {subject}"),
                None => format!("{id} (cannot be read)"),
            };
            let is_on = index == self.wanted.parent;
            let response = ui.radio(is_on, text);
            if response.gained_focus() {
                response.scroll_to_me(None);
            }
            if response.clicked() && !is_on {
                chosen = Some(index);
            }
        }
        chosen
    }

    fn show_expander(&mut self, ui: &mut Ui, env: &Env<'_>) {
        if self.diff.file_count() < 2 {
            return;
        }
        let is_open = self.diff.are_all_open();
        let (icon, text) = if is_open {
            (Icon::Open, "Collapse all")
        } else {
            (Icon::Closed, "Expand all")
        };
        let font = FontId::proportional(TEXT_SIZE);
        let colour = env.theme.ink.dim;
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, colour);
        let size = galley.size() + vec2(20.0, 4.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        describe_choice(&response, text, is_open);
        let arrow = Rect::from_min_size(rect.min, vec2(14.0, rect.height()));
        let colour = if response.hovered() {
            env.theme.ink.text
        } else {
            colour
        };
        outline_focus(ui.painter(), &response, 2.0, env.theme);
        icon.paint(ui.painter(), arrow, colour);
        let corner = rect.min + vec2(20.0, 2.0);
        ui.painter()
            .galley_with_override_text_color(corner, galley, colour);
        if response.clicked() {
            self.diff.open_all(!is_open);
        }
    }
}

/// Draw a subject whose parts are not beside each other in the order of the text, so that it has
/// to be drawn as a whole.
fn show_reordered(ui: &mut Ui, env: &mut Env<'_>, links: &MessageLinks, subject: &str) {
    let plain = TextFormat::simple(TextStyle::Body.resolve(ui.style()), env.theme.ink.text);
    let found = links.find(subject);
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let mut done = 0;
    for link in &found {
        let before = subject.get(done..link.range.start).unwrap_or_default();
        job.append(before, 0.0, plain.clone());
        let format = TextFormat {
            color: links.colour(link).unwrap_or(env.theme.ink.link),
            ..plain.clone()
        };
        job.append(
            subject.get(link.range.clone()).unwrap_or_default(),
            0.0,
            format,
        );
        done = link.range.end;
    }
    job.append(subject.get(done..).unwrap_or_default(), 0.0, plain);
    let (response, character) = prose(ui, job);
    let byte = character.and_then(|character| subject.char_indices().nth(character));
    let link = byte.and_then(|(byte, _)| {
        let mut found = found.into_iter();
        found.find(|link| link.range.contains(&byte))
    });
    let Some(link) = link else {
        return;
    };
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.on_hover_text(&link.target).clicked() {
        env.command(WindowCommand::OpenUri(link.target));
    }
}

fn show_person(ui: &mut Ui, env: &mut Env<'_>, role: &str, person: &Signature) {
    let identity = &person.identity;
    let email = identity.email.to_string();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        let between = WidgetText::from(" <>").into_galley(ui, None, f32::INFINITY, TextStyle::Body);
        ui.set_max_width(ui.available_width() - between.size().x);
        // The signs beside the address stay there, from whichever side the name is read.
        let name = format!("{role}{}", spell_controls(&identity.name.to_string()));
        copyable(ui, name, TextWrapMode::Truncate);
        ui.add(Label::new(" <").extend());
        let local = email.split('@').next().unwrap_or_default();
        let shown = spell_controls(&email);
        if DEAF.contains(&local) {
            ui.add(Label::new(shown).selectable(true));
        } else if ui.link(shown).clicked() {
            env.command(WindowCommand::OpenUri(format!("mailto:{email}")));
        }
        ui.add(Label::new(">").extend());
    });
    let format = DateFormat::try_from(env.preferences.commit.date_format.clone());
    let format = format.unwrap_or_default();
    let date = format.write(person.timestamp.seconds, person.timestamp.offset_seconds);
    let date = RichText::new(date)
        .size(SMALL_TEXT_SIZE)
        .color(env.theme.ink.dim);
    ui.add(Label::new(date).selectable(true).truncate());
}

#[cfg(test)]
mod tests;
