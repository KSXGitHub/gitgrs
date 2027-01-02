use super::display::{Display, unless_lost};
use crate::pacer::RefreshRate;
use x11rb::{
    connection::RequestConnection,
    errors::ConnectionError,
    protocol::randr::{self, ConnectionExt as _},
};

/// Find the rate of the fastest monitor, and ask to be told when the monitors change.
pub(super) fn watch_refresh_rate(display: &Display) -> Result<RefreshRate, ConnectionError> {
    let connection = &display.connection;
    let extension = connection.extension_information(randr::X11_EXTENSION_NAME)?;
    if extension.is_none() {
        return Ok(RefreshRate::DEFAULT);
    }
    let changes = randr::NotifyMask::SCREEN_CHANGE;
    connection.randr_select_input(display.root, changes)?;
    refresh_rate(display)
}

pub(super) fn refresh_rate(display: &Display) -> Result<RefreshRate, ConnectionError> {
    let connection = &display.connection;
    let resources = connection
        .randr_get_screen_resources_current(display.root)?
        .reply();
    let Some(resources) = unless_lost(resources)? else {
        return Ok(RefreshRate::DEFAULT);
    };
    let mut used = Vec::new();
    for crtc in &resources.crtcs {
        let info = connection
            .randr_get_crtc_info(*crtc, resources.config_timestamp)?
            .reply();
        used.extend(unless_lost(info)?.map(|info| info.mode));
    }
    Ok(resources
        .modes
        .iter()
        .filter(|mode| used.contains(&mode.id))
        .filter_map(|mode| RefreshRate::from_timings(mode.dot_clock, mode.htotal, mode.vtotal))
        .reduce(RefreshRate::max)
        .unwrap_or(RefreshRate::DEFAULT))
}
