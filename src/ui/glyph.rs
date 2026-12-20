//! Dashboard artwork compiled from the local SVGs by build.rs.
use crate::view::Card;

macro_rules! art {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name))
    };
}

pub const CARDS: [(Card, &[u8]); 9] = [
    (Card::System, art!("system")),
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
            let half_width = f64::from(w) / 2.0;
            let half_height = f64::from(h) / 2.0;
            (
                crate::icon::Rounded::new(
                    f64::from(x) + half_width,
                    f64::from(y) + half_height,
                    half_width,
                    half_height,
                    f64::from(radius),
                ),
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

#[cfg(test)]
#[path = "tests/glyph.rs"]
mod tests;
