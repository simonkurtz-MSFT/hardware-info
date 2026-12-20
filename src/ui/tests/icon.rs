use super::*;

fn pixel(size: usize, x: f64, y: f64) -> u32 {
    let pixels = render(size);
    pixels[(y * size as f64) as usize * size + (x * size as f64) as usize]
}

// Positive tests; icon rendering has no invalid-input path.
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
