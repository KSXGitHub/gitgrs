use super::probe::PATIENCE;
use gitgrs_fixture::XServer;
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use x11rb::{
    COPY_FROM_PARENT, CURRENT_TIME,
    connection::Connection,
    protocol::{
        Event,
        xfixes::ConnectionExt as _,
        xproto::{
            AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ChangeWindowAttributesAux,
            ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, ImageFormat, InputFocus,
            KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT, MapState, Window, WindowClass,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

/// Another client of the server: it acts as the user and looks at the windows.
pub(super) struct Observer {
    pub(super) connection: RustConnection,
    pub(super) root: Window,
}

/// Something that the other side has yet to do.
pub(super) fn eventually<Output>(what: &str, look: impl Fn() -> Option<Output>) -> Output {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < deadline, "there is no {what}");
        sleep(Duration::from_millis(2));
    }
}

impl Observer {
    pub(super) fn new(server: &XServer) -> Self {
        let (connection, screen) = RustConnection::connect(Some(server.display())).unwrap();
        let root = connection.setup().roots[screen].root;
        // The extension answers nothing before it has been told a version.
        connection.xfixes_query_version(2, 0).unwrap();
        Self { connection, root }
    }

    pub(super) fn atom(&self, name: &str) -> u32 {
        let cookie = self.connection.intern_atom(false, name.as_bytes());
        cookie.unwrap().reply().unwrap().atom
    }

    /// The bytes of a property, which are empty for an absent one.
    pub(super) fn property(&self, window: Window, name: &str) -> Vec<u8> {
        let property = self.atom(name);
        let cookie =
            self.connection
                .get_property(false, window, property, AtomEnum::ANY, 0, u32::MAX);
        cookie
            .unwrap()
            .reply()
            .map(|reply| reply.value)
            .unwrap_or_default()
    }

    /// The numbers in a property.
    pub(super) fn numbers(&self, window: Window, name: &str) -> Vec<u32> {
        let bytes = self.property(window, name);
        let (words, _) = bytes.as_chunks();
        words.iter().copied().map(u32::from_ne_bytes).collect()
    }

    pub(super) fn wait_for_window(&self, title: &str) -> Window {
        eventually("such window", || {
            let tree = self.connection.query_tree(self.root).unwrap().reply();
            let windows = tree.unwrap().children.into_iter();
            windows
                .filter(|window| self.property(*window, "_NET_WM_NAME") == title.as_bytes())
                .find(|window| self.is_mapped(*window))
        })
    }

    pub(super) fn is_mapped(&self, window: Window) -> bool {
        let attributes = self.connection.get_window_attributes(window).unwrap();
        attributes
            .reply()
            .is_ok_and(|attributes| attributes.map_state == MapState::VIEWABLE)
    }

    pub(super) fn focus(&self, window: Window) {
        self.connection
            .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
    }

    fn fake(&self, kind: u8, detail: u8, (x, y): (i16, i16)) {
        self.connection
            .xtest_fake_input(kind, detail, CURRENT_TIME, self.root, x, y, 0)
            .unwrap()
            .check()
            .unwrap();
    }

    pub(super) fn hold_key(&self, keycode: u8) {
        self.fake(KEY_PRESS_EVENT, keycode, (0, 0));
    }

    pub(super) fn release_key(&self, keycode: u8) {
        self.fake(KEY_RELEASE_EVENT, keycode, (0, 0));
    }

    pub(super) fn press_key(&self, keycode: u8) {
        self.hold_key(keycode);
        self.release_key(keycode);
    }

    /// Press a key while another is held.
    pub(super) fn press_with(&self, modifier: u8, keycode: u8) {
        self.hold_key(modifier);
        self.press_key(keycode);
        self.release_key(modifier);
    }

    pub(super) fn move_pointer(&self, position: (i16, i16)) {
        self.fake(MOTION_NOTIFY_EVENT, 0, position);
    }

    pub(super) fn hold_button(&self, button: u8) {
        self.fake(BUTTON_PRESS_EVENT, button, (0, 0));
    }

    pub(super) fn release_button(&self, button: u8) {
        self.fake(BUTTON_RELEASE_EVENT, button, (0, 0));
    }

    pub(super) fn click(&self, button: u8) {
        self.hold_button(button);
        self.release_button(button);
    }

    /// Send a message such as a window manager sends.
    pub(super) fn tell(&self, window: Window, kind: &str, data: [u32; 5]) {
        let message = ClientMessageEvent::new(32, window, self.atom(kind), data);
        self.connection
            .send_event(false, window, EventMask::NO_EVENT, message)
            .unwrap()
            .check()
            .unwrap();
    }

    pub(super) fn ask_to_close(&self, window: Window) {
        let request = [self.atom("WM_DELETE_WINDOW"), CURRENT_TIME, 0, 0, 0];
        self.tell(window, "WM_PROTOCOLS", request);
    }

    /// The colours on the screen, blue first and without an alpha.
    pub(super) fn picture(&self, window: Window) -> Vec<[u8; 3]> {
        let geometry = self
            .connection
            .get_geometry(window)
            .unwrap()
            .reply()
            .unwrap();
        let (width, height) = (geometry.width, geometry.height);
        let image = self
            .connection
            .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, u32::MAX)
            .unwrap()
            .reply()
            .unwrap();
        let (pixels, _) = image.data.as_chunks();
        pixels
            .iter()
            .map(|[blue, green, red, _]| [*blue, *green, *red])
            .collect()
    }

    /// Wait for an event that is as expected.
    pub(super) fn wait_for<Output>(
        &self,
        what: &str,
        read: impl Fn(&Event) -> Option<Output>,
    ) -> Output {
        self.connection.flush().unwrap();
        eventually(what, || {
            while let Some(event) = self.connection.poll_for_event().unwrap() {
                if let Some(output) = read(&event) {
                    return Some(output);
                }
            }
            None
        })
    }

    /// The pixels of the cursor on the screen.
    pub(super) fn cursor(&self) -> Vec<u32> {
        let cookie = self.connection.xfixes_get_cursor_image().unwrap();
        cookie.reply().unwrap().cursor_image
    }

    /// Make a window for the messages that other programs send to a window.
    pub(super) fn hidden_window(&self) -> Window {
        let window = self.connection.generate_id().unwrap();
        let attributes = CreateWindowAux::new();
        let class = WindowClass::INPUT_ONLY;
        self.connection
            .create_window(
                0,
                window,
                self.root,
                0,
                0,
                1,
                1,
                0,
                class,
                COPY_FROM_PARENT,
                &attributes,
            )
            .unwrap()
            .check()
            .unwrap();
        window
    }

    pub(super) fn watch(&self, window: Window, mask: EventMask) {
        let attributes = ChangeWindowAttributesAux::new().event_mask(mask);
        self.connection
            .change_window_attributes(window, &attributes)
            .unwrap()
            .check()
            .unwrap();
    }
}
