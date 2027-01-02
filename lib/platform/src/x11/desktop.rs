//! What the desktop is set to, and how that changes.

use crate::{
    appearance::{Appearance, OtherSettings, PortalSettings},
    scale::Scale,
    x11::{
        display::{Display, unless_lost},
        xsettings::XSettings,
    },
};
use x11rb::{
    NONE,
    errors::{ConnectionError, ReplyError},
    protocol::{
        Event,
        xproto::{Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask, Window},
    },
    resource_manager::{Database, new_from_default},
};

#[cfg(test)]
mod tests;

pub(crate) struct Desktop<'display> {
    display: &'display Display,
    /// The selection that the settings manager owns.
    manager_selection: Atom,
    /// The window that holds the settings. `NONE` without a manager.
    manager: Window,
    settings: XSettings,
    resources: Database,
}

impl<'display> Desktop<'display> {
    pub(crate) fn new(display: &'display Display) -> Result<Self, ReplyError> {
        let connection = &display.connection;
        let events = EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY;
        let attributes = ChangeWindowAttributesAux::new().event_mask(events);
        connection.change_window_attributes(display.root, &attributes)?;
        let selection = format!("_XSETTINGS_S{}", display.screen);
        let mut desktop = Self {
            display,
            manager_selection: connection
                .intern_atom(false, selection.as_bytes())?
                .reply()?
                .atom,
            manager: NONE,
            settings: XSettings::default(),
            resources: new_from_default(connection)?,
        };
        desktop.find_manager()?;
        Ok(desktop)
    }

    pub(crate) fn resources(&self) -> &Database {
        &self.resources
    }

    pub(crate) fn scale(&self) -> Scale {
        scale_of_desktop(&self.settings, self.resources.get_string("Xft.dpi", ""))
    }

    pub(crate) fn appearance(&self, portal: &PortalSettings) -> Appearance {
        let animations = self.settings.integer("Gtk/EnableAnimations");
        let others = OtherSettings {
            theme_name: self.settings.text("Net/ThemeName"),
            enable_animations: animations.map(|number| number != 0),
            font_name: self.settings.text("Gtk/FontName"),
        };
        Appearance::new(portal, others)
    }

    /// Returns whether the event changed anything.
    pub(crate) fn handle(&mut self, event: &Event) -> Result<bool, ConnectionError> {
        let atoms = &self.display.atoms;
        match event {
            Event::PropertyNotify(event)
                if event.window == self.manager && event.atom == atoms._XSETTINGS_SETTINGS =>
            {
                self.read_settings()?;
            }
            Event::PropertyNotify(event)
                if event.window == self.display.root && event.atom == atoms.RESOURCE_MANAGER =>
            {
                if let Some(resources) = unless_lost(new_from_default(&self.display.connection))? {
                    self.resources = resources;
                }
            }
            Event::DestroyNotify(event) if event.window == self.manager => self.find_manager()?,
            Event::ClientMessage(event) if event.type_ == atoms.MANAGER => {
                let [_, selection, ..] = event.data.as_data32();
                if selection != self.manager_selection {
                    return Ok(false);
                }
                self.find_manager()?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn find_manager(&mut self) -> Result<(), ConnectionError> {
        let connection = &self.display.connection;
        let owner = connection.get_selection_owner(self.manager_selection)?;
        self.manager = unless_lost(owner.reply())?.map_or(NONE, |reply| reply.owner);
        if self.manager == NONE {
            self.settings = XSettings::default();
            return Ok(());
        }
        let events = EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY;
        let attributes = ChangeWindowAttributesAux::new().event_mask(events);
        connection.change_window_attributes(self.manager, &attributes)?;
        self.read_settings()
    }

    /// Settings that cannot be read leave the ones before in place.
    fn read_settings(&mut self) -> Result<(), ConnectionError> {
        let property = self.display.atoms._XSETTINGS_SETTINGS;
        let reply = self
            .display
            .connection
            .get_property(false, self.manager, property, AtomEnum::ANY, 0, u32::MAX)?
            .reply();
        if let Some(settings) =
            unless_lost(reply)?.and_then(|property| XSettings::parse(&property.value))
        {
            self.settings = settings;
        }
        Ok(())
    }
}

/// Find the scale that the desktop asks for. `resource` is the value of `Xft.dpi`
/// in the X resources.
fn scale_of_desktop(settings: &XSettings, resource: Option<&str>) -> Scale {
    let integer = |name| settings.integer(name).map(|number| number as f32);
    integer("Xft/DPI")
        .and_then(|dots| Scale::from_dots_per_inch(dots / 1024.0))
        .or_else(|| {
            resource
                .map(str::trim)
                .map(str::parse)
                .and_then(Result::ok)
                .and_then(Scale::from_dots_per_inch)
        })
        .or_else(|| integer("Gdk/WindowScalingFactor").and_then(Scale::new))
        .unwrap_or(Scale::ONE)
}
