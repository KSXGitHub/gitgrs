use crate::{
    bidi::{Aid, lay_out},
    dialog::focus_once,
    env::Env,
    text::Grid,
    widget::{boldness, is_menu_wanted},
};
use egui::{
    Color32, Event, FontId, Id, Key, Modifiers, Rect, ScrollArea, Stroke, TextBuffer, TextEdit,
    TextFormat, Ui,
    text::{CCursor, CCursorRange, LayoutJob},
    text_edit::{TextEditOutput, TextEditState},
    vec2,
};
use gitgrs_settings::{CommitPreferences, Margin};
use gitgrs_text::{Margins, subject_end};
use spelling::Spelling;
use std::{
    ops::Range,
    sync::{Arc, LazyLock},
};

mod spelling;

static FIELD: LazyLock<Id> = LazyLock::new(|| Id::unique("commit message"));

/// The field for the message.
pub(super) struct Editor {
    pub(super) text: String,
    has_opened: bool,
    spelling: Spelling,
    last_job: Option<LastJob>,
}

/// What the message was last laid out from. To make it takes a while if the message is long, and
/// it is the same in most frames.
struct LastJob {
    look: Look,
    job: LayoutJob,
}

/// How the parts of a message look.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    font: FontId,
    ink: Color32,
    /// The colours of what is past a margin.
    excess: Color32,
    on_excess: Color32,
    margins: Margins,
}

fn margins(preferences: &CommitPreferences) -> Margins {
    let shows = |margin: Margin| preferences.show_markup && margin.is_shown;
    let column = |margin| shows(margin).then(|| margin.column.get());
    Margins {
        subject: column(preferences.subject_margin),
        body: column(preferences.body_margin),
    }
}

/// Cut a text where each of the ranges starts and ends, and say which parts are in one.
fn cut(length: usize, ranges: &[Range<usize>]) -> Vec<(Range<usize>, bool)> {
    let mut parts = Vec::new();
    let mut end = 0;
    for range in ranges {
        parts.push((end..range.start, false));
        parts.push((range.clone(), true));
        end = range.end;
    }
    parts.push((end..length, false));
    parts.retain(|(part, _)| !part.is_empty());
    parts
}

impl Look {
    fn of(grid: &Grid, env: &Env<'_>) -> Self {
        Self {
            font: grid.font.clone(),
            ink: env.theme.ink.text,
            excess: env.theme.surface.excess,
            on_excess: env.theme.ink.on_excess,
            margins: margins(&env.preferences.commit),
        }
    }

    /// What [`Self::lay_out`] makes, or the last one if it would be the same.
    fn job(&self, text: &str, width: f32, last: &mut Option<LastJob>) -> LayoutJob {
        let is_same = |last: &&LastJob| {
            let job = &last.job;
            last.look == *self
                && job.wrap.max_width.to_bits() == width.to_bits()
                && job.text == text
        };
        if let Some(last) = last.as_ref().filter(is_same) {
            return last.job.clone();
        }
        let job = self.lay_out(text, width);
        *last = Some(LastJob {
            look: self.clone(),
            job: job.clone(),
        });
        job
    }

    fn lay_out(&self, text: &str, width: f32) -> LayoutJob {
        let mut job = LayoutJob::default();
        job.wrap.max_width = width;
        let plain = TextFormat::simple(self.font.clone(), self.ink);
        for (part, is_excess) in cut(text.len(), &self.margins.overflow(text)) {
            let mut format = plain.clone();
            if is_excess {
                format.color = self.on_excess;
                format.background = self.excess;
            }
            job.append(text.get(part).unwrap_or_default(), 0.0, format);
        }
        if text.is_empty() {
            // Otherwise the empty field would have no height.
            job.append("", 0.0, plain);
        }
        job
    }
}

/// The white space at the start of the line that a character is in, up to that character.
fn indentation(text: &str, character: usize) -> &str {
    let found = text.char_indices().nth(character);
    let end = found.map(|(byte, _)| byte).unwrap_or(text.len());
    let before = text.get(..end).unwrap_or_default();
    let line = before.rsplit('\n').next().unwrap_or_default();
    let rest = line.trim_start();
    line.strip_suffix(rest).unwrap_or_default()
}

impl Editor {
    pub(super) fn new(text: String) -> Self {
        Self {
            text,
            has_opened: false,
            spelling: Spelling::default(),
            last_job: None,
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, height: f32, env: &Env<'_>) {
        self.take_focus(ui);
        let grid = Grid::preferred(ui.painter(), env.preferences, env.preferences.staging.text);
        let look = Look::of(&grid, env);
        let mut last_job = self.last_job.take();
        let mut layouter = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
            let job = look.job(text.as_str(), width, &mut last_job);
            lay_out(ui, job)
        };
        let has_focus = ui.memory(|memory| memory.has_focus(*FIELD));
        if has_focus {
            self.indent(ui);
        }
        let wants_menu = has_focus && is_menu_wanted(ui);
        let aid = Aid::new(&self.text);
        let area = ScrollArea::vertical()
            .id_salt("message")
            .max_height(height)
            .min_scrolled_height(height);
        area.show(ui, |ui| {
            let field = TextEdit::multiline(&mut self.text)
                .id(*FIELD)
                .font(look.font.clone())
                .hint_text("Commit message")
                .desired_width(f32::INFINITY)
                .desired_rows(1)
                .min_size(vec2(0.0, height))
                .layouter(&mut layouter);
            let output = Aid::show(aid, ui, *FIELD, field);
            if env.preferences.commit.show_markup {
                self.paint_subject(ui, &output);
                paint_margin(ui, &output, &grid, env);
            }
            self.spelling
                .show(ui, &mut self.text, &output, wants_menu, env);
        });
        self.last_job = last_job;
    }

    /// Have the keyboard when the dialog opens, and again after a commit has failed. Nothing
    /// that is disabled keeps it.
    fn take_focus(&mut self, ui: &Ui) {
        if !ui.is_enabled() {
            let has_focus = ui.memory(|memory| memory.has_focus(*FIELD));
            self.has_opened &= !has_focus;
            return;
        }
        let mut is_new = !self.has_opened;
        focus_once(ui, &mut is_new, *FIELD);
        self.has_opened = !is_new;
    }

    /// Have a new line begin with the white space that the one before it begins with.
    fn indent(&self, ui: &Ui) {
        let is_new_line = |event: &Event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                },
            )
        };
        if !ui.input(|input| input.events.iter().any(is_new_line)) {
            return;
        }
        let state = TextEditState::load(ui, *FIELD);
        let Some(cursor) = state.and_then(|state| state.cursor.char_range()) else {
            return;
        };
        let indentation = indentation(&self.text, cursor.as_sorted_char_range().start.0);
        if indentation.is_empty() {
            return;
        }
        ui.input_mut(|input| {
            for event in input.events.iter_mut().filter(|event| is_new_line(event)) {
                *event = Event::Paste(format!("\n{indentation}"));
            }
        });
    }

    /// Draw the subject a second time, to make it bold.
    fn paint_subject(&self, ui: &Ui, output: &TextEditOutput) {
        let subject = self.text.get(..subject_end(&self.text));
        let mut left = subject.unwrap_or_default().chars().count();
        let mut bottom = 0.0;
        for row in &output.galley.rows {
            if left == 0 {
                break;
            }
            left = left.saturating_sub(row.char_count_including_newline().0);
            bottom = row.rect().bottom();
        }
        let clip = output.text_clip_rect;
        let lowest = (output.galley_pos.y + bottom).min(clip.bottom());
        let painter = ui.painter().with_clip_rect(clip.with_max_y(lowest));
        let position = output.galley_pos + vec2(boldness(ui.pixels_per_point()), 0.0);
        let ink = ui.visuals().text_color();
        painter.galley(position, Arc::clone(&output.galley), ink);
    }
}

/// Put the cursor into the field, before a character of the message.
fn move_cursor(ui: &Ui, character: usize) {
    let mut state = TextEditState::load(ui, *FIELD).unwrap_or_default();
    let cursor = CCursor::new(character);
    state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
    state.store(ui, *FIELD);
    ui.memory_mut(|memory| memory.request_focus(*FIELD));
}

/// Draw a line where the body of a message has to end at the right.
fn paint_margin(ui: &Ui, output: &TextEditOutput, grid: &Grid, env: &Env<'_>) {
    let margin = env.preferences.commit.body_margin;
    if !margin.is_shown {
        return;
    }
    let columns = usize::try_from(margin.column.get()).unwrap_or_default();
    let right = output.galley_pos.x + grid.width(columns);
    let rect: Rect = output.response.rect;
    if right < rect.right() {
        let stroke = Stroke::new(1.0, env.theme.surface.border);
        ui.painter().vline(right, rect.y_range(), stroke);
    }
}

#[cfg(test)]
mod tests;
