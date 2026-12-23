//! Dashboard artwork compiled from the local SVGs by build.rs.
use crate::view::Card;

macro_rules! art {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name))
    };
}

pub const CARDS: [(Card, &[u8]); 15] = [
    (Card::System, art!("system")),
    (Card::Network, art!("network")),
    (Card::Bluetooth, &[]),
    (Card::Displays, art!("system")),
    (Card::Power, art!("system")),
    (Card::Storage, art!("storage")),
    (Card::OpticalDrives, art!("storage")),
    (Card::Temperatures, art!("temperatures")),
    (Card::Fans, art!("fans")),
    (Card::Processor, art!("processor")),
    (Card::Memory, art!("memory")),
    (Card::Mainboard, art!("mainboard")),
    (Card::Graphics, art!("processor")),
    (Card::NeuralProcessing, art!("processor")),
    (Card::App, art!("app")),
];
pub const INFO: &[u8] = art!("info");

pub fn render(data: &[u8], size: usize) -> Vec<u32> {
    let (layers, remainder) = data.as_chunks::<8>();
    assert!(remainder.is_empty());
    let layers: Vec<_> = layers
        .iter()
        .rev()
        .map(|&[x, y, w, h, radius, r, g, b]| {
            (
                crate::icon::Rounded::from_rect(x, y, w, h, radius),
                [r, g, b],
            )
        })
        .collect();
    crate::icon::rasterize(size, 48.0, |x, y| {
        layers
            .iter()
            .find_map(|(bounds, rgb)| bounds.contains(x, y).then_some(*rgb))
    })
}

/// Renders a card's artwork, using the Bluetooth mark for its card.
pub fn render_card(card: Card, data: &[u8], size: usize) -> Vec<u32> {
    if card == Card::Bluetooth {
        render_bluetooth(size)
    } else {
        render(data, size)
    }
}

/// Render the public-domain mark from Wikimedia Commons' `Bluetooth.svg`,
/// adapted to the dashboard's rounded tile:
/// <https://commons.wikimedia.org/wiki/File:Bluetooth.svg>.
fn render_bluetooth(size: usize) -> Vec<u32> {
    use crate::icon::Rounded;

    const BLUE: [u8; 3] = [10, 61, 145];
    const WHITE: [u8; 3] = [255, 255, 255];
    const PATH: [(f64, f64); 6] = [
        (157.0, 330.0),
        (462.0, 637.0),
        (315.0, 815.0),
        (315.0, 179.0),
        (462.0, 349.0),
        (157.0, 648.0),
    ];
    const STROKE: f64 = 53.0;
    const SCALE: f64 = 40.0 / 689.0;
    const LEFT: f64 = 13.594;
    const TOP: f64 = 4.0;

    let background = Rounded::from_rect(0, 0, 48, 48, 6);
    let points = PATH.map(|(x, y)| ((x - 130.5) * SCALE + LEFT, (y - 152.5) * SCALE + TOP));
    let stroke_radius_squared = (STROKE * SCALE / 2.0).powi(2);
    crate::icon::rasterize(size, 48.0, |x, y| {
        background.contains(x, y).then(|| {
            if points.windows(2).any(|segment| {
                segment_distance_squared((x, y), segment[0], segment[1]) <= stroke_radius_squared
            }) {
                WHITE
            } else {
                BLUE
            }
        })
    })
}

fn segment_distance_squared(point: (f64, f64), start: (f64, f64), end: (f64, f64)) -> f64 {
    let delta = (end.0 - start.0, end.1 - start.1);
    let length_squared = delta.0 * delta.0 + delta.1 * delta.1;
    let projection = (((point.0 - start.0) * delta.0 + (point.1 - start.1) * delta.1)
        / length_squared)
        .clamp(0.0, 1.0);
    let nearest = (
        start.0 + projection * delta.0,
        start.1 + projection * delta.1,
    );
    let offset = (point.0 - nearest.0, point.1 - nearest.1);
    offset.0 * offset.0 + offset.1 * offset.1
}

#[cfg(test)]
#[path = "tests/glyph.rs"]
mod tests;
