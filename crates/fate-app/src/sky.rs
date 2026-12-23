// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Paints the still part of the night sky: the theme's depth wash and its stars.
//!
//! One transparent image per theme, laid over the base surface. Painting it once is what lets the
//! background cost nothing while the window sits open.

use fate_theme::{Colour, RadialWash, Theme};
use slint::{Rgba8Pixel, SharedPixelBuffer};

const WIDTH: usize = 1280;
const HEIGHT: usize = 800;
const STARS: usize = 210;
/// Fixed, so the sky is the same sky every day.
const SEED: u32 = 0x5EED;

/// Everything about a theme that shows in its sky. Two themes that agree on it can share one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SkyOf {
    wash: Vec<RadialWash>,
    /// The colours of the stars, when the theme has them.
    stars: Option<(Colour, Colour)>,
}

impl SkyOf {
    pub(crate) fn of(theme: &Theme) -> Self {
        let c = &theme.colours;
        Self {
            wash: if theme.ornament.depth_wash {
                c.depth_wash.clone()
            } else {
                Vec::new()
            },
            stars: theme
                .ornament
                .starfield
                .then_some((c.text_primary, c.accent_default)),
        }
    }
}

/// Paints a sky, as premultiplied pixels. It takes long enough to be worth doing on another thread
/// while somebody is dragging something.
pub(crate) fn paint(sky: &SkyOf) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut canvas = Canvas::new();
    canvas.wash(&sky.wash);
    if let Some((ink, accent)) = sky.stars {
        canvas.stars(ink, accent);
    }
    canvas.finish()
}

/// Premultiplied linear layers in floating point, so that faint gradients do not band.
struct Canvas {
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    fn new() -> Self {
        Self {
            pixels: vec![[0.0; 4]; WIDTH * HEIGHT],
        }
    }

    fn blend(&mut self, x: usize, y: usize, colour: Colour, alpha: f32) {
        let pixel = &mut self.pixels[y * WIDTH + x];
        let keep = 1.0 - alpha;
        for (channel, value) in pixel.iter_mut().zip([colour.r, colour.g, colour.b]) {
            *channel = *channel * keep + f32::from(value) / 255.0 * alpha;
        }
        pixel[3] = pixel[3] * keep + alpha;
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "canvas coordinates are small"
    )]
    fn wash(&mut self, layers: &[RadialWash]) {
        // The theme lists its washes top first, as CSS does.
        for layer in layers.iter().rev() {
            let strength = f32::from(layer.colour.a) / 255.0;
            for y in 0..HEIGHT {
                let dy = (y as f32 / HEIGHT as f32 - layer.centre_y as f32) / layer.radius_y as f32;
                for x in 0..WIDTH {
                    let dx =
                        (x as f32 / WIDTH as f32 - layer.centre_x as f32) / layer.radius_x as f32;
                    let reach = (dx * dx + dy * dy).sqrt() / layer.falloff as f32;
                    if reach < 1.0 {
                        self.blend(x, y, layer.colour, strength * (1.0 - reach));
                    }
                }
            }
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "canvas coordinates are small")]
    fn stars(&mut self, ink: Colour, accent: Colour) {
        let mut random = Random(SEED);
        for _ in 0..STARS {
            let x = random.next() * WIDTH as f32;
            let y = random.next() * HEIGHT as f32;
            // Cubed, so most stars are faint and a few stand out. An even spread reads as noise.
            let brightness = random.next().powi(3);
            // All gold looks like glitter and all white looks clinical.
            let colour = if random.next() < 0.2 { accent } else { ink };
            self.star(x, y, brightness, colour);
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "clamped to the canvas first"
    )]
    fn star(&mut self, x: f32, y: f32, brightness: f32, colour: Colour) {
        let core = 0.4 + brightness * 0.65;
        let halo = core * 5.0;
        let alpha = 0.10 + brightness * 0.42;
        let from = |centre: f32| (centre - halo).max(0.0) as usize;
        for py in from(y)..((y + halo) as usize + 1).min(HEIGHT) {
            for px in from(x)..((x + halo) as usize + 1).min(WIDTH) {
                let distance =
                    ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
                // A crisp middle with one pixel of soft edge, inside a glow only the brighter
                // stars are given.
                let middle = (core + 0.5 - distance).clamp(0.0, 1.0);
                let glow = (1.0 - distance / halo).max(0.0).powi(3) * brightness * 0.5;
                let cover = (middle + glow).min(1.0) * alpha;
                if cover > 0.002 {
                    self.blend(px, py, colour, cover);
                }
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a byte first"
    )]
    fn finish(self) -> SharedPixelBuffer<Rgba8Pixel> {
        let mut noise = Random(SEED ^ 0xA5A5);
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(WIDTH as u32, HEIGHT as u32);
        for (to, from) in buffer.make_mut_slice().iter_mut().zip(&self.pixels) {
            // Half a level of noise hides the steps an 8-bit gradient this dark would show.
            let dither = if from[3] > 0.0 {
                noise.next() - 0.5
            } else {
                0.0
            };
            let alpha = (from[3] * 255.0 + dither).round().clamp(0.0, 255.0);
            let channel = |value: f32| (value * 255.0 + dither).round().clamp(0.0, alpha) as u8;
            *to = Rgba8Pixel::new(
                channel(from[0]),
                channel(from[1]),
                channel(from[2]),
                alpha as u8,
            );
        }
        buffer
    }
}

/// A small xorshift generator. The sky needs to look scattered, not to be unpredictable.
struct Random(u32);

impl Random {
    #[expect(clippy::cast_precision_loss, reason = "24 bits fit a float exactly")]
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1_u32 << 24) as f32
    }
}
