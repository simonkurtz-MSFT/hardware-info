//! Dashboard artwork compiled from the local SVGs by build.rs.
use crate::view::Card;

macro_rules! art {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name))
    };
}

pub const CARDS: [(Card, &[u8]); 7] = [
    (Card::System, art!("system")),
    (Card::Temperatures, art!("temperatures")),
    (Card::Fans, art!("fans")),
    (Card::Processor, art!("processor")),
    (Card::Memory, art!("memory")),
    (Card::Mainboard, art!("mainboard")),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn dashboard_art_keeps_color_and_smooth_transparent_edges_at_display_scales() {
        for size in [24, 30, 36, 48] {
            for data in CARDS.map(|(_, data)| data).into_iter().chain([INFO]) {
                let pixels = render(data, size);
                assert_eq!(pixels.len(), size * size);
                assert_eq!(pixels[0], 0);
                let colors: BTreeSet<_> =
                    pixels.iter().filter(|&&pixel| pixel >> 24 == 255).collect();
                assert!(colors.len() >= 3);
                assert!(pixels.iter().any(|p| (1..255).contains(&(p >> 24))));
            }
        }
    }
}
