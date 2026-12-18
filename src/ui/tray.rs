//! The icon in the notification area (system tray) that stands in for the
//! window while "Minimize to: System tray" has it hidden: a click brings the
//! window back, and a right click offers "Show" and "Exit".
//!
//! This is a purely local, visual feature. It asks Explorer to draw one icon
//! and to send this window a message when the icon is used; nothing is
//! launched, loaded or sent anywhere, and the icon exists only while the
//! window is hidden. `tests/privacy.rs` confines the Shell API to the few
//! names imported here and to `elevation.rs`, and forbids balloon
//! notifications, which this program never shows.
#![allow(unsafe_code)]

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, DestroyMenu, HICON, MF_DEFAULT,
    MF_STRING, MSGFLT_ALLOW, PostMessageW, RegisterWindowMessageW, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP,
    WM_CONTEXTMENU, WM_LBUTTONUP, WM_NULL,
};

use hardware_info::win::wide;

/// The message Explorer sends to the window about the icon.
pub const WM_TRAY: u32 = WM_APP + 4;

/// `NIN_SELECT` with the keyboard flag: the icon was chosen with Enter or Space.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

const TIP: &str = "Hardware Info";
const ID_SHOW: usize = 1;
const ID_EXIT: usize = 2;
/// This program shows one icon, so one ID is enough.
const ICON_ID: u32 = 1;

/// What the user did to the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Clicked, or chosen with the keyboard: bring the window back.
    Restore,
    /// Right clicked or opened with the keyboard, at this screen position.
    Menu { x: i32, y: i32 },
    /// Anything else Explorer reports, such as the pointer moving over it.
    Ignore,
}

/// What the icon's menu asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Show,
    Exit,
}

/// Reads the message the icon sends. With `NOTIFYICON_VERSION_4` the low word
/// of `lparam` is the event and `wparam` holds the screen position.
pub fn decode(wparam: WPARAM, lparam: LPARAM) -> Event {
    if ((lparam >> 16) & 0xFFFF) as u32 != ICON_ID {
        return Event::Ignore;
    }
    match (lparam & 0xFFFF) as u32 {
        WM_LBUTTONUP | NIN_SELECT | NIN_KEYSELECT => Event::Restore,
        WM_CONTEXTMENU => Event::Menu {
            x: i32::from((wparam & 0xFFFF) as u16 as i16),
            y: i32::from(((wparam >> 16) & 0xFFFF) as u16 as i16),
        },
        _ => Event::Ignore,
    }
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    // SAFETY: NOTIFYICONDATAW is plain data for which all zero is valid.
    let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = ICON_ID;
    data
}

/// Shows `icon` in the notification area on behalf of `hwnd`. Returns whether
/// Explorer accepted it; when it did not, nothing is left behind and the
/// caller should keep the window where it is.
pub fn add(hwnd: HWND, icon: HICON) -> bool {
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon;
    for (slot, unit) in data.szTip.iter_mut().zip(TIP.encode_utf16()) {
        *slot = unit;
    }
    // SAFETY: `data` is a fully initialized NOTIFYICONDATAW naming a live window.
    if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } == 0 {
        return false;
    }
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: as above.
    if unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) } == 0 {
        // SAFETY: as above.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        return false;
    }
    true
}

/// Takes the icon out of the notification area.
pub fn remove(hwnd: HWND) {
    let data = icon_data(hwnd);
    // SAFETY: `data` is a fully initialized NOTIFYICONDATAW naming a live window.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
}

/// The number of the message Explorer broadcasts when its taskbar is created
/// again, for example after it restarts and every icon is gone. A window
/// that is elevated only receives it once it is allowed through, so it is.
pub fn taskbar_created_message(hwnd: HWND) -> u32 {
    let name = wide("TaskbarCreated");
    // SAFETY: `name` is NUL-terminated and outlives the call.
    let message = unsafe { RegisterWindowMessageW(name.as_ptr()) };
    if message != 0 {
        // SAFETY: allows just this one message for a live window; the
        // optional result structure is null.
        unsafe { ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, null_mut()) };
    }
    message
}

/// Shows the icon's menu at a screen position and returns the choice, or
/// `None` when it was dismissed. Runs a nested message loop, so the caller
/// must not hold a borrow of the window's state across it.
pub fn show_menu(hwnd: HWND, x: i32, y: i32) -> Option<TrayCommand> {
    // SAFETY: creates a menu that is destroyed before returning.
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return None;
    }
    let show = wide("Show Hardware Info");
    let exit = wide("Exit");
    // SAFETY: the menu is valid and the strings are NUL-terminated; Windows
    // copies them while appending.
    unsafe {
        AppendMenuW(menu, MF_STRING | MF_DEFAULT, ID_SHOW, show.as_ptr());
        AppendMenuW(menu, MF_STRING, ID_EXIT, exit.as_ptr());
        // Without this the menu would stay open when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
    }
    // SAFETY: the menu and window are live; the optional rectangle is null.
    let chosen = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN,
            x,
            y,
            0,
            hwnd,
            null(),
        )
    };
    // SAFETY: the usual follow-up that lets a tray menu close properly, then
    // the menu is destroyed exactly once.
    unsafe {
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
    match chosen as usize {
        ID_SHOW => Some(TrayCommand::Show),
        ID_EXIT => Some(TrayCommand::Exit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How Explorer packs a version 4 message: the event in the low word of
    /// `lparam`, the icon ID above it, and the position in `wparam`.
    fn message(event: u32, x: i32, y: i32) -> (WPARAM, LPARAM) {
        let position = (x as u16 as usize) | ((y as u16 as usize) << 16);
        (position, (event | (ICON_ID << 16)) as LPARAM)
    }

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

    #[test]
    fn other_events_are_ignored() {
        // WM_MOUSEMOVE, as sent while the pointer is over the icon.
        let (wparam, lparam) = message(0x200, 5, 5);
        assert_eq!(decode(wparam, lparam), Event::Ignore);
        assert_eq!(decode(0, 0), Event::Ignore);
    }
}
