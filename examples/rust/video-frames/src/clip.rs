//! The film: every frame is computed from its number. A real application has
//! its decoder here.

/// The size of a frame in pixels.
pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 180;
/// Frames in a second, and in the film.
pub const RATE: u32 = 30;
pub const LENGTH: u32 = 8 * RATE;

/// The height of the horizon.
const HORIZON: f32 = 126.0;
const SUN_RADIUS: f32 = 22.0;

fn mix(from: [f32; 3], to: [f32; 3], part: f32) -> [f32; 3] {
    let part = part.clamp(0.0, 1.0);
    [0, 1, 2].map(|index| from[index] + (to[index] - from[index]) * part)
}

/// Where the middle of the sun is in frame `number`: it rises on the left and
/// sets on the right.
pub fn sun(number: u32) -> (f32, f32) {
    let part = number as f32 / (LENGTH - 1) as f32;
    let angle = std::f32::consts::PI * part;
    (
        WIDTH as f32 * (0.1 + 0.8 * part),
        HORIZON + 12.0 - 100.0 * angle.sin(),
    )
}

/// The pixels of frame `number`: red, green, blue and alpha.
pub fn frame(number: u32) -> Vec<u8> {
    let (sun_x, sun_y) = sun(number);
    let day = (HORIZON - sun_y).max(0.0) / 88.0;
    let top = mix([18.0, 20.0, 60.0], [50.0, 130.0, 220.0], day);
    let low = mix([230.0, 110.0, 70.0], [190.0, 225.0, 250.0], day);
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let color = if y < HORIZON {
                let away = (x - sun_x).hypot(y - sun_y);
                let sky = mix(top, low, y / HORIZON);
                let glow = mix(sky, [255.0, 235.0, 170.0], 0.6 - (away - SUN_RADIUS) / 60.0);
                mix(glow, [255.0, 240.0, 190.0], SUN_RADIUS + 0.5 - away)
            } else {
                // Waves that carry the light of the sun toward the viewer.
                let depth = (y - HORIZON) / (HEIGHT as f32 - HORIZON);
                let wave = (y * 1.7 + number as f32 * 0.25 + (x * 0.05).sin() * 2.0).sin();
                let water = mix(low, [10.0, 40.0, 80.0], 0.45 + depth * 0.5);
                let path = 1.0 - (x - sun_x).abs() / (14.0 + 40.0 * depth);
                mix(water, [255.0, 230.0, 170.0], path * (0.5 + 0.5 * wave))
            };
            pixels.extend(color.map(|channel| channel.round() as u8));
            pixels.push(255);
        }
    }
    pixels
}
