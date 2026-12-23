use super::*;
use std::collections::BTreeSet;

// Positive tests; glyph rendering has no invalid-input path.
#[test]
fn dashboard_art_keeps_color_and_smooth_transparent_edges_at_display_scales() {
    for size in [24, 30, 36, 48] {
        for pixels in CARDS
            .map(|(card, data)| render_card(card, data, size))
            .into_iter()
            .chain([render(INFO, size)])
        {
            assert_eq!(pixels.len(), size * size);
            assert_eq!(pixels[0], 0);
            let colors: BTreeSet<_> = pixels.iter().filter(|&&pixel| pixel >> 24 == 255).collect();
            assert!(colors.len() >= 3);
            assert!(pixels.iter().any(|p| (1..255).contains(&(p >> 24))));
        }
    }
}

// Positive test: storage has its own drive glyph rather than reusing the display artwork.
#[test]
fn storage_card_uses_dedicated_artwork() {
    let artwork = |target| {
        CARDS
            .iter()
            .find(|(card, _)| *card == target)
            .expect("card artwork")
            .1
    };

    assert_ne!(artwork(Card::Storage), artwork(Card::System));
}

#[test]
fn network_and_bluetooth_cards_use_distinct_artwork() {
    let artwork = |target| {
        CARDS
            .iter()
            .find(|(card, _)| *card == target)
            .map(|(card, data)| render_card(*card, data, 48))
            .expect("card artwork")
    };

    assert_ne!(artwork(Card::Network), artwork(Card::System));
    assert_ne!(artwork(Card::Bluetooth), artwork(Card::System));
    assert_ne!(artwork(Card::Network), artwork(Card::Bluetooth));
}

#[test]
fn bluetooth_art_uses_the_standard_mark_on_a_rounded_blue_tile() {
    let pixels = render_card(Card::Bluetooth, &[], 48);

    assert_eq!(pixels.len(), 48 * 48);
    assert_eq!(pixels[0], 0);
    assert_eq!(pixels[24 * 48 + 24], 0xFFFF_FFFF);
    assert_eq!(pixels[24 * 48 + 8], 0xFF0A_3D91);
}
