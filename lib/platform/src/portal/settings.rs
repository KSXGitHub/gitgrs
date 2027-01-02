use super::{CALL_PATIENCE, DESTINATION, OBJECT};
use crate::{
    appearance::{ColorScheme, PortalSettings},
    dbus::{Body, Call, Connection, Kind, Message, NAME_OWNER_CHANGED, Signal, Value, Wait},
    handle::WindowHandle,
};
use std::{
    io::{self, PipeReader, PipeWriter, pipe},
    thread,
    time::Instant,
};

#[cfg(test)]
mod tests;

const INTERFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";

/// Tells a window what the desktop is set to, now and whenever it changes, until this
/// is dropped.
pub(crate) struct SettingsWatch {
    /// The thread ends when this closes.
    _stop: PipeWriter,
}

impl SettingsWatch {
    pub(crate) fn start(bus: String, handle: WindowHandle) -> io::Result<Self> {
        let (stopped, stop) = pipe()?;
        thread::Builder::new()
            .name("desktop-settings".to_owned())
            // A desktop without a portal is as good as one without preferences.
            .spawn(move || watch(&bus, &handle, &stopped).unwrap_or_default())?;
        Ok(Self { _stop: stop })
    }
}

fn watch(bus: &str, handle: &WindowHandle, stop: &PipeReader) -> io::Result<()> {
    let patient = Wait {
        deadline: Instant::now().checked_add(CALL_PATIENCE),
        stop: Some(stop),
    };
    let mut connection = Connection::open(bus, patient)?;
    let rule = format!("type='signal',sender='{DESTINATION}',interface='{INTERFACE}'");
    connection.subscribe(&rule, patient)?;
    let Signal { sender, member, .. } = NAME_OWNER_CHANGED;
    let rule = format!("type='signal',sender='{sender}',member='{member}',arg0='{DESTINATION}'");
    connection.subscribe(&rule, patient)?;
    let read_all = Call {
        destination: DESTINATION,
        path: OBJECT,
        interface: INTERFACE,
        member: "ReadAll",
    };
    let namespaces = Body::new().texts(&[APPEARANCE, GNOME_INTERFACE]);
    let reply = connection.call(read_all, &namespaces, &[], patient)?;
    if reply.kind == Kind::Error {
        return Ok(());
    }
    let mut settings = PortalSettings::default();
    settings.read_all(&reply.values);
    let mut portal = reply.sender;
    loop {
        let current = settings.clone();
        handle.change_news(|news| news.portal_settings = Some(current));
        loop {
            let signal = connection.next_signal(Wait {
                deadline: None,
                stop: Some(stop),
            })?;
            let setting_changed = Signal {
                sender: &portal,
                path: OBJECT,
                interface: INTERFACE,
                member: "SettingChanged",
            };
            if signal.is_signal(setting_changed) && settings.read_change(&signal.values) {
                break;
            }
            if let Some(owner) = new_portal(&signal) {
                portal = owner.to_owned();
            }
        }
    }
}

/// The connection that is the portal from now on, if the signal says so.
fn new_portal(signal: &Message) -> Option<&str> {
    match signal.values.as_slice() {
        [Value::Text(name), _, Value::Text(owner)] if name == DESTINATION => {
            signal.is_signal(NAME_OWNER_CHANGED).then_some(owner)
        }
        _ => None,
    }
}

impl PortalSettings {
    /// Take a dictionary of namespaces, each of which holds a dictionary of settings.
    fn read_all(&mut self, values: &[Value]) {
        for namespace in values.iter().flat_map(Value::members) {
            let [Value::Text(name), settings] = namespace.members() else {
                continue;
            };
            for setting in settings.members() {
                if let [Value::Text(key), value] = setting.members() {
                    self.set(name, key, value);
                }
            }
        }
    }

    /// Take a namespace, a key and its new value. Returns whether they matter.
    fn read_change(&mut self, values: &[Value]) -> bool {
        match values {
            [Value::Text(namespace), Value::Text(key), value] => self.set(namespace, key, value),
            _ => false,
        }
    }

    fn set(&mut self, namespace: &str, key: &str, value: &Value) -> bool {
        let text = || value.as_text().map(str::to_owned);
        match (namespace, key, value) {
            (APPEARANCE, "color-scheme", Value::U32(number)) => {
                self.color_scheme = Some(match number {
                    1 => ColorScheme::PreferDark,
                    2 => ColorScheme::PreferLight,
                    _ => ColorScheme::NoPreference,
                });
            }
            (GNOME_INTERFACE, "enable-animations", Value::Boolean(is_enabled)) => {
                self.enable_animations = Some(*is_enabled);
            }
            (GNOME_INTERFACE, "cursor-size", Value::I32(size)) => {
                self.cursor_size = u32::try_from(*size).ok();
            }
            (GNOME_INTERFACE, "cursor-theme", _) => self.cursor_theme = text(),
            (GNOME_INTERFACE, "font-name", _) => self.font_name = text(),
            (GNOME_INTERFACE, "monospace-font-name", _) => self.monospace_font_name = text(),
            _ => return false,
        }
        true
    }
}
