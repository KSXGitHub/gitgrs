//! Shows egui's widgets in a window of this crate: `cargo run --example demo`.

use egui::{
    Align, CentralPanel, Layout, Panel, ScrollArea, Sense, Slider, TextEdit, Ui, UiBuilder, Vec2,
};
use gitgrs_platform::{App, PlatformError, ResizeEdge, Window, WindowOptions, run};
use std::panic::resume_unwind;

const SCRIPTS: [(&str, &str); 9] = [
    ("Vietnamese", "Tiếng Việt: gộp các nhánh"),
    ("Japanese", "日本語のコミットメッセージ"),
    ("Korean", "한국어 커밋 메시지"),
    ("Arabic", "رسالة الالتزام"),
    ("Hebrew", "הודעת קומיט"),
    ("Thai", "ข้อความคอมมิต"),
    ("Devanagari", "प्रतिबद्ध संदेश"),
    ("Russian", "Сообщение коммита"),
    ("Emoji", "🦀 🎉 👩‍💻 ✅"),
];

#[derive(Default)]
struct Demo {
    name: String,
    notes: String,
    is_checked: bool,
    amount: f32,
    notice: String,
}

impl Demo {
    fn header(ui: &mut Ui, window: &mut Window) {
        let bar = ui.max_rect();
        let drag = ui.interact(bar, ui.scope_id().with("header"), Sense::click_and_drag());
        if drag.drag_started() {
            window.begin_move();
        }
        if drag.double_clicked() {
            window.toggle_maximize();
        }
        let position = drag.interact_pointer_pos();
        if let Some(position) = position.filter(|_| drag.secondary_clicked()) {
            window.show_window_menu(position);
        }
        ui.scope_builder(UiBuilder::new().max_rect(bar), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                Self::window_buttons(ui, window);
                ui.centered_and_justified(|ui| ui.heading("Demo"));
            });
        });
    }

    fn window_buttons(ui: &mut Ui, window: &mut Window) {
        if ui.button("Close").clicked() {
            window.close();
        }
        let maximize = match window.is_maximized() {
            true => "Restore",
            false => "Maximize",
        };
        if ui.button(maximize).clicked() {
            window.toggle_maximize();
        }
        if ui.button("Minimize").clicked() {
            window.minimize();
        }
    }

    fn widgets(&mut self, ui: &mut Ui, window: &Window) {
        ui.horizontal(|ui| {
            ui.label("Name");
            let field = ui.add(TextEdit::singleline(&mut self.name).hint_text("Type here"));
            if field.changed() {
                self.notice = format!("Hello, {}", self.name);
            }
        });
        ui.add(TextEdit::multiline(&mut self.notes).desired_rows(3));
        ui.checkbox(&mut self.is_checked, "A checkbox");
        ui.add(Slider::new(&mut self.amount, 0.0..=100.0).text("amount"));
        ui.horizontal(|ui| {
            if ui.button("Panic").clicked() {
                resume_unwind(Box::new("the demo was asked to panic"));
            }
            ui.hyperlink_to("A link", "https://github.com/KSXGitHub/gitgrs");
        });
        ui.label(&self.notice);
        ui.separator();
        for (script, sample) in SCRIPTS {
            ui.label(format!("{script}: {sample}"));
        }
        ui.monospace(format!("{:#?}", window.state()));
    }
}

impl App for Demo {
    fn frame(&mut self, ui: &mut Ui, window: &mut Window) {
        Panel::top("header")
            .exact_size(40.0)
            .show(ui, |ui| Self::header(ui, window));
        Panel::bottom("grip").show(ui, |ui| {
            let grip = ui.add(egui::Label::new("Drag here to resize").sense(Sense::drag()));
            if grip.drag_started() {
                window.begin_resize(ResizeEdge::SouthEast);
            }
        });
        CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.widgets(ui, window));
        });
    }

    fn frame_panicked(&mut self, message: &str) {
        self.notice = format!("A frame panicked: {message}");
    }

    fn link_failed(&mut self, uri: &str, reason: &str) {
        self.notice = format!("Cannot open {uri}. {reason}");
    }
}

fn main() -> Result<(), PlatformError> {
    let options = WindowOptions {
        size: Vec2::new(900.0, 700.0),
        ..WindowOptions::new("gitgrs-demo", "gitgrs demo")
    };
    run(options, |_, _| Ok(Demo::default()))
}
