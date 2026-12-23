use super::*;
use std::collections::BTreeSet;

// Positive tests; glyph rendering has no invalid-input path.
#[test]
fn dashboard_art_keeps_color_and_smooth_transparent_edges_at_display_scales() {
    for size in [24, 30, 36, 48] {
        for data in CARDS.map(|(_, data)| data).into_iter().chain([INFO]) {
            let pixels = render(data, size);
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
            .expect("card artwork")
            .1
    };

    assert_ne!(artwork(Card::Network), artwork(Card::System));
    assert_ne!(artwork(Card::Bluetooth), artwork(Card::System));
    assert_ne!(artwork(Card::Network), artwork(Card::Bluetooth));
}
