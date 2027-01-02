use super::{
    observer::{Observer, eventually},
    probe::{Beginning, TestWindow, options},
};
use egui::{
    CentralPanel, Color32, Context, Id, RawInput, Rect, Ui, Vec2, ViewportId, ViewportInfo, pos2,
    util::IdTypeMap, vec2,
};
use gitgrs_fixture::XServer;
use gitgrs_raster::{Frame, PixelSize, Rasterizer};
use x11rb::protocol::xproto::{
    ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, WindowClass,
};

/// What the scene looks like depends on a number that a test can change.
pub(super) fn step() -> Id {
    Id::unique("step")
}

/// Text, edges and colours, without anything that moves by itself or that needs a font of
/// the system.
pub(super) fn draw_scene(ui: &mut Ui) {
    let step: u8 = ui.data(|data| data.get_temp(step())).unwrap_or_default();
    ui.heading(format!("Step {step}"));
    ui.colored_label(Color32::from_rgb(200, 60, 30), "Merge the branches");
    let painter = ui.painter();
    let center = pos2(200.0 + 20.0 * f32::from(step), 150.0);
    painter.circle_filled(center, 40.5, Color32::from_rgb(20, 120, 220));
    let area = ui.ctx().content_rect().shrink(7.5);
    painter.line_segment(
        [area.left_bottom(), area.right_top()],
        (1.5, Color32::LIGHT_GREEN),
    );
}

/// The picture of so many pixels that the window has to show, painted without a window.
pub(super) fn expected_picture(size: Vec2, number: u8, scale: f32) -> Vec<[u8; 3]> {
    let context = Context::default();
    context.data_mut(|data| data.insert_temp(step(), number));
    let viewport = ViewportInfo {
        native_pixels_per_point: Some(scale),
        ..ViewportInfo::default()
    };
    let input = RawInput {
        viewports: [(ViewportId::ROOT, viewport)].into_iter().collect(),
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), size / scale)),
        max_texture_side: Some(4096),
        ..RawInput::default()
    };
    let output = context.run_ui(input, |ui| {
        CentralPanel::default().show(ui, draw_scene);
    });
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the sizes are whole and fit"
    )]
    let size = PixelSize::new(size.x as u16, size.y as u16);
    let mut rasterizer = Rasterizer::new(size);
    rasterizer.paint(Frame {
        textures: output.textures_delta,
        primitives: &context.tessellate(output.shapes, scale),
        pixels_per_point: scale,
        background: context.global_style().visuals.panel_fill,
    });
    let (pixels, _) = rasterizer.canvas().bytes().as_chunks();
    pixels
        .iter()
        .map(|[blue, green, red, _]| [*blue, *green, *red])
        .collect()
}

/// A frame is reported before its pixels reach the server, so the picture may be late.
fn check_picture(observer: &Observer, window: &TestWindow, size: Vec2, number: u8) {
    let expected = expected_picture(size, number, 1.0);
    eventually(&format!("step {number} at size {size}"), || {
        (observer.picture(window.id) == expected).then_some(())
    });
}

fn resize(observer: &Observer, window: &TestWindow, size: Vec2) {
    configure(observer, window, size);
    window.wait_for("the new size", |report| report.state.size == size);
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the sizes are whole and fit"
)]
fn configure(observer: &Observer, window: &TestWindow, size: Vec2) {
    let change = ConfigureWindowAux::new()
        .width(size.x as u32)
        .height(size.y as u32);
    let cookie = observer.connection.configure_window(window.id, &change);
    cookie.unwrap().check().unwrap();
}

/// Put a window over the other one and take it away again.
fn cover_for_a_moment(observer: &Observer) {
    let connection = &observer.connection;
    let cover = x11rb::connection::Connection::generate_id(connection).unwrap();
    let attributes = CreateWindowAux::new()
        .override_redirect(1)
        .background_pixel(0xff_ffff);
    let class = WindowClass::INPUT_OUTPUT;
    connection
        .create_window(
            0,
            cover,
            observer.root,
            50,
            40,
            200,
            150,
            0,
            class,
            0,
            &attributes,
        )
        .unwrap();
    connection.map_window(cover).unwrap().check().unwrap();
    eventually("cover", || observer.is_mapped(cover).then_some(()));
    connection.destroy_window(cover).unwrap().check().unwrap();
}

fn check_pictures(server: &XServer) {
    let observer = Observer::new(server);
    let beginning = Beginning {
        scene: Some(draw_scene),
        ..Beginning::default()
    };
    let window = TestWindow::open_with(&observer, options(server, "Picture"), beginning);
    let size = vec2(400.0, 300.0);
    check_picture(&observer, &window, size, 0);
    for number in 1..4 {
        let set_step = |data: &mut IdTypeMap| data.insert_temp(step(), number);
        window.context.data_mut(set_step);
        window.handle.wake();
        check_picture(&observer, &window, size, number);
    }
    cover_for_a_moment(&observer);
    check_picture(&observer, &window, size, 3);
    for size in [vec2(801.0, 600.0), vec2(333.0, 222.0)] {
        resize(&observer, &window, size);
        check_picture(&observer, &window, size, 3);
    }
    window.close();
}

#[test]
fn the_window_shows_what_was_painted() {
    let Some(server) = XServer::start() else {
        return;
    };
    check_pictures(&server);
}

/// As over a network, where the server cannot read the memory of the window.
#[test]
fn a_server_without_shared_memory_shows_the_same() {
    let Some(server) = XServer::start_without_shared_memory() else {
        return;
    };
    check_pictures(&server);
}

/// Any program can give the window a size that no memory holds.
#[test]
fn a_window_that_becomes_too_large_is_drawn_again_once_it_is_smaller() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let beginning = Beginning {
        scene: Some(draw_scene),
        ..Beginning::default()
    };
    let window = TestWindow::open_with(&observer, options(&server, "Picture"), beginning);
    configure(&observer, &window, vec2(65_535.0, 65_535.0));
    window.wait_for("the longest sides", |report| {
        report.state.size == vec2(32_767.0, 32_767.0)
    });
    let size = vec2(333.0, 222.0);
    resize(&observer, &window, size);
    check_picture(&observer, &window, size, 0);
    window.close();
}
