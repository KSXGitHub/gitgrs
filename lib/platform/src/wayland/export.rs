//! The name of the window for the desktop portal, whose dialogs belong to it.

use super::State;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::xdg::foreign::zv2::client::{
    zxdg_exported_v2::{self, ZxdgExportedV2},
    zxdg_exporter_v2::ZxdgExporterV2,
};

impl State {
    /// Ask for the name.
    pub(super) fn export(&self) {
        if let Some(exporter) = &self.globals.desktop.exporter {
            exporter.export_toplevel(self.surface.wl_surface(), &self.queue, ());
        }
    }
}

impl Dispatch<ZxdgExportedV2, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZxdgExportedV2,
        event: zxdg_exported_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_exported_v2::Event::Handle { handle } = event {
            state.status.portal_name = format!("wayland:{handle}");
        }
    }
}

delegate_noop!(State: ZxdgExporterV2);
