//! The monitors, and which of them show the window.

use super::{State, scale::SurfaceScale};
use crate::{pacer::RefreshRate, window_system::WindowEvent};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::{
        wl_output::{self, Mode, WlOutput},
        wl_registry::WlRegistry,
    },
};

/// The newest version that is made use of.
const VERSION: u32 = 4;

/// The number that the compositor gives to what can come and go.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct GlobalName(pub(super) u32);

struct Output {
    name: GlobalName,
    output: WlOutput,
    factor: i32,
    refresh_rate: Option<RefreshRate>,
    /// Whether it shows a part of the window.
    is_entered: bool,
}

#[derive(Default)]
pub(super) struct Outputs {
    outputs: Vec<Output>,
    /// The scale that the compositor names for the window itself. `None` from one that is
    /// too old for that.
    preferred_factor: Option<i32>,
}

impl Outputs {
    pub(super) fn add(
        &mut self,
        registry: &WlRegistry,
        name: GlobalName,
        version: u32,
        queue: &QueueHandle<State>,
    ) {
        let output = registry.bind(name.0, version.min(VERSION), queue, name);
        self.outputs.push(Output {
            name,
            output,
            factor: 1,
            refresh_rate: None,
            is_entered: false,
        });
    }

    pub(super) fn remove(&mut self, name: GlobalName) {
        let gone = self.outputs.extract_if(.., |output| output.name == name);
        for Output { output, .. } in gone {
            if output.version() >= 3 {
                output.release();
            }
        }
    }

    pub(super) fn entered(&mut self, output: &WlOutput) {
        self.set_entered(output, true);
    }

    pub(super) fn left(&mut self, output: &WlOutput) {
        self.set_entered(output, false);
    }

    fn set_entered(&mut self, changed: &WlOutput, is_entered: bool) {
        for output in &mut self.outputs {
            if output.output == *changed {
                output.is_entered = is_entered;
            }
        }
    }

    pub(super) fn prefer_factor(&mut self, factor: i32) {
        self.preferred_factor = Some(factor);
    }

    fn shown_on(&self) -> impl Iterator<Item = &Output> {
        self.outputs.iter().filter(|output| output.is_entered)
    }

    /// The scale for a window that cannot have a fraction. `None` until it is on a monitor.
    fn scale(&self) -> Option<SurfaceScale> {
        let largest = || self.shown_on().map(|output| output.factor).max();
        SurfaceScale::from_factor(self.preferred_factor.or_else(largest)?)
    }

    /// The rate of the fastest monitor that shows the window.
    fn refresh_rate(&self) -> Option<RefreshRate> {
        self.shown_on()
            .filter_map(|output| output.refresh_rate)
            .reduce(RefreshRate::max)
    }
}

impl State {
    /// Follow the monitors that show the window.
    pub(super) fn outputs_changed(&mut self) {
        if let Some(rate) = self.outputs.refresh_rate() {
            self.events.push_back(WindowEvent::RefreshRateChanged(rate));
        }
        if let Some(scale) = self.outputs.scale()
            && self.globals.scaling.is_none()
        {
            self.rescale(scale);
        }
    }
}

impl Dispatch<WlOutput, GlobalName> for State {
    fn event(
        state: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        name: &GlobalName,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let outputs = &mut state.outputs.outputs;
        let Some(output) = outputs.iter_mut().find(|output| output.name == *name) else {
            return;
        };
        match event {
            wl_output::Event::Scale { factor } => output.factor = factor,
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                refresh,
                ..
            } if flags.contains(Mode::Current) => {
                output.refresh_rate = RefreshRate::from_millihertz(refresh);
            }
            wl_output::Event::Done => state.outputs_changed(),
            _ => {}
        }
    }
}
