use super::*;

/// How Explorer packs a version 4 message: the event in the low word of
/// `lparam`, the icon ID above it, and the position in `wparam`.
fn message(event: u32, x: i32, y: i32) -> (WPARAM, LPARAM) {
    let position = (x as u16 as usize) | ((y as u16 as usize) << 16);
    (position, (event | (ICON_ID << 16)) as LPARAM)
}

// Positive tests
#[test]
fn a_click_or_the_keyboard_restores_the_window() {
    for event in [WM_LBUTTONUP, NIN_SELECT, NIN_KEYSELECT] {
        let (wparam, lparam) = message(event, 10, 20);
        assert_eq!(decode(wparam, lparam), Event::Restore);
        assert_eq!(decode(wparam, lparam + (1 << 16)), Event::Ignore);
    }
}

#[test]
fn a_right_click_opens_the_menu_where_it_happened() {
    let (wparam, lparam) = message(WM_CONTEXTMENU, 1800, 1060);
    assert_eq!(decode(wparam, lparam), Event::Menu { x: 1800, y: 1060 });
}

#[test]
fn positions_on_a_monitor_left_of_or_above_the_primary_are_negative() {
    let (wparam, lparam) = message(WM_CONTEXTMENU, -1200, -300);
    assert_eq!(decode(wparam, lparam), Event::Menu { x: -1200, y: -300 });
}

// Negative tests
#[test]
fn other_events_are_ignored() {
    // WM_MOUSEMOVE, as sent while the pointer is over the icon.
    let (wparam, lparam) = message(0x200, 5, 5);
    assert_eq!(decode(wparam, lparam), Event::Ignore);
    assert_eq!(decode(0, 0), Event::Ignore);
}
