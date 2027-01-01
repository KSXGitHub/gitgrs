use crate::{
    env::Env,
    picture::{WHOLE, upload},
};
use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Id, Sense, TextureHandle, Ui, Vec2,
    epaint::RectShape,
};
use gitgrs_avatar::{AvatarKey, Avatars, FetchError};
use gitgrs_git::Identity;
use gitgrs_picture::{Bitmap, Format};
use gitgrs_worker::{Spawner, Task};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

const COLOURS: [Color32; 8] = [
    Color32::from_rgb(0x1c, 0x71, 0xd8),
    Color32::from_rgb(0x2e, 0x8b, 0x57),
    Color32::from_rgb(0xa5, 0x1d, 0x2d),
    Color32::from_rgb(0x81, 0x3d, 0x9c),
    Color32::from_rgb(0x86, 0x5e, 0x3c),
    Color32::from_rgb(0xc6, 0x46, 0x00),
    Color32::from_rgb(0x1f, 0x7a, 0x8c),
    Color32::from_rgb(0x5e, 0x5c, 0x64),
];
/// A server may send a larger picture than it was asked for.
const MOST_PIXELS: u32 = 256;
/// How many people are remembered before all of them are forgotten.
const MOST_PEOPLE: usize = 500;
/// How many questions may wait for an answer at once, each of them on a thread of its own.
const MOST_QUESTIONS: usize = 4;
/// How long to wait before a server that did not answer is asked again.
const PAUSE: Duration = Duration::from_mins(1);

/// The pictures that this window has shown.
struct Gallery {
    avatars: Avatars,
    people: HashMap<AvatarKey, Portrait>,
}

/// What is known about the picture of a person.
enum Portrait {
    Sought(Task<Option<Bitmap>, FetchError>),
    Found(TextureHandle),
    /// They have none.
    Absent,
    /// The server did not answer.
    Failed(Instant),
}

fn gallery_id() -> Id {
    Id::unique("pictures of people")
}

/// Say where the pictures of people come from. Without this, nobody has one.
pub(crate) fn find_in(context: &Context, avatars: Avatars) {
    let gallery = Gallery {
        avatars,
        people: HashMap::new(),
    };
    let gallery = Arc::new(Mutex::new(gallery));
    context.data_mut(|data| data.insert_temp(gallery_id(), gallery));
}

fn find(avatars: &Avatars, key: &AvatarKey) -> Result<Option<Bitmap>, FetchError> {
    let found = avatars.find(key)?;
    let format = Format::of(Path::new("avatar.png"));
    let decode = |(bytes, format): (Vec<u8>, _)| Bitmap::decode(&bytes, format).ok();
    let mut bitmap = found.picture.zip(format).and_then(decode);
    while let Some(large) =
        bitmap.take_if(|bitmap| bitmap.width().max(bitmap.height()) > MOST_PIXELS)
    {
        bitmap = Some(large.halved());
    }
    Ok(bitmap)
}

impl Gallery {
    /// Take over what the server has said.
    fn poll(&mut self, context: &Context) {
        for portrait in self.people.values_mut() {
            if let Portrait::Sought(task) = portrait
                && let Some(answer) = task.poll()
            {
                *portrait = match answer {
                    Ok(Some(bitmap)) => Portrait::Found(upload(context, &bitmap)),
                    Ok(None) => Portrait::Absent,
                    Err(_) => Portrait::Failed(Instant::now()),
                };
            }
        }
    }

    fn get(
        &mut self,
        key: AvatarKey,
        context: &Context,
        spawner: &Spawner,
    ) -> Option<TextureHandle> {
        self.poll(context);
        match self.people.get(&key) {
            Some(Portrait::Found(texture)) => return Some(texture.clone()),
            Some(Portrait::Failed(since)) if since.elapsed() > PAUSE => {}
            Some(_) => return None,
            None => {}
        }
        let is_sought = |portrait: &&Portrait| matches!(portrait, Portrait::Sought(_));
        if self.people.values().filter(is_sought).count() < MOST_QUESTIONS {
            if self.people.len() >= MOST_PEOPLE {
                self.people.clear();
            }
            let (avatars, wanted) = (self.avatars.clone(), key.clone());
            let answer = spawner.spawn_waiting(move |_, _| find(&avatars, &wanted));
            self.people.insert(key, Portrait::Sought(answer));
        }
        None
    }
}

/// The picture of a person, if the user lets this program ask for it and it is there.
fn picture(ui: &Ui, person: &Identity, env: &Env<'_>) -> Option<TextureHandle> {
    if !env.preferences.interface.use_gravatar {
        return None;
    }
    let key = AvatarKey::of(&person.email.to_string())?;
    let gallery: Arc<Mutex<Gallery>> = ui.data(|data| data.get_temp(gallery_id()))?;
    let mut gallery = gallery.lock().unwrap_or_else(PoisonError::into_inner);
    gallery.get(key, ui.ctx(), env.background)
}

/// Up to two letters that a name begins with.
fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let words = [words.next(), words.next_back()].into_iter().flatten();
    let mut letters = words.map(str::chars);
    let letters = letters
        .by_ref()
        .filter_map(|mut letters| letters.find(|letter| letter.is_alphanumeric()));
    letters.flat_map(char::to_uppercase).collect()
}

/// Draw the picture of a person, or else one that stands for them.
pub(crate) fn show(ui: &mut Ui, person: &Identity, size: f32, env: &Env<'_>) {
    let Some(texture) = picture(ui, person, env) else {
        return show_initials(ui, person, size);
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a picture of a person is small"
    )]
    let radius = CornerRadius::same((size / 2.0) as u8);
    let shape = RectShape::filled(rect, radius, Color32::WHITE);
    ui.painter().add(shape.with_texture(texture.id(), WHOLE));
}

/// Draw the initials of a person in a circle of a colour that they always have.
pub(crate) fn show_initials(ui: &mut Ui, person: &Identity, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let mut hasher = DefaultHasher::new();
    person.email.hash(&mut hasher);
    let index = hasher.finish().checked_rem(COLOURS.len() as u64);
    let index = index.map(usize::try_from).and_then(Result::ok);
    let colour = index.and_then(|index| COLOURS.get(index)).copied();
    let colour = colour.unwrap_or(Color32::GRAY);
    let painter = ui.painter();
    painter.circle_filled(rect.center(), size / 2.0, colour);
    let font = FontId::proportional(size * 0.4);
    let initials = initials(&person.name.to_string());
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initials,
        font,
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests;
