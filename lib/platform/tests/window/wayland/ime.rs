use super::{
    compositor::{Behaviour, Compositor, State, seat::KEY_A, text_input::Field},
    open, open_with, start,
};
use crate::probe::{Beginning, TestWindow};
use egui::{Id, TextEdit, Ui};
use wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::{
    ContentHint, ContentPurpose,
};
use wayland_server::protocol::{wl_keyboard::KeyState, wl_pointer::ButtonState, wl_seat::WlSeat};

fn open_and_attend(compositor: &Compositor) -> TestWindow {
    let window = open(compositor);
    compositor.act(|state| state.attend(true));
    wait_for_field(compositor, |field| field.is_enabled);
    window
}

fn wait_for_field(compositor: &Compositor, is_expected: impl Fn(Field) -> bool) -> Field {
    compositor.wait_for("state of the text field", |state| {
        Some(state.input_method.field).filter(|field| is_expected(*field))
    })
}

#[test]
fn a_text_is_composed_in_the_field_and_then_written() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    compositor.act(|state| {
        state.compose(|input| input.preedit_string(Some("にほ".to_owned()), 3, 6));
    });
    window.wait_for("the composed text", |report| report.text == "にほ");
    compositor.act(|state| {
        state.compose(|input| input.commit_string(Some("日本".to_owned())));
    });
    window.wait_for("the text", |report| report.text == "日本");
    window.close();
}

/// A Vietnamese input method without preedit writes a letter and then replaces it.
#[test]
fn a_letter_is_replaced_by_the_one_with_its_marks() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    for (deleted, written) in [(0, "t"), (0, "iê"), (2, "ế"), (0, "ng")] {
        compositor.act(|state| {
            state.compose(|input| {
                input.delete_surrounding_text(deleted, 0);
                input.commit_string(Some(written.to_owned()));
            });
        });
    }
    window.wait_for("the word", |report| report.text == "tiếng");
    window.close();
}

#[test]
fn the_candidates_appear_at_the_text_cursor() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    let first = wait_for_field(&compositor, |field| field.cursor.is_some());
    let [left, top, _, height] = first.cursor.unwrap();
    assert!((0..20).contains(&left) && (0..20).contains(&top) && height > 5);
    compositor.act(|state| {
        state.compose(|input| input.commit_string(Some("mmmmmmmm".to_owned())));
    });
    let moved = wait_for_field(&compositor, |field| field.cursor != first.cursor);
    assert!(moved.cursor.unwrap()[0] > left + 20);
    window.close();
}

/// Draw a field that holds a password if the window has been told so.
fn draw_field(ui: &mut Ui) {
    let is_secret = ui.data(|data| data.get_temp(Id::NULL).unwrap_or(false));
    let mut text = String::new();
    let field = TextEdit::singleline(&mut text).password(is_secret);
    ui.add(field).request_focus();
}

/// An input method would otherwise show the password, and learn it.
#[test]
fn the_input_method_knows_a_password() {
    let compositor = start();
    let beginning = Beginning {
        scene: Some(draw_field),
        ..Beginning::default()
    };
    let window = open_with(&compositor, compositor.options("Password"), beginning);
    compositor.act(|state| state.attend(true));
    let secret = ContentHint::HiddenText | ContentHint::SensitiveData;
    for (is_secret, content) in [
        (false, (ContentPurpose::Normal, ContentHint::None)),
        (true, (ContentPurpose::Password, secret)),
        (false, (ContentPurpose::Normal, ContentHint::None)),
    ] {
        window.order(move |ui, _| {
            ui.data_mut(|data| data.insert_temp(Id::NULL, is_secret));
        });
        window.order(|_, _| {});
        wait_for_field(&compositor, |field| field.content == Some(content));
    }
    window.close();
}

#[test]
fn the_input_method_is_off_where_nothing_takes_text() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    window.without_field();
    wait_for_field(&compositor, |field| !field.is_enabled);
    window.close();
}

/// Without that, the next window would show what was composed in this one.
#[test]
fn what_is_composed_goes_with_the_focus() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    compositor.act(|state| {
        state.compose(|input| input.preedit_string(Some("にほ".to_owned()), 0, 0));
    });
    window.wait_for("the composed text", |report| report.text == "にほ");
    compositor.act(|state| state.attend(false));
    window.wait_for("the empty field", |report| report.text.is_empty());
    compositor.act(|state| state.attend(true));
    wait_for_field(&compositor, |field| field.is_enabled);
    window.close();
}

/// The input method would otherwise go on with what it was composing.
#[test]
fn a_click_ends_what_is_being_composed() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    compositor.act(|state| {
        state.compose(|input| input.preedit_string(Some("にほ".to_owned()), 0, 0));
    });
    window.wait_for("the composed text", |report| report.text == "にほ");
    let starts = compositor.act(|state| state.input_method.starts);
    compositor.act(|state| {
        state.point(200.0, 100.0);
        state.button(0x110, ButtonState::Pressed);
        state.button(0x110, ButtonState::Released);
    });
    compositor.wait_for("new start", |state| {
        (state.input_method.starts > starts).then_some(())
    });
    // egui keeps the text, as if it had been typed.
    compositor.act(|state| {
        state.key(KEY_A, KeyState::Pressed);
        state.key(KEY_A, KeyState::Released);
    });
    window.wait_for("a later key", |report| report.text == "にほa");
    compositor.act(|state| {
        state.compose(|input| input.commit_string(Some("日".to_owned())));
    });
    window.wait_for("a later word", |report| report.text == "にほa日");
    window.close();
}

/// Each message makes an input method look at the field again, and maybe move its window.
#[test]
fn the_input_method_hears_nothing_where_nothing_changes() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    window.settle();
    let count = || compositor.act(|state| state.input_method.commits);
    let before = count();
    for _ in 0..5 {
        window.order(|_, _| {});
        window.wait_for("a frame", |_| true);
    }
    assert_eq!(count(), before);
    compositor.act(|state| state.attend(false));
    window.order(|ui, _| ui.ctx().set_zoom_factor(1.5));
    window.settle();
    assert_eq!(count(), before, "it looks elsewhere");
    window.close();
}

/// A letter that the user typed is not one of those that the input method may take back.
#[test]
fn a_letter_from_the_keyboard_is_not_replaced() {
    let compositor = start();
    let window = open_and_attend(&compositor);
    compositor.act(|state| {
        state.compose(|input| input.commit_string(Some("t".to_owned())));
        state.key(KEY_A, KeyState::Pressed);
        state.key(KEY_A, KeyState::Released);
    });
    window.wait_for("both letters", |report| report.text == "ta");
    compositor.act(|state| {
        state.compose(|input| {
            input.delete_surrounding_text(1, 0);
            input.commit_string(Some("i".to_owned()));
        });
    });
    window.wait_for("all of them", |report| report.text == "tai");
    window.close();
}

/// The input method would go on to serve a window that no longer listens to this user.
#[test]
fn a_user_who_is_gone_takes_the_input_method_along() {
    let compositor = Compositor::start(Behaviour {
        missing: vec!["wl_seat"],
        ..Behaviour::default()
    });
    let seat = compositor.act(|state| state.handle.create_global::<State, WlSeat, _>(9, ()));
    let window = open(&compositor);
    assert!(compositor.act(|state| state.input_method.is_heard()));
    compositor.act(|state| state.handle.remove_global::<State>(seat));
    compositor.wait_for("end of the input method", |state| {
        (!state.input_method.is_heard()).then_some(())
    });
    window.settle();
    window.close();
}
