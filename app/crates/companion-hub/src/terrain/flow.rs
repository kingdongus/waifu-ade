//! A stream is attached to the same painted pixel as its source. Its small
//! looping texture is shared across islands and independent of the rock cache.
use super::{Rgba, RgbaImage, hash};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Liquid {
    Water,
    Ooze,
}

#[derive(Clone, Copy, Debug)]
pub struct Stream {
    pub liquid: Liquid,
    /// Top centre in world units relative to the terrain anchor.
    pub at: [f64; 2],
    pub scale: f64,
    pub phase: usize,
}

impl Stream {
    pub fn frame(self, ms: u64, still: bool) -> usize {
        let delay = match self.liquid {
            Liquid::Water => 68,
            Liquid::Ooze => 115,
        };
        (self.phase + if still { 0 } else { (ms / delay) as usize }) % Liquid::FRAMES
    }
}

impl Liquid {
    pub const FRAMES: usize = 32;
    pub const WIDTH: u32 = 32;
    pub const HEIGHT: u32 = 128;

    pub fn texture(self, frame: usize) -> RgbaImage {
        let water = self == Self::Water;
        let colours = if water {
            [[49, 88, 88], [74, 124, 124], [96, 150, 146], [154, 197, 182]]
        } else {
            [[40, 65, 26], [62, 104, 35], [86, 136, 40], [132, 164, 64]]
        };
        // Scroll streaks along the current. Give each thread its own speed,
        // with integer cycles per loop so the spray never jumps on wrap.
        RgbaImage::from_fn(Self::WIDTH, Self::HEIGHT, |x, y| {
            let dx = x as i32 - Self::WIDTH as i32 / 2;
            let col = hash(37, dx, 0);
            // Stagger the source edge where the stream emerges from the lip.
            let lip = (col % 4) + (dx.unsigned_abs() / 4);
            if y < lip {
                return Rgba([0; 4]);
            }
            let speed = if water { 3 + (col % 2) as i32 } else { 1 };
            let cycle = frame as i32 * speed;
            let row = y as i32 - cycle;
            let t = y as f32 / Self::HEIGHT as f32;
            let track = hash(17, dx, row.rem_euclid(32));
            let stripe = hash(19, dx, row.rem_euclid(32) / 8);
            let radius = if water {
                11. - 2. * t
            } else {
                // A viscous strand necks into drops long before the water disperses.
                let bulge = ((row as f32 * std::f32::consts::TAU / 32.).cos() + 1.) * 0.9;
                5.2 - 7. * t + bulge
            };
            let edge = (dx.abs() as f32 - radius).max(0.);
            let spray = if water { 0.46 } else { 0.35 };
            let density = ((0.97 - t) / (1. - spray)).clamp(0., 1.) * (1. - edge * 0.7).max(0.);
            if track as f32 / u32::MAX as f32 >= density {
                return Rgba([0; 4]);
            }
            let tone = if y < lip + 3 {
                0
            } else if stripe.is_multiple_of(12) && (water || dx <= 0) {
                3
            } else if edge > 0. || col.is_multiple_of(7) {
                0
            } else {
                1 + ((col ^ stripe) % 2) as usize
            };
            let [r, g, b] = colours[tone];
            Rgba([r, g, b, (225. * (1. - t * t)) as u8])
        })
    }
}
