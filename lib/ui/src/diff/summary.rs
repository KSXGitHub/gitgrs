use super::{
    content::{Extent, measure},
    header::paint_extent,
};
use crate::{
    env::Env,
    theme::{TEXT_SIZE, Theme},
    widget::{elide_middle, line},
};
use egui::{FontId, Rect, ScrollArea, Sense, Ui, pos2, vec2};
use gitgrs_diff::Whitespace;
use gitgrs_git::{FileChange, GitError, Repository};
use gitgrs_worker::Stream;
use std::sync::Arc;

const ROW_HEIGHT: f32 = 28.0;
/// How many files are shown before the list scrolls.
const MOST_ROWS: usize = 3;
const EXTENT_WIDTH: f32 = 74.0;

/// A list of files with how much of each has changed.
pub(crate) struct Summary {
    files: Vec<(Arc<FileChange>, Option<Extent>)>,
    counting: Option<Stream<(usize, Extent), GitError>>,
}

/// Count the lines that differ in one file after another.
pub(super) fn count(
    repository: Repository,
    files: Vec<Arc<FileChange>>,
    whitespace: Whitespace,
    env: &Env<'_>,
) -> Stream<(usize, Extent), GitError> {
    env.spawner.stream(move |cancel, outbox| {
        let mut reader = repository.content_reader()?;
        for (index, change) in files.iter().enumerate() {
            if cancel.is_cancelled() {
                break;
            }
            // What is wrong with the file is said once somebody opens it.
            if let Ok(extent) = measure(&mut reader, change, whitespace) {
                outbox.send((index, extent));
            }
        }
        Ok(())
    })
}

impl Summary {
    pub(crate) fn new(repository: Repository, files: Vec<Arc<FileChange>>, env: &Env<'_>) -> Self {
        let counting = count(repository, files.clone(), Whitespace::Compare, env);
        Self {
            files: files.into_iter().map(|file| (file, None)).collect(),
            counting: Some(counting),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    fn poll(&mut self) {
        let Some(counting) = &mut self.counting else {
            return;
        };
        for (index, extent) in counting.drain() {
            if let Some((_, known)) = self.files.get_mut(index) {
                *known = Some(extent);
            }
        }
        if counting.poll_end().is_some() {
            self.counting = None;
        }
    }

    /// Draw the list, which takes as much room as it needs up to a few rows.
    pub(crate) fn show(&mut self, ui: &mut Ui, theme: &Theme) {
        self.poll();
        #[expect(clippy::cast_precision_loss, reason = "there are only a few")]
        let height = self.files.len().min(MOST_ROWS) as f32 * ROW_HEIGHT;
        ui.spacing_mut().item_spacing.y = 0.0;
        let area = ScrollArea::vertical()
            .id_salt("summary")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false);
        area.show_rows(ui, ROW_HEIGHT, self.files.len(), |ui, rows| {
            let files = self.files.iter().skip(rows.start).take(rows.len());
            for (change, extent) in files {
                show_row(ui, change, *extent, theme);
            }
        });
    }
}

fn show_row(ui: &mut Ui, change: &FileChange, extent: Option<Extent>, theme: &Theme) {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let path = change.path().map(ToString::to_string).unwrap_or_default();
    let corner = pos2(rect.left(), rect.top() + 4.0);
    let bar = Rect::from_min_size(corner, vec2(EXTENT_WIDTH, 20.0));
    paint_extent(ui.painter(), bar, extent, theme);
    let rest = rect.with_min_x(bar.right() + 12.0);
    let font = FontId::proportional(TEXT_SIZE);
    let shown = elide_middle(ui.painter(), &path, &font, rest.width());
    line(ui.painter(), rest, &shown, font, theme.ink.text);
    response.on_hover_text(path);
}
