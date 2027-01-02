//! The text above the files, of which only the first lines are shown if it is long.

use super::DiffSettings;
use crate::{
    accounts::{Person, show_accounts},
    env::Env,
    icon::Icon,
    mail,
    scroll::View,
    text::{
        Area, AreaResponse, Grid, LinkTarget, NamedPerson, PlainRows, ProseStyle, RowIndex,
        TextArea, TextRows, copy_menu, plain_area,
    },
    theme::{TEXT_SIZE, Theme},
    widget::{describe_choice, line, outline_focus},
};
use egui::{Color32, FontId, Id, Mesh, Painter, Rect, Response, Sense, Ui, pos2, vec2};
use gitgrs_diff::Text;
use gitgrs_git::{CommitId, TextEncoding, TrailerPerson, trailer_people};
use gitgrs_history::SearchQuery;
use gitgrs_worker::{Cancel, Task};
use std::{convert::Infallible, sync::Arc};

/// What is left free under the message, in points.
pub(super) const MARGIN: u64 = 10;
/// A message with more lines than this can be folded.
const MOST_LINES: u64 = 8;
/// How many lines are left at most of a message that is folded.
const FOLDED_LINES: u64 = 5;
/// How many lines are shown above the one that a search has found.
const LINES_BEFORE_MATCH: u64 = 3;
/// The height of what folds the message, in points.
const HEADER_HEIGHT: u32 = 28;

pub(super) struct Message {
    commit: CommitId,
    rows: Arc<PlainRows>,
    area: TextArea,
    /// Who the trailers name.
    people: Vec<NamedPerson>,
    /// Whether all of it was shown in the last frame, if there was one.
    was_whole: Option<bool>,
    lookup: Lookup,
}

/// Finds the first row that the search of the history is about.
#[derive(Default)]
struct Lookup {
    query: Option<Arc<SearchQuery>>,
    job: Option<Task<Option<Match>, Infallible>>,
    found: Option<Match>,
}

#[derive(Clone, Copy, Debug)]
struct Match {
    row: RowIndex,
    /// The byte of the row that it ends before.
    end: usize,
}

impl Lookup {
    fn update(&mut self, query: Option<&Arc<SearchQuery>>, rows: &Arc<PlainRows>, env: &Env<'_>) {
        if self.query.as_ref() != query {
            let job = query.cloned().map(|query| {
                let rows = Arc::clone(rows);
                let find = move |cancel: &Cancel, _: &_| Ok(find(&rows, &query, cancel));
                env.spawner.spawn(find)
            });
            *self = Self {
                query: query.cloned(),
                job,
                found: None,
            };
        }
        if let Some(result) = self.job.as_mut().and_then(Task::poll) {
            self.job = None;
            self.found = result.unwrap_or_default();
        }
    }
}

fn find(rows: &PlainRows, query: &SearchQuery, cancel: &Cancel) -> Option<Match> {
    let mut rows = (0..rows.count())
        .map(RowIndex)
        .take_while(|_| !cancel.is_cancelled())
        .map(|row| (row, rows.text(row)));
    rows.find_map(|(row, text)| {
        let end = query.end_in(&text)?;
        Some(Match { row, end })
    })
}

impl Message {
    pub(super) fn new(commit: CommitId, text: &str) -> Self {
        let people = people_in(text);
        let text = Text::try_from(text.as_bytes().to_vec()).unwrap_or_default();
        let (rows, area) = plain_area(text, TextEncoding::default());
        Self {
            commit,
            rows,
            area,
            people,
            was_whole: None,
            lookup: Lookup::default(),
        }
    }

    /// Whether it can be folded.
    fn is_long(&self) -> bool {
        self.area.line_count() > MOST_LINES
    }

    /// How many lines are left when it is folded. Blank ones at the end would be a gap above the
    /// files.
    fn folded_lines(&self) -> u64 {
        let mut counts = (1..=FOLDED_LINES).rev();
        let is_filled = |count: &u64| !self.area.is_blank(count.saturating_sub(1));
        counts.find(is_filled).unwrap_or(1)
    }

    fn is_folded(&self) -> bool {
        self.is_long() && !self.was_whole.unwrap_or(true)
    }

    /// Show as much of it as the user has chosen. Returns whether that is another part than in
    /// the last frame.
    pub(super) fn update(&mut self, env: &Env<'_>, settings: &DiffSettings<'_>) -> bool {
        self.lookup.update(settings.query, &self.rows, env);
        let is_whole = settings.shows_whole_message;
        let was_whole = self.was_whole.replace(is_whole);
        // A message that turns out to be long is not drawn over the files in between.
        let most = if self.is_long() {
            self.folded_lines()
        } else {
            MOST_LINES
        };
        self.area.show_at_most((!is_whole).then_some(most));
        self.is_long() && was_whole.is_some_and(|was_whole| was_whole != is_whole)
    }

    fn header_height(&self) -> u32 {
        if self.is_long() { HEADER_HEIGHT } else { 0 }
    }

    /// How high it is with what folds it.
    pub(super) fn height(&self, grid: &Grid) -> u64 {
        let text = self.area.height(grid);
        text.saturating_add(self.header_height().into())
            .saturating_add(MARGIN)
    }

    /// The line that the search is about, if it is none of the first ones.
    fn match_below(&self) -> Option<u64> {
        let found = self.lookup.found?;
        let line = self.area.line_of(found.row, found.end.saturating_sub(1));
        (line >= FOLDED_LINES).then_some(line)
    }

    /// Where to scroll to after it was folded or unfolded, in points from its top.
    pub(super) fn start(&self, grid: &Grid) -> u64 {
        if self.is_folded() {
            return 0;
        }
        let line = self.match_below().unwrap_or_default();
        let line = line.saturating_sub(LINES_BEFORE_MATCH);
        line.saturating_mul(grid.row_height().into())
    }

    /// Draw what is on screen of it. Returns the response of the text.
    pub(super) fn show(
        &mut self,
        ui: &Ui,
        env: &mut Env<'_>,
        id: Id,
        view: &View,
        grid: &Grid,
        settings: &DiffSettings<'_>,
    ) -> Response {
        let is_long = self.is_long();
        let area = Area {
            id,
            view,
            top: self.header_height().into(),
            left: view.rect.left() + 6.0,
            right: view.rect.right() - 6.0,
            grid,
            wraps: true,
            selects_text: true,
        };
        let style = ProseStyle {
            rows: &self.rows,
            people: if settings.opened.snapshot.remotes.is_empty() {
                &[]
            } else {
                &self.people
            },
            links: &settings.opened.settings.links,
            theme: env.theme,
        };
        let AreaResponse { response, link, .. } = self.area.show(ui, env, &area, &style);
        match link.filter(|_| response.clicked()) {
            None => {}
            Some(LinkTarget::Uri(link)) => mail::follow(link, env),
            Some(LinkTarget::Person { name, email }) => {
                let person = Person {
                    name,
                    email: email.into(),
                    commit: self.commit,
                    role: None,
                };
                show_accounts(env, settings.opened, person);
            }
        }
        copy_menu(&response, || self.area.selected_text(), env);
        if is_long {
            if self.is_folded() {
                let height = 2.0 * grid.row_height() as f32;
                let bottom = view.y(self.height(grid).saturating_sub(MARGIN));
                let end = Rect::from_x_y_ranges(view.rect.x_range(), bottom - height..=bottom);
                fade(ui.painter(), end, env.theme.surface.pane);
            }
            self.show_header(ui, env, id.with("header"), view, grid);
        }
        response
    }

    /// Draw what folds the message. It stays in sight as long as any of the lines under it, so
    /// that it is where the pointer is after a click.
    fn show_header(&self, ui: &Ui, env: &mut Env<'_>, id: Id, view: &View, grid: &Grid) {
        let height = self.height(grid).saturating_sub(MARGIN);
        let lowest = height.saturating_sub(HEADER_HEIGHT.into());
        let top = view.y(view.range().start.min(lowest));
        let size = vec2(view.rect.width(), HEADER_HEIGHT as f32);
        let rect = Rect::from_min_size(pos2(view.rect.left(), top), size);
        let response = ui.interact(rect.intersect(ui.clip_rect()), id, Sense::click());
        let is_folded = self.is_folded();
        let found = self.match_below().filter(|_| is_folded);
        let text = if is_folded {
            title(self.area.line_count(), found)
        } else {
            "Show less of the message".to_owned()
        };
        describe_choice(&response, &text, !is_folded);
        paint_header(ui.painter(), &response, rect, is_folded, env.theme);
        let ink = if found.is_some() {
            env.theme.ink.link
        } else if response.hovered() {
            env.theme.ink.text
        } else {
            env.theme.ink.dim
        };
        let place = rect.with_min_x(rect.left() + 32.0);
        let place = place.with_max_x(rect.right() - 12.0);
        let font = FontId::proportional(TEXT_SIZE);
        line(ui.painter(), place, &text, font, ink);
        if response.clicked() {
            let preferences = &env.files.preferences;
            preferences.update(move |preferences| preferences.diff.show_whole_message = is_folded);
        }
    }

    pub(super) fn clear_selection(&mut self) {
        self.area.clear_selection();
    }

    pub(super) fn selected_text(&self) -> Option<String> {
        self.area.selected_text()
    }
}

/// Who the trailers of a message name, and in which rows.
fn people_in(text: &str) -> Vec<NamedPerson> {
    let named = |person: TrailerPerson| {
        let before = text.get(..person.range.start)?;
        let start = before.rfind('\n').map(|end| end.saturating_add(1));
        let start = start.unwrap_or_default();
        let range = person.range;
        Some(NamedPerson {
            row: RowIndex(before.matches('\n').count()),
            range: range.start.checked_sub(start)?..range.end.checked_sub(start)?,
            name: person.name,
            email: person.email,
        })
    };
    trailer_people(text).into_iter().filter_map(named).collect()
}

fn title(lines: u64, found: Option<u64>) -> String {
    let found = found.map(|line| format!(" (match on line {})", line.saturating_add(1)));
    let found = found.unwrap_or_default();
    format!("Show all {lines} lines of the message{found}")
}

fn paint_header(
    painter: &Painter,
    response: &Response,
    rect: Rect,
    is_folded: bool,
    theme: &Theme,
) {
    let fill = if response.hovered() {
        theme.surface.hovered
    } else {
        theme.surface.pane
    };
    painter.rect_filled(rect, 0.0, fill);
    outline_focus(painter, response, 0.0, theme);
    let icon = if is_folded { Icon::Closed } else { Icon::Open };
    let middle = pos2(rect.left() + 17.0, rect.center().y);
    let arrow = Rect::from_center_size(middle, vec2(14.0, 14.0));
    icon.paint(painter, arrow, theme.ink.text);
}

/// Let what is in `rect` pass into a colour towards its bottom, because there is more of it.
fn fade(painter: &Painter, rect: Rect, colour: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(rect.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(rect.left_bottom(), colour);
    mesh.colored_vertex(rect.right_bottom(), colour);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(mesh);
}

#[cfg(test)]
mod tests;
