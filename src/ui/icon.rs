//! The program's icon: a white thermometer on a rounded blue square, drawn
//! from shapes at whatever size is asked for. Nothing is stored or loaded, so
//! it stays crisp on every display scale and adds nothing to the executable
//! but this code.
//!
//! Pure logic: `gdi::icon_from_pixels` turns the pixels into a Windows icon.

const BLUE: (f64, f64, f64) = (15.0, 108.0, 189.0);
const WHITE: (f64, f64, f64) = (255.0, 255.0, 255.0);

/// Samples per pixel along each axis; edges are smoothed by coverage.
const SUBSAMPLES: usize = 4;

/// A rounded box centered on `(cx, cy)`, in the unit square.
struct Rounded {
    cx: f64,
    cy: f64,
    half_width: f64,
    half_height: f64,
    radius: f64,
}

impl Rounded {
    /// Whether `(x, y)` is inside, using the box's signed distance.
    fn contains(&self, x: f64, y: f64) -> bool {
        let qx = (x - self.cx).abs() - self.half_width + self.radius;
        let qy = (y - self.cy).abs() - self.half_height + self.radius;
        let outside = qx.max(0.0).hypot(qy.max(0.0));
        outside + qx.max(qy).min(0.0) - self.radius < 0.0
    }
}

const BACKGROUND: Rounded = Rounded {
    cx: 0.5,
    cy: 0.5,
    half_width: 0.49,
    half_height: 0.49,
    radius: 0.22,
};

/// The tube of the thermometer, with fully rounded ends.
const STEM: Rounded = Rounded {
    cx: 0.4,
    cy: 0.36,
    half_width: 0.085,
    half_height: 0.25,
    radius: 0.085,
};

/// Scale marks beside the tube.
const MARKS: [Rounded; 3] = [
    Rounded {
        cx: 0.69,
        cy: 0.22,
        half_width: 0.09,
        half_height: 0.032,
        radius: 0.032,
    },
    Rounded {
        cx: 0.69,
        cy: 0.36,
        half_width: 0.09,
        half_height: 0.032,
        radius: 0.032,
    },
    Rounded {
        cx: 0.69,
        cy: 0.5,
        half_width: 0.09,
        half_height: 0.032,
        radius: 0.032,
    },
];

const BULB_CENTER: (f64, f64) = (0.4, 0.68);
const BULB_RADIUS: f64 = 0.17;

fn in_thermometer(x: f64, y: f64) -> bool {
    let (dx, dy) = (x - BULB_CENTER.0, y - BULB_CENTER.1);
    STEM.contains(x, y)
        || dx * dx + dy * dy < BULB_RADIUS * BULB_RADIUS
        || MARKS.iter().any(|mark| mark.contains(x, y))
}

/// The icon at `size` by `size` pixels, row by row from the top. Each pixel is
/// `0xAARRGGBB` with the color not premultiplied by the alpha.
pub fn render(size: usize) -> Vec<u32> {
    let mut pixels = Vec::with_capacity(size * size);
    let samples = (SUBSAMPLES * SUBSAMPLES) as f64;
    for row in 0..size {
        for column in 0..size {
            let (mut covered, mut red, mut green, mut blue) = (0.0, 0.0, 0.0, 0.0);
            for sub_row in 0..SUBSAMPLES {
                for sub_column in 0..SUBSAMPLES {
                    let at = |index: usize, sub: usize| {
                        (index as f64 + (sub as f64 + 0.5) / SUBSAMPLES as f64) / size as f64
                    };
                    let (x, y) = (at(column, sub_column), at(row, sub_row));
                    if !BACKGROUND.contains(x, y) {
                        continue;
                    }
                    let (r, g, b) = if in_thermometer(x, y) { WHITE } else { BLUE };
                    covered += 1.0;
                    red += r;
                    green += g;
                    blue += b;
                }
            }
            pixels.push(if covered == 0.0 {
                0
            } else {
                let alpha = (covered / samples * 255.0).round() as u32;
                let channel = |sum: f64| (sum / covered).round() as u32;
                alpha << 24 | channel(red) << 16 | channel(green) << 8 | channel(blue)
            });
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(size: usize, x: f64, y: f64) -> u32 {
        let pixels = render(size);
        pixels[(y * size as f64) as usize * size + (x * size as f64) as usize]
    }

    #[test]
    fn has_one_pixel_per_position_at_every_size() {
        for size in [0, 1, 7, 16, 24, 32, 48, 256] {
            assert_eq!(render(size).len(), size * size);
        }
    }

    #[test]
    fn the_rounded_corners_are_transparent_and_the_square_is_opaque_blue() {
        assert_eq!(pixel(32, 0.0, 0.0) >> 24, 0, "corner");
        assert_eq!(pixel(32, 0.99, 0.99) >> 24, 0, "opposite corner");
        assert_eq!(pixel(32, 0.15, 0.85), 0xFF0F_6CBD, "background");
    }

    #[test]
    fn the_thermometer_is_opaque_white() {
        assert_eq!(pixel(32, 0.4, 0.3), 0xFFFF_FFFF, "tube");
        assert_eq!(pixel(32, 0.4, 0.7), 0xFFFF_FFFF, "bulb");
        assert_eq!(pixel(32, 0.69, 0.36), 0xFFFF_FFFF, "scale mark");
    }

    #[test]
    fn edges_are_smoothed_with_partial_coverage() {
        let pixels = render(32);
        assert!(
            pixels.iter().any(|p| (1..255).contains(&(p >> 24))),
            "the rounded outline has partially covered pixels"
        );
    }
}
