//! Native Win32 window: a custom-drawn, double-buffered view of the latest
//! snapshot. Sampling runs on a worker thread so a slow driver call can never
//! freeze the window, and it pauses while the window is minimized.
#![allow(unsafe_code)]

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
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
use windows_sys::Win32::UI::Controls::SetScrollInfo;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
    GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_NEXT, VK_PRIOR, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CheckMenuRadioItem,
    CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GWLP_USERDATA, GetClientRect, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HMENU,
    IDC_ARROW, LoadCursorW, MF_BYCOMMAND, MF_POPUP, MF_SEPARATOR, MF_STRING, MINMAXINFO, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, SB_BOTTOM, SB_LINEDOWN, SB_LINEUP,
    SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP, SB_VERT, SCROLLINFO, SIF_PAGE,
    SIF_POS, SIF_RANGE, SIZE_MINIMIZED, SM_CXSCREEN, SM_CXVSCROLL, SM_CYSCREEN, SPI_GETWORKAREA,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TranslateMessage, WM_APP, WM_COMMAND, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY,
    WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WM_VSCROLL, WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WS_VSCROLL,
};

use hardware_info::model::{Group, Snapshot, SystemInfo};
use hardware_info::report::{
    fan_explanation, format_rpm, group_explanation, system_rows, visible_groups,
};
use hardware_info::sampler::Sampler;
use hardware_info::system;
use hardware_info::win::wide;

use crate::process::ProcessMeter;
use crate::settings::{RefreshInterval, Settings, TemperatureUnit, Theme};
use crate::settings_store;
use crate::usage::{MEMORY_NOTE, ProcessUsage, process_rows};
use crate::view::{Area, Heat, bar_fraction, centered_origin, format_temperature, heat};

const WM_APP_SAMPLE: u32 = WM_APP + 1;
const WHEEL_DELTA: i32 = 120;

/// Menu command IDs: each group is a contiguous run so its radio check can be
/// set as a range, one ID per choice in the order of the settings' `ALL`.
const ID_REFRESH: u32 = 1100;
const ID_UNIT: u32 = 1200;
const ID_THEME: u32 = 1300;
const ID_RESET: u32 = 1900;

/// Design size in device-independent pixels (96 DPI). The window is created at
/// this size and then fitted to its content, see `fit_window`.
const START_WIDTH: i32 = 520;
const START_HEIGHT: i32 = 760;
const MIN_WIDTH: i32 = 380;
const MIN_HEIGHT: i32 = 320;
/// The window may start up to this share of the work area's height; beyond
/// that the content scrolls.
const MAX_START_HEIGHT_PERCENT: i32 = 90;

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

/// One sampling pass plus this program's own resource use, which only the
/// window measures.
struct Sample {
    snapshot: Snapshot,
    process: Option<ProcessUsage>,
}

/// State shared with the sampling thread.
struct Shared {
    latest: Mutex<Option<Sample>>,
    stop: AtomicBool,
    paused: AtomicBool,
    /// Seconds between samples; the Settings menu changes it while running.
    interval_secs: AtomicU32,
}

/// The Settings submenus, kept so their radio checks can follow the settings.
struct Menus {
    refresh: HMENU,
    unit: HMENU,
    theme: HMENU,
}

struct App {
    info: SystemInfo,
    snapshot: Snapshot,
    process: Option<ProcessUsage>,
    shared: Arc<Shared>,
    worker: Option<Thread>,
    settings: Settings,
    menus: Option<Menus>,
    dark: bool,
    dpi: u32,
    resources: Option<Resources>,
    scroll: i32,
    content_height: i32,
    /// `(content height, page height, position)` last given to the scroll bar.
    scrollbar: (i32, i32, i32),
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

    let settings = settings_store::load();
    let dark = settings.theme.is_dark(system_uses_dark_theme());
    let shared = Arc::new(Shared {
        latest: Mutex::new(None),
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        interval_secs: AtomicU32::new(settings.refresh.seconds()),
    });
    let info = system::detect();
    let logical_processors = info.logical_processors;
    let (menu_bar, menus) = match build_menu(&settings) {
        Some((bar, menus)) => (bar, Some(menus)),
        None => (null_mut(), None),
    };
    // Reading once before the window exists lets it open already filled in,
    // and lets `initial_placement` size it to its real content.
    let first_snapshot = Sampler::new().sample();
    let app = Box::new(App {
        info,
        snapshot: first_snapshot,
        process: None,
        shared: Arc::clone(&shared),
        worker: None,
        settings,
        menus,
        dark,
        dpi: 96,
        resources: None,
        scroll: 0,
        content_height: 0,
        scrollbar: (0, 0, 0),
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
    // The window takes ownership of `menu_bar` and destroys it with itself.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VSCROLL,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            START_WIDTH,
            START_HEIGHT,
            null_mut(),
            menu_bar,
            instance,
            app_ptr.cast(),
        )
    };
    if hwnd.is_null() {
        if !menu_bar.is_null() {
            // SAFETY: the window was not created, so nothing owns the menu.
            unsafe { DestroyMenu(menu_bar) };
        }
        return 1;
    }

    // SAFETY: nothing else touches the App yet, and the shared borrow ends
    // before any call that could re-enter the window procedure.
    let (x, y, width, height, content) = initial_placement(unsafe { &*app_ptr });
    // SAFETY: as above; the window procedure is not running.
    unsafe { (*app_ptr).content_height = content };
    // SAFETY: repositions a live, still hidden window owned by this thread.
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    apply_title_bar_theme(hwnd, dark);

    let hwnd_value = hwnd as usize;
    let worker_shared = Arc::clone(&shared);
    let spawned = thread::Builder::new()
        .name("sampler".into())
        .stack_size(256 * 1024)
        .spawn(move || sampling_loop(hwnd_value, &worker_shared, logical_processors));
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

fn sampling_loop(hwnd: usize, shared: &Shared, logical_processors: u32) {
    // Created here because the sensor handles must stay on one thread.
    let mut sampler = Sampler::new();
    let mut meter = ProcessMeter::new(logical_processors);
    while !shared.stop.load(Ordering::Relaxed) {
        if shared.paused.load(Ordering::Relaxed) {
            thread::park();
            // Do not average CPU use over the time spent minimized.
            meter.reset();
            continue;
        }
        let snapshot = sampler.sample();
        let process = meter.read();
        *shared.latest.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(Sample { snapshot, process });
        // SAFETY: posting to a window that may already be gone is harmless.
        unsafe { PostMessageW(hwnd as HWND, WM_APP_SAMPLE, 0, 0) };
        let seconds = shared.interval_secs.load(Ordering::Relaxed);
        thread::park_timeout(Duration::from_secs(u64::from(seconds)));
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

fn append_item(menu: HMENU, flags: u32, id: usize, text: &str) {
    let text = wide(text);
    // SAFETY: `menu` is a live menu and `text` is NUL-terminated for the call.
    unsafe { AppendMenuW(menu, flags, id, text.as_ptr()) };
}

/// A popup of mutually exclusive choices with consecutive IDs from `first_id`.
fn choice_menu(labels: impl Iterator<Item = &'static str>, first_id: u32) -> HMENU {
    // SAFETY: creates an empty popup menu; the menu it is attached to owns it.
    let menu = unsafe { CreatePopupMenu() };
    for (offset, label) in labels.enumerate() {
        append_item(menu, MF_STRING, first_id as usize + offset, label);
    }
    menu
}

/// Builds the menu bar with its one "Settings" menu. Returns the bar to give to
/// the window and the submenus whose checks must follow the settings.
fn build_menu(settings: &Settings) -> Option<(HMENU, Menus)> {
    // SAFETY: creates an empty menu bar that the window will own.
    let bar = unsafe { CreateMenu() };
    if bar.is_null() {
        return None;
    }
    let menus = Menus {
        refresh: choice_menu(
            RefreshInterval::ALL.iter().map(|v| v.menu_label()),
            ID_REFRESH,
        ),
        unit: choice_menu(TemperatureUnit::ALL.iter().map(|v| v.menu_label()), ID_UNIT),
        theme: choice_menu(Theme::ALL.iter().map(|v| v.menu_label()), ID_THEME),
    };
    // SAFETY: creates an empty popup menu that the bar will own.
    let settings_menu = unsafe { CreatePopupMenu() };
    append_item(
        settings_menu,
        MF_POPUP,
        menus.refresh as usize,
        "&Refresh interval",
    );
    append_item(
        settings_menu,
        MF_POPUP,
        menus.unit as usize,
        "Temperature &unit",
    );
    append_item(settings_menu, MF_POPUP, menus.theme as usize, "&Theme");
    append_item(settings_menu, MF_SEPARATOR, 0, "");
    append_item(
        settings_menu,
        MF_STRING,
        ID_RESET as usize,
        "Reset to &defaults",
    );
    append_item(bar, MF_POPUP, settings_menu as usize, "&Settings");
    update_menu_checks(&menus, settings);
    Some((bar, menus))
}

fn check_choice(menu: HMENU, first_id: u32, count: usize, selected: Option<usize>) {
    let Some(selected) = selected else { return };
    // SAFETY: `menu` is a live popup menu holding the IDs `first_id..first_id + count`.
    unsafe {
        CheckMenuRadioItem(
            menu,
            first_id,
            first_id + count as u32 - 1,
            first_id + selected as u32,
            MF_BYCOMMAND,
        )
    };
}

fn update_menu_checks(menus: &Menus, settings: &Settings) {
    check_choice(
        menus.refresh,
        ID_REFRESH,
        RefreshInterval::ALL.len(),
        RefreshInterval::ALL
            .iter()
            .position(|v| *v == settings.refresh),
    );
    check_choice(
        menus.unit,
        ID_UNIT,
        TemperatureUnit::ALL.len(),
        TemperatureUnit::ALL
            .iter()
            .position(|v| *v == settings.unit),
    );
    check_choice(
        menus.theme,
        ID_THEME,
        Theme::ALL.len(),
        Theme::ALL.iter().position(|v| *v == settings.theme),
    );
}

/// The settings that result from choosing menu item `id`, or `None` for an ID
/// that is not a settings choice.
fn settings_for_command(current: Settings, id: u32) -> Option<Settings> {
    let index = |first: u32, count: usize| {
        id.checked_sub(first)
            .map(|offset| offset as usize)
            .filter(|offset| *offset < count)
    };
    if id == ID_RESET {
        return Some(Settings::default());
    }
    if let Some(i) = index(ID_REFRESH, RefreshInterval::ALL.len()) {
        return Some(Settings {
            refresh: RefreshInterval::ALL[i],
            ..current
        });
    }
    if let Some(i) = index(ID_UNIT, TemperatureUnit::ALL.len()) {
        return Some(Settings {
            unit: TemperatureUnit::ALL[i],
            ..current
        });
    }
    if let Some(i) = index(ID_THEME, Theme::ALL.len()) {
        return Some(Settings {
            theme: Theme::ALL[i],
            ..current
        });
    }
    None
}

/// Puts `new` into effect and saves it. `reset` removes the saved settings
/// instead of writing the defaults.
fn apply_settings(hwnd: HWND, app: &mut App, new: Settings, reset: bool) {
    let old = app.settings;
    if new == old && !reset {
        return;
    }
    app.settings = new;
    if reset {
        settings_store::clear();
    } else {
        settings_store::save(&new);
    }

    if new.refresh != old.refresh {
        app.shared
            .interval_secs
            .store(new.refresh.seconds(), Ordering::Relaxed);
        // Sample now instead of waiting out the previous interval.
        if let Some(worker) = &app.worker {
            worker.unpark();
        }
    }
    let dark = new.theme.is_dark(system_uses_dark_theme());
    if dark != app.dark {
        app.dark = dark;
        app.rebuild_resources();
        apply_title_bar_theme(hwnd, dark);
    }
    if let Some(menus) = &app.menus {
        update_menu_checks(menus, &new);
    }
    invalidate(hwnd);
}

/// Height of `draw`'s content at `width`, measured without showing anything.
fn measure_content(app: &App, width: i32) -> i32 {
    // SAFETY: a screen-compatible memory DC is created, used and deleted here.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let height = draw(
            dc,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: 1,
            },
            app,
        );
        DeleteDC(dc);
        height
    }
}

/// Works out where the window should open: wide enough for its design width,
/// as tall as its content needs, and no taller than a share of the work area
/// so the rest scrolls. Returns `(x, y, outer width, outer height, content
/// height)` in pixels, centered on the screen and kept clear of the taskbar.
fn initial_placement(app: &App) -> (i32, i32, i32, i32, i32) {
    let dpi = app.dpi;
    let mut work = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `work` is a valid RECT out-pointer.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) };
    let work_height = work.bottom - work.top;
    // The primary monitor always starts at the origin; unlike the work area it
    // includes the taskbar, which is what "centered on the screen" means.
    // SAFETY: plain queries with no pointer arguments.
    let (screen_width, screen_height) =
        unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let screen = Area {
        left: 0,
        top: 0,
        right: screen_width,
        bottom: screen_height,
    };

    let client_width = scale(START_WIDTH, dpi);
    let content = measure_content(app, client_width);

    // What the frame and title bar add around a client area.
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: client_width,
        bottom: 0,
    };
    // SAFETY: `frame` is a valid in/out RECT.
    unsafe {
        AdjustWindowRectExForDpi(
            &mut frame,
            WS_OVERLAPPEDWINDOW,
            i32::from(app.menus.is_some()),
            0,
            dpi,
        )
    };
    let extra_width = frame.right - frame.left - client_width;
    let extra_height = frame.bottom - frame.top;

    let min_client = scale(MIN_HEIGHT, dpi);
    let max_client = if work_height > 0 {
        (work_height * MAX_START_HEIGHT_PERCENT / 100 - extra_height).max(min_client)
    } else {
        scale(START_HEIGHT, dpi)
    };
    let client_height = content.clamp(min_client, max_client);

    // The scroll bar takes width from the client area, which the frame
    // calculation does not include, so add it when the content will scroll.
    let scroll_bar = if content > client_height {
        // SAFETY: plain query with no pointer arguments.
        unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, dpi) }
    } else {
        0
    };
    let width = client_width + extra_width + scroll_bar;
    let height = client_height + extra_height;
    let work_area = Area {
        left: work.left,
        top: work.top,
        right: work.right,
        bottom: work.bottom,
    };
    let (x, y) = centered_origin(screen, work_area, width, height);
    (x, y, width, height, content)
}

/// The scroll bar state to apply if it differs from what was last applied.
/// Kept separate from [`apply_scrollbar`] because applying it can send
/// messages straight back to the window procedure.
fn pending_scrollbar(hwnd: HWND, app: &mut App) -> Option<SCROLLINFO> {
    let state = (app.content_height, client_height(hwnd), app.scroll);
    if state == app.scrollbar {
        return None;
    }
    app.scrollbar = state;
    Some(SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: (state.0 - 1).max(0),
        nPage: state.1.max(0) as u32,
        nPos: state.2,
        nTrackPos: 0,
    })
}

/// Pushes the current scroll range and position to the scroll bar. Call it as
/// the last thing a message handler does: it fetches the `App` itself because
/// applying a change can re-enter the window procedure.
fn sync_scrollbar(hwnd: HWND) {
    let pending = app_from_window(hwnd).and_then(|app| pending_scrollbar(hwnd, app));
    if let Some(info) = pending {
        apply_scrollbar(hwnd, &info);
    }
}

/// Shows, hides or moves the scroll bar. Windows hides it by itself when the
/// page covers the whole range. A change in visibility resizes the client area
/// and re-enters the window procedure, so never call this while holding a
/// borrow of the `App`; use [`sync_scrollbar`].
fn apply_scrollbar(hwnd: HWND, info: &SCROLLINFO) {
    // SAFETY: `info` is a fully initialized SCROLLINFO for a live window.
    unsafe { SetScrollInfo(hwnd, SB_VERT, info, 1) };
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
            sync_scrollbar(hwnd);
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
            if let Some(sample) = latest {
                // Skip repainting when nothing visible changed.
                if sample.snapshot != app.snapshot || sample.process != app.process {
                    app.snapshot = sample.snapshot;
                    app.process = sample.process;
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
                sync_scrollbar(hwnd);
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
            let dark = app.settings.theme.is_dark(system_uses_dark_theme());
            if dark != app.dark {
                app.dark = dark;
                app.rebuild_resources();
                apply_title_bar_theme(hwnd, dark);
                invalidate(hwnd);
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as u32;
            if let Some(settings) = settings_for_command(app.settings, id) {
                apply_settings(hwnd, app, settings, id == ID_RESET);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = i32::from(((wparam >> 16) & 0xFFFF) as u16 as i16);
            scroll_by(hwnd, app, -delta * scale(48, app.dpi) / WHEEL_DELTA);
            sync_scrollbar(hwnd);
            0
        }
        WM_VSCROLL => {
            let page = client_height(hwnd) * 9 / 10;
            let line = scale(48, app.dpi);
            let target = match (wparam & 0xFFFF) as _ {
                SB_LINEUP => app.scroll - line,
                SB_LINEDOWN => app.scroll + line,
                SB_PAGEUP => app.scroll - page,
                SB_PAGEDOWN => app.scroll + page,
                // The position is the high word of wparam; windows this small
                // never exceed its 16-bit range.
                SB_THUMBTRACK | SB_THUMBPOSITION => ((wparam >> 16) & 0xFFFF) as i32,
                SB_TOP => 0,
                SB_BOTTOM => app.content_height,
                _ => return 0,
            };
            scroll_by(hwnd, app, target - app.scroll);
            sync_scrollbar(hwnd);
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
            sync_scrollbar(hwnd);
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
        Sensor(&'a hardware_info::model::Temperature),
    }
    let mut lines = Vec::new();
    for group in visible_groups(&app.snapshot) {
        lines.push(Line::Group(group));
        lines.extend(app.snapshot.in_group(group).map(Line::Sensor));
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
                let mut rect = RECT {
                    left: inner_left,
                    top: row_top + s(6),
                    right: inner_right,
                    bottom: row_top + group_height,
                };
                painter.text(
                    resources.group,
                    palette.text,
                    group.name(),
                    &mut rect,
                    SINGLE_LINE,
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
            &format_temperature(temperature.celsius, app.settings.unit),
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

    // This app card: the process's own CPU and memory use.
    let usage = process_rows(app.process.as_ref());
    if !usage.is_empty() {
        let memory_note = app.process.is_some().then_some(MEMORY_NOTE);
        let note_height = memory_note.map_or(0, |note| {
            painter.wrapped_height(resources.body, note, inner_right - inner_left) + s(8)
        });
        let card_height =
            inner_pad + s(28) + usage.len() as i32 * row_height + note_height + inner_pad - s(4);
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
            "This app",
            &mut rect,
            SINGLE_LINE,
        );
        let mut row_top = y + inner_pad + s(28);
        for usage_row in &usage {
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
                usage_row.label,
                &mut rect,
                SINGLE_LINE,
            );
            let mut rect = row;
            painter.text(
                resources.body,
                palette.muted,
                &usage_row.value,
                &mut rect,
                SINGLE_LINE | DT_RIGHT,
            );
            row_top += row_height;
        }
        if let Some(note) = memory_note {
            let mut rect = RECT {
                left: inner_left,
                top: row_top + s(4),
                right: inner_right,
                bottom: row_top + note_height,
            };
            painter.text(resources.body, palette.muted, note, &mut rect, DT_WORDBREAK);
        }
        y += card_height + s(16);
    }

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
    let footer = format!(
        "Reads this PC's sensors locally. Nothing is sent anywhere. {}",
        app.settings.refresh.footer_text()
    );
    let footer_height = painter.wrapped_height(resources.small, &footer, right - left);
    let mut rect = RECT {
        left,
        top: y,
        right,
        bottom: y + footer_height,
    };
    painter.text(
        resources.small,
        palette.muted,
        &footer,
        &mut rect,
        DT_WORDBREAK,
    );
    y += footer_height + margin;

    // Add the scroll offset back so the result is the absolute content height.
    y + app.scroll
}
