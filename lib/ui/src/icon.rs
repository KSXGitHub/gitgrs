use egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};

/// A picture of one colour, drawn in a square of 16 by 16 units.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Icon {
    Back,
    Search,
    List,
    Save,
    Dots,
    Minimize,
    Maximize,
    Restore,
    Close,
    Check,
    Folder,
    File,
    Image,
    Submodule,
    /// A file that changed.
    Changes,
    /// A row whose children are hidden.
    Closed,
    Open,
    Up,
    Down,
    Error,
    Info,
    Add,
    Edit,
    Delete,
    /// Two sides that disagree.
    Conflict,
    /// Things that can be adjusted.
    Sliders,
}

/// Draws on the square that an icon has been given.
struct Pen<'painter> {
    painter: &'painter Painter,
    origin: Pos2,
    /// The size of a unit.
    scale: f32,
    stroke: Stroke,
}

impl Pen<'_> {
    fn at(&self, across: f32, down: f32) -> Pos2 {
        self.origin + vec2(across, down) * self.scale
    }

    fn line(&self, points: &[(f32, f32)]) {
        let points = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.painter.line(points, self.stroke);
    }

    fn rect(&self, left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect::from_min_max(self.at(left, top), self.at(right, bottom))
    }

    fn fill(&self, rect: Rect, radius: f32) {
        let radius = radius * self.scale;
        self.painter.rect_filled(rect, radius, self.stroke.color);
    }

    fn frame(&self, rect: Rect, radius: f32) {
        let radius = radius * self.scale;
        self.painter
            .rect_stroke(rect, radius, self.stroke, StrokeKind::Middle);
    }

    fn dot(&self, across: f32, down: f32, radius: f32) {
        let radius = radius * self.scale;
        self.painter
            .circle_filled(self.at(across, down), radius, self.stroke.color);
    }

    fn ring(&self, across: f32, down: f32, radius: f32) {
        let radius = radius * self.scale;
        self.painter
            .circle_stroke(self.at(across, down), radius, self.stroke);
    }

    fn polygon(&self, points: &[(f32, f32)]) {
        let points = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        let shape = egui::Shape::convex_polygon(points, self.stroke.color, Stroke::NONE);
        self.painter.add(shape);
    }
}

impl Icon {
    /// Draw the icon in the middle of `rect`.
    pub(crate) fn paint(self, painter: &Painter, rect: Rect, colour: Color32) {
        let size = rect.width().min(rect.height());
        let square = Rect::from_center_size(rect.center(), Vec2::splat(size));
        let scale = size / 16.0;
        let pen = Pen {
            painter,
            origin: pos2(square.left(), square.top()),
            scale,
            stroke: Stroke::new(1.6 * scale, colour),
        };
        self.draw(&pen);
    }

    fn draw(self, pen: &Pen<'_>) {
        match self {
            Self::Back => pen.line(&[(10.0, 3.0), (5.0, 8.0), (10.0, 13.0)]),
            Self::Up => pen.line(&[(3.0, 10.5), (8.0, 5.5), (13.0, 10.5)]),
            Self::Down => pen.line(&[(3.0, 5.5), (8.0, 10.5), (13.0, 5.5)]),
            Self::Check => pen.line(&[(3.0, 8.5), (6.5, 12.0), (13.0, 4.5)]),
            Self::Closed => pen.polygon(&[(6.0, 4.0), (11.0, 8.0), (6.0, 12.0)]),
            Self::Open => pen.polygon(&[(4.0, 6.0), (12.0, 6.0), (8.0, 11.0)]),
            Self::Minimize => pen.fill(pen.rect(4.0, 11.0, 12.0, 12.6), 0.0),
            Self::Maximize => pen.frame(pen.rect(4.5, 4.5, 11.5, 11.5), 0.0),
            Self::Close => {
                pen.line(&[(4.0, 4.0), (12.0, 12.0)]);
                pen.line(&[(12.0, 4.0), (4.0, 12.0)]);
            }
            Self::Restore => {
                pen.frame(pen.rect(3.5, 6.0, 10.0, 12.5), 0.0);
                pen.line(&[(6.0, 3.5), (12.5, 3.5), (12.5, 10.0)]);
            }
            Self::Search => {
                pen.ring(6.5, 6.5, 4.0);
                pen.line(&[(9.5, 9.5), (13.5, 13.5)]);
            }
            _ => self.draw_object(pen),
        }
    }

    /// The icons that show a thing rather than a sign.
    fn draw_object(self, pen: &Pen<'_>) {
        match self {
            Self::List => draw_list(pen),
            Self::Save => draw_save(pen),
            Self::Sliders => draw_sliders(pen),
            Self::Dots => {
                for y in [3.5, 8.0, 12.5] {
                    pen.dot(8.0, y, 1.5);
                }
            }
            Self::Folder => {
                pen.fill(pen.rect(1.0, 3.0, 7.0, 7.0), 1.0);
                pen.fill(pen.rect(1.0, 4.5, 15.0, 13.5), 1.0);
            }
            Self::File | Self::Image => draw_file(pen, self == Self::Image),
            Self::Submodule => {
                pen.frame(pen.rect(2.0, 3.0, 14.0, 13.0), 1.5);
                pen.fill(pen.rect(5.0, 6.0, 11.0, 10.0), 0.5);
            }
            Self::Changes => draw_changes(pen),
            Self::Add => {
                pen.line(&[(3.0, 8.0), (13.0, 8.0)]);
                pen.line(&[(8.0, 3.0), (8.0, 13.0)]);
            }
            Self::Edit => draw_pencil(pen),
            Self::Delete => draw_bin(pen),
            Self::Conflict => {
                pen.line(&[(6.5, 3.0), (2.5, 8.0), (6.5, 13.0)]);
                pen.line(&[(9.5, 3.0), (13.5, 8.0), (9.5, 13.0)]);
            }
            Self::Error | Self::Info => draw_sign(pen, self == Self::Info),
            _ => {}
        }
    }
}

fn draw_list(pen: &Pen<'_>) {
    for y in [4.0, 8.0, 12.0] {
        pen.dot(3.5, y, 1.1);
        pen.line(&[(6.5, y), (13.5, y)]);
    }
}

/// An arrow into a tray.
fn draw_sliders(pen: &Pen<'_>) {
    for (height, knob) in [(4.0, 10.5), (8.0, 5.5), (12.0, 9.0)] {
        pen.line(&[(2.0, height), (14.0, height)]);
        pen.dot(knob, height, 2.0);
    }
}

fn draw_save(pen: &Pen<'_>) {
    pen.fill(pen.rect(6.5, 2.0, 9.5, 6.5), 0.0);
    pen.polygon(&[(4.0, 6.0), (12.0, 6.0), (8.0, 10.5)]);
    pen.line(&[(2.5, 9.5), (2.5, 13.2), (13.5, 13.2), (13.5, 9.5)]);
}

fn draw_file(pen: &Pen<'_>, is_image: bool) {
    pen.frame(pen.rect(3.0, 2.0, 13.0, 14.0), 1.0);
    if is_image {
        pen.dot(6.3, 5.8, 1.2);
        pen.polygon(&[(4.5, 12.0), (8.0, 7.5), (11.5, 12.0)]);
    } else {
        for y in [5.5, 8.0, 10.5] {
            pen.line(&[(5.5, y), (10.5, y)]);
        }
    }
}

fn draw_pencil(pen: &Pen<'_>) {
    pen.polygon(&[(2.5, 13.5), (3.5, 9.8), (6.2, 12.5)]);
    pen.polygon(&[(4.3, 9.0), (9.8, 3.5), (12.5, 6.2), (7.0, 11.7)]);
    pen.line(&[(11.4, 2.9), (13.1, 4.6)]);
}

fn draw_bin(pen: &Pen<'_>) {
    pen.line(&[(2.5, 4.5), (13.5, 4.5)]);
    pen.line(&[(6.0, 2.6), (10.0, 2.6)]);
    pen.line(&[(4.0, 4.5), (4.8, 13.5), (11.2, 13.5), (12.0, 4.5)]);
    pen.line(&[(8.0, 7.0), (8.0, 11.0)]);
}

/// Two lines that were added to, and a dash under each.
fn draw_changes(pen: &Pen<'_>) {
    for x in [4.5, 11.5] {
        pen.line(&[(x - 2.2, 5.5), (x + 2.2, 5.5)]);
        pen.line(&[(x, 3.3), (x, 7.7)]);
        pen.line(&[(x - 2.2, 12.0), (x + 2.2, 12.0)]);
    }
}

/// An `i`, or an exclamation mark, in a circle.
fn draw_sign(pen: &Pen<'_>, is_information: bool) {
    pen.ring(8.0, 8.0, 6.2);
    let (dot, line) = if is_information {
        (4.9, (7.3, 11.5))
    } else {
        (11.1, (4.5, 8.7))
    };
    pen.dot(8.0, dot, 1.0);
    pen.line(&[(8.0, line.0), (8.0, line.1)]);
}
