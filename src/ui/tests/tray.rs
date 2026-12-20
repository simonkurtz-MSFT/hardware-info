use super::*;
use std::cell::RefCell;

// Positive and negative: exercise add, version negotiation and rollback
// without registering a real icon in Explorer.
#[test]
fn tray_registration_rolls_back_only_when_version_negotiation_fails() {
    for (register, version, expected) in [
        (false, false, &["add"][..]),
        (true, false, &["add", "version", "delete"]),
        (true, true, &["add", "version"]),
    ] {
        let calls = RefCell::new(Vec::new());
        let result = add_with(
            null_mut(),
            null_mut(),
            |data| {
                calls.borrow_mut().push("add");
                assert_eq!(data.uID, ICON_ID);
                assert_eq!(data.uFlags, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
                assert_eq!(data.uCallbackMessage, WM_TRAY);
                let mut tooltip = TIP.encode_utf16().chain([0]);
                assert!(
                    data.szTip
                        .iter()
                        .copied()
                        .zip(&mut tooltip)
                        .all(|(a, b)| a == b)
                );
                assert_eq!(tooltip.next(), None);
                register
            },
            |data| {
                calls.borrow_mut().push("version");
                // SAFETY: add_with sets the version union member before negotiating.
                assert_eq!(unsafe { data.Anonymous.uVersion }, NOTIFYICON_VERSION_4);
                version
            },
            |data| {
                calls.borrow_mut().push("delete");
                assert_eq!(data.uID, ICON_ID);
            },
        );
        assert_eq!(result, register && version);
        assert_eq!(calls.into_inner(), expected);
    }
}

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

#[test]
fn native_tray_menu_offers_only_show_and_exit_and_releases_its_handle() {
    use std::cell::Cell;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuItemID, IsMenu};

    for (choice, expected) in [
        (ID_SHOW, Some(TrayCommand::Show)),
        (ID_EXIT, Some(TrayCommand::Exit)),
        (0, None),
        (99, None),
    ] {
        let observed = Cell::new(None);
        let result = show_menu_with(null_mut(), -200, 50, &|menu, _, x, y| {
            // SAFETY: the menu exists until the callback returns.
            let (count, show, exit) = unsafe {
                (
                    GetMenuItemCount(menu),
                    GetMenuItemID(menu, 0),
                    GetMenuItemID(menu, 1),
                )
            };
            observed.set(Some((menu, count, show, exit, x, y)));
            choice as i32
        });
        let (menu, count, show, exit, x, y) = observed.get().expect("native menu was created");
        assert_eq!((count, show as usize, exit as usize), (2, ID_SHOW, ID_EXIT));
        assert_eq!((x, y), (-200, 50));
        assert_eq!(result, expected);
        // SAFETY: IsMenu accepts an expired handle to check whether it is live.
        assert_eq!(unsafe { IsMenu(menu) }, 0);
    }
}
