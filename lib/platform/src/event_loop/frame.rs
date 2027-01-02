use super::EventLoop;
use crate::{
    app::App,
    appearance::ThemePreference,
    clipboard::Selection,
    error::PlatformError,
    handle::FailedLink,
    panics::caught,
    portal::Portal,
    scale::Scale,
    units::point_size,
    window::{Window, WindowRequest, WindowState},
    window_system::TextField,
};
use egui::{
    FullOutput, IMEPurpose, OutputCommand, PlatformOutput, Pos2, RawInput, Rect, Theme, Vec2,
    ViewportId, ViewportInfo,
};
use gitgrs_raster::{Frame, PixelRect};
use std::{mem::replace, thread, time::Instant};

/// The widest texture that egui may collect its glyphs in.
const WIDEST_TEXTURE: usize = 4096;

/// What a frame leaves to be done.
struct Outcome {
    platform: PlatformOutput,
    damage: Vec<PixelRect>,
    /// The message of a panic that part of the frame got lost in.
    panic: Option<String>,
}

impl EventLoop<'_> {
    /// How many pixels a point takes once the zoom of egui is counted in.
    fn pixels_per_point(&self) -> Scale {
        let zoomed = self.painter.scale.factor() * self.painter.context.zoom_factor();
        Scale::new(zoomed).unwrap_or(self.painter.scale)
    }

    pub(super) fn size_in_points(&self) -> Vec2 {
        point_size(self.system.size(), self.pixels_per_point())
    }

    pub(super) fn draw(&mut self, app: &mut dyn App) -> Result<(), PlatformError> {
        self.painter.pacer.frame_starts(Instant::now());
        self.painter.rasterizer.resize(self.system.size());
        let mut window = Window::new(self.window_state());
        let input = self.raw_input();
        let panic = match self.paint(app, &mut window, input) {
            Ok(outcome) => {
                self.system.mark_stale(outcome.damage);
                self.carry_out(outcome.platform)?;
                outcome.panic
            }
            Err(message) => Some(message),
        };
        self.report_panic(app, panic.as_deref());
        self.input.set_scale(self.pixels_per_point());
        let canvas = self.painter.rasterizer.canvas();
        self.system.present(canvas)?;
        self.system.acknowledge_resize()?;
        for request in window.take_requests() {
            self.fulfil(request)?;
        }
        for paste in self.input.take_postponed() {
            self.paste(paste)?;
        }
        Ok(())
    }

    /// Tell the app about a panic, and give it a frame to show that in. An app that
    /// panics again and again gets no more frames than usual.
    fn report_panic(&mut self, app: &mut dyn App, message: Option<&str>) {
        let panicked_before = replace(&mut self.status.has_panicked, message.is_some());
        let Some(message) = message else {
            return;
        };
        self.guarded(app, |app| app.frame_panicked(message));
        if !panicked_before {
            self.painter.pacer.want_frame_at(Instant::now());
        }
    }

    /// Run the app and paint what it shows. An error is the message of a panic that
    /// nothing can be shown after.
    fn paint(
        &mut self,
        app: &mut dyn App,
        window: &mut Window,
        input: RawInput,
    ) -> Result<Outcome, String> {
        let context = &self.painter.context;
        let mut panicked = None;
        let output = caught(|| {
            context.run_ui(input, |ui| {
                // egui has to see the end of the frame even if the app does not get there.
                panicked = caught(|| app.frame(ui, window)).err().or(panicked.take());
            })
        })
        .or_else(|message| {
            panicked = Some(message);
            // egui refuses every later frame until the one that failed is over.
            caught(|| context.end_pass())
        })?;
        let FullOutput {
            platform_output,
            textures_delta,
            shapes,
            pixels_per_point,
            ..
        } = output;
        // Without shapes, the frame still changes the textures that later frames use.
        let primitives = caught(|| context.tessellate(shapes, pixels_per_point));
        let primitives = primitives.unwrap_or_else(|message| {
            panicked = Some(message);
            Vec::new()
        });
        let damage = caught(|| {
            self.painter.rasterizer.paint(Frame {
                textures: textures_delta,
                primitives: &primitives,
                pixels_per_point,
                background: context.global_style().visuals.panel_fill.to_opaque(),
            })
        })?;
        Ok(Outcome {
            platform: platform_output,
            damage,
            panic: panicked,
        })
    }

    fn window_state(&self) -> WindowState {
        let appearance = self.system.appearance(&self.painter.portal);
        WindowState {
            size: self.size_in_points(),
            scale: self.pixels_per_point(),
            is_maximized: self.system.is_maximized(),
            is_focused: self.status.is_focused,
            has_window_menu: self.system.has_window_menu(),
            theme: appearance.theme,
            reduces_motion: appearance.reduces_motion,
            interface_font: appearance.interface_font,
            monospace_font: appearance.monospace_font,
        }
    }

    fn raw_input(&mut self) -> RawInput {
        let screen = Rect::from_min_size(Pos2::ZERO, self.size_in_points());
        let theme = self.system.appearance(&self.painter.portal).theme;
        let viewport = ViewportInfo {
            native_pixels_per_point: Some(self.painter.scale.factor()),
            inner_rect: Some(screen),
            minimized: Some(self.system.is_hidden()),
            maximized: Some(self.system.is_maximized()),
            focused: Some(self.status.is_focused),
            ..ViewportInfo::default()
        };
        RawInput {
            viewports: [(ViewportId::ROOT, viewport)].into_iter().collect(),
            screen_rect: Some(screen),
            max_texture_side: Some(WIDEST_TEXTURE),
            time: Some(self.status.opened.elapsed().as_secs_f64()),
            events: self.input.take_events(),
            focused: self.status.is_focused,
            system_theme: match theme {
                ThemePreference::Dark => Some(Theme::Dark),
                ThemePreference::Light => Some(Theme::Light),
                ThemePreference::Unknown => None,
            },
            ..RawInput::default()
        }
    }

    fn carry_out(&mut self, output: PlatformOutput) -> Result<(), PlatformError> {
        for command in output.commands {
            match command {
                OutputCommand::CopyText(text) => {
                    self.system.offer(Selection::Clipboard, text)?;
                }
                OutputCommand::TextSelectionSettled(text) => {
                    self.system.offer(Selection::Primary, text)?;
                }
                OutputCommand::OpenUrl(link) => self.open_link(link.url),
                // No form of an image is offered to other programs.
                OutputCommand::CopyImage(_) => {}
            }
        }
        self.system.show_cursor(output.cursor_icon)?;
        if output
            .ime
            .is_some_and(|ime| ime.should_interrupt_composition)
        {
            self.system.interrupt_composition();
        }
        let text_field = output.ime.map(|ime| TextField {
            cursor: ime.cursor_rect,
            is_secret: ime.purpose == IMEPurpose::Password,
        });
        let scale = self.pixels_per_point();
        self.system.set_text_field(text_field, scale);
        Ok(())
    }

    /// Open a link without waiting for the desktop, which takes as long as it likes.
    fn open_link(&self, uri: String) {
        let portal = Portal::new(&self.options.environment).for_window(self.system.portal_name());
        let handle = self.handle.clone();
        // Without the thread, nothing opens, and there is nobody to say why.
        let _ = thread::Builder::new()
            .name("open-link".to_owned())
            .spawn(move || {
                if let Err(error) = portal.open_uri(&uri) {
                    let reason = error.to_string();
                    handle.change_news(|news| news.failed_links.push(FailedLink { uri, reason }));
                }
            });
    }

    fn fulfil(&mut self, request: WindowRequest) -> Result<(), PlatformError> {
        match request {
            WindowRequest::SetTitle(title) => self.system.set_title(&title)?,
            WindowRequest::SetPrimarySelection(text) => {
                self.system.offer(Selection::Primary, text)?;
            }
            WindowRequest::SetFonts(definitions) => {
                self.painter.set_fonts(definitions);
                self.painter.pacer.want_frame_at(Instant::now());
            }
            WindowRequest::Minimize => self.system.minimize()?,
            WindowRequest::ToggleMaximize => self.system.toggle_maximize()?,
            WindowRequest::BeginMove => {
                let is_taken = self.system.begin_move()?;
                self.pointer_handed_over(is_taken);
            }
            WindowRequest::BeginResize(edge) => {
                let is_taken = self.system.begin_resize(edge)?;
                self.pointer_handed_over(is_taken);
            }
            WindowRequest::ShowWindowMenu(position) => {
                let scale = self.pixels_per_point();
                let is_taken = self.system.show_window_menu(position, scale)?;
                self.pointer_handed_over(is_taken);
            }
            WindowRequest::Close => self.status.is_closing = true,
        }
        Ok(())
    }

    /// The window manager keeps the release of a button that it was handed.
    fn pointer_handed_over(&mut self, is_taken: bool) {
        if is_taken {
            self.input.pointer_taken();
            self.painter.pacer.want_frame_at(Instant::now());
        }
    }
}
