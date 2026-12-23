use super::*;
use crate::settings::Settings;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, MSG, PM_REMOVE, PeekMessageW};

struct HiddenWindow(HWND);

impl HiddenWindow {
    fn owner() -> Self {
        let name = wide("STATIC");
        // SAFETY: the predefined class name is terminated and no state is passed.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                name.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                350,
                550,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        assert!(!hwnd.is_null(), "could not create hidden menu fixture");
        Self(hwnd)
    }

    fn take_message(&self, message: u32) -> Option<MSG> {
        let mut received = MSG::default();
        // SAFETY: filter only messages sent to this fixture's live window.
        let found = unsafe { PeekMessageW(&mut received, self.0, message, message, PM_REMOVE) };
        (found != 0).then_some(received)
    }

    fn menu(&self) -> &Menu {
        menu_from_window(self.0).expect("live menu fixture")
    }

    fn send(&self, message: u32, position: LPARAM) {
        // SAFETY: send only scalar mouse or paint messages to the fixture.
        unsafe { SendMessageW(self.0, message, 0, position) };
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        // SAFETY: any remaining live window belongs to this test thread.
        unsafe {
            if IsWindow(self.0) != 0 {
                DestroyWindow(self.0);
            }
        }
    }
}

fn popup(owner: &HiddenWindow, entries: Vec<Entry>, keyboard: bool) -> HiddenWindow {
    let hwnd = open_hidden(
        owner.0,
        (10, 36),
        entries,
        350,
        Colors {
            background: 0xffffff,
            border: 0x808080,
            text: 0,
            muted: 0x404040,
            hover: 0xc0c0c0,
            link: 0x008000,
        },
        96,
        keyboard,
    );
    assert!(!hwnd.is_null(), "could not create hidden menu");
    HiddenWindow(hwnd)
}

pub(crate) fn open_hidden(
    owner: HWND,
    anchor: (i32, i32),
    entries: Vec<Entry>,
    width: i32,
    colors: Colors,
    dpi: u32,
    keyboard: bool,
) -> HWND {
    static REGISTERED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    assert!(*REGISTERED.get_or_init(register));
    let (x, y, menu) = prepare(owner, anchor, entries, width, colors, dpi, keyboard);
    create(x, y, menu)
}

pub(crate) fn entries(popup: HWND) -> Vec<Entry> {
    menu_from_window(popup).unwrap().entries.clone()
}

// Positive tests: every Settings command, including Reset, stays open for
// both input methods; the hidden owner never applies or persists the choices.
#[test]
fn settings_choices_keep_popup_open_for_mouse_and_keyboard() {
    let owner = HiddenWindow::owner();
    let entries = menu::settings_entries(&Settings::default());
    for (row, entry) in entries.iter().enumerate() {
        let Some(id) = entry.id() else { continue };
        for keyboard in [false, true] {
            let settings = popup(&owner, entries.clone(), keyboard);
            if keyboard {
                send_key(settings.0, VK_HOME);
                for _ in entries[..row].iter().filter(|entry| entry.is_selectable()) {
                    send_key(settings.0, VK_DOWN);
                }
                send_key(settings.0, VK_SPACE);
            } else {
                let position = ((settings.menu().tops[row] as LPARAM + 1) << 16) | 40;
                settings.send(WM_LBUTTONDOWN, position);
                settings.send(WM_LBUTTONUP, position);
            }
            assert_eq!(owner.take_message(WM_COMMAND).unwrap().wParam, id as WPARAM);
            assert!(owner.take_message(WM_MENU_CLOSED).is_none());
            assert!(menu_from_window(settings.0).is_some());
            send_key(settings.0, VK_ESCAPE);
            assert!(owner.take_message(WM_MENU_CLOSED).is_some());
        }
    }
}

// Changing a live popup's palette discards its cached GDI objects.
#[test]
fn updating_popup_recreates_objects_for_new_colors() {
    let owner = HiddenWindow::owner();
    let settings = popup(&owner, menu::settings_entries(&Settings::default()), true);
    settings.send(WM_PAINT, 0);
    assert!(settings.menu().objects.is_some());
    let mut colors = settings.menu().colors;
    colors.background ^= 0xffffff;
    assert!(update(
        settings.0,
        (10, 36),
        menu::settings_entries(&Settings::default()),
        350,
        colors,
    ));
    assert!(settings.menu().objects.is_none());
    assert!(settings.menu().colors == colors);
    settings.send(WM_PAINT, 0);
    assert!(settings.menu().objects.is_some());
}

// Positive and negative: manual checks keep the popup open for both input
// methods; other commands and Escape retain their usual dismissal behavior.
#[test]
fn release_check_keeps_popup_open_for_mouse_and_keyboard() {
    let owner = HiddenWindow::owner();
    for keyboard in [false, true] {
        let about = popup(
            &owner,
            menu::about_entries(crate::settings::ReleaseCheckMode::Release),
            keyboard,
        );
        let row = about
            .menu()
            .entries
            .iter()
            .position(|entry| entry.id() == Some(menu::ID_CHECK_RELEASE))
            .unwrap();
        if keyboard {
            send_key(about.0, VK_RETURN);
        } else {
            let position = ((about.menu().tops[row] as LPARAM + 1) << 16) | 40;
            about.send(WM_MOUSEMOVE, position);
            about.send(WM_LBUTTONDOWN, position);
            about.send(WM_LBUTTONUP, position);
        }
        assert_eq!(
            owner.take_message(WM_COMMAND).unwrap().wParam,
            menu::ID_CHECK_RELEASE as WPARAM
        );
        assert!(owner.take_message(WM_MENU_CLOSED).is_none());
        assert!(update(
            about.0,
            (10, 36),
            menu::about_entries_with_status(
                &crate::release_check::ReleaseStatus::Newer {
                    tag: "v2.0.0".to_string(),
                    published_at: None,
                },
                None,
                crate::settings::ReleaseCheckMode::Release,
            ),
            350,
            about.menu().colors,
        ));
        assert_eq!(
            about.menu().hot.and_then(|i| about.menu().entries[i].id()),
            Some(menu::ID_CHECK_RELEASE)
        );
        assert!(
            about
                .menu()
                .entries
                .iter()
                .any(|entry| entry.id() == Some(menu::ID_OPEN_RELEASE))
        );
        send_key(about.0, VK_ESCAPE);
        assert!(owner.take_message(WM_MENU_CLOSED).is_some());
    }
    let colors = Colors {
        background: 0,
        border: 0,
        text: 0,
        muted: 0,
        hover: 0,
        link: 0,
    };
    assert!(!update(null_mut(), (10, 36), Vec::new(), 350, colors));
}

// Positive and negative: the real popup procedure paints both menus and posts
// choices to a hidden owner, which never dispatches them to settings or the browser.
#[test]
fn native_popup_routes_keyboard_and_mouse_choices_but_ignores_incomplete_clicks() {
    let owner = HiddenWindow::owner();
    let settings = popup(&owner, menu::settings_entries(&Settings::default()), false);
    send_key(settings.0, VK_RETURN);
    assert!(owner.take_message(WM_COMMAND).is_none());
    send_key(settings.0, VK_HOME);
    assert!(settings.menu().hot.is_some());
    send_key(settings.0, VK_DOWN);
    send_key(settings.0, VK_UP);
    send_key(settings.0, VK_END);
    assert_eq!(
        settings
            .menu()
            .hot
            .and_then(|i| settings.menu().entries[i].id()),
        Some(menu::ID_RESET)
    );
    settings.send(WM_PAINT, 0);
    settings.send(WM_PAINT, 0);
    assert!(settings.menu().objects.is_some());
    send_key(settings.0, VK_SPACE);
    assert!(owner.take_message(WM_MENU_CLOSED).is_none());
    assert_eq!(
        owner.take_message(WM_COMMAND).unwrap().wParam,
        menu::ID_RESET as WPARAM
    );
    send_key(settings.0, VK_ESCAPE);
    assert_eq!(
        owner.take_message(WM_MENU_CLOSED).unwrap().lParam,
        settings.0 as LPARAM
    );

    let about = popup(
        &owner,
        menu::about_entries(crate::settings::ReleaseCheckMode::Off),
        false,
    );
    let menu = about.menu();
    let row = menu
        .entries
        .iter()
        .position(|entry| entry.id() == Some(menu::ID_AUTHOR_WEBSITE))
        .unwrap();
    let position = ((menu.tops[row] as LPARAM + 1) << 16) | 40;
    about.send(WM_PAINT, 0);
    about.send(WM_LBUTTONUP, position);
    about.send(WM_RBUTTONDOWN, position);
    about.send(WM_LBUTTONUP, position);
    about.send(WM_LBUTTONDOWN, 40);
    about.send(WM_LBUTTONUP, 40);
    assert!(owner.take_message(WM_COMMAND).is_none());
    about.send(WM_MOUSEMOVE, position);
    assert_eq!(about.menu().hot, Some(row));
    about.send(WM_LBUTTONDOWN, position);
    about.send(WM_LBUTTONUP, position);
    assert_eq!(
        owner.take_message(WM_COMMAND).unwrap().wParam,
        menu::ID_AUTHOR_WEBSITE as WPARAM
    );
    assert_eq!(
        owner.take_message(WM_MENU_CLOSED).unwrap().lParam,
        about.0 as LPARAM
    );

    let dismissed = popup(&owner, menu::settings_entries(&Settings::default()), true);
    assert!(dismissed.menu().hot.is_some());
    send_key(dismissed.0, VK_ESCAPE);
    assert_eq!(
        owner.take_message(WM_MENU_CLOSED).unwrap().lParam,
        dismissed.0 as LPARAM
    );
    assert!(owner.take_message(WM_COMMAND).is_none());

    let outside = popup(
        &owner,
        menu::about_entries(crate::settings::ReleaseCheckMode::Off),
        false,
    );
    outside.send(WM_RBUTTONDOWN, -1);
    assert_eq!(
        owner.take_message(WM_MENU_CLOSED).unwrap().lParam,
        outside.0 as LPARAM
    );
    assert!(owner.take_message(WM_COMMAND).is_none());

    let lost_capture = popup(
        &owner,
        menu::about_entries(crate::settings::ReleaseCheckMode::Off),
        false,
    );
    lost_capture.send(WM_CAPTURECHANGED, lost_capture.0 as LPARAM);
    assert!(owner.take_message(WM_MENU_CLOSED).is_none());
    lost_capture.send(WM_CAPTURECHANGED, owner.0 as LPARAM);
    assert_eq!(
        owner.take_message(WM_MENU_CLOSED).unwrap().lParam,
        lost_capture.0 as LPARAM
    );

    // A captured click on the owner's bar must be forwarded rather than
    // consumed as a dismissal; an outside click elsewhere closes the popup.
    let switched = popup(
        &owner,
        menu::about_entries(crate::settings::ReleaseCheckMode::Off),
        false,
    );
    let bar = menu::bar_item(menu::BarMenu::Settings, |value| value);
    let mut point = POINT {
        x: bar.left + 1,
        y: bar.top + 1,
    };
    // SAFETY: both fixtures are live on this thread and point is writable.
    unsafe {
        assert_ne!(ClientToScreen(owner.0, &mut point), 0);
        assert_ne!(ScreenToClient(switched.0, &mut point), 0);
    }

    assert!(point.y < 0 || point.x < 0 || point.x >= switched.menu().width);
    let position = ((point.y as u16 as LPARAM) << 16) | point.x as u16 as LPARAM;
    switched.send(WM_LBUTTONDOWN, position);
    let forwarded = owner.take_message(WM_LBUTTONDOWN).unwrap();
    assert_eq!(client_point(forwarded.lParam), (bar.left + 1, bar.top + 1));
    assert!(owner.take_message(WM_MENU_CLOSED).is_none());
    switched.send(WM_LBUTTONDOWN, -1);
    assert_eq!(
        owner.take_message(WM_MENU_CLOSED).unwrap().lParam,
        switched.0 as LPARAM
    );
}

// Positive tests
#[test]
fn newer_release_link_routes_keyboard_and_mouse_activation_to_the_owner() {
    let owner = HiddenWindow::owner();
    let entries = menu::about_entries_with_status(
        &crate::release_check::ReleaseStatus::Newer {
            tag: "v2.0.0".to_string(),
            published_at: None,
        },
        None,
        crate::settings::ReleaseCheckMode::Release,
    );
    let keyboard = popup(&owner, entries.clone(), true);
    keyboard.send(WM_PAINT, 0);
    send_key(keyboard.0, VK_HOME);
    send_key(keyboard.0, VK_DOWN);
    send_key(keyboard.0, VK_RETURN);
    assert_eq!(
        owner.take_message(WM_COMMAND).unwrap().wParam,
        menu::ID_OPEN_RELEASE as WPARAM
    );
    owner.take_message(WM_MENU_CLOSED).unwrap();

    let mouse = popup(&owner, entries, false);
    let row = mouse
        .menu()
        .entries
        .iter()
        .position(|entry| entry.id() == Some(menu::ID_OPEN_RELEASE))
        .unwrap();
    let position = ((mouse.menu().tops[row] as LPARAM + 1) << 16) | 40;
    mouse.send(WM_MOUSEMOVE, position);
    mouse.send(WM_LBUTTONDOWN, position);
    mouse.send(WM_LBUTTONUP, position);
    assert_eq!(
        owner.take_message(WM_COMMAND).unwrap().wParam,
        menu::ID_OPEN_RELEASE as WPARAM
    );
    owner.take_message(WM_MENU_CLOSED).unwrap();
}
