use crate::{
    env::Env,
    picture::{ShownPicture, decode, fit, natural_size, on_pixel},
    scroll::Scroll,
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE},
    widget::inside,
};
use egui::{Align2, FontId, Id, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use gitgrs_diff::Text;
use gitgrs_picture::{Format, Picture};
use gitgrs_worker::Task;

const MARGIN: f32 = 16.0;
const CAPTION: f32 = 26.0;

/// The picture that a file holds.
pub(super) enum Exhibit {
    /// A drawing that nobody has looked at yet, as the text that describes it.
    Unread(Text, Format),
    Reading(Task<Picture, String>),
    Shown(Box<ShownPicture>),
    /// Why it cannot be shown.
    Failed(String),
}

impl Exhibit {
    pub(super) fn of_bytes(bytes: &[u8], format: Format) -> Self {
        match decode(bytes, format) {
            Ok(bitmap) => Self::Shown(Box::new(ShownPicture::new(bitmap.into()))),
            Err(reason) => Self::Failed(reason),
        }
    }

    fn poll(&mut self, env: &Env<'_>) {
        let next = match self {
            Self::Unread(text, format) => {
                let (text, format) = (text.clone(), *format);
                let job = move |_: &_, _: &_| decode(text.bytes(), format).map(Picture::from);
                Self::Reading(env.spawner.spawn(job))
            }
            Self::Reading(task) => match task.poll() {
                None => return,
                Some(Ok(picture)) => Self::Shown(Box::new(ShownPicture::new(picture))),
                Some(Err(failure)) => Self::Failed(failure.to_string()),
            },
            Self::Shown(_) | Self::Failed(_) => return,
        };
        *self = next;
    }

    pub(super) fn show(&mut self, ui: &mut Ui, rect: Rect, scroll: &mut Scroll, env: &Env<'_>) {
        self.poll(env);
        let text = match self {
            Self::Shown(shown) => return show_picture(shown, ui, rect, scroll, env),
            Self::Failed(reason) => reason.as_str(),
            Self::Unread(..) | Self::Reading(_) => "Loading…",
        };
        let font = FontId::proportional(TEXT_SIZE);
        let painter = ui.painter_at(rect);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            font,
            env.theme.ink.dim,
        );
    }
}

fn show_picture(
    shown: &mut ShownPicture,
    ui: &mut Ui,
    rect: Rect,
    scroll: &mut Scroll,
    env: &Env<'_>,
) {
    let (width, height) = shown.size();
    let size = natural_size(width, height, ui.pixels_per_point());
    let size = fit(size, rect.width() - 2.0 * MARGIN);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a cast of a float saturates"
    )]
    let content = (size.y + CAPTION + 2.0 * MARGIN).ceil() as u64;
    let view = scroll.view(ui, rect, content);
    let ui = &inside(ui, rect);
    let painter = ui.painter();
    let corner = pos2(rect.center().x - size.x / 2.0, view.y(0) + MARGIN);
    let place = Rect::from_min_size(on_pixel(painter, corner), size);
    let stroke = Stroke::new(1.0, env.theme.surface.border);
    painter.rect_stroke(place, 0.0, stroke, StrokeKind::Outside);
    shown.paint(painter, place, 1.0);
    painter.text(
        place.center_bottom() + vec2(0.0, CAPTION / 2.0),
        Align2::CENTER_CENTER,
        format!("{width} x {height}"),
        FontId::proportional(SMALL_TEXT_SIZE),
        env.theme.ink.dim,
    );
    scroll.bar(ui, Id::unique("file picture"), &view, content, env.theme);
}
