//! Original pixel landscapes. A folder keeps its colours across searches and renames.
use std::cell::Cell;

use iced::widget::canvas::{Cache, Frame, Geometry, Program};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, color, mouse};

use crate::theme::mix;

pub struct Landscape<'a>(pub &'a str);

#[derive(Default)]
pub struct Scene {
    seed: Cell<u32>,
    cache: Cache,
}

impl<Message> Program<Message> for Landscape<'_> {
    type State = Scene;

    fn draw(
        &self,
        scene: &Scene,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let seed = self.0.bytes().fold(0u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
        if scene.seed.replace(seed) != seed {
            scene.cache.clear();
        }
        vec![scene.cache.draw(renderer, bounds.size(), |frame| paint(frame, seed))]
    }
}

// A little floating island. Coordinates are on a 24 × 24 pixel grid.
fn paint(frame: &mut Frame, seed: u32) {
    let [ground, cliff, foliage] = match seed % 6 {
        0 => [color!(0x9ad869), color!(0x9c6955), color!(0x48b980)],
        1 => [color!(0xaee7ff), color!(0x6386ba), color!(0x5badd2)],
        2 => [color!(0xbe91fa), color!(0x6957a9), color!(0xffabe1)],
        3 => [color!(0xffcd7d), color!(0xbc6945), color!(0xe6803d)],
        4 => [color!(0x78d9c7), color!(0x48709c), color!(0x51afac)],
        _ => [color!(0xfda19c), color!(0x96658b), color!(0xf47399)],
    };
    let unit = frame.width() / 24.0;
    let mut block = |cx: i32, y: i32, radius: i32, height: i32, face: Color| {
        for x in -radius..radius {
            let slope = (if x < 0 { -x - 1 } else { x }) / 2;
            let top = y + slope;
            let edge = y + radius - slope;
            let shade = if x < 0 { 0.22 } else { 0.47 };
            for (a, b, tone) in [(top, edge, face), (edge, edge + height, mix(face, Color::BLACK, shade))] {
                frame.fill_rectangle(
                    Point::new((cx + x) as f32 * unit, a as f32 * unit),
                    Size::new(unit + 0.1, (b - a) as f32 * unit),
                    tone,
                );
            }
        }
    };
    block(12, 12, 6, 5, cliff);
    block(12, 9, 10, 3, cliff);
    block(12, 7, 10, 2, ground);
    let (tree, stone) = if seed & 1 == 0 { (9, 17) } else { (15, 7) };
    block(stone, 10, 2, 2, mix(cliff, Color::WHITE, 0.5));
    block(tree, 6, 1, 6, cliff);
    block(tree, 4, 4, 2, foliage);
    block(tree, 2, 3, 2, mix(foliage, Color::WHITE, 0.15));
    if seed & 2 == 0 {
        block(tree, 0, 2, 2, mix(foliage, Color::WHITE, 0.35));
    }
}
