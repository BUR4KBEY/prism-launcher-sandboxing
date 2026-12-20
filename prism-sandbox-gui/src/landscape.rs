//! Original pixel landscapes. A folder keeps its colours across searches and renames.
use std::cell::Cell;

use iced::widget::canvas::{Cache, Frame, Geometry, Program};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, color, mouse};

use crate::theme::{INK, mix};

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

fn paint(frame: &mut Frame, seed: u32) {
    let [sky, haze, sun, rock] = match seed % 6 {
        0 => [color!(0x303779), color!(0xff9781), color!(0xffefae), color!(0x674277)],
        1 => [color!(0x1b456b), color!(0x66dfd2), color!(0xe3ffdb), color!(0x286480)],
        2 => [color!(0x463476), color!(0xd49aff), color!(0xffd6ee), color!(0x624997)],
        3 => [color!(0x3b3668), color!(0xffbb6e), color!(0xfff7bc), color!(0xa05260)],
        4 => [color!(0x273178), color!(0x75bfff), color!(0xe7faff), color!(0x405bb6)],
        _ => [color!(0x215265), color!(0xefe891), color!(0xfffee0), color!(0x34736b)],
    };
    let (width, height) = (frame.width(), frame.height());
    let thumb = width <= height;
    let unit = if thumb { 2.0 } else { 3.0 };
    let (w, h) = ((width / unit).ceil() as i32, (height / unit).ceil() as i32);
    let water = h * 3 / 4;
    let x_sun = if thumb { w / 2 } else { w * 4 / 5 };
    let y_sun = h * 2 / 5;
    let mut rect = |x: i32, y: i32, dx: i32, dy: i32, color: Color| {
        frame.fill_rectangle(
            Point::new(x as f32 * unit, y as f32 * unit),
            Size::new(dx as f32 * unit, dy as f32 * unit),
            color,
        );
    };
    for y in 0..h {
        let t = y as f32 / water as f32;
        let tone = if y < water { mix(sky, haze, t) } else { mix(rock, sky, (t - 1.0) * 3.0) };
        rect(0, y, w, 1, tone);
    }
    let r = h / 9;
    for scale in [3, 2, 1] {
        let d = r * scale;
        rect(x_sun - d, y_sun - d, d * 2, d * 2, sun.scale_alpha(if scale == 1 { 1.0 } else { 0.12 }));
    }
    let mut n = seed;
    let mut rand = |limit: i32| {
        n = n.wrapping_mul(1664525).wrapping_add(1013904223);
        (n >> 16) as i32 % limit
    };
    if !thumb {
        for _ in 0..w / 5 {
            rect(rand(w), rand(y_sun), 1, 1, sun.scale_alpha(0.6));
        }
        for _ in 0..12 {
            let (x, y, length) = (rand(w), rand(water / 2) + h / 5, rand(20) + 6);
            rect(x, y, length, 1, sun.scale_alpha(0.34));
            rect(x + 4, y - 1, length / 2, 1, sun.scale_alpha(0.24));
        }
    }
    for y in water..h {
        rect(x_sun + rand(2 * r) - r * 2, y, rand(3 * r) + 1, 1, haze.scale_alpha(0.8));
        rect(rand(w), y, rand(9) + 1, 1, haze.scale_alpha(0.4));
    }
    // Stepped ridges frame a valley around the sun. Each nearer ridge is darker.
    for layer in 0..3 {
        let tone = mix(rock, INK, layer as f32 * 0.39);
        let base = water + layer * h / 8;
        let mut ridge = 0;
        for x in (0..w).step_by(2) {
            let distance = (x - x_sun).abs().min(h);
            ridge = (ridge + rand(5) - 2).clamp(-h / 10, h / 10);
            let y = base - (distance * (4 + layer) / 10 + ridge + h / 8 - layer * h / 10).max(0);
            rect(x, y, 2, (base - y).max(1), tone);
            if layer > 0 && y < base - 2 && rand(5) == 0 {
                let tall = rand(h / 6) + layer * 2;
                rect(x, y - tall, 1, tall + 2, tone);
                for j in 1..tall {
                    let span = (j + 2) / 4;
                    rect(x - span, y - tall + j, 2 * span + 1, 1, tone);
                }
            }
        }
    }
    if !thumb {
        // Only the right third reaches full brightness; labels sit on solid ink.
        for x in 0..w {
            let t = (x as f32 / w as f32 * 2.4 - 0.9).clamp(0.0, 1.0);
            rect(x, 0, 1, h, INK.scale_alpha(1.0 - t * t));
        }
    }
}
