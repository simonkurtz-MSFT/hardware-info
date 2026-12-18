//! The program's icon: a white thermometer on a rounded blue square, drawn
//! from shapes at whatever size is asked for. Nothing is stored or loaded, so
//! it stays crisp on every display scale and adds nothing to the executable
//! but this code.
//!
//! Pure logic: `gdi::icon_from_pixels` turns the pixels into a Windows icon.

const BLUE: [u8; 3] = [15, 108, 189];
const WHITE: [u8; 3] = [255, 255, 255];

/// Samples per pixel along each axis; edges are smoothed by coverage.
const SUBSAMPLES: usize = 4;

pub struct Rounded {
    cx: f64,
    cy: f64,
    half_width: f64,
    half_height: f64,
    radius: f64,
}

impl Rounded {
    pub fn from_rect(x: u8, y: u8, width: u8, height: u8, radius: u8) -> Self {
        let half_width = f64::from(width) / 2.0;
        let half_height = f64::from(height) / 2.0;
        Self {
            cx: f64::from(x) + half_width,
            cy: f64::from(y) + half_height,
            half_width,
            half_height,
            radius: f64::from(radius),
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        let dx = (x - self.cx).abs() - self.half_width;
        let dy = (y - self.cy).abs() - self.half_height;
        if dx >= 0.0 || dy >= 0.0 {
            return false;
        }
        let (qx, qy) = (dx + self.radius, dy + self.radius);
        qx <= 0.0 || qy <= 0.0 || qx * qx + qy * qy < self.radius * self.radius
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

pub fn render(size: usize) -> Vec<u32> {
    rasterize(size, 1.0, |x, y| {
        BACKGROUND
            .contains(x, y)
            .then(|| if in_thermometer(x, y) { WHITE } else { BLUE })
    })
}

/// Top-down, straight-alpha ARGB for CreateIconIndirect. Averaging color only
/// over covered samples avoids dark fringes when Windows blends the icon.
pub fn rasterize(
    size: usize,
    extent: f64,
    color: impl Fn(f64, f64) -> Option<[u8; 3]>,
) -> Vec<u32> {
    let mut pixels = Vec::with_capacity(size * size);
    let samples = (SUBSAMPLES * SUBSAMPLES) as u16;
    let step = extent / (size * SUBSAMPLES) as f64;
    for row in 0..size {
        for column in 0..size {
            let mut covered = 0;
            let mut sums = [0u16; 3];
            for sy in row * SUBSAMPLES..(row + 1) * SUBSAMPLES {
                let y = (sy as f64 + 0.5) * step;
                for sx in column * SUBSAMPLES..(column + 1) * SUBSAMPLES {
                    let x = (sx as f64 + 0.5) * step;
                    if let Some(rgb) = color(x, y) {
                        covered += 1;
                        for (sum, channel) in sums.iter_mut().zip(rgb) {
                            *sum += u16::from(channel);
                        }
                    }
                }
            }
            pixels.push(if covered == 0 {
                0
            } else {
                let alpha = ((covered * 255 + samples / 2) / samples) as u8;
                let [r, g, b] = sums.map(|v| ((v + covered / 2) / covered) as u8);
                u32::from_be_bytes([alpha, r, g, b])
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
    fn partially_covered_edges_keep_their_color_for_windows_to_blend() {
        let mut edges = render(32)
            .into_iter()
            .filter(|p| (1..255).contains(&(p >> 24)))
            .peekable();
        assert!(edges.peek().is_some());
        assert!(edges.all(|p| p.to_be_bytes()[1..] == BLUE));
    }
}
