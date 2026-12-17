//! Native Win32 window: a custom-drawn, double-buffered view of the latest
//! snapshot. Sampling runs on a worker thread so a slow driver call can never
//! freeze the window, and it pauses while the window is minimized.
#![allow(unsafe_code)]

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, Thread};
use std::time::Duration;

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CALCRECT, DT_END_ELLIPSIS, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, FillRect,
    HBRUSH, HDC, HFONT, HGDIOBJ, HPEN, InvalidateRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    RoundRect, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_NEXT, VK_PRIOR, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
    DispatchMessageW, GWLP_USERDATA, GetClientRect, GetMessageW, GetWindowLongPtrW, IDC_ARROW,
    LoadCursorW, MINMAXINFO, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SIZE_MINIMIZED,
    SPI_GETWORKAREA, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage, WM_APP, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_MOUSEWHEEL, WM_NCCREATE,
    WM_NCDESTROY, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

use crate::model::{Group, Snapshot, SystemInfo};
use crate::report::{
    fan_explanation, format_celsius, format_rpm, group_explanation, group_status, system_rows,
};
use crate::sampler::Sampler;
use crate::system;
use crate::view::{Heat, bar_fraction, heat};
use crate::win::wide;

const WM_APP_SAMPLE: u32 = WM_APP + 1;
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const WHEEL_DELTA: i32 = 120;

/// Design size in device-independent pixels (96 DPI).
const START_WIDTH: i32 = 520;
const START_HEIGHT: i32 = 760;
const MIN_WIDTH: i32 = 380;
const MIN_HEIGHT: i32 = 320;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[derive(Clone, Copy)]
struct Palette {
    background: COLORREF,
    card: COLORREF,
    border: COLORREF,
    text: COLORREF,
    muted: COLORREF,
    track: COLORREF,
    cool: COLORREF,
    warm: COLORREF,
    hot: COLORREF,
}

const LIGHT: Palette = Palette {
    background: rgb(0xF3, 0xF3, 0xF3),
    card: rgb(0xFF, 0xFF, 0xFF),
    border: rgb(0xE0, 0xE0, 0xE0),
    text: rgb(0x1B, 0x1B, 0x1B),
    muted: rgb(0x5F, 0x5F, 0x5F),
    track: rgb(0xE6, 0xE6, 0xE6),
    cool: rgb(0x10, 0x7C, 0x41),
    warm: rgb(0xB3, 0x6B, 0x00),
    hot: rgb(0xC5, 0x1F, 0x24),
};

const DARK: Palette = Palette {
    background: rgb(0x20, 0x20, 0x20),
    card: rgb(0x2B, 0x2B, 0x2B),
    border: rgb(0x3D, 0x3D, 0x3D),
    text: rgb(0xFF, 0xFF, 0xFF),
    muted: rgb(0xA6, 0xA6, 0xA6),
    track: rgb(0x40, 0x40, 0x40),
    cool: rgb(0x6C, 0xCB, 0x5F),
    warm: rgb(0xFC, 0xB9, 0x40),
    hot: rgb(0xFF, 0x99, 0xA4),
};

/// GDI objects that depend on the theme or the DPI; rebuilt when either changes.
struct Resources {
    title: HFONT,
    heading: HFONT,
    group: HFONT,
    body: HFONT,
    small: HFONT,
    background: HBRUSH,
    card: HBRUSH,
    border_pen: HPEN,
    track: HBRUSH,
    cool: HBRUSH,
    warm: HBRUSH,
    hot: HBRUSH,
}

impl Resources {
    fn new(dpi: u32, palette: &Palette) -> Self {
        Self {
            title: font(dpi, 24, FW_SEMIBOLD),
            heading: font(dpi, 16, FW_SEMIBOLD),
            group: font(dpi, 14, FW_SEMIBOLD),
            body: font(dpi, 14, FW_NORMAL),
            small: font(dpi, 12, FW_NORMAL),
            background: brush(palette.background),
            card: brush(palette.card),
            border_pen: pen(palette.border),
            track: brush(palette.track),
            cool: brush(palette.cool),
            warm: brush(palette.warm),
            hot: brush(palette.hot),
        }
    }

    fn heat_brush(&self, level: Heat) -> HBRUSH {
        match level {
            Heat::Cool => self.cool,
            Heat::Warm => self.warm,
            Heat::Hot => self.hot,
        }
    }
}

impl Drop for Resources {
    fn drop(&mut self) {
        for object in [
            self.title,
            self.heading,
            self.group,
            self.body,
            self.small,
            self.background,
            self.card,
            self.border_pen,
            self.track,
            self.cool,
            self.warm,
            self.hot,
        ] {
            // SAFETY: each object was created by this struct and is deleted once.
            unsafe { DeleteObject(object) };
        }
    }
}

fn font(dpi: u32, pixels: i32, weight: u32) -> HFONT {
    let face = wide("Segoe UI");
    // SAFETY: `face` is NUL-terminated and outlives the call.
    unsafe {
        CreateFontW(
            -scale(pixels, dpi),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            u32::from(OUT_DEFAULT_PRECIS),
            u32::from(CLIP_DEFAULT_PRECIS),
            u32::from(CLEARTYPE_QUALITY),
            u32::from(DEFAULT_PITCH) | u32::from(FF_DONTCARE),
            face.as_ptr(),
        )
    }
}

fn brush(color: COLORREF) -> HBRUSH {
    // SAFETY: plain value argument.
    unsafe { CreateSolidBrush(color) }
}

fn pen(color: COLORREF) -> HPEN {
    // SAFETY: plain value arguments.
    unsafe { CreatePen(PS_SOLID, 1, color) }
}

/// Scales a 96-DPI length to the given DPI, rounding to nearest.
fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

/// State shared with the sampling thread.
struct Shared {
    latest: Mutex<Option<Snapshot>>,
    stop: AtomicBool,
    paused: AtomicBool,
}

struct App {
    info: SystemInfo,
    snapshot: Snapshot,
    shared: Arc<Shared>,
    worker: Option<Thread>,
    dark: bool,
    dpi: u32,
    resources: Option<Resources>,
    scroll: i32,
    content_height: i32,
}

impl App {
    fn palette(&self) -> &'static Palette {
        if self.dark { &DARK } else { &LIGHT }
    }

    fn rebuild_resources(&mut self) {
        self.resources = Some(Resources::new(self.dpi, self.palette()));
    }
}

/// Runs the window until it is closed. Returns the process exit code.
pub fn run() -> i32 {
    // SAFETY: called before any window exists, as the API requires.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let shared = Arc::new(Shared {
        latest: Mutex::new(None),
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
    });
    let app = Box::new(App {
        info: system::detect(),
        snapshot: Snapshot::default(),
        shared: Arc::clone(&shared),
        worker: None,
        dark: system_uses_dark_theme(),
        dpi: 96,
        resources: None,
        scroll: 0,
        content_height: 0,
    });
    let app_ptr = Box::into_raw(app);

    let class_name = wide("HardwareInfoWindow");
    let title = wide("Hardware Info");
    // SAFETY: a null module name returns the handle of this executable.
    let instance = unsafe { GetModuleHandleW(null()) };

    // SAFETY: WNDCLASSEXW is plain data; every used field is set below.
    let mut class: WNDCLASSEXW = unsafe { zeroed() };
    class.cbSize = size_of::<WNDCLASSEXW>() as u32;
    class.style = CS_HREDRAW | CS_VREDRAW;
    class.lpfnWndProc = Some(window_proc);
    class.hInstance = instance;
    // SAFETY: loads a shared system cursor; no ownership is transferred.
    class.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
    class.lpszClassName = class_name.as_ptr();
    // SAFETY: `class` is fully initialized and `class_name` outlives the call.
    if unsafe { RegisterClassExW(&class) } == 0 {
        return 1;
    }

    // SAFETY: the class is registered; `app_ptr` stays valid until WM_NCDESTROY.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            START_WIDTH,
            START_HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            app_ptr.cast(),
        )
    };
    if hwnd.is_null() {
        return 1;
    }

    apply_initial_size(hwnd);
    apply_title_bar_theme(hwnd, system_uses_dark_theme());

    let hwnd_value = hwnd as usize;
    let worker_shared = Arc::clone(&shared);
    let spawned = thread::Builder::new()
        .name("sampler".into())
        .stack_size(256 * 1024)
        .spawn(move || sampling_loop(hwnd_value, &worker_shared));
    if let Ok(handle) = spawned {
        // SAFETY: the window procedure only runs on this thread, from the
        // message loop below, so nothing else touches the App right now.
        unsafe { (*app_ptr).worker = Some(handle.thread().clone()) };
    }

    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { ShowWindow(hwnd, SW_SHOW) };

    // SAFETY: MSG is plain data; GetMessageW fills it.
    let mut message: MSG = unsafe { zeroed() };
    // SAFETY: standard message loop on the thread that created the window.
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        // SAFETY: `message` was just filled by GetMessageW.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    message.wParam as i32
}

fn sampling_loop(hwnd: usize, shared: &Shared) {
    // Created here because the sensor handles must stay on one thread.
    let mut sampler = Sampler::new();
    while !shared.stop.load(Ordering::Relaxed) {
        if shared.paused.load(Ordering::Relaxed) {
            thread::park();
            continue;
        }
        let snapshot = sampler.sample();
        *shared.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(snapshot);
        // SAFETY: posting to a window that may already be gone is harmless.
        unsafe { PostMessageW(hwnd as HWND, WM_APP_SAMPLE, 0, 0) };
        thread::park_timeout(REFRESH_INTERVAL);
    }
}

fn system_uses_dark_theme() -> bool {
    let subkey = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value = wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated; `data`/`size` describe one DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    status == 0 && data == 0
}

fn apply_title_bar_theme(hwnd: HWND, dark: bool) {
    let flag: i32 = i32::from(dark);
    // SAFETY: `flag` is a 4-byte BOOL as this attribute requires.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw const flag).cast(),
            size_of::<i32>() as u32,
        )
    };
}

/// Sizes the window for the monitor's DPI, never taller than the work area.
fn apply_initial_size(hwnd: HWND) {
    // SAFETY: plain query on a live window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let mut work = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `work` is a valid RECT out-pointer.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) };

    let work_height = work.bottom - work.top;
    let mut height = scale(START_HEIGHT, dpi);
    if work_height > 0 {
        height = height.min(work_height * 9 / 10);
    }
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: scale(START_WIDTH, dpi),
        bottom: height,
    };
    // SAFETY: `frame` is a valid in/out RECT.
    unsafe { AdjustWindowRectExForDpi(&mut frame, WS_OVERLAPPEDWINDOW, 0, 0, dpi) };
    // SAFETY: repositions a live window owned by this thread.
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            frame.right - frame.left,
            frame.bottom - frame.top,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

fn app_from_window<'a>(hwnd: HWND) -> Option<&'a mut App> {
    // SAFETY: GWLP_USERDATA holds either null or the Box<App> pointer stored in
    // WM_NCCREATE, which stays valid until WM_NCDESTROY clears it. Messages are
    // dispatched on one thread and never re-enter with a second live borrow.
    unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App).as_mut() }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        // SAFETY: for WM_NCCREATE, lparam points to a CREATESTRUCTW.
        let create = unsafe { &*(lparam as *const CREATESTRUCTW) };
        // SAFETY: stores the App pointer passed to CreateWindowExW.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize) };
        if let Some(app) = app_from_window(hwnd) {
            // SAFETY: plain query on the window being created.
            app.dpi = unsafe { GetDpiForWindow(hwnd) };
            app.rebuild_resources();
        }
        // SAFETY: default handling continues window creation.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }

    if message == WM_NCDESTROY {
        // SAFETY: reclaims the Box stored in WM_NCCREATE exactly once and clears it.
        unsafe {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
            }
        }
        // SAFETY: default handling.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }

    let Some(app) = app_from_window(hwnd) else {
        // SAFETY: default handling for messages before/after the App exists.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };

    match message {
        WM_PAINT => {
            paint(hwnd, app);
            0
        }
        WM_ERASEBKGND => 1,
        WM_APP_SAMPLE => {
            let latest = app
                .shared
                .latest
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(snapshot) = latest {
                // Skip repainting when nothing visible changed.
                if snapshot != app.snapshot {
                    app.snapshot = snapshot;
                    invalidate(hwnd);
                }
            }
            0
        }
        WM_SIZE => {
            let minimized = wparam == SIZE_MINIMIZED as usize;
            app.shared.paused.store(minimized, Ordering::Relaxed);
            if !minimized {
                if let Some(worker) = &app.worker {
                    worker.unpark();
                }
                clamp_scroll(hwnd, app);
                invalidate(hwnd);
            }
            0
        }
        WM_GETMINMAXINFO => {
            // SAFETY: for this message, lparam points to a MINMAXINFO.
            let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            info.ptMinTrackSize.x = scale(MIN_WIDTH, app.dpi);
            info.ptMinTrackSize.y = scale(MIN_HEIGHT, app.dpi);
            0
        }
        WM_DPICHANGED => {
            app.dpi = (wparam & 0xFFFF) as u32;
            app.rebuild_resources();
            // SAFETY: for this message, lparam points to the suggested RECT.
            let suggested = unsafe { &*(lparam as *const RECT) };
            // SAFETY: repositions the window to the suggested size.
            unsafe {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            invalidate(hwnd);
            0
        }
        WM_SETTINGCHANGE => {
            let dark = system_uses_dark_theme();
            if dark != app.dark {
                app.dark = dark;
                app.rebuild_resources();
                apply_title_bar_theme(hwnd, dark);
                invalidate(hwnd);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = i32::from(((wparam >> 16) & 0xFFFF) as u16 as i16);
            scroll_by(hwnd, app, -delta * scale(48, app.dpi) / WHEEL_DELTA);
            0
        }
        WM_KEYDOWN => {
            let page = client_height(hwnd) * 9 / 10;
            let line = scale(48, app.dpi);
            match wparam as u16 {
                VK_UP => scroll_by(hwnd, app, -line),
                VK_DOWN => scroll_by(hwnd, app, line),
                VK_PRIOR => scroll_by(hwnd, app, -page),
                VK_NEXT => scroll_by(hwnd, app, page),
                VK_HOME => scroll_by(hwnd, app, -app.content_height),
                VK_END => scroll_by(hwnd, app, app.content_height),
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            app.shared.stop.store(true, Ordering::Relaxed);
            if let Some(worker) = &app.worker {
                worker.unpark();
            }
            // SAFETY: ends the message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn invalidate(hwnd: HWND) {
    // SAFETY: a null rect invalidates the whole client area of a live window.
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

fn client_height(hwnd: HWND) -> i32 {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `rect` is a valid out-pointer.
    unsafe { GetClientRect(hwnd, &mut rect) };
    rect.bottom - rect.top
}

fn clamp_scroll(hwnd: HWND, app: &mut App) {
    let max = (app.content_height - client_height(hwnd)).max(0);
    app.scroll = app.scroll.clamp(0, max);
}

fn scroll_by(hwnd: HWND, app: &mut App, delta: i32) {
    let before = app.scroll;
    app.scroll += delta;
    clamp_scroll(hwnd, app);
    if app.scroll != before {
        invalidate(hwnd);
    }
}

fn paint(hwnd: HWND, app: &mut App) {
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
        // SAFETY: the memory DC and bitmap are created, used and deleted here.
        unsafe {
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let previous = SelectObject(memory, bitmap as HGDIOBJ);

            app.content_height = draw(memory, client, app);

            BitBlt(screen, 0, 0, width, height, memory, 0, 0, SRCCOPY);
            SelectObject(memory, previous);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(memory);
        }
        clamp_scroll(hwnd, app);
    }

    // SAFETY: matches the BeginPaint above.
    unsafe { EndPaint(hwnd, &ps) };
}

struct Painter {
    dc: HDC,
}

impl Painter {
    fn fill(&self, rect: &RECT, brush: HBRUSH) {
        // SAFETY: `rect` and `brush` are valid for the call.
        unsafe { FillRect(self.dc, rect, brush) };
    }

    fn text(&self, font: HFONT, color: COLORREF, text: &str, rect: &mut RECT, flags: u32) {
        // DrawTextW reads through the pointer even for a zero length, and an
        // empty Vec's pointer is dangling.
        if text.is_empty() {
            return;
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the font is valid; the buffer is valid for `len` elements.
        unsafe {
            SelectObject(self.dc, font as HGDIOBJ);
            SetTextColor(self.dc, color);
            DrawTextW(
                self.dc,
                utf16.as_ptr(),
                utf16.len() as i32,
                rect,
                flags | DT_NOPREFIX,
            );
        }
    }

    /// Height that `text` needs when wrapped to `width`.
    fn wrapped_height(&self, font: HFONT, text: &str, width: i32) -> i32 {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: 0,
        };
        self.text(font, 0, text, &mut rect, DT_WORDBREAK | DT_CALCRECT);
        rect.bottom - rect.top
    }

    fn card(&self, rect: &RECT, resources: &Resources, radius: i32) {
        // SAFETY: the pen and brush are owned by `resources`; the previous
        // selections are restored before returning.
        unsafe {
            let old_pen = SelectObject(self.dc, resources.border_pen as HGDIOBJ);
            let old_brush = SelectObject(self.dc, resources.card as HGDIOBJ);
            RoundRect(
                self.dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                radius,
                radius,
            );
            SelectObject(self.dc, old_pen);
            SelectObject(self.dc, old_brush);
        }
    }
}

const SINGLE_LINE: u32 = DT_SINGLELINE | DT_VCENTER;

/// Draws the whole view into `dc` and returns the full content height
/// (independent of the current scroll offset).
fn draw(dc: HDC, client: RECT, app: &App) -> i32 {
    let Some(resources) = app.resources.as_ref() else {
        return 0;
    };
    let palette = app.palette();
    let s = |value: i32| scale(value, app.dpi);
    let painter = Painter { dc };

    // SAFETY: plain state change on a DC owned by this paint pass.
    unsafe { SetBkMode(dc, TRANSPARENT as i32) };
    painter.fill(&client, resources.background);

    let margin = s(20);
    let left = margin;
    let right = (client.right - margin).max(left + s(100));
    let inner_pad = s(16);
    let inner_left = left + inner_pad;
    let inner_right = (right - inner_pad).max(inner_left + s(60));
    let row_height = s(32);
    let mut y = margin - app.scroll;

    // Header.
    let mut rect = RECT {
        left,
        top: y,
        right,
        bottom: y + s(34),
    };
    painter.text(
        resources.title,
        palette.text,
        "Hardware Info",
        &mut rect,
        SINGLE_LINE,
    );
    y += s(40);

    // System card.
    let rows = system_rows(&app.info);
    let system_row_height = s(26);
    let card_height = inner_pad + rows.len() as i32 * system_row_height + inner_pad - s(6);
    painter.card(
        &RECT {
            left,
            top: y,
            right,
            bottom: y + card_height,
        },
        resources,
        s(10),
    );
    let label_width = s(110);
    let mut row_top = y + inner_pad - s(2);
    for row in &rows {
        let line = RECT {
            left: inner_left,
            top: row_top,
            right: inner_right,
            bottom: row_top + system_row_height,
        };
        let mut rect = RECT {
            right: inner_left + label_width,
            ..line
        };
        painter.text(
            resources.body,
            palette.muted,
            row.label,
            &mut rect,
            SINGLE_LINE | DT_END_ELLIPSIS,
        );
        let mut rect = RECT {
            left: inner_left + label_width,
            ..line
        };
        painter.text(
            resources.body,
            if row.missing {
                palette.muted
            } else {
                palette.text
            },
            &row.value,
            &mut rect,
            SINGLE_LINE | DT_END_ELLIPSIS,
        );
        row_top += system_row_height;
    }
    y += card_height + s(16);

    // Temperatures card.
    let temps = &app.snapshot.temperatures;
    enum Line<'a> {
        Group(Group),
        Sensor(&'a crate::model::Temperature),
    }
    let mut lines = Vec::new();
    if !temps.is_empty() {
        for group in Group::ALL {
            lines.push(Line::Group(group));
            lines.extend(app.snapshot.in_group(group).map(Line::Sensor));
        }
    }
    let group_height = s(32);
    let group_note = group_explanation(&app.snapshot);
    let group_note_height = group_note.map_or(0, |note| {
        painter.wrapped_height(resources.body, note, inner_right - inner_left) + s(8)
    });
    let body_height = if temps.is_empty() {
        s(28)
    } else {
        lines
            .iter()
            .map(|line| match line {
                Line::Group(_) => group_height,
                Line::Sensor(_) => row_height,
            })
            .sum::<i32>()
    };
    let card_height = inner_pad + s(28) + body_height + group_note_height + inner_pad - s(4);
    painter.card(
        &RECT {
            left,
            top: y,
            right,
            bottom: y + card_height,
        },
        resources,
        s(10),
    );

    let header = RECT {
        left: inner_left,
        top: y + inner_pad,
        right: inner_right,
        bottom: y + inner_pad + s(28),
    };
    let mut rect = header;
    painter.text(
        resources.heading,
        palette.text,
        "Temperatures",
        &mut rect,
        SINGLE_LINE,
    );
    if let Some(hottest) = app.snapshot.hottest() {
        let summary = format!("Hottest {}", format_celsius(hottest.celsius));
        let mut rect = header;
        painter.text(
            resources.body,
            palette.muted,
            &summary,
            &mut rect,
            SINGLE_LINE | DT_RIGHT,
        );
    }

    let mut row_top = y + inner_pad + s(28);
    if temps.is_empty() {
        let mut rect = RECT {
            top: row_top,
            bottom: row_top + s(28),
            ..header
        };
        painter.text(
            resources.body,
            palette.muted,
            "No temperature sensors were found.",
            &mut rect,
            SINGLE_LINE,
        );
    }
    let label_width = s(70);
    let value_width = s(80);
    let bar_left = inner_left + label_width + s(8);
    let bar_right = (inner_right - value_width - s(12)).max(bar_left + s(20));
    let bar_height = s(8);
    for line in &lines {
        let temperature = match line {
            Line::Group(group) => {
                let header_row = RECT {
                    left: inner_left,
                    top: row_top + s(6),
                    right: inner_right,
                    bottom: row_top + group_height,
                };
                let mut rect = header_row;
                painter.text(
                    resources.group,
                    palette.text,
                    group.name(),
                    &mut rect,
                    SINGLE_LINE,
                );
                let mut rect = header_row;
                painter.text(
                    resources.body,
                    palette.muted,
                    &group_status(&app.snapshot, *group),
                    &mut rect,
                    SINGLE_LINE | DT_RIGHT,
                );
                row_top += group_height;
                continue;
            }
            Line::Sensor(temperature) => temperature,
        };
        let row = RECT {
            left: inner_left,
            top: row_top,
            right: inner_right,
            bottom: row_top + row_height,
        };

        let mut rect = RECT {
            right: inner_left + label_width,
            ..row
        };
        painter.text(
            resources.body,
            palette.text,
            &temperature.label,
            &mut rect,
            SINGLE_LINE | DT_END_ELLIPSIS,
        );

        let bar_top = row_top + (row_height - bar_height) / 2;
        let track = RECT {
            left: bar_left,
            top: bar_top,
            right: bar_right,
            bottom: bar_top + bar_height,
        };
        painter.fill(&track, resources.track);
        if let Some(celsius) = temperature.celsius {
            let filled = ((bar_right - bar_left) as f64 * bar_fraction(celsius)).round() as i32;
            painter.fill(
                &RECT {
                    right: bar_left + filled,
                    ..track
                },
                resources.heat_brush(heat(celsius)),
            );
        }

        let value_color = match temperature.celsius.map(heat) {
            Some(Heat::Cool) => palette.text,
            Some(Heat::Warm) => palette.warm,
            Some(Heat::Hot) => palette.hot,
            None => palette.muted,
        };
        let mut rect = row;
        painter.text(
            resources.body,
            value_color,
            &format_celsius(temperature.celsius),
            &mut rect,
            SINGLE_LINE | DT_RIGHT,
        );
        row_top += row_height;
    }
    if let Some(note) = group_note {
        let mut rect = RECT {
            left: inner_left,
            top: row_top + s(4),
            right: inner_right,
            bottom: row_top + group_note_height,
        };
        painter.text(resources.body, palette.muted, note, &mut rect, DT_WORDBREAK);
    }
    y += card_height + s(16);

    // Fans card.
    let fans = &app.snapshot.fans;
    let explanation = fan_explanation(&app.snapshot);
    let note_height = explanation.map_or(0, |note| {
        painter.wrapped_height(resources.body, note, inner_right - inner_left) + s(8)
    });
    let card_height =
        inner_pad + s(28) + fans.len() as i32 * row_height + note_height + inner_pad - s(4);
    painter.card(
        &RECT {
            left,
            top: y,
            right,
            bottom: y + card_height,
        },
        resources,
        s(10),
    );

    let mut rect = RECT {
        left: inner_left,
        top: y + inner_pad,
        right: inner_right,
        bottom: y + inner_pad + s(28),
    };
    painter.text(
        resources.heading,
        palette.text,
        "Fans",
        &mut rect,
        SINGLE_LINE,
    );
    let mut row_top = y + inner_pad + s(28);
    for fan in fans {
        let row = RECT {
            left: inner_left,
            top: row_top,
            right: inner_right,
            bottom: row_top + row_height,
        };
        let mut rect = row;
        painter.text(
            resources.body,
            palette.text,
            &fan.label,
            &mut rect,
            SINGLE_LINE | DT_END_ELLIPSIS,
        );
        let color = if fan.rpm.is_some() {
            palette.text
        } else {
            palette.muted
        };
        let mut rect = row;
        painter.text(
            resources.body,
            color,
            &format_rpm(fan.rpm),
            &mut rect,
            SINGLE_LINE | DT_RIGHT,
        );
        row_top += row_height;
    }
    if let Some(note) = explanation {
        let mut rect = RECT {
            left: inner_left,
            top: row_top + s(4),
            right: inner_right,
            bottom: row_top + note_height,
        };
        painter.text(resources.body, palette.muted, note, &mut rect, DT_WORDBREAK);
    }
    y += card_height + s(16);

    // Warnings and footer.
    for warning in &app.snapshot.warnings {
        let message = format!("Warning: {warning}");
        let height = painter.wrapped_height(resources.small, &message, right - left);
        let mut rect = RECT {
            left,
            top: y,
            right,
            bottom: y + height,
        };
        painter.text(
            resources.small,
            palette.hot,
            &message,
            &mut rect,
            DT_WORDBREAK,
        );
        y += height + s(8);
    }
    let footer =
        "Reads this PC's sensors locally. Nothing is sent anywhere. Refreshes every second.";
    let footer_height = painter.wrapped_height(resources.small, footer, right - left);
    let mut rect = RECT {
        left,
        top: y,
        right,
        bottom: y + footer_height,
    };
    painter.text(
        resources.small,
        palette.muted,
        footer,
        &mut rect,
        DT_WORDBREAK,
    );
    y += footer_height + margin;

    // Add the scroll offset back so the result is the absolute content height.
    y + app.scroll
}
