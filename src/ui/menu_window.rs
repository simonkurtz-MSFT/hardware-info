//! The bar's drop-downs (Settings and About): small popup windows that the app
//! draws itself.
//!
//! Windows only draws its own menus in the dark through undocumented
//! `uxtheme.dll` entry points, which would mean loading a library at run time
//! and importing a DLL this program deliberately does not use (see
//! `docs/privacy.md`). Drawing the menu here keeps it in the window's colors in
//! both themes, lets it be taller than the system's, and adds no import.
//!
//! The popup never takes the keyboard focus: it captures the mouse, and the
//! window forwards key presses to it with [`send_key`]. Choices and closing
//! use posted messages; a heading switch is sent synchronously after the
//! popup's state borrow ends, so stale pointer moves cannot reopen an old menu.
#![allow(unsafe_code)]

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC,
    DT_END_ELLIPSIS, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, EndPaint, FW_NORMAL,
    FW_SEMIBOLD, FillRect, FrameRect, GetMonitorInfoW, HBRUSH, HDC, HFONT, HGDIOBJ, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT, SRCCOPY, ScreenToClient,
    SelectObject, SetBkMode, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_RETURN,
    VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
    GetClientRect, GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, PostMessageW,
    RegisterClassExW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_APP, WM_CAPTURECHANGED, WM_COMMAND, WM_DESTROY,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE,
    WM_NCDESTROY, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};

use hardware_info::win::wide;

use crate::gdi::{self, client_point, draw_text, fill_rounded};
use crate::menu::{self, Entry};
use crate::view::Area;

/// Posted to the owner when the popup is destroyed; `lparam` is the popup's
/// handle, so a late message about an old popup cannot clear a newer one.
pub const WM_MENU_CLOSED: u32 = WM_APP + 2;
/// Sent by [`send_key`]; `wparam` is the virtual-key code.
const WM_MENU_KEY: u32 = WM_APP + 3;
/// Synchronously requests a heading switch, identifying the current popup.
pub const WM_MENU_HOVER: u32 = WM_APP + 7;

const CLASS_NAME: &str = "HardwareInfoMenu";

/// The colors the popup is drawn in, taken from the window's palette.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    pub background: COLORREF,
    pub border: COLORREF,
    pub text: COLORREF,
    pub muted: COLORREF,
    pub hover: COLORREF,
    pub link: COLORREF,
}

/// GDI objects, created on the first paint and deleted with the popup.
struct Objects {
    body: HFONT,
    heading: HFONT,
    title: HFONT,
    background: HBRUSH,
    border: HBRUSH,
    hover: HBRUSH,
    text: HBRUSH,
}

impl Objects {
    fn new(dpi: u32, colors: &Colors) -> Self {
        Self {
            body: gdi::font(dpi, 14, FW_NORMAL),
            heading: gdi::font(dpi, 12, FW_SEMIBOLD),
            title: gdi::font(dpi, 18, FW_SEMIBOLD),
            background: gdi::brush(colors.background),
            border: gdi::brush(colors.border),
            hover: gdi::brush(colors.hover),
            text: gdi::brush(colors.text),
        }
    }
}

impl Drop for Objects {
    fn drop(&mut self) {
        for object in [
            self.body,
            self.heading,
            self.title,
            self.background,
            self.border,
            self.hover,
            self.text,
        ] {
            // SAFETY: each object was created by `Objects::new` and is deleted once.
            unsafe { DeleteObject(object) };
        }
    }
}

struct Menu {
    owner: HWND,
    entries: Vec<Entry>,
    /// Row edges from [`menu::row_tops`], in pixels.
    tops: Vec<i32>,
    colors: Colors,
    dpi: u32,
    width: i32,
    height: i32,
    /// The highlighted row: under the mouse, or chosen with the keyboard.
    hot: Option<usize>,
    pressed: bool,
    closing: bool,
    objects: Option<Objects>,
}

/// What a message handler asks for once it has finished with the popup's state.
/// These re-enter the window procedure, so they run only after the state
/// borrow has ended.
enum Next {
    Nothing,
    Close,
    Hover { owner: HWND, menu: menu::BarMenu },
    Choose { owner: HWND, id: u32 },
}

/// Registers the popup's window class. Call once before [`open`].
pub fn register() -> bool {
    let name = wide(CLASS_NAME);
    // SAFETY: WNDCLASSEXW is plain data; every used field is set below.
    let mut class: WNDCLASSEXW = unsafe { zeroed() };
    class.cbSize = size_of::<WNDCLASSEXW>() as u32;
    class.style = CS_DROPSHADOW;
    class.lpfnWndProc = Some(menu_proc);
    // SAFETY: a null module name returns the handle of this executable.
    class.hInstance = unsafe { GetModuleHandleW(null()) };
    // SAFETY: loads a shared system cursor; no ownership is transferred.
    class.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
    class.lpszClassName = name.as_ptr();
    // SAFETY: `class` is fully initialized and `name` outlives the call.
    unsafe { RegisterClassExW(&class) != 0 }
}

/// The work area (the screen minus the taskbar) of the monitor nearest `point`,
/// in screen pixels. The drop-down has to be kept on the monitor its window is
/// on: the system-wide work-area query answers only for the primary monitor,
/// which pulled the drop-down onto a different screen whenever the window was
/// on another one.
fn work_area_near(point: (i32, i32)) -> Option<Area> {
    // SAFETY: MONITORINFO is plain data; `cbSize` is set as the API requires.
    let mut info: MONITORINFO = unsafe { zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: the monitor handle comes from the call just before it, and
    // `info` is a valid out-pointer.
    let found = unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: point.0,
                y: point.1,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        GetMonitorInfoW(monitor, &mut info) != 0
    };
    found.then_some(Area {
        left: info.rcWork.left,
        top: info.rcWork.top,
        right: info.rcWork.right,
        bottom: info.rcWork.bottom,
    })
}

/// Shows the drop-down, `width` 96-DPI pixels wide, with its top-left corner at
/// `anchor` (screen pixels), moved as needed to stay on the screen, and starts
/// capturing the mouse. Returns its handle, or null if it could not be created.
/// With `select_first` the first choice starts highlighted, for opening from
/// the keyboard.
pub fn open(
    owner: HWND,
    anchor: (i32, i32),
    entries: Vec<Entry>,
    width: i32,
    colors: Colors,
    dpi: u32,
    select_first: bool,
) -> HWND {
    let (x, y, menu) = prepare(owner, anchor, entries, width, colors, dpi, select_first);
    let hwnd = create(x, y, menu);
    if hwnd.is_null() {
        return hwnd;
    }

    let rounded = DWMWCP_ROUND;
    // SAFETY: `rounded` is a 4-byte value as this attribute requires. It only
    // has an effect on Windows 11, which is the only version supported.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const rounded).cast(),
            size_of::<i32>() as u32,
        )
    };
    // SAFETY: `hwnd` is a live window owned by this thread. Capturing the mouse
    // lets the popup see a click anywhere and close itself.
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetCapture(hwnd);
    }
    hwnd
}

fn prepare(
    owner: HWND,
    anchor: (i32, i32),
    entries: Vec<Entry>,
    width: i32,
    colors: Colors,
    dpi: u32,
    select_first: bool,
) -> (i32, i32, Menu) {
    let s = |value: i32| gdi::scale(value, dpi);
    let work = work_area_near(anchor);
    // On a small screen the rows are squeezed so the whole drop-down fits,
    // rather than running off the bottom of the work area.
    let natural = menu::popup_height(&menu::row_tops(&entries, s), s);
    let percent = work.map_or(100, |area| {
        menu::fit_percent(natural, area.bottom - area.top)
    });
    let squeeze = |value: i32| s(value) * percent / 100;
    let tops = menu::row_tops(&entries, squeeze);
    let (width, height) = (s(width), menu::popup_height(&tops, squeeze));

    let (x, y) = match work {
        Some(area) => {
            let origin = menu::popup_origin(anchor, width, height, area);
            let mut start = POINT { x: 0, y: 0 };
            // SAFETY: start is writable and owner is a live window.
            if unsafe { ClientToScreen(owner, &mut start) } != 0 {
                let bar = Area {
                    left: start.x + menu::bar_item(menu::BarMenu::Settings, s).left,
                    right: start.x + menu::bar_item(menu::BarMenu::About, s).right,
                    top: start.y,
                    bottom: anchor.1,
                };
                menu::clear_bar(origin, width, height, bar, area)
            } else {
                origin
            }
        }
        None => anchor,
    };
    let hot = if select_first {
        menu::step(&entries, None, true)
    } else {
        None
    };
    (
        x,
        y,
        Menu {
            owner,
            entries,
            tops,
            colors,
            dpi,
            width,
            height,
            hot,
            pressed: false,
            closing: false,
            objects: None,
        },
    )
}

fn create(x: i32, y: i32, menu: Menu) -> HWND {
    let (width, height, owner) = (menu.width, menu.height, menu.owner);
    // WM_NCCREATE takes the state, or it drops here if creation fails first.
    let mut state = Some(menu);
    let class_name = wide(CLASS_NAME);
    // SAFETY: the class name is terminated and state outlives WM_NCCREATE.
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            null(),
            WS_POPUP,
            x,
            y,
            width,
            height,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            (&raw mut state).cast(),
        )
    }
}

/// Closes the drop-down. Harmless for a null or already closed handle.
pub fn close(popup: HWND) {
    if popup.is_null() {
        return;
    }
    let Some(menu) = menu_from_window(popup) else {
        return;
    };
    // Releasing the mouse capture below reports WM_CAPTURECHANGED, which would
    // otherwise close the popup a second time.
    if menu.closing {
        return;
    }
    menu.closing = true;
    // SAFETY: `popup` is a live popup window owned by this thread; the state
    // borrow above has ended, as destroying the window frees it.
    unsafe {
        if GetCapture() == popup {
            ReleaseCapture();
        }
        DestroyWindow(popup);
    }
}

/// Replaces a live popup's rows and refits it while retaining the selected command.
/// Returns false if the popup is gone or Windows cannot resize it.
pub fn update(
    popup: HWND,
    anchor: (i32, i32),
    entries: Vec<Entry>,
    width: i32,
    colors: Colors,
) -> bool {
    let Some(current) = menu_from_window(popup) else {
        return false;
    };
    let selected = current.hot.and_then(|row| current.entries[row].id());
    let (x, y, replacement) = prepare(
        current.owner,
        anchor,
        entries,
        width,
        colors,
        current.dpi,
        false,
    );
    current.hot =
        selected.and_then(|id| replacement.entries.iter().position(|e| e.id() == Some(id)));
    current.entries = replacement.entries;
    current.tops = replacement.tops;
    current.width = replacement.width;
    current.height = replacement.height;
    if current.colors != colors {
        current.colors = colors;
        current.objects = None;
    }
    let (width, height) = (current.width, current.height);
    // SAFETY: the popup is owned by this thread, and the state borrow ends
    // before SetWindowPos can dispatch messages to the popup.
    let resized = unsafe {
        SetWindowPos(
            popup,
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_NOZORDER,
        )
    } != 0;
    if !resized {
        return false;
    }
    invalidate(popup);
    true
}

/// Forwards a key press from the owner: Up, Down, Home, End move the highlight,
/// Enter or Space chooses it and Escape closes the drop-down.
pub fn send_key(popup: HWND, key: u16) {
    if popup.is_null() {
        return;
    }
    // SAFETY: `popup` is a window of this thread, so this calls its procedure
    // directly.
    unsafe { SendMessageW(popup, WM_MENU_KEY, WPARAM::from(key), 0) };
}

/// Whether `key` is one the open drop-down uses.
pub fn handles_key(key: u16) -> bool {
    matches!(
        key,
        VK_UP | VK_DOWN | VK_HOME | VK_END | VK_RETURN | VK_SPACE | VK_ESCAPE
    )
}

fn menu_from_window<'a>(hwnd: HWND) -> Option<&'a mut Menu> {
    // SAFETY: GWLP_USERDATA holds either null or the Box<Menu> pointer stored in
    // WM_NCCREATE, which stays valid until WM_NCDESTROY clears it. Messages are
    // dispatched on one thread, and callers drop their borrow before anything
    // that can re-enter the procedure.
    unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Menu).as_mut() }
}

fn invalidate(hwnd: HWND) {
    // SAFETY: a null rect invalidates the whole client area of a live window.
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

impl Menu {
    /// The selectable row at a client position, if any.
    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || x >= self.width {
            return None;
        }
        menu::row_at(&self.tops, y).filter(|&i| self.entries[i].is_selectable())
    }

    fn choose(&self, row: Option<usize>) -> Next {
        match row.and_then(|i| self.entries[i].id()) {
            Some(id) => Next::Choose {
                owner: self.owner,
                id,
            },
            None => Next::Nothing,
        }
    }

    /// Highlights the row after or before `from` (see [`menu::step`]).
    fn move_highlight(&mut self, hwnd: HWND, from: Option<usize>, forward: bool) -> Next {
        self.hot = menu::step(&self.entries, from, forward);
        invalidate(hwnd);
        Next::Nothing
    }
}

unsafe extern "system" fn menu_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // These need no state, and BeginPaint sends the erase message while the
    // paint handler still holds the state.
    match message {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_NCCREATE => {
            // SAFETY: for WM_NCCREATE, lparam points to a CREATESTRUCTW whose
            // parameter is the `Option<Menu>` that `create` passed.
            let create = unsafe { &*(lparam as *const CREATESTRUCTW) };
            // SAFETY: as above; `create` keeps the slot alive for the call.
            let slot = unsafe { &mut *create.lpCreateParams.cast::<Option<Menu>>() };
            if let Some(menu) = slot.take() {
                // SAFETY: stores the Box, reclaimed in WM_NCDESTROY.
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(menu)) as isize)
                };
            }
            // SAFETY: default handling continues window creation.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        WM_NCDESTROY => {
            // SAFETY: reclaims the Box stored in WM_NCCREATE exactly once and
            // clears it; no state borrow is live while a window is destroyed.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Menu;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr));
                }
            }
            // SAFETY: default handling.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        _ => {}
    }

    let Some(menu) = menu_from_window(hwnd) else {
        // SAFETY: default handling for messages before/after the state exists.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };

    let next = match message {
        WM_PAINT => {
            paint(hwnd, menu);
            Next::Nothing
        }
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lparam);
            let mut point = POINT { x, y };
            let mut origin = POINT { x: 0, y: 0 };
            // SAFETY: both windows are live and both points are writable.
            let mapped = unsafe {
                ClientToScreen(hwnd, &mut point) != 0
                    && ScreenToClient(menu.owner, &mut point) != 0
                    && ClientToScreen(hwnd, &mut origin) != 0
                    && ScreenToClient(menu.owner, &mut origin) != 0
            };
            if !mapped {
                Next::Close
            } else {
                let popup = Area {
                    left: origin.x,
                    top: origin.y,
                    right: origin.x + menu.width,
                    bottom: origin.y + menu.height,
                };
                match menu::pointer_target(point.x, point.y, popup, |v| gdi::scale(v, menu.dpi)) {
                    menu::PointerTarget::Heading(target) => {
                        if menu.hot.take().is_some() {
                            invalidate(hwnd);
                        }
                        Next::Hover {
                            owner: menu.owner,
                            menu: target,
                        }
                    }
                    menu::PointerTarget::Connected => {
                        let hot = menu.row_at(x, y);
                        if hot != menu.hot {
                            menu.hot = hot;
                            invalidate(hwnd);
                        }
                        Next::Nothing
                    }
                    menu::PointerTarget::Outside => Next::Close,
                }
            }
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let (x, y) = client_point(lparam);
            if x >= 0 && y >= 0 && x < menu.width && y < menu.height {
                menu.pressed = message == WM_LBUTTONDOWN;
                Next::Nothing
            } else if message == WM_LBUTTONDOWN {
                // The popup owns capture, even over the owner's menu bar.
                let mut point = POINT { x, y };
                // SAFETY: both windows are live and point is a writable POINT.
                let mapped = unsafe {
                    ClientToScreen(hwnd, &mut point) != 0
                        && ScreenToClient(menu.owner, &mut point) != 0
                };
                if mapped
                    && menu::bar_menu_at(point.x, point.y, |v| gdi::scale(v, menu.dpi)).is_some()
                {
                    // Leave this popup open until the owner toggles it. That also
                    // makes a second click on the same bar item close it.
                    let position = ((point.y as LPARAM) << 16) | point.x as LPARAM;
                    // SAFETY: only client coordinates are posted to the owner, never pointers.
                    unsafe { PostMessageW(menu.owner, WM_LBUTTONDOWN, wparam, position) };
                    Next::Nothing
                } else {
                    Next::Close
                }
            } else {
                Next::Close
            }
        }
        // Ignore the release of the click that opened or switched menus.
        WM_LBUTTONUP => {
            if std::mem::take(&mut menu.pressed) {
                let (x, y) = client_point(lparam);
                menu.choose(menu.row_at(x, y))
            } else {
                Next::Nothing
            }
        }
        WM_MENU_KEY => match wparam as u16 {
            VK_DOWN => menu.move_highlight(hwnd, menu.hot, true),
            VK_UP => menu.move_highlight(hwnd, menu.hot, false),
            VK_HOME => menu.move_highlight(hwnd, None, true),
            VK_END => menu.move_highlight(hwnd, None, false),
            VK_RETURN | VK_SPACE => menu.choose(menu.hot),
            VK_ESCAPE => Next::Close,
            _ => Next::Nothing,
        },
        WM_CAPTURECHANGED => {
            if lparam as HWND == hwnd {
                Next::Nothing
            } else {
                Next::Close
            }
        }
        WM_DESTROY => {
            // SAFETY: posting to a window that may already be gone is harmless.
            unsafe { PostMessageW(menu.owner, WM_MENU_CLOSED, 0, hwnd as LPARAM) };
            // SAFETY: default handling.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        _ => {
            // SAFETY: default handling for everything else.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
    };

    // The state borrow has ended; these may re-enter this procedure.
    match next {
        Next::Nothing => {}
        Next::Close => close(hwnd),
        Next::Hover { owner, menu } => {
            let index = menu::BarMenu::ALL
                .iter()
                .position(|&item| item == menu)
                .unwrap();
            // SAFETY: both windows are on this thread; only scalar values are sent.
            unsafe { SendMessageW(owner, WM_MENU_HOVER, index, hwnd as LPARAM) };
        }
        Next::Choose { owner, id } => {
            if id != menu::ID_CHECK_RELEASE
                && id != menu::ID_TRACK_EXTREMA
                && menu::settings_for_command(crate::settings::Settings::default(), id).is_none()
            {
                close(hwnd);
            }
            // SAFETY: posting to a window that may already be gone is harmless.
            unsafe { PostMessageW(owner, WM_COMMAND, id as WPARAM, 0) };
        }
    }
    0
}

fn paint(hwnd: HWND, menu: &mut Menu) {
    // SAFETY: PAINTSTRUCT is plain data filled by BeginPaint.
    let mut ps: PAINTSTRUCT = unsafe { zeroed() };
    // SAFETY: paired with EndPaint below on the same window.
    let screen = unsafe { BeginPaint(hwnd, &mut ps) };

    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `client` is a valid out-pointer.
    unsafe { GetClientRect(hwnd, &mut client) };
    let (width, height) = (client.right - client.left, client.bottom - client.top);

    if width > 0 && height > 0 {
        let objects = menu
            .objects
            .take()
            .unwrap_or_else(|| Objects::new(menu.dpi, &menu.colors));
        // SAFETY: the memory DC and bitmap are created, used and deleted here.
        unsafe {
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let previous = SelectObject(memory, bitmap as HGDIOBJ);

            draw(memory, &client, menu, &objects);

            BitBlt(screen, 0, 0, width, height, memory, 0, 0, SRCCOPY);
            SelectObject(memory, previous);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(memory);
        }
        menu.objects = Some(objects);
    }

    // SAFETY: matches the BeginPaint above.
    unsafe { EndPaint(hwnd, &ps) };
}

fn draw(dc: HDC, client: &RECT, menu: &Menu, objects: &Objects) {
    let s = |value: i32| gdi::scale(value, menu.dpi);
    let colors = &menu.colors;
    let line = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;

    // SAFETY: plain state change and fills on a DC owned by this paint pass.
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        FillRect(dc, client, objects.background);
    }

    for (i, entry) in menu.entries.iter().enumerate() {
        let (top, bottom) = (menu.tops[i], menu.tops[i + 1]);
        let middle = (top + bottom) / 2;
        let highlight_row = || {
            if menu.hot == Some(i) {
                let highlight = RECT {
                    left: s(4),
                    top: top + s(1),
                    right: client.right - s(4),
                    bottom: bottom - s(1),
                };
                fill_rounded(dc, &highlight, objects.hover, s(8));
            }
        };
        let label_rect = |left: i32| RECT {
            left,
            top,
            right: client.right - s(12),
            bottom,
        };
        match entry {
            Entry::Title(text) => {
                let mut rect = RECT {
                    top: top + s(4),
                    ..label_rect(s(16))
                };
                draw_text(dc, objects.title, colors.text, text, &mut rect, line);
            }
            Entry::Text(text) => {
                let mut rect = label_rect(s(16));
                draw_text(dc, objects.body, colors.text, text, &mut rect, line);
            }
            Entry::TextOwned(text) => {
                let mut rect = label_rect(s(16));
                draw_text(dc, objects.body, colors.text, text, &mut rect, line);
            }
            Entry::Heading(label) => {
                let mut rect = RECT {
                    top: top + s(6),
                    ..label_rect(s(16))
                };
                draw_text(dc, objects.heading, colors.muted, label, &mut rect, line);
            }
            Entry::Separator => {
                let rule = RECT {
                    left: s(12),
                    top: middle,
                    right: client.right - s(12),
                    bottom: middle + 1,
                };
                // SAFETY: `rule` and the brush are valid for the call.
                unsafe { FillRect(dc, &rule, objects.border) };
            }
            Entry::Choice { label, checked, .. } => {
                highlight_row();
                if *checked {
                    let diameter = s(7);
                    let left = s(22) - diameter / 2;
                    let top = middle - diameter / 2;
                    let dot = RECT {
                        left,
                        top,
                        right: left + diameter,
                        bottom: top + diameter,
                    };
                    fill_rounded(dc, &dot, objects.text, diameter);
                }
                draw_text(
                    dc,
                    objects.body,
                    colors.text,
                    label,
                    &mut label_rect(s(38)),
                    line,
                );
            }
            Entry::Command { label, .. } => {
                highlight_row();
                draw_text(
                    dc,
                    objects.body,
                    colors.text,
                    label,
                    &mut label_rect(s(16)),
                    line,
                );
            }
            Entry::Link { label, .. } => {
                highlight_row();
                draw_text(
                    dc,
                    objects.body,
                    colors.link,
                    label,
                    &mut label_rect(s(16)),
                    line,
                );
            }
        }
    }

    // SAFETY: `client` and the brush are valid for the call.
    unsafe { FrameRect(dc, client, objects.border) };
}

#[cfg(test)]
#[path = "tests/menu_window.rs"]
mod tests;

#[cfg(test)]
pub(super) use tests::{entries as test_entries, open_hidden};
