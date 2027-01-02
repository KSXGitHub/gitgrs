use super::{PointerSurface, ThemedCursor};
use crate::{
    pointer_theme::PointerTheme,
    wayland::{
        State,
        pointer::{
            Pointer,
            cursor::{Artist, Cursor},
        },
        scale::SurfaceScale,
        serial::Serial,
    },
};
use egui::CursorIcon;
use std::os::unix::net::UnixStream;
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{
        wl_compositor::WlCompositor,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};

/// Whoever is told what a compositor offers, which is nothing here.
struct Nobody;

impl Dispatch<WlRegistry, ()> for Nobody {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// A theme that is not installed.
fn theme(name: &str) -> PointerTheme {
    PointerTheme {
        name: Some(format!("gitgrs-test-{name}")),
        size: None,
    }
}

/// A pointer over the window, whose requests a compositor will never read.
fn pointer(connection: &Connection) -> Pointer {
    let registry = connection
        .display()
        .get_registry(&connection.new_event_queue::<Nobody>().handle(), ());
    let queue = connection.new_event_queue::<State>().handle();
    let compositor: WlCompositor = registry.bind(1, 6, &queue, ());
    let seat: WlSeat = registry.bind(2, 9, &queue, ());
    let themed = ThemedCursor {
        memory: registry.bind(3, 1, &queue, ()),
        surface: compositor.create_surface(&queue, PointerSurface),
        theme: theme("old"),
        scale: SurfaceScale::ONE,
        loaded: Vec::new(),
        queue: queue.clone(),
    };
    let device = seat.get_pointer(&queue, ());
    let mut cursor = Cursor {
        artist: Artist::Window(themed),
        icon: CursorIcon::Default,
        entered: None,
    };
    cursor.entered(Serial(1), &device);
    Pointer::new(device, cursor)
}

fn themed(pointer: &mut Pointer) -> &mut ThemedCursor {
    match &mut pointer.cursor.artist {
        Artist::Window(themed) => themed,
        Artist::Compositor(_) => panic!("the window draws it"),
    }
}

/// The user chooses another pointer in the settings of the desktop.
#[test]
fn another_theme_is_shown_at_once() {
    let (ours, _theirs) = UnixStream::pair().unwrap();
    let connection = Connection::from_socket(ours).unwrap();
    let mut pointer = pointer(&connection);
    // What was loaded from the old theme.
    let old = (CursorIcon::Help, None);
    themed(&mut pointer).loaded.push(old);
    let knows = |pointer: &mut Pointer, icon| {
        let loaded = &themed(pointer).loaded;
        loaded.iter().any(|(known, _)| *known == icon)
    };
    pointer.set_theme(theme("old"));
    assert!(knows(&mut pointer, CursorIcon::Help));
    pointer.set_theme(theme("new"));
    assert_eq!(themed(&mut pointer).theme, theme("new"));
    assert!(!knows(&mut pointer, CursorIcon::Help));
    assert!(
        knows(&mut pointer, CursorIcon::Default),
        "it is drawn again",
    );
}

/// A theme is read from the disk, and its pictures take memory of the compositor.
#[test]
fn a_shape_is_loaded_once() {
    let (ours, _theirs) = UnixStream::pair().unwrap();
    let connection = Connection::from_socket(ours).unwrap();
    let mut pointer = pointer(&connection);
    let device = pointer.pointer.clone();
    let themed = themed(&mut pointer);
    for icon in [CursorIcon::Help, CursorIcon::Default, CursorIcon::Help] {
        themed.draw(icon, 1, &device);
    }
    let loaded: Vec<_> = themed.loaded.iter().map(|(icon, _)| *icon).collect();
    assert_eq!(loaded, [CursorIcon::Default, CursorIcon::Help]);
}
