//! The seal: a ring of three arcs, one per permission. A sealed arc sits in
//! the ring in mint. An open one lifts out of it and turns amber. With no
//! sandbox at all the ring is a broken red outline.

use std::f32::consts::PI;

use iced::alignment::Vertical;
use iced::mouse;
use iced::widget::canvas::{Frame, Geometry, LineCap, LineDash, Path, Program, Stroke, Text, path::Arc};
use iced::{Point, Radians, Rectangle, Renderer, Theme};

use crate::theme::{self, AMBER, INK, LINE, MINT, RED};

pub struct Seal {
    /// How far each arc is open, 0 to 1: saves, network, audio.
    pub open: [f32; 3],
    pub sandboxed: bool,
    /// Each arc carries its permission's icon. For the large seal only.
    pub labelled: bool,
}

impl Seal {
    pub fn small(open: [f32; 3], sandboxed: bool) -> Self {
        Seal { open, sandboxed, labelled: false }
    }
}

/// The app icon from `packaging/arch/prism-sandbox.svg`, flat: a closed mint
/// ring around a lock. Not a status, so it never changes.
pub struct Logo;

impl<Message> Program<Message> for Logo {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (center, size) = (frame.center(), bounds.width.min(bounds.height));
        let tile = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), (size * 0.22).into());
        frame.fill(&tile, theme::RAISED);
        frame.stroke(&tile, Stroke::default().with_color(LINE).with_width(1.0));
        let ring = Stroke::default().with_color(MINT).with_width(size * 0.06).with_line_cap(LineCap::Round);
        frame.stroke(&Path::circle(center, size * 0.3), ring);
        frame.fill_text(Text {
            content: theme::LOCK.to_string(),
            position: center,
            color: theme::TEXT,
            size: (size * 0.3).into(),
            font: theme::ICONS,
            align_x: iced::widget::text::Alignment::Center,
            align_y: Vertical::Center,
            ..Text::default()
        });
        vec![frame.into_geometry()]
    }
}

impl<Message> Program<Message> for Seal {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        // The software renderer repaints only where the new drawing lies, so a
        // lifted arc that drops back would leave its old pixels. Covering the
        // whole canvas every frame makes it repaint all of it.
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), iced::Color::TRANSPARENT);
        let center = frame.center();
        let unit = bounds.width.min(bounds.height) / 2.0;
        let (width, lift) = if self.labelled { (unit * 0.085, unit * 0.13) } else { (unit * 0.13, unit * 0.14) };
        let bead = if self.labelled { unit * 0.15 } else { 0.0 };
        let radius = unit - lift - (width * 0.6).max(bead) - 1.0;
        let arc = |middle: f32, half: f32, radius: f32| {
            Path::new(|path| {
                path.arc(Arc {
                    center,
                    radius,
                    start_angle: Radians(middle - half),
                    end_angle: Radians(middle + half),
                });
            })
        };
        let stroke = |color, width| Stroke::default().with_color(color).with_width(width).with_line_cap(LineCap::Round);
        // The groove the arcs sit in, so a lifted arc visibly leaves a gap.
        frame.stroke(&Path::circle(center, radius), stroke(LINE.scale_alpha(0.7), (width * 0.16).max(1.0)));
        for (index, open) in self.open.into_iter().enumerate() {
            // Clockwise from the upper left, in the order of the tiles.
            let middle = (index as f32 * 120.0 - 150.0) * PI / 180.0;
            let half = 49.0 * PI / 180.0;
            let (color, radius) = if self.sandboxed {
                let radius = radius + lift * open;
                frame.stroke(
                    &arc(middle, half * (1.0 - 0.1 * open), radius),
                    stroke(theme::mix(MINT, AMBER, open), width),
                );
                (theme::mix(MINT, AMBER, open), radius)
            } else {
                let dashes = [unit * 0.09, unit * 0.13];
                let dashed = Stroke {
                    line_dash: LineDash { segments: &dashes, offset: 0 },
                    line_cap: LineCap::Butt,
                    ..stroke(RED, width * 0.5)
                };
                frame.stroke(&arc(middle, half, radius), dashed);
                (RED, radius)
            };
            if self.labelled {
                let position = Point::new(center.x + radius * middle.cos(), center.y + radius * middle.sin());
                let disc = Path::circle(position, bead);
                frame.fill(&disc, theme::mix(INK, color, 0.16));
                frame.stroke(&disc, stroke(color, (width * 0.22).max(1.2)));
                frame.fill_text(Text {
                    content: theme::PERMISSION_GLYPHS[index].to_string(),
                    position,
                    color,
                    size: (bead * 1.05).into(),
                    font: theme::ICONS,
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: Vertical::Center,
                    ..Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }
}
