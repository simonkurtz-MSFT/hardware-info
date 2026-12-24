//! Native Win32 window: a custom-drawn, double-buffered view of the latest
//! snapshot. Sampling runs on a worker thread so a slow driver call can never
//! freeze the window. Sampling pauses while minimized or in the native
//! move/size loop. Reading updates also pause during move/size, but layout
//! and painting remain responsive.
#![allow(unsafe_code)]

use std::cell::{Cell, Ref, RefCell};
use std::ffi::OsString;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, Thread};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
    QueryDisplayConfig,
};
use windows_sys::Win32::Foundation::{
    COLORREF, CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_INSUFFICIENT_BUFFER,
    ERROR_INVALID_DATA, GetLastError, GlobalFree, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DT_CALCRECT,
    DT_CENTER, DT_END_ELLIPSIS, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC,
    DeleteObject, EndPaint, EnumDisplayMonitors, FW_NORMAL, FW_SEMIBOLD, FillRect, GetMonitorInfoW,
    HBRUSH, HDC, HFONT, HGDIOBJ, HMONITOR, HPEN, IntersectClipRect, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, PAINTSTRUCT, RoundRect, SRCCOPY,
    ScreenToClient, SelectClipRgn, SelectObject, SetBkMode, TRANSPARENT,
};
use windows_sys::Win32::Security::{
    ACL, ACL_REVISION, AddAccessAllowedAce, CreateWellKnownSid, InitializeAcl,
    InitializeSecurityDescriptor, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE,
    SetSecurityDescriptorDacl, WinWorldSid,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Controls::{SetScrollInfo, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem,
    GetDpiForWindow, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN,
    VK_END, VK_ESCAPE, VK_F1, VK_F6, VK_F10, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyWindow, DispatchMessageW, FindWindowExW, GWLP_USERDATA, GetClientRect,
    GetCursorPos, GetMessageW, GetPropW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, HICON, HTCLIENT, IDC_ARROW, IDC_HAND, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, KillTimer, LoadCursorW, MB_ICONERROR, MB_OK, MINMAXINFO, MSG,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, RemovePropW, SB_BOTTOM, SB_CTL,
    SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP,
    SBS_VERT, SCROLLINFO, SIF_DISABLENOSCROLL, SIF_PAGE, SIF_POS, SIF_RANGE, SIZE_MINIMIZED,
    SM_CXICON, SM_CXSCREEN, SM_CXSMICON, SM_CXVSCROLL, SM_CYSCREEN, SMTO_ABORTIFHUNG,
    SMTO_ERRORONEXIT, SPI_GETWORKAREA, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNA, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageTimeoutW, SetCursor, SetForegroundWindow, SetPropW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage,
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CLOSE, WM_COMMAND,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_ERASEBKGND, WM_EXITSIZEMOVE,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_NCDESTROY, WM_NULL, WM_PAINT, WM_SETCURSOR, WM_SETTINGCHANGE, WM_SHOWWINDOW,
    WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_TIMER, WM_VSCROLL, WNDCLASSEXW, WS_CHILD,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use hardware_info::model::{Snapshot, SystemInfo};
use hardware_info::report::{Row, fan_explanation, format_rpm, group_explanation, visible_groups};
use hardware_info::sampler::Sampler;
use hardware_info::storage::{self, StorageSnapshot};
use hardware_info::system;
use hardware_info::win::wide;

use crate::display::{self, Display, Inventory as DisplayInventory};
use crate::dxcore;
use crate::elevation;
use crate::gdi::{
    self, DashboardIcons, app_icon, brush, client_point, draw_text, fill_rounded, font, pen, scale,
};
use crate::handoff::{
    self, AbortFailures, ActiveModePersistence, HandoffError, HandoffFailure, HandoffPlatform,
    HandoffRequest,
};
use crate::menu::{self, BarMenu, ID_RESET, settings_for_command};
use crate::menu_window::{self, WM_MENU_CLOSED, WM_MENU_HOVER};
use crate::placement::{self, Bounds, SavedPlacement, WorkArea};
use crate::release_check;
use crate::sampling::{self, Sample, Shared};
use crate::settings::{
    HandoffWindowAction, LabelAlignment, MinimizeTo, ReleaseCheckMode, RunAs, Settings,
    StartupAction, TransitionDecision, transition_decision,
};
use crate::settings_store;
use crate::status_bar::{FooterStatus, footer_status};
use crate::temperature_tracking::{Extrema, TemperatureTracking, fan_occurrence};
use crate::tray::{self, TrayCommand, WM_TRAY};
use crate::usage::{MEMORY_LABEL, MEMORY_NOTE, ProcessUsage, memory_spans, process_rows};
use crate::view::{
    Area, Card, Columns, DashboardRows, DropTarget, Heat, Hint, HintTarget, Hints, KeyboardReorder,
    MARGIN, ROW_COLUMN_GAP, SectionId, SectionLayout, bar_fraction, centered_origin,
    device_heading, format_temperature, heat, hint_area, labeled_row, reading_visible,
    row_column_edges, row_top_gap, scroll_limit, section_clipboard_text, shared_label_width,
    visible_rows,
};

const WM_APP_SAMPLE: u32 = WM_APP + 1;
/// Posted to itself when the window is minimized, so that hiding it to the
/// tray happens outside the size message that announced the minimizing.
const WM_HIDE_TO_TRAY: u32 = WM_APP + 5;
const WM_RECOVER_TRAY: u32 = WM_APP + 6;
const WM_HANDOFF_FINISHED: u32 = WM_APP + 8;
const WM_SETTINGS_ERROR: u32 = WM_APP + 9;
const WM_PLACEMENT_ERROR: u32 = WM_APP + 10;
const WM_RELEASE_RESULT: u32 = WM_APP + 11;
const WM_SECTION_LAYOUT_ERROR: u32 = WM_APP + 12;
const WM_COPY_ERROR: u32 = WM_APP + 13;
const WM_HIDE_FOR_HANDOFF: u32 = WM_APP + 14;
const HANDOFF_COMMIT_MARKER: usize = 0x4849;
const HANDOFF_TIMER_ID: usize = 1;
const COPY_FEEDBACK_TIMER_ID: usize = 2;
const COPY_FEEDBACK_DURATION_MS: u32 = 2500;
const HANDOFF_CHILD_TIMEOUT_MS: u32 = 20_000;
const WINDOW_CLASS: &str = "HardwareInfoWindow";
// Keep this exact title consistent across window creation and discovery.
const WINDOW_TITLE: &str = "\u{00a0}\u{00a0}Hardware Info";
const WHEEL_DELTA: i32 = 120;

/// Design size in device-independent pixels (96 DPI). The window is created at
/// this size and then fitted to its content, see `initial_placement`.
const START_WIDTH: i32 = 1080;
const START_HEIGHT: i32 = 760;
const MIN_WIDTH: i32 = 420;
const MIN_HEIGHT: i32 = 320;
const FOOTER_HEIGHT: i32 = 36;
const FOOTER_TOP_GAP: i32 = 8;
const FOOTER_SIDE_PADDING: i32 = 12;
/// The window may start up to this share of the work area's height; beyond
/// that the content scrolls.
const MAX_START_HEIGHT_PERCENT: i32 = 90;
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const MAX_DISPLAY_PATHS: u32 = 64;
const MAX_DISPLAY_MODES: u32 = 256;
const DISPLAY_QUERY_ATTEMPTS: usize = 3;

fn query_display_inventory() -> DisplayInventory {
    match read_display_paths() {
        Ok(displays) => DisplayInventory::available(displays),
        Err(error) => DisplayInventory::unavailable(error),
    }
}

fn read_display_paths() -> Result<Vec<Display>, u32> {
    for _ in 0..DISPLAY_QUERY_ATTEMPTS {
        let mut path_count = 0;
        let mut mode_count = 0;
        // SAFETY: both count pointers are writable and flags request only the
        // current active display paths; no caller-owned data is modified.
        let error = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if error != 0 {
            return Err(error);
        }
        if path_count > MAX_DISPLAY_PATHS || mode_count > MAX_DISPLAY_MODES {
            return Err(ERROR_INVALID_DATA);
        }

        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        let (mut returned_paths, mut returned_modes) = (path_count, mode_count);
        // SAFETY: both vectors provide initialized storage matching the
        // capacities passed in; QueryDisplayConfig fills no more than those
        // capacities or returns ERROR_INSUFFICIENT_BUFFER.
        let error = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut returned_paths,
                paths.as_mut_ptr(),
                &mut returned_modes,
                modes.as_mut_ptr(),
                null_mut(),
            )
        };
        if error == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if error != 0 {
            return Err(error);
        }
        if returned_paths > path_count || returned_modes > mode_count {
            return Err(ERROR_INVALID_DATA);
        }
        paths.truncate(returned_paths as usize);
        modes.truncate(returned_modes as usize);
        return Ok(paths
            .iter()
            .enumerate()
            .map(|(index, path)| display_from_path(index, path, &modes))
            .collect());
    }
    Err(ERROR_INSUFFICIENT_BUFFER)
}

fn display_from_path(
    index: usize,
    path: &DISPLAYCONFIG_PATH_INFO,
    modes: &[DISPLAYCONFIG_MODE_INFO],
) -> Display {
    let source_mode_index = {
        // SAFETY: the query uses QDC_ONLY_ACTIVE_PATHS without virtual-mode
        // awareness, so active sourceInfo.modeInfoIdx is the documented union member.
        unsafe { path.sourceInfo.Anonymous.modeInfoIdx as usize }
    };
    let resolution = modes.get(source_mode_index).and_then(|mode| {
        if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            return None;
        }
        // SAFETY: `infoType` confirms the active union member is sourceMode.
        let source_mode = unsafe { mode.Anonymous.sourceMode };
        (source_mode.width > 0 && source_mode.height > 0)
            .then_some((source_mode.width, source_mode.height))
    });

    let label = display_source_label(path, index + 1);
    let (manufacturer, model) = display_target_details(path);
    Display {
        label,
        manufacturer,
        model,
        resolution,
        refresh_rate: (path.targetInfo.refreshRate.Numerator > 0
            && path.targetInfo.refreshRate.Denominator > 0)
            .then_some((
                path.targetInfo.refreshRate.Numerator,
                path.targetInfo.refreshRate.Denominator,
            )),
        orientation: display::orientation(path.targetInfo.rotation),
        connection: display::connection(path.targetInfo.outputTechnology),
    }
}

fn display_target_details(path: &DISPLAYCONFIG_PATH_INFO) -> (Option<String>, Option<String>) {
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..DISPLAYCONFIG_TARGET_DEVICE_NAME::default()
    };
    // SAFETY: the request header is initialized with the target adapter and
    // target ID from this active path, and the full target-name packet is writable.
    if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0 {
        return (None, None);
    }
    (
        display::manufacturer(target.edidManufactureId),
        hardware_info::device::clean_text(&hardware_info::win::string_from_wide_buf(
            &target.monitorFriendlyDeviceName,
        )),
    )
}

fn display_source_label(path: &DISPLAYCONFIG_PATH_INFO, ordinal: usize) -> String {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..DISPLAYCONFIG_SOURCE_DEVICE_NAME::default()
    };
    // SAFETY: the request header is initialized with the source adapter and
    // source ID from this active path, and the full source-name packet is writable.
    let result = unsafe { DisplayConfigGetDeviceInfo(&mut source.header) };
    if result == 0 {
        display::source_label(ordinal, Some(&source.viewGdiDeviceName))
    } else {
        display::source_label(ordinal, None)
    }
}

fn show_placement_error(hwnd: HWND, error: u32, reading: bool) {
    let title = wide("Hardware Info");
    let message = if reading {
        format!(
            "Hardware Info could not read its saved window placement (Windows error {error}). \
             It will use a safe default placement."
        )
    } else {
        format!(
            "Hardware Info could not save its window placement (Windows error {error}). \
             The window remains usable, but its position and size may not be remembered."
        )
    };
    let message = wide(&message);
    // SAFETY: both strings are NUL-terminated and live through the dialog.
    unsafe { MessageBoxW(hwnd, message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

fn show_clipboard_error(hwnd: HWND, error: u32) {
    let title = wide("Hardware Info");
    let message = wide(&format!(
        "Could not copy this section to the clipboard (Windows error {error})."
    ));
    // SAFETY: hwnd is live and both strings remain valid for the dialog.
    unsafe { MessageBoxW(hwnd, message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

#[derive(Clone, Copy)]
struct Palette {
    background: COLORREF,
    card: COLORREF,
    border: COLORREF,
    text: COLORREF,
    muted: COLORREF,
    track: COLORREF,
    accent: COLORREF,
    cool: COLORREF,
    warm: COLORREF,
    hot: COLORREF,
}

const LIGHT: Palette = Palette {
    accent: rgb(0x00, 0x64, 0xB0),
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
    accent: rgb(0x74, 0xC3, 0xFF),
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
    display_heading: HFONT,
    footer: HFONT,
    action_font: Option<HFONT>,
    background: HBRUSH,
    card: HBRUSH,
    border: HBRUSH,
    border_pen: HPEN,
    accent: HBRUSH,
    icons: DashboardIcons,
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
            display_heading: font(dpi, 12, FW_SEMIBOLD),
            footer: font(dpi, 11, FW_NORMAL),
            action_font: gdi::action_font(dpi),
            background: brush(palette.background),
            card: brush(palette.card),
            border: brush(palette.border),
            border_pen: pen(palette.border),
            accent: brush(palette.accent),
            icons: DashboardIcons::new(dpi),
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
            self.display_heading,
            self.footer,
            self.background,
            self.card,
            self.border,
            self.border_pen,
            self.accent,
            self.track,
            self.cool,
            self.warm,
            self.hot,
        ] {
            // SAFETY: each object was created by this struct and is deleted once.
            unsafe { DeleteObject(object) };
        }
        if let Some(font) = self.action_font {
            // SAFETY: the action font is owned by this resource set.
            unsafe { DeleteObject(font) };
        }
    }
}

struct App {
    info: SystemInfo,
    displays: DisplayInventory,
    snapshot: Snapshot,
    storage: StorageSnapshot,
    dxcore: dxcore::Snapshot,
    rows: RefCell<DashboardRows>,
    rows_dirty: Cell<bool>,
    sampling_pending: bool,
    minimized: bool,
    in_size_move: bool,
    process: Option<ProcessUsage>,
    shared: Arc<Shared>,
    worker: Option<Thread>,
    settings: Settings,
    temperature_tracking: TemperatureTracking,
    section_layout: SectionLayout,
    save_section_layout: fn(usize, &SectionLayout) -> Result<(), u32>,
    section_drag: Option<SectionId>,
    drop_target: Option<DropTarget>,
    keyboard_reorder: Option<KeyboardReorder>,
    saved_placement: Option<SavedPlacement>,
    placement_load_error: Option<u32>,
    /// Whether this process runs as Administrator; `None` if Windows would not say.
    elevated: Option<bool>,
    profile: Option<elevation::UserProfile>,
    handoff_child: bool,
    startup_action: StartupAction,
    handoff_pending: bool,
    handoff_hidden: bool,
    handoff_target: Option<RunAs>,
    handoff_cancelled: Arc<AtomicBool>,
    handoff_committed: Arc<AtomicBool>,
    dark: bool,
    dpi: u32,
    resources: Option<Resources>,
    hints: Hints,
    scroll: i32,
    content_height: i32,
    /// Top and bottom, in content coordinates, of the cards that show live
    /// readings (processor speed and memory use), as last drawn. Lets a
    /// sample that changed only those skip a redraw while they are scrolled
    /// out of view.
    live_span: Cell<(i32, i32)>,
    /// `(scroll limit, page height, position)` last given to the scroll bar.
    scrollbar: (i32, i32, i32),
    scrollbar_window: HWND,
    /// The open drop-down, or null. Cleared when it reports closing.
    menu_popup: HWND,
    /// Which bar menu `menu_popup` belongs to.
    open_menu: Option<BarMenu>,
    /// The bar item the mouse is over.
    bar_hot: Option<BarMenu>,
    footer_hot: bool,
    footer_link_focused: bool,
    copy_feedback: Option<String>,
    /// Registered on first minimize to the tray and retained across restores.
    tray_icon: HICON,
    /// The message Explorer sends when its taskbar is created again.
    taskbar_created: u32,
    release_status: Arc<Mutex<release_check::ReleaseStatus>>,
    release_check_pending: bool,
    release_last_checked: Option<String>,
}

impl App {
    fn sync_sampling_pause(&self) {
        let paused = self.minimized || self.in_size_move;
        let was_paused = self.shared.paused.swap(paused, Ordering::Relaxed);
        if was_paused
            && !paused
            && let Some(worker) = &self.worker
        {
            worker.unpark();
        }
    }

    fn update_displays(&mut self, displays: DisplayInventory) -> bool {
        if self.displays == displays {
            return false;
        }
        self.displays = displays;
        self.rows.borrow_mut().update_displays(&self.displays);
        true
    }

    fn dashboard_rows(&self) -> Ref<'_, DashboardRows> {
        if self.rows_dirty.get() {
            self.rows.borrow_mut().update_live_with_dxcore(
                &self.info,
                &self.snapshot,
                self.settings.unit,
                &self.dxcore,
            );
            self.rows
                .borrow_mut()
                .update_storage(&self.storage, self.settings.unit);
            self.rows_dirty.set(false);
        }
        self.rows
            .borrow_mut()
            .update_power_visibility(self.settings.show_unavailable);
        self.rows.borrow()
    }

    fn palette(&self) -> &'static Palette {
        if self.dark { &DARK } else { &LIGHT }
    }

    fn page_height(&self, height: i32) -> i32 {
        (height - scale(menu::BAR_HEIGHT, self.dpi) - scale(FOOTER_HEIGHT, self.dpi)).max(1)
    }

    fn scroll_limit(&self, height: i32) -> i32 {
        scroll_limit(
            self.content_height,
            (height - scale(FOOTER_HEIGHT, self.dpi)).max(1),
            scale(MARGIN, self.dpi),
        )
    }

    fn rebuild_resources(&mut self) {
        self.resources = Some(Resources::new(self.dpi, self.palette()));
    }

    fn accept_sample(&mut self, sample: Sample, live_visible: impl FnOnce(&Self) -> bool) -> bool {
        // A poll already in flight may finish inside Windows' modal move/size
        // loop. Discard it rather than changing the values used by resize paints.
        if self.in_size_move {
            return false;
        }
        let was_pending = std::mem::replace(&mut self.sampling_pending, false);
        let tracking_changed = self.temperature_tracking.observe(&sample.snapshot);
        let structural = sample.snapshot.differs_beyond_live(&self.snapshot)
            || sample.storage != self.storage
            || sample.process != self.process;
        let live_changed = sample.snapshot != self.snapshot || sample.dxcore != self.dxcore;
        let storage_changed = sample.storage != self.storage;
        self.snapshot = sample.snapshot;
        self.storage = sample.storage;
        self.dxcore = sample.dxcore;
        self.process = sample.process;
        if live_changed || storage_changed {
            self.rows_dirty.set(true);
        }
        was_pending || structural || tracking_changed || (live_changed && live_visible(self))
    }
}

/// Runs the window until it is closed. Returns the process exit code.
#[derive(Debug, PartialEq, Eq)]
enum StartupFailure {
    ProfileUnavailable,
    SettingsRead(u32),
    InvalidHandoffPrivilege,
}

#[derive(Debug, PartialEq, Eq)]
struct StartupPlan {
    settings: Settings,
    action: StartupAction,
    saved_placement: Option<SavedPlacement>,
    placement_load_error: Option<u32>,
}

/// A session-local, per-version marker held until every handoff process exits.
struct VersionReservation(HANDLE);

impl Drop for VersionReservation {
    fn drop(&mut self) {
        // SAFETY: this owns the non-null handle returned by a successful call.
        unsafe { CloseHandle(self.0) };
    }
}

enum ReservationResult {
    Acquired(VersionReservation),
    AlreadyRunning,
}

fn version_name(version: &str) -> String {
    format!("HardwareInfo-{version}")
}

fn window_has_version(hwnd: HWND, version: &str) -> bool {
    let version = wide(&version_name(version));
    // SAFETY: the name is terminated and the property value is only queried,
    // never dereferenced.
    !unsafe { GetPropW(hwnd, version.as_ptr()) }.is_null()
}

fn reserve_version(name: &str, handoff_child: bool) -> Result<ReservationResult, u32> {
    let name = wide(&format!("Local\\{name}"));
    if handoff_child {
        // SAFETY: the name is terminated and the returned handle is owned here.
        let handle = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
        if handle.is_null() {
            // SAFETY: immediately retrieve the failed open's error.
            return Err(unsafe { GetLastError() });
        }
        return Ok(ReservationResult::Acquired(VersionReservation(handle)));
    }

    // The marker holds no data. The world SID receives only SYNCHRONIZE so
    // replacements at another integrity level can keep the marker alive.
    let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / size_of::<u32>()];
    let mut sid_size = size_of_val(&sid) as u32;
    let mut acl = [0u32; 32];
    // SAFETY: Windows initializes this descriptor before it is read.
    let mut descriptor: SECURITY_DESCRIPTOR = unsafe { zeroed() };
    // SAFETY: the aligned writable buffers fit the world SID and one ACE and
    // remain live through initialization and mutex creation.
    let initialized = unsafe {
        CreateWellKnownSid(
            WinWorldSid,
            null_mut(),
            sid.as_mut_ptr().cast(),
            &mut sid_size,
        ) != 0
            && InitializeAcl(
                acl.as_mut_ptr().cast::<ACL>(),
                size_of_val(&acl) as u32,
                ACL_REVISION,
            ) != 0
            && AddAccessAllowedAce(
                acl.as_mut_ptr().cast::<ACL>(),
                ACL_REVISION,
                SYNCHRONIZATION_SYNCHRONIZE,
                sid.as_mut_ptr().cast(),
            ) != 0
            && InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) != 0
            && SetSecurityDescriptorDacl(
                (&raw mut descriptor).cast(),
                1,
                acl.as_ptr().cast::<ACL>(),
                0,
            ) != 0
    };
    if !initialized {
        // SAFETY: immediately retrieve the failing security API's error.
        return Err(unsafe { GetLastError() });
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: (&raw mut descriptor).cast(),
        bInheritHandle: 0,
    };
    // SAFETY: the attributes and terminated name remain valid for the call.
    // The mutex is not acquired; its lifetime is the reservation.
    let handle = unsafe { CreateMutexW(&attributes, 0, name.as_ptr()) };
    // SAFETY: retrieve the creation result's last-error value immediately.
    let error = unsafe { GetLastError() };
    if !handle.is_null() {
        let reservation = VersionReservation(handle);
        return if error == ERROR_ALREADY_EXISTS {
            Ok(ReservationResult::AlreadyRunning)
        } else {
            Ok(ReservationResult::Acquired(reservation))
        };
    }
    if error == ERROR_ACCESS_DENIED {
        // CreateMutexW requests all access to an existing mutex, whereas the
        // marker intentionally grants only SYNCHRONIZE to other processes.
        // SAFETY: the name is terminated and the returned handle is closed.
        let existing = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
        if !existing.is_null() {
            // SAFETY: this is the handle returned by the successful open.
            unsafe { CloseHandle(existing) };
            return Ok(ReservationResult::AlreadyRunning);
        }
        // SAFETY: immediately retrieve the failed open's error.
        return Err(unsafe { GetLastError() });
    }
    Err(error)
}

pub fn run() -> i32 {
    // SAFETY: called before any window exists, as the API requires.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let elevated = hardware_info::win::is_elevated();
    let profile = elevation::UserProfile::interactive().or_else(|| {
        (elevated != Some(true))
            .then(elevation::UserProfile::current)
            .flatten()
    });
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let plan = match prepare_startup(
        elevated,
        profile.as_ref(),
        &arguments,
        settings_store::load,
        settings_store::load_placement,
    ) {
        Ok(plan) => plan,
        Err(StartupFailure::ProfileUnavailable) => {
            show_startup_error(
                "Hardware Info could not access the interactive user's profile. \
                 Close the app and start it from the Windows desktop session.",
            );
            return 1;
        }
        Err(StartupFailure::SettingsRead(error)) => {
            show_startup_error(&format!(
                "Hardware Info could not read its settings (Windows error {error}). \
                 Check access to your Windows user profile, then restart the app."
            ));
            return 1;
        }
        Err(StartupFailure::InvalidHandoffPrivilege) => return 1,
    };
    let StartupPlan {
        settings,
        action: startup_action,
        saved_placement,
        placement_load_error,
    } = plan;
    let handoff_child = startup_action == StartupAction::WaitForHiddenCommit;
    let _reservation =
        match reserve_version(&version_name(env!("CARGO_PKG_VERSION")), handoff_child) {
            Ok(ReservationResult::Acquired(reservation)) => reservation,
            Ok(ReservationResult::AlreadyRunning) => {
                if let Some(elevated) = elevated {
                    recover_tray_window(elevated);
                }
                return 0;
            }
            Err(error) => {
                show_startup_error(&format!(
                    "Hardware Info could not reserve its window (Windows error {error}). \
                 Close other copies and retry."
                ));
                return 1;
            }
        };

    let dark = settings.theme.is_dark(system_uses_dark_theme());
    let shared = Arc::new(Shared {
        latest: Mutex::new(None),
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        interval_secs: AtomicU32::new(settings.refresh.seconds()),
    });
    let info = system::detect();
    let logical_processors = info.logical_processors;
    let first_snapshot = Snapshot::default();
    let first_storage = StorageSnapshot::default();
    let profile_token = profile
        .as_ref()
        .map_or(0, elevation::UserProfile::impersonation_handle);
    let reset_handoff = arguments
        .first()
        .and_then(|argument| argument.to_str())
        .and_then(handoff::parse_argument)
        .is_some_and(|request| request.reset);
    let section_layout = if reset_handoff {
        SectionLayout::default()
    } else {
        match settings_store::load_section_layout(profile_token) {
            Ok(layout) => layout,
            Err(error) => {
                show_startup_error(&format!(
                    "Hardware Info could not read its saved section layout (Windows error {error}). \
                     It will use the default section layout."
                ));
                SectionLayout::default()
            }
        }
    };
    let numbers = match settings_store::load_number_format(profile_token) {
        Ok(numbers) => numbers,
        Err(error) => {
            show_startup_error(&format!(
                "Hardware Info could not read regional number settings (Windows error {error}). \
                 Numbers will be displayed without grouping."
            ));
            hardware_info::number_format::NumberFormat::invariant()
        }
    };
    let mut rows = DashboardRows::new(&info, &first_snapshot, settings.unit, numbers);
    let displays = query_display_inventory();
    rows.update_displays(&displays);
    let app = Box::new(App {
        info,
        displays,
        snapshot: first_snapshot,
        storage: first_storage,
        dxcore: dxcore::Snapshot::default(),
        rows: RefCell::new(rows),
        rows_dirty: Cell::new(false),
        sampling_pending: true,
        minimized: false,
        in_size_move: false,
        process: None,
        shared: Arc::clone(&shared),
        worker: None,
        settings,
        temperature_tracking: TemperatureTracking::default(),
        section_layout,
        save_section_layout: settings_store::save_section_layout,
        section_drag: None,
        drop_target: None,
        keyboard_reorder: None,
        saved_placement,
        placement_load_error,
        elevated,
        profile,
        handoff_child,
        startup_action,
        handoff_pending: false,
        handoff_hidden: false,
        handoff_target: handoff_child.then_some(settings.run_as),
        handoff_cancelled: Arc::new(AtomicBool::new(false)),
        handoff_committed: Arc::new(AtomicBool::new(false)),
        dark,
        dpi: 96,
        resources: None,
        hints: Hints::default(),
        scroll: 0,
        content_height: 0,
        live_span: Cell::new((0, 0)),
        scrollbar: (0, 0, 0),
        scrollbar_window: null_mut(),
        menu_popup: null_mut(),
        open_menu: None,
        bar_hot: None,
        footer_hot: false,
        footer_link_focused: false,
        copy_feedback: None,
        tray_icon: null_mut(),
        taskbar_created: 0,
        release_status: Arc::new(Mutex::new(release_check::ReleaseStatus::NeverChecked)),
        release_check_pending: false,
        release_last_checked: None,
    });
    let class_name = wide(WINDOW_CLASS);
    let title = wide(WINDOW_TITLE);
    // SAFETY: a null module name returns the handle of this executable.
    let instance = unsafe { GetModuleHandleW(null()) };
    if !register_dashboard(&class_name, instance) || !menu_window::register() {
        return 1;
    }

    let hwnd = create_dashboard(&class_name, &title, instance, app);
    if hwnd.is_null() {
        return 1;
    }
    let version = wide(&version_name(env!("CARGO_PKG_VERSION")));
    // SAFETY: the name is terminated and the non-null value is an opaque
    // marker, not a dereferenced pointer. The window belongs to this thread.
    if unsafe { SetPropW(hwnd, version.as_ptr(), std::ptr::without_provenance_mut(1)) } == 0 {
        // SAFETY: retrieve the failed call's error before destroying the window.
        let error = unsafe { GetLastError() };
        show_startup_error(&format!(
            "Hardware Info could not identify its window (Windows error {error})."
        ));
        // SAFETY: this thread owns the newly created window.
        unsafe { DestroyWindow(hwnd) };
        return 1;
    }
    place_dashboard(hwnd);
    apply_title_bar_theme(hwnd, dark);
    if let Err(error) = start_dashboard_worker(hwnd, &shared, logical_processors, sampling_loop) {
        show_startup_error(&format!("Hardware Info could not start sampling: {error}"));
        // SAFETY: hwnd belongs to this thread and the worker did not start.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd) };
        return 1;
    }
    if !activate_dashboard(hwnd, startup_action, settings) {
        return 1;
    }
    message_loop()
}

fn prepare_startup(
    elevated: Option<bool>,
    profile: Option<&elevation::UserProfile>,
    arguments: &[OsString],
    load_settings: fn(usize) -> Result<Settings, u32>,
    load_placement: fn(usize) -> Result<Option<SavedPlacement>, u32>,
) -> Result<StartupPlan, StartupFailure> {
    if elevated == Some(true) && profile.is_none() {
        return Err(StartupFailure::ProfileUnavailable);
    }
    let token = profile.map_or(0, elevation::UserProfile::impersonation_handle);
    let stored_settings = load_settings(token).map_err(StartupFailure::SettingsRead)?;
    let (saved_placement, placement_load_error) = match load_placement(token) {
        Ok(placement) => (placement, None),
        Err(error) => (None, Some(error)),
    };
    let (settings, action) = startup_settings(arguments, stored_settings, elevated)
        .ok_or(StartupFailure::InvalidHandoffPrivilege)?;
    Ok(StartupPlan {
        settings,
        action,
        saved_placement,
        placement_load_error,
    })
}

fn register_dashboard(class_name: &[u16], instance: HINSTANCE) -> bool {
    // SAFETY: WNDCLASSEXW is plain data; every used field is set below.
    let mut class: WNDCLASSEXW = unsafe { zeroed() };
    class.cbSize = size_of::<WNDCLASSEXW>() as u32;
    class.style = CS_HREDRAW | CS_VREDRAW;
    class.lpfnWndProc = Some(window_proc);
    class.hInstance = instance;
    // The icons live as long as the window class, which is the whole run, so
    // they are not freed.
    // SAFETY: plain queries with no pointer arguments.
    let (large, small) = unsafe { (GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CXSMICON)) };
    class.hIcon = app_icon(large);
    class.hIconSm = app_icon(small);
    // SAFETY: loads a shared system cursor; no ownership is transferred.
    class.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
    class.lpszClassName = class_name.as_ptr();
    // SAFETY: `class` is fully initialized and `class_name` outlives the call.
    unsafe { RegisterClassExW(&class) != 0 }
}

fn start_dashboard_worker(
    hwnd: HWND,
    shared: &Arc<Shared>,
    logical_processors: u32,
    run_worker: fn(usize, &Shared, u32),
) -> std::io::Result<()> {
    let hwnd_value = hwnd as usize;
    let worker_shared = Arc::clone(shared);
    let spawned = thread::Builder::new()
        .name("sampler".into())
        .stack_size(256 * 1024)
        .spawn(move || run_worker(hwnd_value, &worker_shared, logical_processors));
    attach_dashboard_worker(hwnd, spawned)
}

fn attach_dashboard_worker(
    hwnd: HWND,
    spawned: std::io::Result<thread::JoinHandle<()>>,
) -> std::io::Result<()> {
    let handle = spawned?;
    if let Some(app) = app_from_window(hwnd) {
        app.worker = Some(handle.thread().clone());
    }
    Ok(())
}

fn checked_date() -> Option<String> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let days = seconds / 86_400;
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

fn start_release_check(hwnd: HWND, app: &mut App) {
    if app.release_check_pending || !app.settings.release_check.is_enabled() {
        return;
    }
    app.release_check_pending = true;
    app.footer_hot = false;
    app.footer_link_focused = false;
    *app.release_status
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = release_check::ReleaseStatus::Checking;
    app.release_last_checked = checked_date();
    let status: Arc<Mutex<release_check::ReleaseStatus>> = Arc::clone(&app.release_status);
    let mode = app.settings.release_check;
    let owner = hwnd as usize;
    thread::spawn(move || {
        let result = release_check::check(env!("CARGO_PKG_VERSION"), mode);
        let result = match result {
            Ok(result) => result,
            Err(error) => release_check::ReleaseStatus::Failed(error),
        };
        *status.lock().unwrap_or_else(PoisonError::into_inner) = result;
        // SAFETY: owner is the live window handle that started this check.
        unsafe { PostMessageW(owner as HWND, WM_RELEASE_RESULT, 0, 0) };
    });
}

fn activate_dashboard(hwnd: HWND, startup_action: StartupAction, settings: Settings) -> bool {
    match startup_action {
        StartupAction::WaitForHiddenCommit => {
            // SAFETY: the coordinator verifies this hidden child before commit.
            if unsafe { SetTimer(hwnd, HANDOFF_TIMER_ID, HANDOFF_CHILD_TIMEOUT_MS, None) } == 0 {
                // SAFETY: destroying the uncommitted hidden window releases App.
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd) };
                return false;
            }
        }
        StartupAction::StartHiddenHandoff => {
            if let Some(app) = app_from_window(hwnd) {
                begin_handoff(hwnd, app, settings, false);
            }
        }
        StartupAction::Show | StartupAction::ShowWithPrivilegeError => {
            show_dashboard(hwnd);
            if startup_action == StartupAction::ShowWithPrivilegeError {
                show_startup_error(
                    "Windows could not determine Hardware Info's active privilege level. \
                     The window remains open and no restart was attempted.",
                );
            }
        }
    }

    true
}

fn startup_settings(
    arguments: &[OsString],
    stored: Settings,
    elevated: Option<bool>,
) -> Option<(Settings, StartupAction)> {
    #[cfg(feature = "microsoft-store")]
    {
        let _ = (arguments, elevated);
        Some((
            Settings {
                run_as: RunAs::StandardUser,
                ..stored
            },
            StartupAction::from_transition(TransitionDecision::AlreadyActive),
        ))
    }
    #[cfg(not(feature = "microsoft-store"))]
    {
        let request = match arguments {
            [argument] => argument.to_str().and_then(handoff::parse_argument),
            _ => None,
        };
        let settings = request.map_or(stored, |request| request.settings);
        let child = request.is_some();
        if child && !elevated.is_some_and(|active| settings.run_as.is_active(active)) {
            return None;
        }
        let action =
            StartupAction::from_transition(transition_decision(settings.run_as, elevated, child));
        Some((settings, action))
    }
}

fn message_loop() -> i32 {
    // SAFETY: MSG is plain data; GetMessageW fills it.
    let mut message: MSG = unsafe { zeroed() };
    loop {
        // SAFETY: standard message loop on the thread that created the window.
        match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
            -1 => {
                show_startup_error("Windows could not read the Hardware Info message queue.");
                return 1;
            }
            0 => return message.wParam as i32,
            _ => {}
        }
        // SAFETY: `message` was just filled by GetMessageW.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn create_dashboard(class_name: &[u16], title: &[u16], instance: HINSTANCE, app: Box<App>) -> HWND {
    let mut state = Some(app);
    // SAFETY: callers supply terminated strings. The registered procedure
    // takes the App from the slot in WM_NCCREATE; the slot lives through the call.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            START_WIDTH,
            START_HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            (&raw mut state).cast(),
        )
    };
    if hwnd.is_null() {
        return hwnd;
    }
    let class = wide("SCROLLBAR");
    // SAFETY: the class name is terminated, and the child belongs to this live
    // window and is destroyed by Windows with its parent.
    let scrollbar = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | SBS_VERT as u32,
            0,
            0,
            0,
            0,
            hwnd,
            null_mut(),
            instance,
            null(),
        )
    };
    if scrollbar.is_null() {
        // SAFETY: the newly created parent belongs to this thread.
        unsafe { DestroyWindow(hwnd) };
        return null_mut();
    }
    if let Some(app) = app_from_window(hwnd) {
        app.scrollbar_window = scrollbar;
    }
    sync_scrollbar(hwnd);
    hwnd
}

fn place_dashboard(hwnd: HWND) {
    let taskbar_created = tray::taskbar_created_message(hwnd);
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    app.taskbar_created = taskbar_created;
    // The first move can change DPI synchronously. Fit the saved size again
    // using the target monitor's DPI, without holding App across either move.
    let passes = if app.saved_placement.is_some() { 2 } else { 1 };
    for _ in 0..passes {
        let Some(app) = app_from_window(hwnd) else {
            return;
        };
        let (x, y, width, height, content) = initial_placement(app);
        app.content_height = content;
        // SAFETY: repositions the live window on its creating thread.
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
    }
    let mut client = RECT::default();
    // SAFETY: the window is live and `client` is writable.
    if unsafe { GetClientRect(hwnd, &mut client) } != 0
        && let Some(app) = app_from_window(hwnd)
    {
        app.content_height =
            measure_content(app, content_width(client.right - client.left, app.dpi));
    }
}

mod dxcore_reader {
    use std::ffi::c_void;
    use std::ptr::{NonNull, null_mut};
    use std::time::Instant;

    use hardware_info::device::clean_text;
    use windows_sys::core::GUID;

    use crate::dxcore::{self, Adapter, Engine, HardwareType, MemoryUsage, PhysicalAdapter};

    type HResult = i32;

    const IID_FACTORY: GUID = GUID {
        data1: 0x78ee_5945,
        data2: 0xc36e,
        data3: 0x4b13,
        data4: [0xa6, 0x69, 0x00, 0x5d, 0xd1, 0x1c, 0x0f, 0x06],
    };
    const IID_ADAPTER_LIST: GUID = GUID {
        data1: 0x526c_7776,
        data2: 0x40e9,
        data3: 0x459b,
        data4: [0xb7, 0x11, 0xf3, 0x2a, 0xd7, 0x6d, 0xfc, 0x28],
    };
    const IID_ADAPTER: GUID = GUID {
        data1: 0xf0db_4c7f,
        data2: 0xfe5a,
        data3: 0x42a2,
        data4: [0xbd, 0x62, 0xf2, 0xa6, 0xcf, 0x6f, 0xc8, 0x3e],
    };
    const IID_ADAPTER1: GUID = GUID {
        data1: 0xa078_3366,
        data2: 0xcfa3,
        data3: 0x43be,
        data4: [0x9d, 0x79, 0x55, 0xb2, 0xda, 0x97, 0xc6, 0x3c],
    };
    const ATTRIBUTE_GPU: GUID = GUID {
        data1: 0xb69e_b219,
        data2: 0x3ded,
        data3: 0x4464,
        data4: [0x97, 0x9f, 0xa0, 0x0b, 0xd4, 0x68, 0x70, 0x06],
    };
    const ATTRIBUTE_NPU: GUID = GUID {
        data1: 0xd461_40c4,
        data2: 0xadd7,
        data3: 0x451b,
        data4: [0x9e, 0x56, 0x06, 0xfe, 0x8c, 0x3b, 0x58, 0xed],
    };

    const PROPERTY_DRIVER_DESCRIPTION: u32 = 2;
    const PROPERTY_DEDICATED_MEMORY: u32 = 7;
    const PROPERTY_SHARED_MEMORY: u32 = 9;
    const PROPERTY_IS_INTEGRATED: u32 = 12;
    const PROPERTY_PHYSICAL_ADAPTER_COUNT: u32 = 15;
    const PROPERTY_ENGINE_COUNT: u32 = 16;
    const STATE_MEMORY_USAGE: u32 = 2;
    const STATE_ENGINE_RUNNING_TIME: u32 = 4;
    const STATE_TEMPERATURE: u32 = 6;
    const STATE_ENGINE_FREQUENCY: u32 = 9;
    const STATE_MEMORY_FREQUENCY: u32 = 10;

    const MAX_PHYSICAL_ADAPTERS: u32 = 8;
    const MAX_ENGINES: u32 = 128;
    const MAX_PROPERTY_BYTES: usize = 4096;

    #[link(name = "dxcore")]
    unsafe extern "system" {
        fn DXCoreCreateAdapterFactory(riid: *const GUID, factory: *mut *mut c_void) -> HResult;
    }

    #[repr(C)]
    struct Unknown {
        vtable: *const UnknownVtable,
    }

    #[repr(C)]
    struct UnknownVtable {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HResult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
    }

    #[repr(C)]
    struct Factory {
        vtable: *const FactoryVtable,
    }

    #[repr(C)]
    struct FactoryVtable {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HResult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        create_adapter_list: unsafe extern "system" fn(
            *mut Factory,
            u32,
            *const GUID,
            *const GUID,
            *mut *mut c_void,
        ) -> HResult,
    }

    #[repr(C)]
    struct AdapterList {
        vtable: *const AdapterListVtable,
    }

    #[repr(C)]
    struct AdapterListVtable {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HResult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_adapter: unsafe extern "system" fn(
            *mut AdapterList,
            u32,
            *const GUID,
            *mut *mut c_void,
        ) -> HResult,
        get_adapter_count: unsafe extern "system" fn(*mut AdapterList) -> u32,
    }

    #[repr(C)]
    struct AdapterInterface {
        vtable: *const AdapterVtable,
    }

    #[repr(C)]
    struct AdapterInterface1 {
        vtable: *const Adapter1Vtable,
    }

    #[repr(C)]
    struct AdapterVtable {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HResult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        is_valid: unsafe extern "system" fn(*mut AdapterInterface) -> bool,
        is_attribute_supported:
            unsafe extern "system" fn(*mut AdapterInterface, *const GUID) -> bool,
        is_property_supported: unsafe extern "system" fn(*mut AdapterInterface, u32) -> bool,
        get_property:
            unsafe extern "system" fn(*mut AdapterInterface, u32, usize, *mut c_void) -> HResult,
        get_property_size:
            unsafe extern "system" fn(*mut AdapterInterface, u32, *mut usize) -> HResult,
        is_query_state_supported: unsafe extern "system" fn(*mut AdapterInterface, u32) -> bool,
        query_state: unsafe extern "system" fn(
            *mut AdapterInterface,
            u32,
            usize,
            *const c_void,
            usize,
            *mut c_void,
        ) -> HResult,
        is_set_state_supported: unsafe extern "system" fn(*mut AdapterInterface, u32) -> bool,
        set_state: unsafe extern "system" fn(
            *mut AdapterInterface,
            u32,
            usize,
            *const c_void,
            usize,
            *const c_void,
        ) -> HResult,
        get_factory: unsafe extern "system" fn(
            *mut AdapterInterface,
            *const GUID,
            *mut *mut c_void,
        ) -> HResult,
    }

    #[repr(C)]
    struct Adapter1Vtable {
        base: AdapterVtable,
        get_property_with_input: unsafe extern "system" fn(
            *mut AdapterInterface1,
            u32,
            usize,
            *const c_void,
            usize,
            *mut c_void,
        ) -> HResult,
    }

    struct ComPtr<T> {
        raw: NonNull<T>,
    }

    impl<T> ComPtr<T> {
        fn from_raw(raw: *mut T) -> Option<Self> {
            NonNull::new(raw).map(|raw| Self { raw })
        }

        fn as_ptr(&self) -> *mut T {
            self.raw.as_ptr()
        }
    }

    impl<T> Drop for ComPtr<T> {
        fn drop(&mut self) {
            let unknown = self.raw.as_ptr().cast::<Unknown>();
            // SAFETY: each pointer is a live COM interface and its first
            // three vtable slots implement IUnknown.
            let vtable = unsafe { (*unknown).vtable };
            if !vtable.is_null() {
                // SAFETY: this reference is released exactly once while its
                // COM interface pointer and IUnknown vtable remain valid.
                unsafe { ((*vtable).release)(unknown.cast()) };
            }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct MemoryQueryInput {
        physical_adapter_index: u32,
        memory_type: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct MemoryQueryOutput {
        committed: u64,
        resident: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct EngineIndex {
        physical_adapter_index: u32,
        engine_index: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FrequencyQueryOutput {
        frequency: u64,
        max_frequency: u64,
        max_overclocked_frequency: u64,
    }

    struct NativeAdapter {
        interface: ComPtr<AdapterInterface>,
        hardware_type: HardwareType,
        index: u32,
        driver_description: Option<String>,
        integrated: Option<bool>,
        dedicated_memory_bytes: Option<u64>,
        shared_memory_bytes: Option<u64>,
        physical_adapter_count: Option<u32>,
        engine_counts: Vec<Option<u32>>,
        supports_memory: bool,
        supports_engine_time: bool,
        supports_temperature: bool,
        supports_engine_frequency: bool,
        supports_memory_frequency: bool,
        previous_engine_times: Vec<Vec<Option<u64>>>,
    }

    impl NativeAdapter {
        fn new(
            interface: ComPtr<AdapterInterface>,
            hardware_type: HardwareType,
            index: u32,
        ) -> Option<Self> {
            // SAFETY: `interface` owns a live IDXCoreAdapter reference and
            // `is_valid` is the first method after IUnknown in its vtable.
            let is_valid =
                unsafe { ((*(*interface.as_ptr()).vtable).is_valid)(interface.as_ptr()) };
            if !is_valid {
                return None;
            }

            let physical_adapter_count =
                read_property::<u32>(&interface, PROPERTY_PHYSICAL_ADAPTER_COUNT)
                    .filter(|count| (1..=MAX_PHYSICAL_ADAPTERS).contains(count));
            let interface1 = query_adapter1(&interface);
            let engine_counts: Vec<_> = (0..physical_adapter_count.unwrap_or(0))
                .map(|index| {
                    interface1
                        .as_ref()
                        .and_then(|adapter| {
                            read_property_with_input(adapter, PROPERTY_ENGINE_COUNT, &index)
                        })
                        .filter(|count: &u32| *count <= MAX_ENGINES)
                })
                .collect();

            Some(Self {
                driver_description: read_property_bytes(&interface, PROPERTY_DRIVER_DESCRIPTION)
                    .and_then(|bytes| {
                        let end = bytes
                            .iter()
                            .position(|byte| *byte == 0)
                            .unwrap_or(bytes.len());
                        std::str::from_utf8(&bytes[..end]).ok().and_then(clean_text)
                    }),
                integrated: read_property(&interface, PROPERTY_IS_INTEGRATED),
                dedicated_memory_bytes: read_property(&interface, PROPERTY_DEDICATED_MEMORY),
                shared_memory_bytes: read_property(&interface, PROPERTY_SHARED_MEMORY),
                previous_engine_times: engine_counts
                    .iter()
                    .map(|count| vec![None; count.unwrap_or(0) as usize])
                    .collect(),
                supports_memory: query_state_supported(&interface, STATE_MEMORY_USAGE),
                supports_engine_time: query_state_supported(&interface, STATE_ENGINE_RUNNING_TIME),
                supports_temperature: query_state_supported(&interface, STATE_TEMPERATURE),
                supports_engine_frequency: query_state_supported(
                    &interface,
                    STATE_ENGINE_FREQUENCY,
                ),
                supports_memory_frequency: query_state_supported(
                    &interface,
                    STATE_MEMORY_FREQUENCY,
                ),
                interface,
                hardware_type,
                index,
                physical_adapter_count,
                engine_counts,
            })
        }

        fn sample(&mut self, elapsed_microseconds: u128) -> Adapter {
            // SAFETY: the owned adapter remains live for this call; DXCore
            // reports false after the adapter becomes invalid.
            let valid =
                unsafe { ((*(*self.interface.as_ptr()).vtable).is_valid)(self.interface.as_ptr()) };
            let physical_count = if valid {
                self.physical_adapter_count.unwrap_or(0)
            } else {
                0
            };
            let mut physical = Vec::new();
            for physical_index in 0..physical_count {
                let temperature_celsius = query_state::<_, f32>(
                    &self.interface,
                    STATE_TEMPERATURE,
                    &physical_index,
                    self.supports_temperature,
                )
                .and_then(dxcore::plausible_temperature);
                let dedicated_memory = self.memory_usage(physical_index, 0);
                let shared_memory = self.memory_usage(physical_index, 1);
                let engine_count = self.engine_counts[physical_index as usize];
                let engines = self.engines(physical_index, engine_count, elapsed_microseconds);
                let memory_frequency_hertz = query_state::<_, FrequencyQueryOutput>(
                    &self.interface,
                    STATE_MEMORY_FREQUENCY,
                    &physical_index,
                    self.supports_memory_frequency,
                )
                .and_then(|frequency| (frequency.frequency > 0).then_some(frequency.frequency));
                physical.push(PhysicalAdapter {
                    index: physical_index,
                    engine_count,
                    temperature_celsius,
                    dedicated_memory,
                    shared_memory,
                    memory_frequency_hertz,
                    engines,
                });
            }
            Adapter {
                hardware_type: self.hardware_type,
                index: self.index,
                driver_description: self.driver_description.clone(),
                integrated: self.integrated,
                dedicated_memory_bytes: self.dedicated_memory_bytes,
                shared_memory_bytes: self.shared_memory_bytes,
                physical,
            }
        }

        fn memory_usage(
            &self,
            physical_adapter_index: u32,
            memory_type: u32,
        ) -> Option<MemoryUsage> {
            let input = MemoryQueryInput {
                physical_adapter_index,
                memory_type,
            };
            query_state::<_, MemoryQueryOutput>(
                &self.interface,
                STATE_MEMORY_USAGE,
                &input,
                self.supports_memory,
            )
            .map(|usage| MemoryUsage {
                committed_bytes: usage.committed,
                resident_bytes: usage.resident,
            })
        }

        fn engines(
            &mut self,
            physical_adapter_index: u32,
            engine_count: Option<u32>,
            elapsed_microseconds: u128,
        ) -> Vec<Engine> {
            let Some(engine_count) = engine_count else {
                return Vec::new();
            };
            let mut engines = Vec::with_capacity(engine_count as usize);
            for engine_index in 0..engine_count {
                let input = EngineIndex {
                    physical_adapter_index,
                    engine_index,
                };
                let counter = query_state::<_, u64>(
                    &self.interface,
                    STATE_ENGINE_RUNNING_TIME,
                    &input,
                    self.supports_engine_time,
                );
                let previous = &mut self.previous_engine_times[physical_adapter_index as usize]
                    [engine_index as usize];
                let previous_value = std::mem::replace(previous, counter);
                let utilization_percent = counter.and_then(|current| {
                    dxcore::utilization_percent(previous_value, current, elapsed_microseconds)
                });
                let frequency_hertz = query_state::<_, FrequencyQueryOutput>(
                    &self.interface,
                    STATE_ENGINE_FREQUENCY,
                    &input,
                    self.supports_engine_frequency,
                )
                .and_then(|frequency| (frequency.frequency > 0).then_some(frequency.frequency));
                engines.push(Engine {
                    index: engine_index,
                    utilization_percent,
                    frequency_hertz,
                });
            }
            engines
        }
    }

    pub(super) struct Reader {
        adapters: Vec<NativeAdapter>,
        last_sample: Option<Instant>,
    }

    impl Reader {
        pub(super) fn new() -> Option<Self> {
            let mut raw_factory = null_mut();
            // SAFETY: `IID_FACTORY` is the documented IDXCoreAdapterFactory
            // IID, and `raw_factory` is a writable interface out-pointer.
            let result = unsafe { DXCoreCreateAdapterFactory(&IID_FACTORY, &mut raw_factory) };
            if result < 0 {
                return None;
            }
            let factory = ComPtr::from_raw(raw_factory.cast::<Factory>())?;
            let mut adapters = enumerate(&factory, &ATTRIBUTE_GPU, HardwareType::Gpu);
            adapters.extend(enumerate(&factory, &ATTRIBUTE_NPU, HardwareType::Npu));
            Some(Self {
                adapters,
                last_sample: None,
            })
        }

        pub(super) fn sample(&mut self) -> dxcore::Snapshot {
            let now = Instant::now();
            let elapsed_microseconds = self
                .last_sample
                .replace(now)
                .map_or(0, |previous| now.duration_since(previous).as_micros());
            dxcore::Snapshot {
                adapters: self
                    .adapters
                    .iter_mut()
                    .map(|adapter| adapter.sample(elapsed_microseconds))
                    .collect(),
            }
        }
    }

    fn enumerate(
        factory: &ComPtr<Factory>,
        attribute: &GUID,
        hardware_type: HardwareType,
    ) -> Vec<NativeAdapter> {
        let mut raw_list = null_mut();
        // SAFETY: the factory is live, both GUIDs are valid, and `raw_list`
        // is a writable out-pointer for the returned adapter-list interface.
        let result = unsafe {
            ((*(*factory.as_ptr()).vtable).create_adapter_list)(
                factory.as_ptr(),
                1,
                attribute,
                &IID_ADAPTER_LIST,
                &mut raw_list,
            )
        };
        if result < 0 {
            return Vec::new();
        }
        let Some(list) = ComPtr::from_raw(raw_list.cast::<AdapterList>()) else {
            return Vec::new();
        };
        // SAFETY: `list` owns a live IDXCoreAdapterList; this method takes no
        // pointers other than its valid interface receiver.
        let count = unsafe { ((*(*list.as_ptr()).vtable).get_adapter_count)(list.as_ptr()) };
        let mut adapters = Vec::new();
        for index in 0..count {
            let mut raw_adapter = null_mut();
            // SAFETY: `list` remains live, the IID requests IDXCoreAdapter,
            // and `raw_adapter` is a writable out-pointer.
            let result = unsafe {
                ((*(*list.as_ptr()).vtable).get_adapter)(
                    list.as_ptr(),
                    index,
                    &IID_ADAPTER,
                    &mut raw_adapter,
                )
            };
            if result < 0 {
                continue;
            }
            if let Some(adapter) = ComPtr::from_raw(raw_adapter.cast::<AdapterInterface>())
                && let Some(adapter) = NativeAdapter::new(adapter, hardware_type, index)
            {
                adapters.push(adapter);
            }
        }
        adapters
    }

    fn property_size(adapter: &ComPtr<AdapterInterface>, property: u32) -> Option<usize> {
        // SAFETY: `adapter` owns a live IDXCoreAdapter and `property` is a
        // documented DXCoreAdapterProperty value.
        let supported = unsafe {
            ((*(*adapter.as_ptr()).vtable).is_property_supported)(adapter.as_ptr(), property)
        };
        if !supported {
            return None;
        }
        let mut size = 0usize;
        // SAFETY: `adapter` remains live and `size` is a writable size_t out-pointer.
        let result = unsafe {
            ((*(*adapter.as_ptr()).vtable).get_property_size)(adapter.as_ptr(), property, &mut size)
        };
        (result >= 0).then_some(size)
    }

    fn query_adapter1(adapter: &ComPtr<AdapterInterface>) -> Option<ComPtr<AdapterInterface1>> {
        let mut raw = null_mut();
        // SAFETY: `adapter` owns a live IDXCoreAdapter and `raw` is a
        // writable out-pointer for the requested IDXCoreAdapter1 interface.
        let result = unsafe {
            ((*(*adapter.as_ptr()).vtable).query_interface)(
                adapter.as_ptr().cast(),
                &IID_ADAPTER1,
                &mut raw,
            )
        };
        (result >= 0)
            .then(|| ComPtr::from_raw(raw.cast()))
            .flatten()
    }

    fn read_property<T: Copy + Default>(
        adapter: &ComPtr<AdapterInterface>,
        property: u32,
    ) -> Option<T> {
        if property_size(adapter, property)? != std::mem::size_of::<T>() {
            return None;
        }
        let mut value = T::default();
        // SAFETY: the adapter and property were validated above, and `value`
        // is writable for exactly the property size reported by DXCore.
        let result = unsafe {
            ((*(*adapter.as_ptr()).vtable).get_property)(
                adapter.as_ptr(),
                property,
                std::mem::size_of::<T>(),
                (&mut value as *mut T).cast(),
            )
        };
        (result >= 0).then_some(value)
    }

    fn read_property_with_input<I, T: Copy + Default>(
        adapter: &ComPtr<AdapterInterface1>,
        property: u32,
        input: &I,
    ) -> Option<T> {
        // SAFETY: `adapter` owns a live IDXCoreAdapter1 interface.
        let vtable = unsafe { (*adapter.as_ptr()).vtable };
        // SAFETY: the base vtable is shared by IDXCoreAdapter1, and
        // `property` is the documented AdapterEngineCount property.
        let supported =
            unsafe { ((*vtable).base.is_property_supported)(adapter.as_ptr().cast(), property) };
        if !supported {
            return None;
        }
        let mut value = T::default();
        // SAFETY: `input` and `value` are initialized repr(C) values with
        // sizes matching AdapterEngineCount's query contract.
        let result = unsafe {
            ((*vtable).get_property_with_input)(
                adapter.as_ptr(),
                property,
                std::mem::size_of::<I>(),
                (input as *const I).cast(),
                std::mem::size_of::<T>(),
                (&mut value as *mut T).cast(),
            )
        };
        (result >= 0).then_some(value)
    }

    fn read_property_bytes(adapter: &ComPtr<AdapterInterface>, property: u32) -> Option<Vec<u8>> {
        let size = property_size(adapter, property)?;
        if !(1..=MAX_PROPERTY_BYTES).contains(&size) {
            return None;
        }
        let mut value = vec![0u8; size];
        // SAFETY: `value` has the exact bounded size reported by DXCore and
        // remains writable for the duration of the call.
        let result = unsafe {
            ((*(*adapter.as_ptr()).vtable).get_property)(
                adapter.as_ptr(),
                property,
                value.len(),
                value.as_mut_ptr().cast(),
            )
        };
        (result >= 0).then_some(value)
    }

    fn query_state_supported(adapter: &ComPtr<AdapterInterface>, state: u32) -> bool {
        // SAFETY: `adapter` owns a live IDXCoreAdapter and `state` is a
        // documented DXCoreAdapterState value.
        unsafe { ((*(*adapter.as_ptr()).vtable).is_query_state_supported)(adapter.as_ptr(), state) }
    }

    fn query_state<I, O: Copy + Default>(
        adapter: &ComPtr<AdapterInterface>,
        state: u32,
        input: &I,
        supported: bool,
    ) -> Option<O> {
        if !supported {
            return None;
        }
        let mut output = O::default();
        // SAFETY: `input` and `output` are initialized repr(C) values with
        // sizes matching their DXCore query contracts; the adapter owns the
        // interface and the state was checked for support.
        let result = unsafe {
            ((*(*adapter.as_ptr()).vtable).query_state)(
                adapter.as_ptr(),
                state,
                std::mem::size_of::<I>(),
                (input as *const I).cast(),
                std::mem::size_of::<O>(),
                (&mut output as *mut O).cast(),
            )
        };
        (result >= 0).then_some(output)
    }
}

fn sampling_loop(hwnd: usize, shared: &Shared, logical_processors: u32) {
    // Created here because the sensor handles must stay on one thread.
    let mut sampler = Sampler::new();
    let mut dxcore = dxcore_reader::Reader::new();
    sample_on_worker(
        hwnd,
        shared,
        logical_processors,
        || {
            (
                sampler.sample(),
                dxcore
                    .as_mut()
                    .map_or_else(dxcore::Snapshot::default, dxcore_reader::Reader::sample),
            )
        },
        storage::read,
    );
}

fn sample_on_worker(
    hwnd: usize,
    shared: &Shared,
    logical_processors: u32,
    sample: impl FnMut() -> (Snapshot, dxcore::Snapshot),
    read_storage: impl FnMut() -> StorageSnapshot,
) {
    sampling::run(shared, logical_processors, sample, read_storage, || {
        // SAFETY: posting to a window that may already be gone is harmless.
        unsafe { PostMessageW(hwnd as HWND, WM_APP_SAMPLE, 0, 0) };
    });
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

/// Palette colors the drop-downs are drawn in.
fn menu_colors(palette: &Palette) -> menu_window::Colors {
    menu_window::Colors {
        background: palette.card,
        border: palette.border,
        text: palette.text,
        muted: palette.muted,
        hover: palette.track,
        link: palette.cool,
    }
}

/// Opens the drop-down of `menu` under its bar item, or closes it if it is
/// already open. Another menu's drop-down is replaced. Fetches the `App`
/// itself, in steps, because opening the drop-down changes the mouse capture,
/// which re-enters the window procedure.
fn toggle_menu(hwnd: HWND, menu: BarMenu, from_keyboard: bool) {
    toggle_menu_with(hwnd, menu, from_keyboard, menu_window::open);
}

type OpenPopup =
    fn(HWND, (i32, i32), Vec<menu::Entry>, i32, menu_window::Colors, u32, bool) -> HWND;

fn toggle_menu_with(hwnd: HWND, menu: BarMenu, from_keyboard: bool, open: OpenPopup) {
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    app.hints.dismiss();
    if !app.menu_popup.is_null() {
        let was_open = app.open_menu;
        menu_window::close(app.menu_popup);
        let Some(app) = app_from_window(hwnd) else {
            return;
        };
        app.menu_popup = null_mut();
        app.open_menu = None;
        invalidate(hwnd);
        if was_open == Some(menu) {
            return;
        }
    }
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    let item = menu::bar_item(menu, |value| scale(value, app.dpi));
    let mut anchor = POINT {
        x: item.left,
        y: scale(menu::BAR_HEIGHT, app.dpi),
    };
    let entries = if menu == BarMenu::About {
        let status = app
            .release_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        menu::about_entries_with_status(
            &status,
            app.release_last_checked.as_deref(),
            app.settings.release_check,
        )
    } else {
        menu.entries_with_tracking(&app.settings, app.temperature_tracking.enabled())
    };
    let (colors, dpi) = (menu_colors(app.palette()), app.dpi);
    // SAFETY: `anchor` is a valid in/out POINT and `hwnd` is a live window.
    unsafe { ClientToScreen(hwnd, &mut anchor) };
    let popup = open(
        hwnd,
        (anchor.x, anchor.y),
        entries,
        menu.popup_width(),
        colors,
        dpi,
        from_keyboard,
    );
    if let Some(app) = app_from_window(hwnd) {
        app.menu_popup = popup;
        app.open_menu = (!popup.is_null()).then_some(menu);
    }
    invalidate(hwnd);
}

fn menu_bar_mouse_move(hwnd: HWND, x: i32, y: i32) {
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    let hot = menu::bar_menu_at(x, y, |value| scale(value, app.dpi));
    let over_content = y >= scale(menu::BAR_HEIGHT, app.dpi) && app.menu_popup.is_null();
    let hint_changed = app.hints.hover(over_content.then_some((x, y)));
    if hot != app.bar_hot || hint_changed {
        app.bar_hot = hot;
        invalidate(hwnd);
        if hot.is_some() || app.hints.open.is_some() {
            track_mouse_leave(hwnd);
        }
    }
}

fn refresh_about_menu(hwnd: HWND) {
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    if app.open_menu != Some(BarMenu::About) || app.menu_popup.is_null() {
        return;
    }
    let status = app
        .release_status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let entries = menu::about_entries_with_status(
        &status,
        app.release_last_checked.as_deref(),
        app.settings.release_check,
    );
    let mut anchor = POINT {
        x: menu::bar_item(BarMenu::About, |value| scale(value, app.dpi)).left,
        y: scale(menu::BAR_HEIGHT, app.dpi),
    };
    let popup = app.menu_popup;
    let colors = menu_colors(app.palette());
    // SAFETY: hwnd is live and anchor is a writable point.
    if unsafe { ClientToScreen(hwnd, &mut anchor) } == 0
        || !menu_window::update(
            popup,
            (anchor.x, anchor.y),
            entries,
            BarMenu::About.popup_width(),
            colors,
        )
    {
        menu_window::close(popup);
        let title = wide("Hardware Info");
        let text = wide("Could not update the About menu. Reopen it to see the release status.");
        // SAFETY: hwnd is live and both strings remain valid for the dialog.
        unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
    }
}

fn refresh_settings_menu(hwnd: HWND) {
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    if app.open_menu != Some(BarMenu::Settings) || app.menu_popup.is_null() {
        return;
    }
    let mut anchor = POINT {
        x: menu::bar_item(BarMenu::Settings, |value| scale(value, app.dpi)).left,
        y: scale(menu::BAR_HEIGHT, app.dpi),
    };
    let popup = app.menu_popup;
    let entries =
        menu::settings_entries_with_tracking(&app.settings, app.temperature_tracking.enabled());
    let colors = menu_colors(app.palette());
    // SAFETY: hwnd is live and anchor is a writable point.
    if unsafe { ClientToScreen(hwnd, &mut anchor) } == 0
        || !menu_window::update(
            popup,
            (anchor.x, anchor.y),
            entries,
            BarMenu::Settings.popup_width(),
            colors,
        )
    {
        menu_window::close(popup);
        let title = wide("Hardware Info");
        let text =
            wide("Could not update the Settings menu. Reopen it to see the current settings.");
        // SAFETY: hwnd is live and both strings remain valid for the dialog.
        unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
    }
}

/// Puts `new` into effect and saves it. `reset` removes the saved settings
/// instead of writing the defaults.
fn apply_settings(hwnd: HWND, app: &mut App, new: Settings, reset: bool) {
    let release_capture = apply_settings_with(hwnd, app, new, reset, |profile_token| {
        if reset {
            settings_store::clear(profile_token)
        } else {
            settings_store::save(profile_token, &new)
        }
    });
    release_capture_after_update(release_capture, || {
        // SAFETY: reset cleared the drag state before releasing its capture.
        unsafe { ReleaseCapture() };
    });
}

fn apply_settings_with(
    hwnd: HWND,
    app: &mut App,
    new: Settings,
    reset: bool,
    persist: impl FnOnce(usize) -> Result<(), u32>,
) -> bool {
    #[cfg(feature = "microsoft-store")]
    let new = Settings {
        run_as: RunAs::StandardUser,
        ..new
    };
    let old = app.settings;
    if app.handoff_pending {
        return false;
    }
    if new == old && !reset {
        match transition_decision(new.run_as, app.elevated, false) {
            TransitionDecision::StartHandoff => {
                begin_handoff(hwnd, app, new, false);
            }
            TransitionDecision::PrivilegeUnknown => {
                app.handoff_pending = true;
                app.handoff_target = Some(new.run_as);
                post_handoff_result(hwnd, Err(HandoffError::ActivePrivilegeUnknown));
            }
            TransitionDecision::AlreadyActive | TransitionDecision::HandoffChild => {}
        }
        return false;
    }

    if new.run_as != old.run_as || reset {
        match transition_decision(new.run_as, app.elevated, false) {
            TransitionDecision::StartHandoff => {
                begin_handoff(hwnd, app, new, reset);
                return false;
            }
            TransitionDecision::PrivilegeUnknown => {
                app.handoff_pending = true;
                app.handoff_target = Some(new.run_as);
                post_handoff_result(hwnd, Err(HandoffError::ActivePrivilegeUnknown));
                return false;
            }
            TransitionDecision::AlreadyActive | TransitionDecision::HandoffChild => {}
        }
    }

    let release_capture = if reset { cancel_reordering(app) } else { false };
    if reset {
        app.section_layout = SectionLayout::default();
        app.temperature_tracking.reset();
    }
    app.settings = new;
    if new.unit != old.unit {
        app.rows_dirty.set(true);
    }
    let profile_token = app
        .profile
        .as_ref()
        .map_or(0, elevation::UserProfile::impersonation_handle);
    if let Err(error) = persist(profile_token) {
        // SAFETY: the error is an integer and the message is processed after
        // this settings borrow has ended.
        unsafe { PostMessageW(hwnd, WM_SETTINGS_ERROR, error as usize, 0) };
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
    if new.minimize_to == MinimizeTo::Taskbar && !app.tray_icon.is_null() {
        drop_tray_icon(hwnd);
        show_taskbar_if_hidden(hwnd);
    }
    invalidate(hwnd);
    release_capture
}

fn find_window_for_process(process_id: u32) -> Option<HWND> {
    let class = wide(WINDOW_CLASS);
    let title = wide(WINDOW_TITLE);
    let mut previous = null_mut();
    loop {
        // SAFETY: both filters are NUL-terminated and remain live through the call.
        let window = unsafe { FindWindowExW(null_mut(), previous, class.as_ptr(), title.as_ptr()) };
        if window.is_null() {
            return None;
        }
        let mut owner = 0;
        // SAFETY: `window` is a live HWND returned by FindWindowExW.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == process_id {
            return Some(window);
        }
        previous = window;
    }
}

fn is_window(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    // SAFETY: this is a read-only query on the supplied HWND.
    unsafe { IsWindow(hwnd) != 0 }
}

fn show_startup_error(message: &str) {
    let title = wide("Hardware Info");
    let message = wide(message);
    // SAFETY: both strings are NUL-terminated and live through the dialog.
    unsafe {
        MessageBoxW(
            null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

fn show_settings_error(hwnd: HWND, error: u32) {
    let title = wide("Hardware Info");
    let message = wide(&format!(
        "Hardware Info could not save its settings (Windows error {error}). \
         The choices remain active until this window closes."
    ));
    // SAFETY: both strings are NUL-terminated and live through the dialog.
    unsafe { MessageBoxW(hwnd, message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

fn show_section_layout_error(hwnd: HWND, error: u32) {
    let title = wide("Hardware Info");
    let message = wide(&format!(
        "Hardware Info could not save the section layout (Windows error {error}). \
         The previous saved layout has been restored."
    ));
    // SAFETY: hwnd is live and both strings remain valid for the dialog.
    unsafe { MessageBoxW(hwnd, message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

fn clipboard_last_error() -> u32 {
    // SAFETY: reads the calling thread's error code immediately after a failed Win32 call.
    unsafe { GetLastError() }
}

fn write_clipboard_text(hwnd: HWND, text: &str) -> Result<(), u32> {
    const CF_UNICODETEXT_FORMAT: u32 = 13;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let Some(bytes) = wide.len().checked_mul(size_of::<u16>()) else {
        return Err(ERROR_INVALID_DATA);
    };
    // SAFETY: allocates a movable global-memory block sized for the complete
    // NUL-terminated UTF-16 payload required by CF_UNICODETEXT.
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
    if memory.is_null() {
        return Err(clipboard_last_error());
    }

    // SAFETY: `memory` is a live movable block returned by GlobalAlloc.
    let destination = unsafe { GlobalLock(memory) };
    if destination.is_null() {
        let error = clipboard_last_error();
        // SAFETY: ownership has not been transferred to the clipboard.
        unsafe {
            let _ = GlobalFree(memory);
        }
        return Err(error);
    }
    // SAFETY: the locked block has at least `wide.len()` u16s and both ranges
    // are valid and non-overlapping for the copy.
    unsafe {
        std::ptr::copy_nonoverlapping(wide.as_ptr(), destination.cast::<u16>(), wide.len());
        GlobalUnlock(memory);
    }

    // SAFETY: hwnd is the live owner window for this clipboard operation.
    if unsafe { OpenClipboard(hwnd) } == 0 {
        let error = clipboard_last_error();
        // SAFETY: ownership has not been transferred to the clipboard.
        unsafe {
            let _ = GlobalFree(memory);
        }
        return Err(error);
    }

    // SAFETY: the clipboard is open and owned by this live window.
    if unsafe { EmptyClipboard() } == 0 {
        let error = clipboard_last_error();
        // SAFETY: closes the clipboard opened above and frees untransferred memory.
        unsafe {
            CloseClipboard();
            let _ = GlobalFree(memory);
        }
        return Err(error);
    }
    // SAFETY: the clipboard is open and `memory` contains movable,
    // NUL-terminated UTF-16 text; success transfers ownership to Windows.
    let data = unsafe { SetClipboardData(CF_UNICODETEXT_FORMAT, memory) };
    if data.is_null() {
        let error = clipboard_last_error();
        // SAFETY: the clipboard is open and ownership was not transferred.
        unsafe {
            CloseClipboard();
            let _ = GlobalFree(memory);
        }
        return Err(error);
    }
    // SAFETY: balances the successful OpenClipboard call.
    if unsafe { CloseClipboard() } == 0 {
        return Err(clipboard_last_error());
    }
    Ok(())
}

fn section_copy_text(app: &App, section: SectionId) -> String {
    let dashboard = app.dashboard_rows();
    let mut retained = None;
    let mut rows = match section {
        SectionId::System => dashboard.system.clone(),
        SectionId::Network => dashboard.network.clone(),
        SectionId::Bluetooth => dashboard.bluetooth.clone(),
        SectionId::Displays => dashboard.displays.clone(),
        SectionId::Mainboard => dashboard.mainboard.clone(),
        SectionId::Power => {
            retained = Some(dashboard.power_visible.clone());
            dashboard.power.clone()
        }
        SectionId::Fans => app
            .snapshot
            .fans
            .iter()
            .filter(|fan| reading_visible(fan.rpm.is_some(), app.settings.show_unavailable))
            .map(|fan| Row {
                label: "",
                value: format!("{}: {}", fan.label, format_rpm(fan.rpm, &dashboard.numbers)),
                missing: fan.rpm.is_none(),
            })
            .collect(),
        SectionId::Temperatures => {
            let mut rows = Vec::new();
            for group in visible_groups(&app.snapshot) {
                let temperatures: Vec<_> = app
                    .snapshot
                    .in_group(group)
                    .filter(|temperature| {
                        reading_visible(
                            temperature.celsius.is_some(),
                            app.settings.show_unavailable,
                        )
                    })
                    .collect();
                if temperatures.is_empty() {
                    continue;
                }
                rows.push(Row::found(group.name(), ""));
                rows.extend(temperatures.into_iter().map(|temperature| Row {
                    label: "",
                    value: format!(
                        "{}: {}",
                        temperature.label,
                        format_temperature(
                            temperature.celsius,
                            app.settings.unit,
                            &dashboard.numbers,
                        )
                    ),
                    missing: temperature.celsius.is_none(),
                }));
            }
            if rows.is_empty() && app.settings.show_unavailable {
                rows.push(Row::missing(
                    "",
                    if app.sampling_pending {
                        "Collecting temperature readings..."
                    } else {
                        "No temperature sensors were found."
                    },
                ));
            }
            rows
        }
        SectionId::Storage => dashboard.storage.clone(),
        SectionId::OpticalDrives => dashboard.optical_drives.clone(),
        SectionId::Processor => dashboard.cpu.clone(),
        SectionId::Graphics => dashboard.graphics.clone(),
        SectionId::NeuralProcessing => dashboard.neural.clone(),
        SectionId::Memory => dashboard.memory.clone(),
        SectionId::App => process_rows(app.process.as_ref(), app.elevated, &dashboard.numbers),
    };
    if section == SectionId::Fans && rows.is_empty() && app.settings.show_unavailable {
        rows.push(Row::missing(
            "",
            if app.sampling_pending {
                "Collecting fan readings..."
            } else {
                "Fan speed unavailable."
            },
        ));
    }
    if app.section_layout.is_collapsed(section) {
        rows.clear();
        retained = None;
    }
    section_clipboard_text(
        section.label(),
        &rows,
        app.settings.show_unavailable,
        retained.as_deref(),
    )
}

#[cfg(test)]
fn copy_section_with(
    app: &App,
    section: SectionId,
    write: impl FnOnce(&str) -> Result<(), u32>,
) -> Result<(), u32> {
    let text = section_copy_text(app, section);
    write(&text)
}

fn copy_section_to_clipboard(hwnd: HWND, section: SectionId) {
    copy_section_to_clipboard_with(hwnd, section, |text| write_clipboard_text(hwnd, text));
}

fn copy_section_to_clipboard_with(
    hwnd: HWND,
    section: SectionId,
    write: impl FnOnce(&str) -> Result<(), u32>,
) {
    // The writer can dispatch messages, so retain only owned text across it.
    let Some(text) = app_from_window(hwnd).map(|app| section_copy_text(app, section)) else {
        return;
    };
    let result = write(&text);
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    app.hints.dismiss();
    app.footer_hot = false;
    app.footer_link_focused = false;
    app.copy_feedback = Some(match result {
        Ok(()) => format!("Copied {} to clipboard", section.label()),
        Err(error) => format!("Could not copy {} (Windows error {error})", section.label()),
    });
    // SAFETY: replaces this window's prior one-shot feedback timer.
    unsafe { KillTimer(hwnd, COPY_FEEDBACK_TIMER_ID) };
    // SAFETY: a short window timer clears only this local status message.
    unsafe {
        SetTimer(
            hwnd,
            COPY_FEEDBACK_TIMER_ID,
            COPY_FEEDBACK_DURATION_MS,
            None,
        )
    };
    invalidate(hwnd);
    if let Err(error) = result {
        // SAFETY: defer the modal error dialog until the current App borrow ends.
        unsafe { PostMessageW(hwnd, WM_COPY_ERROR, error as WPARAM, 0) };
    }
}

fn reorder_status(app: &App) -> Option<String> {
    let reorder = app.keyboard_reorder.as_ref()?;
    let column = app
        .section_layout
        .column(reorder.section)
        .unwrap_or_else(|| reorder.section.default_column());
    let position = app.section_layout.position(reorder.section).unwrap_or(0) + 1;
    let count = app
        .section_layout
        .placements()
        .filter(|placement| placement.column == column)
        .count();
    Some(format!(
        "Reordering {} in the {} (position {position} of {count}). Use arrows to move, Tab to select, Enter to save, or Esc to cancel.",
        reorder.section.label(),
        column.label()
    ))
}

fn persist_section_layout_with(
    app: &mut App,
    previous: SectionLayout,
    persist: impl FnOnce(&SectionLayout) -> Result<(), u32>,
) -> Result<(), u32> {
    if app.section_layout == previous {
        return Ok(());
    }
    if let Err(error) = persist(&app.section_layout) {
        app.section_layout = previous;
        return Err(error);
    }
    Ok(())
}

fn persist_section_layout(hwnd: HWND, app: &mut App, previous: SectionLayout) {
    let profile_token = app
        .profile
        .as_ref()
        .map_or(0, elevation::UserProfile::impersonation_handle);
    let save_section_layout = app.save_section_layout;
    if let Err(error) = persist_section_layout_with(app, previous, |layout| {
        save_section_layout(profile_token, layout)
    }) {
        // SAFETY: the error is an integer; display it after returning to the
        // window message loop.
        unsafe { PostMessageW(hwnd, WM_SECTION_LAYOUT_ERROR, error as usize, 0) };
    }
}

/// Clears reordering state and reports whether capture must be released afterward.
fn cancel_reordering(app: &mut App) -> bool {
    if let Some(reorder) = app.keyboard_reorder.take() {
        app.section_layout = reorder.original;
    }
    let had_capture = app.section_drag.take().is_some();
    app.drop_target = None;
    had_capture
}

fn release_capture_after_update(release_capture: bool, release: impl FnOnce()) {
    if release_capture {
        release();
    }
}

/// Finishes the state update before releasing capture, which can synchronously
/// dispatch messages and destroy the window.
fn finish_section_drag(hwnd: HWND, release_capture: impl FnOnce()) {
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    let Some(dragged) = app.section_drag.take() else {
        return;
    };
    let target = app.drop_target.take();
    if let Some(target) = target {
        let previous = app.section_layout.clone();
        if app
            .section_layout
            .move_before(dragged, target.section, target.after)
        {
            persist_section_layout(hwnd, app, previous);
        }
    }
    invalidate(hwnd);
    release_capture_after_update(true, release_capture);
}

fn section_hand_cursor_at(app: &App, point: POINT) -> bool {
    app.section_drag.is_some()
        || app.hints.sections.iter().any(|hit| {
            hit.handle.contains(point.x, point.y) || hit.toggle.contains(point.x, point.y)
        })
        || app
            .hints
            .buttons
            .iter()
            .any(|hint| hint.button.contains(point.x, point.y))
}

type SaveSettings<'a> = dyn Fn(usize, &Settings) -> Result<(), u32> + 'a;

fn persist_active_mode(app: &mut App, save: &SaveSettings<'_>) -> ActiveModePersistence {
    handoff::remember_active_mode(&mut app.settings, app.elevated, |settings| {
        let Some(profile) = app.profile.as_ref() else {
            return ActiveModePersistence::ProfileUnavailable;
        };
        match save(profile.impersonation_handle(), settings) {
            Ok(()) => ActiveModePersistence::Saved,
            Err(error) => ActiveModePersistence::Failed(error),
        }
    })
}

fn show_handoff_error(
    hwnd: HWND,
    target: RunAs,
    active: Option<bool>,
    failure: HandoffFailure,
    persistence: ActiveModePersistence,
) {
    let title = wide("Hardware Info");
    let message = wide(&handoff::failure_message(
        target,
        active,
        failure,
        persistence,
    ));
    // SAFETY: both strings are NUL-terminated and live through the dialog.
    unsafe { MessageBoxW(hwnd, message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

type ReportHandoffError<'a> =
    dyn Fn(HWND, RunAs, Option<bool>, HandoffFailure, ActiveModePersistence) + 'a;

fn show_dashboard_with(hwnd: HWND, start_check: impl FnOnce(HWND, &mut App)) {
    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { ShowWindow(hwnd, SW_SHOW) };
    if let Some(app) = app_from_window(hwnd)
        && app.settings.release_check.is_enabled()
    {
        start_check(hwnd, app);
    }
}

fn show_dashboard(hwnd: HWND) {
    show_dashboard_with(hwnd, start_release_check);
}

fn finish_handoff(
    hwnd: HWND,
    status: WPARAM,
    details: LPARAM,
    reveal: &dyn Fn(HWND),
    report: &ReportHandoffError<'_>,
    save: &SaveSettings<'_>,
) {
    let result = app_from_window(hwnd).map(|app| {
        let target = app.handoff_target.unwrap_or(app.settings.run_as);
        let active = app.elevated;
        let window_action = app.startup_action.handoff_finished(status == 0);
        app.handoff_pending = false;
        app.handoff_target = None;
        let hidden = std::mem::take(&mut app.handoff_hidden);
        let persistence = if status == 0 {
            ActiveModePersistence::NotApplicable
        } else {
            let result = persist_active_mode(app, save);
            if result != ActiveModePersistence::NotApplicable {
                invalidate(hwnd);
            }
            result
        };
        (target, active, persistence, window_action, hidden)
    });
    let Some((target, active, persistence, window_action, hidden)) = result else {
        return;
    };
    if window_action == HandoffWindowAction::Close {
        // SAFETY: the replacement is ready; closing stops the sampler and removes the tray icon.
        unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
    } else {
        let failure = handoff::decode_failure(status, details);
        if (window_action == HandoffWindowAction::Reveal || hidden)
            && failure.cleanup_error.is_none()
        {
            reveal(hwnd);
        }
        report(hwnd, target, active, failure, persistence);
    }
}

fn begin_handoff(hwnd: HWND, app: &mut App, settings: Settings, reset: bool) {
    if app.handoff_pending {
        return;
    }
    app.handoff_pending = true;
    app.handoff_target = Some(settings.run_as);
    let Some(profile) = app
        .profile
        .as_ref()
        .and_then(elevation::UserProfile::duplicate)
    else {
        post_handoff_result(hwnd, Err(HandoffError::ProfileUnavailable));
        return;
    };
    let old_settings = app.elevated.map_or(app.settings, |elevated| {
        app.settings.with_active_mode(elevated)
    });
    let request = HandoffRequest { settings, reset };
    let cancelled = Arc::clone(&app.handoff_cancelled);
    let owner = hwnd as usize;

    let spawn = thread::Builder::new()
        .name("privilege-handoff".into())
        .spawn(move || {
            let mut platform = WindowsHandoff {
                owner,
                profile,
                target: settings.run_as,
                old_settings,
                child_window: null_mut(),
                saved_candidate: false,
                cancelled,
            };
            let result = handoff::coordinate(&mut platform, settings.run_as, request);
            let (status, error) = handoff::encode_result(result);
            // SAFETY: posting an integer result to the original window is safe;
            // a closed window simply rejects the message.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    owner as HWND,
                    WM_HANDOFF_FINISHED,
                    status,
                    error,
                )
            };
        });
    if let Err(error) = spawn {
        let code = error.raw_os_error().map_or(0, |value| value as u32);
        post_handoff_result(hwnd, Err(HandoffError::WorkerStartFailed(code)));
    }
}

fn post_handoff_result(hwnd: HWND, result: Result<(), HandoffError>) {
    let (status, error) = handoff::encode_result(result.map_err(HandoffFailure::from));
    // SAFETY: the result contains only small integers and is handled by the
    // window after the active App borrow has ended.
    unsafe { PostMessageW(hwnd, WM_HANDOFF_FINISHED, status, error) };
}

struct WindowsHandoff {
    owner: usize,
    profile: elevation::UserProfile,
    target: RunAs,
    old_settings: Settings,
    child_window: HWND,
    saved_candidate: bool,
    cancelled: Arc<AtomicBool>,
}

fn poll_handoff<T>(
    mut check: impl FnMut() -> Result<Option<T>, HandoffError>,
    mut expired: impl FnMut() -> bool,
    mut wait: impl FnMut(),
    timeout_error: HandoffError,
) -> Result<T, HandoffError> {
    loop {
        if let Some(result) = check()? {
            return Ok(result);
        }
        if expired() {
            return Err(timeout_error);
        }
        wait();
    }
}

fn ready_window<T>(
    target: RunAs,
    cancelled: impl FnOnce() -> bool,
    running: impl FnOnce() -> Result<bool, u32>,
    elevated: impl FnOnce() -> Option<bool>,
    find: impl FnOnce() -> Option<T>,
) -> Result<Option<T>, HandoffError> {
    if cancelled() {
        return Err(HandoffError::Cancelled);
    }
    if !running().map_err(HandoffError::ProcessCheckFailed)? {
        return Err(HandoffError::ChildExited);
    }
    let active = elevated().ok_or(HandoffError::PrivilegeMismatch)?;
    if !target.is_active(active) {
        return Err(HandoffError::PrivilegeMismatch);
    }
    Ok(find())
}

fn committed_window(
    running: impl FnOnce() -> Result<bool, u32>,
    exists: impl FnOnce() -> bool,
    visible_owner: impl FnOnce() -> Option<u32>,
    expected_owner: u32,
) -> Result<Option<()>, HandoffError> {
    if !running().map_err(HandoffError::ProcessCheckFailed)? {
        return Err(HandoffError::ChildExitedDuringCommit);
    }
    if !exists() {
        return Err(HandoffError::ChildWindowLost);
    }
    match visible_owner() {
        None => Ok(None),
        Some(owner) if owner == expected_owner => Ok(Some(())),
        Some(_) => Err(HandoffError::ChildWindowMismatch),
    }
}

impl HandoffPlatform for WindowsHandoff {
    type Child = elevation::ChildProcess;

    fn launch(
        &mut self,
        target: RunAs,
        request: HandoffRequest,
    ) -> Result<Self::Child, HandoffError> {
        let arguments = handoff::arguments(request);
        match target {
            RunAs::Administrator => {
                elevation::start_elevated(self.owner, &arguments).map_err(|error| {
                    if error == 1223 {
                        HandoffError::Cancelled
                    } else {
                        HandoffError::LaunchFailed(error)
                    }
                })
            }
            RunAs::StandardUser => elevation::start_standard_user(&self.profile, &arguments),
        }
    }

    fn wait_until_ready(
        &mut self,
        child: &mut Self::Child,
        timeout: Duration,
    ) -> Result<(), HandoffError> {
        let started = Instant::now();
        if !child.is_own_executable() {
            return Err(HandoffError::PrivilegeMismatch);
        }
        self.child_window = poll_handoff(
            || {
                ready_window(
                    self.target,
                    || self.cancelled.load(Ordering::Relaxed) || !is_window(self.owner as HWND),
                    || child.is_running(),
                    || child.is_elevated(),
                    || find_window_for_process(child.process_id()),
                )
            },
            || started.elapsed() >= timeout,
            || thread::sleep(Duration::from_millis(40)),
            HandoffError::TimedOut,
        )?;
        Ok(())
    }

    fn commit(
        &mut self,
        child: &mut Self::Child,
        request: HandoffRequest,
    ) -> Result<(), HandoffError> {
        let token = self.profile.impersonation_handle();
        self.saved_candidate = true;
        let persisted = if request.reset {
            settings_store::clear(token)
        } else {
            settings_store::save(token, &request.settings)
        };
        persisted.map_err(HandoffError::SettingsWriteFailed)?;

        let mut hidden = 0;
        // SAFETY: this sends a pointer-free request to our own original window.
        // A bounded wait avoids blocking the worker if its UI thread is hung.
        let sent = unsafe {
            SendMessageTimeoutW(
                self.owner as HWND,
                WM_HIDE_FOR_HANDOFF,
                0,
                0,
                SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                1000,
                &mut hidden,
            )
        };
        if sent == 0 || hidden != 1 {
            let error = if sent == 0 {
                // SAFETY: retrieve the message error immediately on failure.
                unsafe { GetLastError() }
            } else {
                ERROR_INVALID_DATA
            };
            return Err(HandoffError::CommitFailed(error));
        }

        // SAFETY: `child_window` belongs to the verified process. WM_NULL is
        // permitted across UIPI integrity levels; the marker distinguishes this
        // commit from ordinary null messages without widening the message filter.
        if unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                self.child_window,
                WM_NULL,
                HANDOFF_COMMIT_MARKER,
                0,
            )
        } == 0
        {
            // SAFETY: read the error from the failed PostMessageW call above.
            let error = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            return Err(HandoffError::CommitFailed(error));
        }

        let started = Instant::now();
        poll_handoff(
            || {
                committed_window(
                    || child.is_running(),
                    || is_window(self.child_window),
                    || {
                        // SAFETY: read-only query after checking the child window.
                        if unsafe { IsWindowVisible(self.child_window) } == 0 {
                            return None;
                        }
                        let mut process_id = 0;
                        // SAFETY: `process_id` is writable for the call.
                        unsafe { GetWindowThreadProcessId(self.child_window, &mut process_id) };
                        Some(process_id)
                    },
                    child.process_id(),
                )
            },
            || started.elapsed() >= handoff::STARTUP_TIMEOUT,
            || thread::sleep(Duration::from_millis(40)),
            HandoffError::CommitTimedOut,
        )
    }

    fn abort(&mut self, child: Self::Child) -> AbortFailures {
        if is_window(self.child_window) {
            // SAFETY: closes only the verified, not-yet-committed app window.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    self.child_window,
                    WM_CLOSE,
                    0,
                    0,
                )
            };
        }
        let cleanup_error = handoff::cleanup_child(&child).err();
        let rollback_error = if self.saved_candidate {
            settings_store::save(self.profile.impersonation_handle(), &self.old_settings).err()
        } else {
            None
        };
        AbortFailures {
            cleanup_error,
            rollback_error,
        }
    }

    fn finish(&mut self, _child: Self::Child) {}
}

/// Takes the notification-area icon out, if it is shown, and frees it.
fn drop_tray_icon(hwnd: HWND) {
    drop_tray_icon_with(hwnd, &tray::remove);
}

fn drop_tray_icon_with(hwnd: HWND, remove: &dyn Fn(HWND)) {
    let icon = app_from_window(hwnd)
        .map(|app| std::mem::replace(&mut app.tray_icon, null_mut()))
        .unwrap_or(null_mut());
    if icon.is_null() {
        return;
    }
    remove(hwnd);
    // SAFETY: the app owned this icon and no longer uses it.
    unsafe { DestroyIcon(icon) };
}

/// Explorer can accept an icon even when both the icon and overflow menu are
/// hidden. A new launch can then bring the window back without a tray click.
fn recover_tray_window(elevated: bool) -> bool {
    let class = wide(WINDOW_CLASS);
    let title = wide(WINDOW_TITLE);
    let mut hwnd = null_mut();
    loop {
        // SAFETY: both filters are NUL-terminated and live throughout the search.
        hwnd = unsafe { FindWindowExW(null_mut(), hwnd, class.as_ptr(), title.as_ptr()) };
        if hwnd.is_null() {
            return false;
        }
        if !window_has_version(hwnd, env!("CARGO_PKG_VERSION")) {
            continue;
        }
        // SAFETY: these queries take no pointers and tolerate a destroyed window.
        if unsafe { IsWindowVisible(hwnd) != 0 || IsIconic(hwnd) == 0 } {
            continue;
        }
        let mut restored = 0;
        // SAFETY: the request carries no pointers and `restored` is a writable
        // result slot. A hung, closed or older copy must not prevent startup.
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_RECOVER_TRAY,
                usize::from(elevated),
                0,
                SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                1000,
                &mut restored,
            )
        };
        if sent != 0 && restored == 1 {
            // SAFETY: the launching process can ask to foreground the restored window.
            unsafe { SetForegroundWindow(hwnd) };
            return true;
        }
    }
}

/// Register once, independently of whether the window is currently visible.
fn ensure_tray_icon(hwnd: HWND) -> bool {
    ensure_tray_icon_with(hwnd, &tray::add, &tray::remove)
}

fn ensure_tray_icon_with(
    hwnd: HWND,
    add: &dyn Fn(HWND, HICON) -> bool,
    remove: &dyn Fn(HWND),
) -> bool {
    let Some(app) = app_from_window(hwnd) else {
        return false;
    };
    if app.settings.minimize_to != MinimizeTo::SystemTray {
        return false;
    }
    if !app.tray_icon.is_null() {
        return true;
    }
    // The tray uses the main display's scale, not the window's.
    // SAFETY: plain queries with no pointer arguments.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    let icon = app_icon(size);
    if icon.is_null() {
        return false;
    }
    if add(hwnd, icon) {
        // Explorer can dispatch messages during registration.
        if let Some(app) = app_from_window(hwnd) {
            if app.settings.minimize_to == MinimizeTo::SystemTray {
                app.tray_icon = icon;
                return true;
            }
            remove(hwnd);
        }
    }
    // SAFETY: the icon was made here and ownership never passed to the App.
    unsafe { DestroyIcon(icon) };
    false
}

fn show_taskbar_if_hidden(hwnd: HWND) {
    // SAFETY: show the hidden window without activating or restoring it.
    unsafe {
        if IsIconic(hwnd) != 0 && IsWindowVisible(hwnd) == 0 {
            ShowWindow(hwnd, SW_SHOWNA);
        }
    }
}

fn restore_from_tray(hwnd: HWND) {
    // Explorer may send both a release and a selection. Don't unmaximize an
    // already restored window on the second event or a subsequent click.
    // SAFETY: shows and activates a live window without holding an App borrow.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}

/// Acts on what the user did to the notification-area icon. Does not take the
/// `App`: the icon's menu runs a nested message loop that re-enters the
/// window procedure.
fn on_tray_event(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    on_tray_event_with(hwnd, wparam, lparam, &tray::show_menu, &restore_from_tray);
}

fn on_tray_event_with(
    hwnd: HWND,
    wparam: WPARAM,
    lparam: LPARAM,
    show_menu: &dyn Fn(HWND, i32, i32) -> Option<TrayCommand>,
    restore: &dyn Fn(HWND),
) {
    match tray::decode(wparam, lparam) {
        tray::Event::Restore => restore(hwnd),
        tray::Event::Menu { x, y } => match show_menu(hwnd, x, y) {
            Some(TrayCommand::Show) => restore(hwnd),
            // SAFETY: posting to a live window; closing it ends the program.
            Some(TrayCommand::Exit) => unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            },
            None => {}
        },
        tray::Event::Ignore => {}
    }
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
            &mut Hints::default(),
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
    let dpi = if (48..=768).contains(&app.dpi) {
        app.dpi
    } else {
        96
    };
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
    let (screen_width, screen_height) = unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN).max(1),
            GetSystemMetrics(SM_CYSCREEN).max(1),
        )
    };
    let screen = Area {
        left: 0,
        top: 0,
        right: screen_width,
        bottom: screen_height,
    };

    let design_width = scale(START_WIDTH, dpi);

    // What the frame and title bar add around a client area.
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: design_width,
        bottom: 0,
    };
    // SAFETY: `frame` is a valid in/out RECT.
    unsafe { AdjustWindowRectExForDpi(&mut frame, WS_OVERLAPPEDWINDOW, 0, 0, dpi) };
    let extra_width = frame.right - frame.left - design_width;
    let extra_height = frame.bottom - frame.top;

    let min_client = scale(MIN_HEIGHT, dpi);
    let max_client = if work_height > 0 {
        (work_height * MAX_START_HEIGHT_PERCENT / 100 - extra_height).max(min_client)
    } else {
        scale(START_HEIGHT, dpi)
    };
    let work_width = if work.right > work.left {
        work.right - work.left
    } else {
        screen_width
    };
    let client_width = design_width.min((work_width - extra_width).max(1));
    let content = measure_content(app, content_width(client_width, dpi));
    let width = client_width + extra_width;
    let client_height =
        (content + scale(MARGIN, dpi) + scale(FOOTER_HEIGHT, dpi)).clamp(min_client, max_client);
    let height = client_height + extra_height;
    let work_area = Area {
        left: work.left,
        top: work.top,
        right: work.right,
        bottom: work.bottom,
    };
    let (x, y) = centered_origin(
        screen,
        if work_area.right > work_area.left && work_area.bottom > work_area.top {
            work_area
        } else {
            screen
        },
        width,
        height,
    );
    let default = (x, y, width, height, content);

    let Some(saved) = app.saved_placement.filter(|saved| saved.is_valid()) else {
        return default;
    };
    let Some(area) =
        monitor_work_areas().and_then(|areas| placement::nearest_work_area(saved.bounds, &areas))
    else {
        return default;
    };
    let Some(bounds) = placement::fit_to_work_area(
        saved,
        area,
        dpi,
        scale(MIN_WIDTH, dpi),
        scale(MIN_HEIGHT, dpi),
    ) else {
        return default;
    };
    let client_width = (bounds.width - extra_width).max(1);
    let content = measure_content(app, content_width(client_width, dpi));
    (bounds.x, bounds.y, bounds.width, bounds.height, content)
}

fn monitor_work_areas() -> Option<Vec<WorkArea>> {
    let mut areas = Vec::new();
    // SAFETY: EnumDisplayMonitors invokes the callback synchronously while
    // `areas` remains live and passes its pointer back unchanged.
    let success = unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect_monitor_work_area),
            (&mut areas as *mut Vec<WorkArea>) as isize,
        )
    };
    (success != 0 && !areas.is_empty()).then_some(areas)
}

unsafe extern "system" fn collect_monitor_work_area(
    monitor: HMONITOR,
    _dc: HDC,
    _monitor_rect: *mut RECT,
    context: isize,
) -> i32 {
    // SAFETY: `context` is the mutable Vec passed to EnumDisplayMonitors above;
    // the callback is synchronous and the caller does not access it meanwhile.
    let areas = unsafe { &mut *(context as *mut Vec<WorkArea>) };
    // SAFETY: MONITORINFO is plain data with its size initialized for the API.
    let mut info: MONITORINFO = unsafe { zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: the monitor handle is supplied by EnumDisplayMonitors and `info`
    // is a valid output structure.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
        let rect = info.rcWork;
        let area = WorkArea {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        if area.is_valid() {
            areas.push(area);
        }
    }
    1
}

fn window_work_area(hwnd: HWND) -> Option<WorkArea> {
    // SAFETY: the live window handle is valid for this monitor query.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() {
        return None;
    }
    // SAFETY: MONITORINFO is plain data with its size initialized for the API.
    let mut info: MONITORINFO = unsafe { zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: `monitor` is the handle returned above and `info` is writable.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let rect = info.rcWork;
    let area = WorkArea {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    area.is_valid().then_some(area)
}

fn save_normal_placement(hwnd: HWND, app: &App) {
    // Never persist minimized, maximized or tray-hidden window coordinates.
    // SAFETY: these are read-only queries on the live window.
    let show_state = unsafe {
        (
            IsWindowVisible(hwnd) != 0,
            IsIconic(hwnd) != 0,
            IsZoomed(hwnd) != 0,
        )
    };
    save_normal_placement_with(
        hwnd,
        app,
        show_state,
        window_rect,
        &settings_store::save_placement,
    );
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out-pointer for a live top-level window.
    (unsafe { GetWindowRect(hwnd, &mut rect) } != 0).then_some(rect)
}

fn save_normal_placement_with(
    hwnd: HWND,
    app: &App,
    (visible, minimized, maximized): (bool, bool, bool),
    read_rect: fn(HWND) -> Option<RECT>,
    persist: &dyn Fn(usize, SavedPlacement) -> Result<(), u32>,
) {
    if !placement::should_save(visible, minimized, maximized) {
        return;
    }
    let Some(rect) = read_rect(hwnd) else {
        return;
    };
    let Some(bounds) = Bounds::from_edges(rect.left, rect.top, rect.right, rect.bottom) else {
        return;
    };
    let saved = SavedPlacement {
        bounds,
        dpi: if (48..=768).contains(&app.dpi) {
            app.dpi
        } else {
            96
        },
    };
    let token = app
        .profile
        .as_ref()
        .map_or(0, elevation::UserProfile::impersonation_handle);
    if let Err(error) = persist(token, saved) {
        // SAFETY: queue an error after this window-procedure borrow ends.
        unsafe { PostMessageW(hwnd, WM_PLACEMENT_ERROR, error as usize, 0) };
    }
}

/// The scroll bar state to apply if it differs from what was last applied.
/// Kept separate from [`apply_scrollbar`] because applying it can send
/// messages straight back to the window procedure.
fn pending_scrollbar(hwnd: HWND, app: &mut App) -> Option<SCROLLINFO> {
    let height = client_height(hwnd);
    let page = app.page_height(height);
    let limit = app.scroll_limit(height);
    let state = (limit, page, app.scroll);
    if state == app.scrollbar {
        return None;
    }
    app.scrollbar = state;
    Some(SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
        nMin: 0,
        nMax: limit + page - 1,
        nPage: page as u32,
        nPos: app.scroll,
        nTrackPos: 0,
    })
}

/// Pushes the current scroll range and position to the scroll bar. Call it as
/// the last thing a message handler does: it fetches the `App` itself because
/// applying a change can re-enter the window procedure.
fn sync_scrollbar(hwnd: HWND) {
    let Some(app) = app_from_window(hwnd) else {
        return;
    };
    let scrollbar = app.scrollbar_window;
    if scrollbar.is_null() {
        return;
    }
    let client = window_client_rect(hwnd);
    let dpi = app.dpi;
    let pending = pending_scrollbar(hwnd, app);
    let width = scrollbar_width(dpi).min((client.right - client.left).max(0));
    let top = scale(menu::BAR_HEIGHT, dpi).min(client.bottom);
    let bottom = (client.bottom - scale(FOOTER_HEIGHT, dpi)).max(top);
    // SAFETY: the child is owned by this live parent; no App borrow is held
    // across the synchronous window messages from repositioning it.
    unsafe {
        SetWindowPos(
            scrollbar,
            null_mut(),
            client.right - width,
            top,
            width,
            bottom - top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    if let Some(info) = pending {
        apply_scrollbar(scrollbar, &info);
    }
}

/// Updates the child control without holding an App borrow across Win32 calls.
fn apply_scrollbar(hwnd: HWND, info: &SCROLLINFO) {
    // SAFETY: `info` is a fully initialized SCROLLINFO for a live scroll bar.
    unsafe { SetScrollInfo(hwnd, SB_CTL, info, 1) };
}

fn app_from_window<'a>(hwnd: HWND) -> Option<&'a mut App> {
    // SAFETY: GWLP_USERDATA holds either null or the Box<App> pointer stored in
    // WM_NCCREATE, which stays valid until WM_NCDESTROY clears it. Callers must
    // end the borrow before any call that can re-enter or destroy the window;
    // single-threaded message dispatch does not enforce that requirement.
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
        // SAFETY: create_dashboard keeps this slot live for the synchronous callback.
        let state = unsafe { &mut *create.lpCreateParams.cast::<Option<Box<App>>>() };
        let Some(app) = state.take() else {
            return 0;
        };
        // SAFETY: WM_NCDESTROY reclaims the stored box.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(app) as isize) };
        if let Some(app) = app_from_window(hwnd) {
            // SAFETY: plain query on the window being created.
            app.dpi = unsafe { GetDpiForWindow(hwnd) };
            app.rebuild_resources();
        }
        // SAFETY: default handling continues window creation.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }

    if message == WM_NCDESTROY {
        let version = wide(&version_name(env!("CARGO_PKG_VERSION")));
        // SAFETY: this window is being destroyed and the property name is
        // terminated. Its value is an opaque marker without owned resources.
        unsafe { RemovePropW(hwnd, version.as_ptr()) };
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

    // Browser launch and error dialogs can re-enter this procedure. Do not
    // borrow App across either call.
    if message == WM_COMMAND && wparam == menu::ID_AUTHOR_WEBSITE as usize && lparam == 0 {
        if let Err(code) = crate::github_links::open_author_website(hwnd) {
            let title = wide("Hardware Info");
            let text = wide(&format!(
                "Could not open the author's website (Windows Shell error {code}).\n\
                 Open https://www.simondoescloud.com in your browser manually."
            ));
            // SAFETY: hwnd is live, and both terminated strings outlive the dialog.
            unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
        }
        return 0;
    }

    if message == WM_COMMAND && wparam == menu::ID_SOURCE_CODE as usize && lparam == 0 {
        if let Err(code) = crate::github_links::open_source_code(hwnd) {
            let title = wide("Hardware Info");
            let text = wide(&format!(
                "Could not open the source repository (Windows Shell error {code}).\n\
                 Open https://github.com/simonkurtz-MSFT/hardware-info in your browser manually."
            ));
            // SAFETY: hwnd is live, and both terminated strings outlive the dialog.
            unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
        }
        return 0;
    }

    if message == WM_COMMAND && wparam == menu::ID_PRIVACY_POLICY as usize && lparam == 0 {
        if let Err(code) = crate::github_links::open_privacy_policy(hwnd) {
            let title = wide("Hardware Info");
            let text = wide(&format!(
                "Could not open the privacy policy (Windows Shell error {code}).\n\
                 Open {} in your browser manually.",
                menu::PRIVACY_POLICY_URL
            ));
            // SAFETY: hwnd is live, and both terminated strings outlive the dialog.
            unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
        }
        return 0;
    }

    if message == WM_COMMAND && wparam == menu::ID_LICENSE as usize && lparam == 0 {
        if let Err(code) = crate::github_links::open_license(hwnd) {
            let title = wide("Hardware Info");
            let text = wide(&format!(
                "Could not open the MIT License (Windows Shell error {code}).\n\
                 The license.txt file should be beside the application."
            ));
            // SAFETY: hwnd is live, and both terminated strings outlive the dialog.
            unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
        }
        return 0;
    }

    if message == WM_SETTINGS_ERROR {
        show_settings_error(hwnd, wparam as u32);
        return 0;
    }

    if message == WM_COPY_ERROR {
        show_clipboard_error(hwnd, wparam as u32);
        return 0;
    }

    if message == WM_SECTION_LAYOUT_ERROR {
        show_section_layout_error(hwnd, wparam as u32);
        return 0;
    }

    if message == WM_PLACEMENT_ERROR {
        show_placement_error(hwnd, wparam as u32, lparam != 0);
        return 0;
    }

    if message == WM_NULL && wparam == HANDOFF_COMMIT_MARKER && lparam == 0 {
        let is_child = app_from_window(hwnd).is_some_and(|app| {
            if app.handoff_child {
                app.handoff_committed.store(true, Ordering::Relaxed);
                true
            } else {
                false
            }
        });
        if is_child {
            // SAFETY: stop the hidden-child watchdog and reveal the window
            // only after the parent has verified its process token.
            unsafe { KillTimer(hwnd, HANDOFF_TIMER_ID) };
            show_dashboard(hwnd);
        }
        return 0;
    }

    if message == WM_HANDOFF_FINISHED {
        finish_handoff(
            hwnd,
            wparam,
            lparam,
            &show_dashboard,
            &show_handoff_error,
            &settings_store::save,
        );
        return 0;
    }

    if message == WM_HIDE_FOR_HANDOFF {
        let Some(app) = app_from_window(hwnd) else {
            return 0;
        };
        if !app.handoff_pending {
            return 0;
        }
        // SAFETY: hwnd belongs to this UI thread. End the App borrow before
        // ShowWindow can synchronously re-enter the window procedure.
        app.handoff_hidden |= unsafe { IsWindowVisible(hwnd) != 0 };
        // SAFETY: hide only this process's window before revealing the child.
        unsafe { ShowWindow(hwnd, SW_HIDE) };
        // SAFETY: this is a read-only query on the window being handled.
        return isize::from(unsafe { IsWindowVisible(hwnd) == 0 });
    }

    if message == WM_TIMER && wparam == HANDOFF_TIMER_ID {
        let should_close = app_from_window(hwnd)
            .is_some_and(|app| app.handoff_child && !app.handoff_committed.load(Ordering::Relaxed));
        if should_close {
            // SAFETY: an uncommitted hidden child must never remain behind if
            // its parent disappears before the bounded handoff ends.
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        }
        return 0;
    }

    if message == WM_TIMER && wparam == COPY_FEEDBACK_TIMER_ID {
        // SAFETY: stops this window's one-shot clipboard-feedback timer.
        unsafe { KillTimer(hwnd, COPY_FEEDBACK_TIMER_ID) };
        if let Some(app) = app_from_window(hwnd) {
            app.copy_feedback = None;
            invalidate(hwnd);
        }
        return 0;
    }

    let Some(app) = app_from_window(hwnd) else {
        // SAFETY: default handling for messages before/after the App exists.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };

    if message == WM_COMMAND && wparam == menu::ID_CHECK_RELEASE as usize && lparam == 0 {
        start_release_check(hwnd, app);
        refresh_about_menu(hwnd);
        invalidate(hwnd);
        return 0;
    }

    if message == WM_COMMAND && wparam == menu::ID_OPEN_RELEASE as usize && lparam == 0 {
        let tag = match &*app
            .release_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            release_check::ReleaseStatus::Newer { tag, .. } => Some(tag.clone()),
            _ => None,
        };
        if let Some(tag) = tag
            && let Err(code) = crate::github_links::open_release(hwnd, &tag)
        {
            let title = wide("Hardware Info");
            let text = wide(&format!(
                "Could not open the release page (Windows Shell error {code})."
            ));
            // SAFETY: hwnd is live and both strings are NUL-terminated.
            unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
        }
        return 0;
    }

    if message == WM_RELEASE_RESULT {
        app.release_check_pending = false;
        if newer_release_tag(app).is_none() {
            app.footer_link_focused = false;
            app.footer_hot = false;
        }
        refresh_about_menu(hwnd);
        invalidate(hwnd);
        return 0;
    }

    if message == app.taskbar_created && message != 0 {
        if !app.tray_icon.is_null() {
            // A DPI change or duplicate broadcast can leave the old icon
            // registered. Clear it before adding its replacement.
            drop_tray_icon(hwnd);
            if !ensure_tray_icon(hwnd) {
                show_taskbar_if_hidden(hwnd);
            }
        }
        return 0;
    }

    match message {
        WM_PAINT => {
            paint(hwnd, app);
            sync_scrollbar(hwnd);
            0
        }
        WM_DISPLAYCHANGE => {
            if app.update_displays(query_display_inventory()) {
                invalidate(hwnd);
            }
            0
        }
        WM_SHOWWINDOW if wparam != 0 => {
            if let Some(error) = app.placement_load_error.take() {
                // SAFETY: defer the startup warning until the window is visible.
                unsafe { PostMessageW(hwnd, WM_PLACEMENT_ERROR, error as usize, 1) };
            }
            0
        }
        WM_ENTERSIZEMOVE => {
            app.in_size_move = true;
            app.sync_sampling_pause();
            0
        }
        WM_EXITSIZEMOVE => {
            app.in_size_move = false;
            app.sync_sampling_pause();
            save_normal_placement(hwnd, app);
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
                // Skip repainting when nothing visible changed. The live
                // readings change on almost every sample, so they count only
                // while the cards that show them are in view.
                if app.accept_sample(sample, |app| live_cards_visible(hwnd, app)) {
                    invalidate(hwnd);
                }
            }
            0
        }
        WM_SIZE => {
            app.hints.dismiss();
            app.hints.buttons.clear();
            app.hints.sections.clear();
            menu_window::close(app.menu_popup);
            app.minimized = wparam == SIZE_MINIMIZED as usize;
            app.sync_sampling_pause();
            if app.minimized {
                if app.settings.minimize_to == MinimizeTo::SystemTray {
                    // SAFETY: posting to this live window.
                    unsafe { PostMessageW(hwnd, WM_HIDE_TO_TRAY, 0, 0) };
                }
            } else {
                clamp_scroll(hwnd, app);
                invalidate(hwnd);
                sync_scrollbar(hwnd);
            }
            0
        }
        WM_HIDE_TO_TRAY => {
            // A restore can race the posted message or Explorer's registration.
            // SAFETY: query and hide this thread's window without holding an App borrow.
            unsafe {
                if IsIconic(hwnd) != 0 && ensure_tray_icon(hwnd) && IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            0
        }
        WM_RECOVER_TRAY => {
            if app.tray_icon.is_null() || app.elevated.map(usize::from) != Some(wparam) {
                return 0;
            }
            // SAFETY: recheck on the owning thread; a visible window can now have an icon.
            if unsafe { IsWindowVisible(hwnd) != 0 || IsIconic(hwnd) == 0 } {
                return 0;
            }
            restore_from_tray(hwnd);
            // SAFETY: plain queries; acknowledge only if the window actually came back.
            isize::from(unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 })
        }
        WM_TRAY => {
            if !app.tray_icon.is_null() {
                on_tray_event(hwnd, wparam, lparam);
            }
            0
        }
        WM_GETMINMAXINFO => {
            // SAFETY: for this message, lparam points to a MINMAXINFO.
            let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            let mut minimum_width = scale(MIN_WIDTH, app.dpi);
            let mut minimum_height = scale(MIN_HEIGHT, app.dpi);
            if let Some(area) = window_work_area(hwnd) {
                minimum_width = minimum_width.min(area.right - area.left);
                minimum_height = minimum_height.min(area.bottom - area.top);
            }
            info.ptMinTrackSize.x = minimum_width.max(1);
            info.ptMinTrackSize.y = minimum_height.max(1);
            0
        }
        WM_DPICHANGED => {
            menu_window::close(app.menu_popup);
            let Some(app) = app_from_window(hwnd) else {
                return 0;
            };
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
            let Some(app) = app_from_window(hwnd) else {
                return 0;
            };
            let mut client = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            // SAFETY: `client` is a valid out-pointer for this live window.
            if unsafe { GetClientRect(hwnd, &mut client) } != 0 {
                app.content_height =
                    measure_content(app, content_width(client.right - client.left, app.dpi));
            }
            clamp_scroll(hwnd, app);
            invalidate(hwnd);
            sync_scrollbar(hwnd);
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
            if let Some(enabled) =
                menu::tracking_for_command(app.temperature_tracking.enabled(), id)
            {
                if !app.handoff_pending {
                    app.temperature_tracking.set_enabled(enabled);
                    if enabled && let Some(worker) = &app.worker {
                        worker.unpark();
                    }
                    invalidate(hwnd);
                    refresh_settings_menu(hwnd);
                }
            } else if let Some(settings) = settings_for_command(app.settings, id) {
                apply_settings(hwnd, app, settings, id == ID_RESET);
                refresh_settings_menu(hwnd);
            }
            0
        }
        WM_SETCURSOR if wparam as HWND == hwnd => {
            let dragging = app.section_drag.is_some();
            let over_handle = if dragging {
                true
            } else if (lparam as u16 as i16) as i32 == HTCLIENT as i32 {
                let mut point = POINT::default();
                // SAFETY: `point` is a writable output buffer.
                if unsafe { GetCursorPos(&mut point) } != 0 {
                    // SAFETY: `hwnd` is the live window receiving this message.
                    let converted = unsafe { ScreenToClient(hwnd, &mut point) };
                    converted != 0
                        && (section_hand_cursor_at(app, point)
                            || footer_link_area(app, window_client_rect(hwnd))
                                .is_some_and(|area| area.contains(point.x, point.y)))
                } else {
                    false
                }
            } else {
                false
            };
            if over_handle {
                // SAFETY: a null instance requests the shared system hand cursor.
                let cursor = unsafe { LoadCursorW(null_mut(), IDC_HAND) };
                if !cursor.is_null() {
                    // SAFETY: `cursor` is the shared system cursor returned above.
                    unsafe { SetCursor(cursor) };
                    return 1;
                }
            }
            // SAFETY: preserve the registered arrow cursor outside drag handles.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = client_point(lparam);
            if footer_link_area(app, window_client_rect(hwnd))
                .is_some_and(|area| area.contains(x, y))
            {
                app.footer_link_focused = true;
                app.hints.dismiss();
                // SAFETY: the live window handles this command after the
                // current window-procedure borrow has ended.
                unsafe { PostMessageW(hwnd, WM_COMMAND, menu::ID_OPEN_RELEASE as WPARAM, 0) };
                invalidate(hwnd);
                return 0;
            }
            if std::mem::replace(&mut app.footer_link_focused, false) {
                invalidate(hwnd);
            }
            if app.keyboard_reorder.is_some() {
                cancel_reordering(app);
                invalidate(hwnd);
            }
            if let Some(menu) = menu::bar_menu_at(x, y, |value| scale(value, app.dpi)) {
                toggle_menu(hwnd, menu, false);
            } else if let Some(HintTarget::Copy(section)) = app
                .hints
                .buttons
                .iter()
                .find(|hint| hint.button.contains(x, y))
                .map(|hint| hint.target)
            {
                copy_section_to_clipboard(hwnd, section);
            } else if let Some(hit) = app
                .hints
                .sections
                .iter()
                .find(|hit| hit.handle.contains(x, y))
            {
                app.section_drag = Some(hit.section);
                app.drop_target = None;
                app.hints.dismiss();
                // SAFETY: this live window captures the pointer only for an
                // active section drag, and releases it on drop or cancellation.
                unsafe { SetCapture(hwnd) };
                invalidate(hwnd);
            } else if let Some(section) = app
                .hints
                .sections
                .iter()
                .find(|hit| hit.toggle.contains(x, y))
                .map(|hit| hit.section)
            {
                let previous = app.section_layout.clone();
                app.section_layout.toggle_collapsed(section);
                app.hints.dismiss();
                persist_section_layout(hwnd, app, previous);
                invalidate(hwnd);
            } else if app.hints.focused.is_some()
                && !app.hints.popup.is_some_and(|r| r.contains(x, y))
            {
                app.hints.dismiss();
                invalidate(hwnd);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lparam);
            if let Some(dragged) = app.section_drag {
                let target = app
                    .hints
                    .sections
                    .iter()
                    .find(|hit| hit.section != dragged && hit.bounds.contains(x, y))
                    .map(|hit| DropTarget {
                        section: hit.section,
                        after: y >= (hit.bounds.top + hit.bounds.bottom) / 2,
                    });
                if target != app.drop_target {
                    app.drop_target = target;
                    invalidate(hwnd);
                }
            } else {
                let footer_hot = footer_link_area(app, window_client_rect(hwnd))
                    .is_some_and(|area| area.contains(x, y));
                if footer_hot != app.footer_hot {
                    app.footer_hot = footer_hot;
                    invalidate(hwnd);
                }
                menu_bar_mouse_move(hwnd, x, y);
            }
            0
        }
        WM_LBUTTONUP if app.section_drag.is_some() => {
            finish_section_drag(hwnd, || {
                // SAFETY: capture was acquired for this drag in WM_LBUTTONDOWN;
                // no dashboard state is borrowed across the resulting messages.
                unsafe { ReleaseCapture() };
            });
            0
        }
        WM_MOUSELEAVE => {
            let hint_changed = app.hints.hover(None);
            if app.bar_hot.take().is_some() || std::mem::take(&mut app.footer_hot) || hint_changed {
                invalidate(hwnd);
            }
            0
        }
        WM_MENU_CLOSED => {
            // A late message about an older drop-down must not clear a newer one.
            if app.menu_popup == lparam as HWND {
                app.menu_popup = null_mut();
                app.open_menu = None;
                invalidate(hwnd);
            }
            0
        }
        WM_MENU_HOVER => {
            if app.menu_popup == lparam as HWND
                && let Some(&target) = BarMenu::ALL.get(wparam)
                && app.open_menu != Some(target)
            {
                toggle_menu(hwnd, target, false);
            }
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) as u32 == WA_INACTIVE && app.keyboard_reorder.is_some() {
                cancel_reordering(app);
                invalidate(hwnd);
            }
            if (wparam & 0xFFFF) as u32 == WA_INACTIVE {
                if app.hints.dismiss() {
                    invalidate(hwnd);
                }
                menu_window::close(app.menu_popup);
            }
            // SAFETY: default handling for everything the window does on activation.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_CANCELMODE => {
            let reordering = app.keyboard_reorder.is_some() || app.section_drag.is_some();
            let release_capture = cancel_reordering(app);
            if app.hints.dismiss() || reordering {
                invalidate(hwnd);
            }
            menu_window::close(app.menu_popup);
            release_capture_after_update(release_capture, || {
                // SAFETY: dashboard drag state is cleared before this synchronous notification.
                unsafe { ReleaseCapture() };
            });
            // SAFETY: default handling.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_CAPTURECHANGED if app.section_drag.is_some() => {
            cancel_reordering(app);
            invalidate(hwnd);
            0
        }
        // F10 and Alt+S open the Settings menu, as its underlined S did in the
        // system menu bar it replaced; Alt+A opens About.
        WM_SYSKEYDOWN => {
            let alt_down = lparam & (1 << 29) != 0;
            let key = wparam as u16;
            if key == VK_F10 || (alt_down && key == u16::from(b'S')) {
                toggle_menu(hwnd, BarMenu::Settings, true);
                0
            } else if alt_down && key == u16::from(b'A') {
                toggle_menu(hwnd, BarMenu::About, true);
                0
            } else {
                // SAFETY: default handling, which includes the system menu.
                unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
            }
        }
        // Without this Windows beeps for an Alt+letter that matches no menu.
        WM_SYSCHAR
            if u8::try_from(wparam).is_ok_and(|c| matches!(c, b's' | b'S' | b'a' | b'A')) =>
        {
            0
        }
        WM_MOUSEWHEEL => {
            if !app.menu_popup.is_null() {
                return 0;
            }
            let delta = i32::from(((wparam >> 16) & 0xFFFF) as u16 as i16);
            scroll_by(hwnd, app, -delta * scale(48, app.dpi) / WHEEL_DELTA);
            sync_scrollbar(hwnd);
            0
        }
        WM_VSCROLL => {
            let page = app.page_height(client_height(hwnd)) * 9 / 10;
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
            // F1 opens About, which also replaces an open Settings menu.
            if wparam as u16 == VK_F1 {
                toggle_menu(hwnd, BarMenu::About, true);
                return 0;
            }
            // While a drop-down is open it owns the keyboard.
            if !app.menu_popup.is_null() {
                let key = wparam as u16;
                if matches!(key, VK_LEFT | VK_RIGHT) {
                    if let Some(current) = app.open_menu {
                        toggle_menu(hwnd, current.adjacent(key == VK_RIGHT), true);
                    }
                } else if menu_window::handles_key(key) {
                    menu_window::send_key(app.menu_popup, key);
                }
                return 0;
            }
            if wparam as u16 == VK_F6 {
                if let Some(reorder) = app.keyboard_reorder.take() {
                    persist_section_layout(hwnd, app, reorder.original);
                } else if let Some(section) = app.hints.sections.first().map(|hit| hit.section) {
                    app.keyboard_reorder = Some(KeyboardReorder {
                        original: app.section_layout.clone(),
                        section,
                    });
                }
                invalidate(hwnd);
                return 0;
            }
            if let Some(reorder) = app.keyboard_reorder.as_mut() {
                let section = reorder.section;
                let changed = match wparam as u16 {
                    VK_TAB => {
                        let sections: Vec<_> =
                            app.hints.sections.iter().map(|hit| hit.section).collect();
                        let current = sections.iter().position(|candidate| *candidate == section);
                        // SAFETY: reads only the Shift modifier for this keyboard event.
                        let backwards = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
                        if sections.is_empty() {
                            false
                        } else {
                            let next = match (current, backwards) {
                                (Some(index), true) => {
                                    (index + sections.len() - 1) % sections.len()
                                }
                                (Some(index), false) => (index + 1) % sections.len(),
                                (None, true) => sections.len() - 1,
                                (None, false) => 0,
                            };
                            reorder.section = sections[next];
                            true
                        }
                    }
                    VK_UP => app.section_layout.move_one_step(section, false),
                    VK_DOWN => app.section_layout.move_one_step(section, true),
                    VK_LEFT => app.section_layout.move_to_other_column(section, false),
                    VK_RIGHT => app.section_layout.move_to_other_column(section, true),
                    VK_RETURN | VK_SPACE => {
                        let reorder = app.keyboard_reorder.take().unwrap();
                        persist_section_layout(hwnd, app, reorder.original);
                        invalidate(hwnd);
                        return 0;
                    }
                    VK_ESCAPE => {
                        cancel_reordering(app);
                        invalidate(hwnd);
                        return 0;
                    }
                    _ => false,
                };
                if changed {
                    invalidate(hwnd);
                }
                return 0;
            }
            let page = app.page_height(client_height(hwnd)) * 9 / 10;
            let line = scale(48, app.dpi);
            match wparam as u16 {
                VK_TAB => {
                    // SAFETY: reads only the Shift modifier for this keyboard event.
                    let backwards = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
                    let footer_was_focused = app.footer_link_focused;
                    if let Some(button) = tab_focus(app, backwards) {
                        let top = scale(menu::BAR_HEIGHT + 8, app.dpi);
                        let bottom = client_height(hwnd) - scale(FOOTER_HEIGHT + 8, app.dpi);
                        let delta = (button.top - top).min(0) + (button.bottom - bottom).max(0);
                        let focused = app.hints.focused;
                        scroll_by(hwnd, app, delta);
                        app.hints.focused = focused;
                        invalidate(hwnd);
                    } else if footer_was_focused != app.footer_link_focused {
                        invalidate(hwnd);
                    }
                }
                VK_RETURN | VK_SPACE if app.footer_link_focused => {
                    // SAFETY: the live window handles this command after the
                    // current window-procedure borrow has ended.
                    unsafe { PostMessageW(hwnd, WM_COMMAND, menu::ID_OPEN_RELEASE as WPARAM, 0) };
                }
                VK_RETURN | VK_SPACE if app.hints.focused.is_some() => {
                    match app.hints.focused.unwrap() {
                        HintTarget::Copy(section) => {
                            copy_section_to_clipboard(hwnd, section);
                        }
                        target @ HintTarget::Information(_) => {
                            app.hints.open = if app.hints.open == Some(target) {
                                None
                            } else {
                                Some(target)
                            };
                            app.hints.popup = None;
                        }
                    }
                    invalidate(hwnd);
                }
                VK_ESCAPE if app.footer_link_focused => {
                    app.footer_link_focused = false;
                    invalidate(hwnd);
                }
                VK_ESCAPE if app.hints.dismiss() => invalidate(hwnd),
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
            let icon = std::mem::replace(&mut app.tray_icon, null_mut());
            let handoff_cancelled = Arc::clone(&app.handoff_cancelled);
            let shared = Arc::clone(&app.shared);
            let worker = app.worker.clone();
            if !icon.is_null() {
                tray::remove(hwnd);
                // SAFETY: the app no longer owns this icon.
                unsafe { DestroyIcon(icon) };
            }
            // SAFETY: releases the window's optional copy-feedback timer.
            unsafe { KillTimer(hwnd, COPY_FEEDBACK_TIMER_ID) };
            handoff_cancelled.store(true, Ordering::Relaxed);
            shared.stop.store(true, Ordering::Relaxed);
            if let Some(worker) = worker {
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

/// Asks Windows to send WM_MOUSELEAVE when the mouse leaves the window.
fn track_mouse_leave(hwnd: HWND) {
    let mut request = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: `request` is a fully initialized TRACKMOUSEEVENT for a live window.
    unsafe { TrackMouseEvent(&mut request) };
}

fn client_height(hwnd: HWND) -> i32 {
    let rect = window_client_rect(hwnd);
    rect.bottom - rect.top
}

fn scrollbar_width(dpi: u32) -> i32 {
    // SAFETY: this system metric query takes no pointers.
    unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, dpi).max(0) }
}

fn content_width(width: i32, dpi: u32) -> i32 {
    (width - scrollbar_width(dpi)).max(0)
}

fn window_client_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `rect` is a valid out-pointer.
    unsafe { GetClientRect(hwnd, &mut rect) };
    rect
}

fn clamp_scroll(hwnd: HWND, app: &mut App) {
    app.scroll = app.scroll.clamp(0, app.scroll_limit(client_height(hwnd)));
}

/// Whether any part of the cards that show live readings is on screen.
fn live_cards_visible(hwnd: HWND, app: &App) -> bool {
    let (top, bottom) = app.live_span.get();
    let view_top = app.scroll + scale(menu::BAR_HEIGHT, app.dpi);
    let view_bottom = app.scroll + client_height(hwnd) - scale(FOOTER_HEIGHT, app.dpi);
    bottom > view_top && top < view_bottom
}

fn scroll_by(hwnd: HWND, app: &mut App, delta: i32) {
    let before = app.scroll;
    app.scroll += delta;
    clamp_scroll(hwnd, app);
    if app.scroll != before {
        app.hints.dismiss();
        for hint in &mut app.hints.buttons {
            hint.button.top += before - app.scroll;
            hint.button.bottom += before - app.scroll;
        }
        invalidate(hwnd);
    }
}

fn paint(hwnd: HWND, app: &mut App) {
    // SAFETY: PAINTSTRUCT is plain data filled by BeginPaint.
    let mut ps: PAINTSTRUCT = unsafe { zeroed() };
    // SAFETY: paired with EndPaint below on the same window.
    let screen = unsafe { BeginPaint(hwnd, &mut ps) };

    let client = window_client_rect(hwnd);
    let (width, height) = (client.right - client.left, client.bottom - client.top);

    if width > 0 && height > 0 {
        // SAFETY: the memory DC and bitmap are created, used and deleted here.
        unsafe {
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let previous = SelectObject(memory, bitmap as HGDIOBJ);

            if let Some(resources) = app.resources.as_ref() {
                FillRect(memory, &client, resources.background);
            }
            let mut content = client;
            content.right = content.left + content_width(width, app.dpi);
            content.bottom = (content.bottom - scale(FOOTER_HEIGHT, app.dpi)).max(0);
            // SAFETY: the clip rectangle is within this paint's compatible
            // bitmap, which remains live until the DC is deleted below.
            IntersectClipRect(
                memory,
                content.left,
                content.top,
                content.right,
                content.bottom,
            );
            let mut hints = std::mem::take(&mut app.hints);
            app.content_height = draw(memory, content, app, &mut hints);
            let old_scroll = app.scroll;
            clamp_scroll(hwnd, app);
            if old_scroll != app.scroll {
                hints.dismiss();
                draw(memory, content, app, &mut hints);
            }
            app.hints = hints;
            // SAFETY: null resets the clip region on this temporary memory DC.
            SelectClipRgn(memory, null_mut());
            if let Some(resources) = app.resources.as_ref() {
                let painter = Painter {
                    dc: memory,
                    visible_height: height,
                };
                draw_menu_bar(&painter, resources, app.palette(), app, client.right);
            }
            draw_footer(memory, client, app);
            BitBlt(screen, 0, 0, width, height, memory, 0, 0, SRCCOPY);
            SelectObject(memory, previous);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(memory);
        }
    }

    // SAFETY: matches the BeginPaint above.
    unsafe { EndPaint(hwnd, &ps) };
}

fn footer_bounds(client: RECT, dpi: u32) -> RECT {
    let height = scale(FOOTER_HEIGHT, dpi).min(client.bottom - client.top);
    RECT {
        left: client.left,
        top: client.bottom - height,
        right: client.right,
        bottom: client.bottom,
    }
}

fn footer_line_area(client: RECT, dpi: u32) -> Area {
    let footer = footer_bounds(client, dpi);
    let vertical_padding = scale(3, dpi);
    let top = footer.top + scale(FOOTER_TOP_GAP + 3, dpi);
    Area {
        left: client.left + scale(FOOTER_SIDE_PADDING, dpi),
        top,
        right: client.right - scale(FOOTER_SIDE_PADDING, dpi),
        bottom: footer.bottom - vertical_padding,
    }
}

fn newer_release_tag(app: &App) -> Option<String> {
    if app.settings.release_check == ReleaseCheckMode::Off || app.copy_feedback.is_some() {
        return None;
    }
    match &*app
        .release_status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
    {
        release_check::ReleaseStatus::Newer { tag, .. } => Some(tag.clone()),
        _ => None,
    }
}

fn footer_link_area(app: &App, client: RECT) -> Option<Area> {
    newer_release_tag(app)?;
    Some(footer_line_area(client, app.dpi))
}

fn current_footer_status(app: &App) -> FooterStatus {
    let release = app
        .release_status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let rows = app.dashboard_rows();
    footer_status(
        option_env!("CARGO_PKG_VERSION"),
        &release,
        app.elevated,
        app.process.as_ref(),
        &rows.numbers,
    )
}

fn draw_footer(dc: HDC, client: RECT, app: &App) {
    let Some(resources) = app.resources.as_ref() else {
        return;
    };
    let palette = app.palette();
    let footer = footer_bounds(client, app.dpi);
    let painter = Painter {
        dc,
        visible_height: client.bottom,
    };
    let status = current_footer_status(app);
    painter.fill(&footer, resources.background);
    let rule_top = footer.top + scale(FOOTER_TOP_GAP, app.dpi);
    painter.fill(
        &RECT {
            top: rule_top,
            ..footer
        },
        resources.card,
    );
    painter.fill(
        &RECT {
            top: rule_top,
            bottom: rule_top + scale(1, app.dpi).max(1),
            ..footer
        },
        resources.border,
    );

    let bounds = rect(footer_line_area(client, app.dpi));
    if let Some(feedback) = &app.copy_feedback {
        let mut bounds = bounds;
        painter.text(
            resources.footer,
            palette.text,
            feedback,
            &mut bounds,
            DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
        );
    } else if let Some(update) = &status.update {
        let prefix = format!("{} | ", status.version);
        let suffix = format!(" | {} | {}", status.privilege, status.usage);
        let mut left = bounds.left;
        for (text, color) in [
            (prefix.as_str(), palette.text),
            (update.as_str(), palette.cool),
            (suffix.as_str(), palette.text),
        ] {
            if left >= bounds.right {
                break;
            }
            let width = painter.line_size(resources.footer, text).right;
            let mut part = RECT {
                left,
                right: (left + width).min(bounds.right),
                ..bounds
            };
            painter.text(
                resources.footer,
                color,
                text,
                &mut part,
                DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
            );
            left += width;
        }
    } else {
        let mut bounds = bounds;
        painter.text(
            resources.footer,
            palette.text,
            &status.line(),
            &mut bounds,
            DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
        );
    }

    if (app.footer_hot || app.footer_link_focused) && status.release_tag.is_some() {
        let focus = rect(footer_line_area(client, app.dpi));
        let thickness = scale(1, app.dpi).max(1);
        for edge in [
            RECT {
                bottom: focus.top + thickness,
                ..focus
            },
            RECT {
                top: focus.bottom - thickness,
                ..focus
            },
            RECT {
                right: focus.left + thickness,
                ..focus
            },
            RECT {
                left: focus.right - thickness,
                ..focus
            },
        ] {
            painter.fill(&edge, resources.cool);
        }
    }
}

fn tab_focus(app: &mut App, backwards: bool) -> Option<Area> {
    let has_release_link = newer_release_tag(app).is_some();
    if app.footer_link_focused {
        app.footer_link_focused = false;
        return app.hints.tab(backwards);
    }

    let current_index = app.hints.focused.and_then(|focused| {
        app.hints
            .buttons
            .iter()
            .position(|hint| hint.target == focused)
    });
    let reaches_footer = has_release_link
        && if app.hints.buttons.is_empty() {
            current_index.is_none()
        } else {
            match (current_index, backwards) {
                (Some(0), true) => true,
                (Some(index), false) => index + 1 == app.hints.buttons.len(),
                _ => false,
            }
        };
    if reaches_footer {
        app.hints.focused = None;
        app.hints.open = None;
        app.footer_link_focused = true;
        return None;
    }
    app.hints.tab(backwards)
}

struct Painter {
    dc: HDC,
    /// Height of the visible area. Text wholly below it, or above the top, is
    /// clipped anyway, so it is not laid out at all: most of a tall view is
    /// off screen at any moment and this keeps each repaint cheap.
    visible_height: i32,
}

impl Painter {
    fn fill(&self, rect: &RECT, brush: HBRUSH) {
        // SAFETY: `rect` and `brush` are valid for the call.
        unsafe { FillRect(self.dc, rect, brush) };
    }

    fn text(&self, font: HFONT, color: COLORREF, text: &str, rect: &mut RECT, flags: u32) {
        let measuring = flags & DT_CALCRECT != 0;
        if !measuring && (rect.bottom <= 0 || rect.top >= self.visible_height) {
            return;
        }
        draw_text(self.dc, font, color, text, rect, flags);
    }

    fn line_size(&self, font: HFONT, text: &str) -> RECT {
        let mut bounds = RECT::default();
        self.text(font, 0, text, &mut bounds, DT_SINGLELINE | DT_CALCRECT);
        bounds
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

struct Dashboard<'a> {
    painter: &'a Painter,
    resources: &'a Resources,
    palette: &'a Palette,
    dpi: u32,
    columns: Columns,
    hints: &'a mut Hints,
    show_unavailable: bool,
    layout: &'a SectionLayout,
    keyboard_reorder: Option<&'a KeyboardReorder>,
    label_alignment: LabelAlignment,
}

fn rect(area: Area) -> RECT {
    RECT {
        left: area.left,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    }
}

fn section_drag_handle(bounds: Area, dpi: u32) -> Area {
    let s = |value| scale(value, dpi);
    let left = bounds.right - s(38);
    Area {
        left,
        top: bounds.top + s(6),
        right: left + s(28),
        bottom: bounds.top + s(32),
    }
}

fn section_info_button(copy_button: Area, header: RECT, dpi: u32) -> Area {
    let s = |value| scale(value, dpi);
    Area {
        left: copy_button.left - s(34),
        top: header.top,
        right: copy_button.left - s(4),
        bottom: header.bottom,
    }
}

fn section_copy_button(handle: Area, header: RECT, dpi: u32) -> Area {
    let s = |value| scale(value, dpi);
    let right = handle.left - s(4);
    Area {
        left: right - s(30),
        top: header.top,
        right,
        bottom: header.bottom,
    }
}

fn section_title_area(header: RECT, left: i32, right: i32, dpi: u32) -> RECT {
    let offset = scale(3, dpi);
    RECT {
        left,
        top: header.top + offset,
        right,
        bottom: header.bottom + offset,
    }
}

fn copy_icon(painter: &Painter, button: Area, color: HBRUSH, dpi: u32) {
    let s = |value| scale(value, dpi);
    let left = button.left + (button.right - button.left - s(16)) / 2;
    let top = button.top + (button.bottom - button.top - s(16)) / 2;
    let thickness = s(2);
    let outline = |left, top, right, bottom| {
        painter.fill(
            &RECT {
                left,
                top,
                right,
                bottom: top + thickness,
            },
            color,
        );
        painter.fill(
            &RECT {
                left,
                top: bottom - thickness,
                right,
                bottom,
            },
            color,
        );
        painter.fill(
            &RECT {
                left,
                top,
                right: left + thickness,
                bottom,
            },
            color,
        );
        painter.fill(
            &RECT {
                left: right - thickness,
                top,
                right,
                bottom,
            },
            color,
        );
    };

    outline(left + s(5), top, left + s(16), top + s(13));
    outline(left, top + s(4), left + s(11), top + s(16));
}

impl Dashboard<'_> {
    fn start(&mut self, card: Card, height: i32, note: Option<&'static str>) -> RECT {
        let s = |v| scale(v, self.dpi);
        let (p, r, colors) = (self.painter, self.resources, self.palette);
        let title_width = (self.columns.width - s(188)).max(1);
        let header_height = p
            .wrapped_height(r.heading, card.title(), title_width)
            .max(s(30));
        let body_offset = s(12) + header_height;
        let section = card.section();
        let collapsed = self.layout.is_collapsed(section);
        let column = self
            .layout
            .column(section)
            .unwrap_or_else(|| section.default_column());
        let body_height = if collapsed { 0 } else { height };
        let bounds = rect(
            self.columns
                .place_in(body_offset + body_height + s(10), column),
        );
        let section_bounds = Area {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        };
        let handle = section_drag_handle(section_bounds, self.dpi);
        let header = RECT {
            left: bounds.left + s(16),
            right: bounds.right - s(16),
            top: bounds.top + s(8),
            bottom: bounds.top + s(8) + header_height,
        };
        let copy_button = section_copy_button(handle, header, self.dpi);
        let info_button = section_info_button(copy_button, header, self.dpi);
        let toggle = Area {
            left: bounds.left,
            top: header.top,
            right: if note.is_some() {
                info_button.left
            } else {
                copy_button.left
            },
            bottom: header.bottom,
        };
        self.hints.sections.push(crate::view::SectionHit {
            section,
            bounds: section_bounds,
            handle,
            toggle,
        });
        if bounds.bottom > 0 && bounds.top < p.visible_height {
            p.card(&bounds, r, s(16));
            r.icons.card(p.dc, card, header.left, header.top + s(3));
            let mut disclosure = RECT {
                left: header.left + s(30),
                right: header.left + s(48),
                ..header
            };
            p.text(
                r.group,
                colors.accent,
                if collapsed { "+" } else { "-" },
                &mut disclosure,
                SINGLE_LINE | DT_CENTER,
            );
            let selected = self
                .keyboard_reorder
                .is_some_and(|reorder| reorder.section == section);
            if selected {
                fill_rounded(p.dc, &rect(handle), r.track, s(8));
            }
            for row in 0..3 {
                for column in 0..2 {
                    let left = handle.left + s(6 + column * 6);
                    let top = handle.top + s(7 + row * 6);
                    p.fill(
                        &RECT {
                            left,
                            top,
                            right: left + s(3),
                            bottom: top + s(3),
                        },
                        r.border,
                    );
                }
            }
            let title_right = (if note.is_some() {
                info_button.left
            } else {
                copy_button.left
            }) - s(4);
            let mut title = section_title_area(header, header.left + s(48), title_right, self.dpi);
            p.text(
                r.heading,
                if selected { colors.accent } else { colors.text },
                card.title(),
                &mut title,
                DT_WORDBREAK,
            );
            let copy_target = HintTarget::Copy(section);
            self.hints.buttons.push(Hint {
                target: copy_target,
                button: copy_button,
                text: "Copy the visible values in this section to the clipboard.",
            });
            if self.hints.focused == Some(copy_target) || self.hints.open == Some(copy_target) {
                fill_rounded(p.dc, &rect(copy_button), r.track, s(8));
            }
            if let Some(font) = r.action_font {
                p.text(
                    font,
                    colors.accent,
                    gdi::COPY_ACTION,
                    &mut rect(copy_button),
                    SINGLE_LINE | DT_CENTER,
                );
            } else {
                copy_icon(p, copy_button, r.accent, self.dpi);
            }
        }
        if let Some(text) = note {
            let target = HintTarget::Information(card);
            self.hints.buttons.push(Hint {
                target,
                button: info_button,
                text,
            });
            if self.hints.focused == Some(target) || self.hints.open == Some(target) {
                fill_rounded(p.dc, &rect(info_button), r.track, s(10));
            }
            if let Some(font) = r.action_font {
                p.text(
                    font,
                    colors.accent,
                    gdi::INFO_ACTION,
                    &mut rect(info_button),
                    SINGLE_LINE | DT_CENTER,
                );
            } else if !r
                .icons
                .info(p.dc, info_button.left + s(3), info_button.top + s(3))
            {
                // Keep the button visible even if Windows runs out of icon handles.
                p.text(
                    r.group,
                    colors.accent,
                    "i",
                    &mut rect(info_button),
                    SINGLE_LINE | DT_CENTER,
                );
            }
        }
        RECT {
            top: bounds.top + body_offset,
            bottom: if collapsed {
                bounds.top + body_offset
            } else {
                bounds.bottom - s(10)
            },
            ..header
        }
    }

    fn row_label_width(&self) -> i32 {
        let s = |value| scale(value, self.dpi);
        let content_width = self.columns.width - 2 * s(16);
        let app_font = if content_width < s(344) {
            self.resources.small
        } else {
            self.resources.body
        };
        shared_label_width(
            content_width,
            s(124),
            self.painter.line_size(app_font, MEMORY_LABEL).right + s(ROW_COLUMN_GAP / 2),
            s(112 + ROW_COLUMN_GAP / 2),
        )
    }

    fn memory_field(&self, font: HFONT, color: COLORREF, text: &str, mut bounds: RECT) {
        let p = self.painter;
        if bounds.bottom <= 0 || bounds.top >= p.visible_height {
            return;
        }
        let (private, rest, wrapped) = memory_spans(text, |line| {
            p.line_size(font, line).right <= bounds.right - bounds.left
        });
        let private_width = p.line_size(font, private).right;
        let mut first = RECT {
            right: bounds.left + private_width,
            ..bounds
        };
        let mut remainder = RECT {
            left: first.right,
            ..bounds
        };
        let flags = DT_SINGLELINE;
        p.text(font, self.palette.accent, private, &mut first, flags);
        p.text(font, color, rest, &mut remainder, flags);
        if !wrapped.is_empty() {
            bounds.top += p.line_size(font, private).bottom;
            p.text(font, color, wrapped, &mut bounds, DT_WORDBREAK);
        }
    }

    fn rows(&mut self, card: Card, rows: &[Row], note: Option<&'static str>) -> Option<RECT> {
        self.rows_with_visibility(card, rows, None, note)
    }

    fn rows_with_visibility(
        &mut self,
        card: Card,
        rows: &[Row],
        retained: Option<&[bool]>,
        note: Option<&'static str>,
    ) -> Option<RECT> {
        let rows = visible_rows(rows, self.show_unavailable, retained);
        rows.clone().next()?;
        if self.layout.is_collapsed(card.section()) {
            self.start(card, 0, note);
            return None;
        }
        let dpi = self.dpi;
        let s = |v| scale(v, dpi);
        let p = self.painter;
        let width = self.columns.width - 2 * s(16);
        let label_width = self.row_label_width();
        let value_width = width - label_width - s(ROW_COLUMN_GAP / 2);
        let font = if card == Card::App && width < s(344) {
            self.resources.small
        } else {
            self.resources.body
        };
        let heights: Vec<_> = rows
            .clone()
            .enumerate()
            .map(|(index, row)| {
                let row_font = if device_heading(card, row) {
                    self.resources.display_heading
                } else {
                    font
                };
                let wrapped = p.wrapped_height(row_font, &row.value, value_width);
                (
                    (wrapped + s(6)).max(s(26)),
                    s(row_top_gap(card, index, row)),
                )
            })
            .collect();
        let body = self.start(
            card,
            heights.iter().map(|(height, gap)| height + gap).sum(),
            note,
        );
        let mut top = body.top;
        for (row, (height, gap)) in rows.zip(heights) {
            top += gap;
            let (label_right, value_left) = row_column_edges(body.left, label_width, s);
            let mut label = RECT {
                top: top + s(3),
                right: label_right,
                bottom: top + height,
                ..body
            };
            let mut value = RECT {
                left: value_left,
                right: body.right,
                ..label
            };
            top += height;
            if device_heading(card, row) {
                p.text(
                    self.resources.display_heading,
                    self.palette.text,
                    &row.value,
                    &mut value,
                    DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                continue;
            }
            if card == Card::App && row.label == MEMORY_LABEL && !row.missing {
                if self.label_alignment == LabelAlignment::Right {
                    p.text(
                        font,
                        self.palette.muted,
                        row.label,
                        &mut label,
                        DT_SINGLELINE | DT_END_ELLIPSIS | DT_RIGHT,
                    );
                } else {
                    self.memory_field(font, self.palette.muted, row.label, label);
                }
                self.memory_field(font, self.palette.text, &row.value, value);
                if self.label_alignment == LabelAlignment::Right && labeled_row(row.label) {
                    let mut colon = RECT {
                        left: label.right,
                        right: value.left,
                        top: label.top,
                        bottom: label.bottom,
                    };
                    p.text(
                        font,
                        self.palette.muted,
                        ":",
                        &mut colon,
                        DT_SINGLELINE | DT_CENTER,
                    );
                }
                continue;
            }
            let label_flags = if self.label_alignment == LabelAlignment::Right {
                DT_SINGLELINE | DT_END_ELLIPSIS | DT_RIGHT
            } else {
                DT_SINGLELINE | DT_END_ELLIPSIS
            };
            p.text(font, self.palette.muted, row.label, &mut label, label_flags);
            if self.label_alignment == LabelAlignment::Right && labeled_row(row.label) {
                let mut colon = RECT {
                    left: label.right,
                    right: value.left,
                    top: label.top,
                    bottom: label.bottom,
                };
                p.text(
                    font,
                    self.palette.muted,
                    ":",
                    &mut colon,
                    DT_SINGLELINE | DT_CENTER,
                );
            }
            let color = if row.missing {
                self.palette.muted
            } else {
                self.palette.text
            };
            p.text(font, color, &row.value, &mut value, DT_WORDBREAK);
        }
        Some(body)
    }

    fn popup(&mut self, client: RECT) {
        let s = |v| scale(v, self.dpi);
        let (p, r) = (self.painter, self.resources);
        let Some(target) = self.hints.open.or(self.hints.focused) else {
            return;
        };
        let bounds = Area {
            left: s(8),
            top: s(menu::BAR_HEIGHT),
            right: client.right - s(8),
            bottom: client.bottom - s(4),
        };
        let Some(hint) = self.hints.buttons.iter().find(|h| {
            h.target == target && h.button.bottom > bounds.top && h.button.top < client.bottom
        }) else {
            self.hints.dismiss();
            return;
        };
        if self.hints.open.is_none() {
            return;
        }
        let pad = s(14);
        let area = hint_area(hint.button, bounds, s(356), |width| {
            p.wrapped_height(r.body, hint.text, width - 2 * pad) + 2 * pad
        });
        self.hints.popup = Some(area);
        let mut box_rect = rect(area);
        fill_rounded(p.dc, &box_rect, r.accent, s(14));
        box_rect.left += s(1);
        box_rect.right -= s(1);
        box_rect.top += s(1);
        box_rect.bottom -= s(1);
        fill_rounded(p.dc, &box_rect, r.card, s(12));
        let mut text = RECT {
            left: area.left + pad,
            top: area.top + pad,
            right: area.right - pad,
            bottom: area.bottom - pad,
        };
        p.text(
            r.body,
            self.palette.text,
            hint.text,
            &mut text,
            DT_WORDBREAK,
        );
    }
}

fn draw_fans(board: &mut Dashboard<'_>, app: &App, rows: &DashboardRows) {
    let dpi = board.dpi;
    let s = |value| scale(value, dpi);
    let count = app
        .snapshot
        .fans
        .iter()
        .filter(|fan| reading_visible(fan.rpm.is_some(), app.settings.show_unavailable))
        .count();
    if !reading_visible(count > 0, app.settings.show_unavailable) {
        return;
    }
    let tracking = app.temperature_tracking.enabled();
    let height = s(if tracking { 42 } else { 26 });
    let label_width = board.row_label_width();
    let mut row = board.start(
        Card::Fans,
        height * count.max(1) as i32,
        (!app.sampling_pending)
            .then(|| fan_explanation(&app.snapshot))
            .flatten(),
    );
    if board.layout.is_collapsed(Card::Fans.section()) {
        return;
    }
    if count == 0 {
        board.painter.text(
            board.resources.body,
            board.palette.muted,
            if app.sampling_pending {
                "Collecting fan readings..."
            } else {
                "Fan speed unavailable."
            },
            &mut row,
            SINGLE_LINE,
        );
    }
    for (index, fan) in app.snapshot.fans.iter().enumerate() {
        if !reading_visible(fan.rpm.is_some(), app.settings.show_unavailable) {
            continue;
        }
        let range = tracking
            .then(|| {
                let occurrence = fan_occurrence(&app.snapshot.fans, index);
                app.temperature_tracking.fan_range(&fan.label, occurrence)
            })
            .flatten();
        row.bottom = row.top + height;
        let (label_right, value_left) = row_column_edges(row.left, label_width, s);
        let mut label = RECT {
            right: label_right,
            bottom: row.top + s(24),
            ..row
        };
        board.painter.text(
            board.resources.body,
            board.palette.text,
            &fan.label,
            &mut label,
            SINGLE_LINE | DT_END_ELLIPSIS,
        );
        let mut value = RECT {
            left: value_left,
            bottom: row.top + s(24),
            ..row
        };
        board.painter.text(
            board.resources.body,
            if fan.rpm.is_some() {
                board.palette.text
            } else {
                board.palette.muted
            },
            &format_rpm(fan.rpm, &rows.numbers),
            &mut value,
            SINGLE_LINE,
        );
        if tracking && let Some(range) = range {
            let mut bounds = RECT {
                left: value_left,
                top: row.top + s(22),
                ..row
            };
            board.painter.text(
                board.resources.small,
                board.palette.muted,
                &format_fan_range(range, &rows.numbers),
                &mut bounds,
                SINGLE_LINE,
            );
        }
        row.top += height;
    }
}

fn format_fan_range(
    range: Extrema<u32>,
    numbers: &hardware_info::number_format::NumberFormat,
) -> String {
    format!(
        "Low: {} / High: {}",
        format_rpm(Some(range.low), numbers),
        format_rpm(Some(range.high), numbers)
    )
}

fn draw_temperature_markers(
    painter: &Painter,
    resources: &Resources,
    track: &RECT,
    range: Extrema<f64>,
    scale: impl Fn(i32) -> i32,
) {
    let marker_width = scale(2).max(1);
    let marker_top = track.top - scale(3);
    let marker_bottom = track.bottom + scale(3);
    let marker = |value: f64| {
        let position =
            track.left + ((track.right - track.left) as f64 * bar_fraction(value)).round() as i32;
        let left = (position - marker_width / 2).clamp(track.left, track.right - marker_width);
        RECT {
            left,
            right: left + marker_width,
            top: marker_top,
            bottom: marker_bottom,
        }
    };
    painter.fill(&marker(range.low), resources.accent);
    if range.high != range.low {
        painter.fill(&marker(range.high), resources.hot);
    }
}

fn draw_temperatures(board: &mut Dashboard<'_>, app: &App, rows: &DashboardRows) {
    let dpi = board.dpi;
    let s = |value| scale(value, dpi);
    let mut groups = visible_groups(&app.snapshot);
    groups.retain(|group| {
        app.snapshot.in_group(*group).any(|temperature| {
            reading_visible(temperature.celsius.is_some(), app.settings.show_unavailable)
        })
    });
    let count = app
        .snapshot
        .temperatures
        .iter()
        .filter(|temperature| {
            reading_visible(temperature.celsius.is_some(), app.settings.show_unavailable)
        })
        .count();
    if !reading_visible(count > 0, app.settings.show_unavailable) {
        return;
    }
    let row_height = s(26);
    let group_height = s(28);
    let body_height = groups.len() as i32 * group_height + count.max(1) as i32 * row_height;
    let mut body = board.start(
        Card::Temperatures,
        body_height,
        group_explanation(&app.snapshot),
    );
    if board.layout.is_collapsed(Card::Temperatures.section()) {
        return;
    }
    let (inner_left, inner_right) = (body.left, body.right);
    let mut row_top = body.top;
    if groups.is_empty() {
        board.painter.text(
            board.resources.body,
            board.palette.muted,
            if app.sampling_pending {
                "Collecting temperature readings..."
            } else {
                "No temperature sensors were found."
            },
            &mut body,
            SINGLE_LINE,
        );
    }
    let label_width = s(70);
    let bar_left = inner_left + label_width + s(8);
    let bar_right = (inner_right - s(80) - s(12)).max(bar_left + s(20));
    let bar_height = s(8);
    for group in groups {
        let mut heading = RECT {
            top: row_top + s(4),
            bottom: row_top + group_height,
            ..body
        };
        board.painter.text(
            board.resources.group,
            board.palette.text,
            group.name(),
            &mut heading,
            SINGLE_LINE,
        );
        row_top += group_height;
        for temperature in app.snapshot.in_group(group) {
            if !reading_visible(temperature.celsius.is_some(), app.settings.show_unavailable) {
                continue;
            }
            let row = RECT {
                left: inner_left,
                top: row_top,
                right: inner_right,
                bottom: row_top + row_height,
            };
            let mut label = RECT {
                right: inner_left + label_width,
                ..row
            };
            board.painter.text(
                board.resources.body,
                board.palette.text,
                &temperature.label,
                &mut label,
                SINGLE_LINE | DT_END_ELLIPSIS,
            );
            let bar_top = row_top + (row_height - bar_height) / 2;
            let track = RECT {
                left: bar_left,
                top: bar_top,
                right: bar_right,
                bottom: bar_top + bar_height,
            };
            board.painter.fill(&track, board.resources.track);
            if let Some(celsius) = temperature.celsius {
                let filled = ((bar_right - bar_left) as f64 * bar_fraction(celsius)).round() as i32;
                board.painter.fill(
                    &RECT {
                        right: bar_left + filled,
                        ..track
                    },
                    board.resources.heat_brush(heat(celsius)),
                );
            }
            if app.temperature_tracking.enabled()
                && let Some(range) = app
                    .temperature_tracking
                    .temperature_range(&temperature.id, &temperature.label)
            {
                draw_temperature_markers(board.painter, board.resources, &track, range, s);
            }
            let mut value = row;
            board.painter.text(
                board.resources.body,
                match temperature.celsius.map(heat) {
                    Some(Heat::Cool) => board.palette.text,
                    Some(Heat::Warm) => board.palette.warm,
                    Some(Heat::Hot) => board.palette.hot,
                    None => board.palette.muted,
                },
                &format_temperature(temperature.celsius, app.settings.unit, &rows.numbers),
                &mut value,
                SINGLE_LINE | DT_RIGHT,
            );
            row_top += row_height;
        }
    }
}

fn draw_ordered_sections(board: &mut Dashboard<'_>, app: &App, rows: &DashboardRows) -> (i32, i32) {
    let mut live_span = (i32::MAX, i32::MIN);
    for placement in app.section_layout.placements() {
        let card = placement.section.card();
        match card {
            Card::System => {
                board.rows(card, &rows.system, rows.system_note);
            }
            Card::Network => {
                board.rows(card, &rows.network, None);
            }
            Card::Bluetooth => {
                board.rows(card, &rows.bluetooth, None);
            }
            Card::Displays => {
                board.rows(card, &rows.displays, None);
            }
            Card::Mainboard if !rows.mainboard.is_empty() => {
                board.rows(card, &rows.mainboard, None);
            }
            Card::Power => {
                board.rows_with_visibility(
                    card,
                    &rows.power,
                    Some(&rows.power_visible),
                    Some(
                        "Capacity retention compares reported full-charge and design capacities; it is not a diagnosis. Smart Charging can limit current charge, but whether it affects the reported capacity is unknown. Charger wattage is shown only when Windows reports it.",
                    ),
                );
            }
            Card::Fans => draw_fans(board, app, rows),
            Card::Temperatures => draw_temperatures(board, app, rows),
            Card::Storage => {
                board.rows(
                    card,
                    &rows.storage,
                    Some(
                        "Missing values mean unsupported or failed queries, not zero or a healthy drive. Endurance used is an estimate, not a universal health score, and can exceed 100%. Storage is refreshed every five minutes while the window is active; a query may wake an idle drive.",
                    ),
                );
            }
            Card::OpticalDrives => {
                board.rows(
                    card,
                    &rows.optical_drives,
                    Some(
                        "Optical-drive inventory is read locally from Windows and does not inspect discs or read disc contents. Media type labels are inferred only from Windows-provided model or description text.",
                    ),
                );
            }
            Card::Processor | Card::Graphics | Card::NeuralProcessing | Card::Memory => {
                let (card_rows, note) = match card {
                    Card::Processor => (&rows.cpu, None),
                    Card::Graphics => (
                        &rows.graphics,
                        Some(
                            "Firmware zone names are not proof of a GPU temperature and cannot be matched to an adapter. Fan speeds and clocks are not attributed.",
                        ),
                    ),
                    Card::NeuralProcessing => (
                        &rows.neural,
                        Some(
                            "Windows lists compute accelerators, which are not necessarily NPUs. Firmware zones are not per-device readings; fan speeds and clocks are not attributed.",
                        ),
                    ),
                    Card::Memory => (&rows.memory, None),
                    _ => unreachable!(),
                };
                if let Some(body) = board.rows(card, card_rows, note) {
                    live_span.0 = live_span.0.min(body.top + app.scroll);
                    live_span.1 = live_span.1.max(body.bottom + app.scroll);
                }
            }
            Card::App => {
                board.rows(
                    card,
                    &process_rows(app.process.as_ref(), app.elevated, &rows.numbers),
                    app.process.is_some().then_some(MEMORY_NOTE),
                );
            }
            Card::Mainboard => {}
        }
    }
    live_span
}

/// Draws the whole view into `dc` and returns the full content height
/// (independent of the current scroll offset).
fn draw(dc: HDC, client: RECT, app: &App, hints: &mut Hints) -> i32 {
    if app.section_layout != SectionLayout::default()
        || app.section_drag.is_some()
        || app.drop_target.is_some()
        || app.keyboard_reorder.is_some()
    {
        return draw_custom_layout(dc, client, app, hints);
    }
    let Some(resources) = app.resources.as_ref() else {
        return 0;
    };
    let palette = app.palette();
    let s = |value: i32| scale(value, app.dpi);
    let painter = Painter {
        dc,
        visible_height: client.bottom - client.top,
    };

    // SAFETY: plain state change on a DC owned by this paint pass.
    unsafe { SetBkMode(dc, TRANSPARENT as i32) };
    painter.fill(&client, resources.background);

    let margin = s(MARGIN);
    let left = margin;
    let right = (client.right - margin).max(left + s(100));
    let bar_height = s(menu::BAR_HEIGHT);
    hints.buttons.clear();
    hints.sections.clear();
    hints.popup = None;
    let mut board = Dashboard {
        painter: &painter,
        resources,
        palette,
        dpi: app.dpi,
        hints,
        show_unavailable: app.settings.show_unavailable,
        layout: &app.section_layout,
        keyboard_reorder: app.keyboard_reorder.as_ref(),
        label_alignment: app.settings.label_alignment,
        columns: Columns::new(client.right, bar_height + margin - app.scroll, s),
    };
    let rows = app.dashboard_rows();
    let row_label_width = board.row_label_width();
    board.rows(Card::System, &rows.system, rows.system_note);
    board.rows(Card::Displays, &rows.displays, None);
    if !rows.mainboard.is_empty() {
        board.rows(Card::Mainboard, &rows.mainboard, None);
    }
    board.rows_with_visibility(
        Card::Power,
        &rows.power,
        Some(&rows.power_visible),
        Some(
            "Capacity retention compares reported full-charge and design capacities; it is not a diagnosis. Smart Charging can limit current charge, but whether it affects the reported capacity is unknown. Charger wattage is shown only when Windows reports it.",
        ),
    );
    let row_height = s(26);
    let fans = app
        .snapshot
        .fans
        .iter()
        .filter(|fan| reading_visible(fan.rpm.is_some(), app.settings.show_unavailable));
    let fan_count = fans.clone().count();
    if reading_visible(fan_count > 0, app.settings.show_unavailable) {
        let mut row = board.start(
            Card::Fans,
            row_height * fan_count.max(1) as i32,
            (!app.sampling_pending)
                .then(|| fan_explanation(&app.snapshot))
                .flatten(),
        );
        if fan_count == 0 {
            painter.text(
                resources.body,
                palette.muted,
                if app.sampling_pending {
                    "Collecting fan readings..."
                } else {
                    "Fan speed unavailable."
                },
                &mut row,
                SINGLE_LINE,
            );
        }
        for fan in fans {
            row.bottom = row.top + row_height;
            let (label_right, value_left) = row_column_edges(row.left, row_label_width, s);
            let mut label = RECT {
                right: label_right,
                ..row
            };
            let label_flags = if app.settings.label_alignment == LabelAlignment::Right {
                SINGLE_LINE | DT_END_ELLIPSIS | DT_RIGHT
            } else {
                SINGLE_LINE | DT_END_ELLIPSIS
            };
            painter.text(
                resources.body,
                palette.text,
                &fan.label,
                &mut label,
                label_flags,
            );
            if app.settings.label_alignment == LabelAlignment::Right {
                let mut colon = RECT {
                    left: label.right,
                    right: value_left,
                    top: label.top,
                    bottom: label.bottom,
                };
                painter.text(
                    resources.body,
                    palette.muted,
                    ":",
                    &mut colon,
                    SINGLE_LINE | DT_CENTER,
                );
            }
            let color = if fan.rpm.is_some() {
                palette.text
            } else {
                palette.muted
            };
            let mut value = RECT {
                left: value_left,
                ..row
            };
            painter.text(
                resources.body,
                color,
                &format_rpm(fan.rpm, &rows.numbers),
                &mut value,
                SINGLE_LINE,
            );
            row.top += row_height;
        }
    }

    let mut groups = visible_groups(&app.snapshot);
    groups.retain(|group| {
        app.snapshot.in_group(*group).any(|temperature| {
            reading_visible(temperature.celsius.is_some(), app.settings.show_unavailable)
        })
    });
    let temperature_count = app
        .snapshot
        .temperatures
        .iter()
        .filter(|temperature| {
            reading_visible(temperature.celsius.is_some(), app.settings.show_unavailable)
        })
        .count();
    if reading_visible(temperature_count > 0, app.settings.show_unavailable) {
        let group_height = s(28);
        let body_height =
            groups.len() as i32 * group_height + temperature_count.max(1) as i32 * row_height;
        let mut body = board.start(
            Card::Temperatures,
            body_height,
            group_explanation(&app.snapshot),
        );
        let (inner_left, inner_right) = (body.left, body.right);
        let mut row_top = body.top;
        if groups.is_empty() {
            painter.text(
                resources.body,
                palette.muted,
                if app.sampling_pending {
                    "Collecting temperature readings..."
                } else {
                    "No temperature sensors were found."
                },
                &mut body,
                SINGLE_LINE,
            );
        }
        let label_width = s(70);
        let value_width = s(80);
        let bar_left = inner_left + label_width + s(8);
        let bar_right = (inner_right - value_width - s(12)).max(bar_left + s(20));
        let bar_height = s(8);
        for group in groups {
            let mut rect = RECT {
                top: row_top + s(4),
                bottom: row_top + group_height,
                ..body
            };
            painter.text(
                resources.group,
                palette.text,
                group.name(),
                &mut rect,
                SINGLE_LINE,
            );
            row_top += group_height;
            for temperature in app.snapshot.in_group(group) {
                if !reading_visible(temperature.celsius.is_some(), app.settings.show_unavailable) {
                    continue;
                }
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
                    let filled =
                        ((bar_right - bar_left) as f64 * bar_fraction(celsius)).round() as i32;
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
                    &format_temperature(temperature.celsius, app.settings.unit, &rows.numbers),
                    &mut rect,
                    SINGLE_LINE | DT_RIGHT,
                );
                row_top += row_height;
            }
        }
    }
    board.rows(
        Card::Storage,
        &rows.storage,
        Some(
            "Missing values mean unsupported or failed queries, not zero or a healthy drive. Endurance used is an estimate, not a universal health score, and can exceed 100%. Storage is refreshed every five minutes while the window is active; a query may wake an idle drive.",
        ),
    );
    board.rows(
        Card::OpticalDrives,
        &rows.optical_drives,
        Some(
            "Optical-drive inventory is read locally from Windows and does not inspect discs or read disc contents. Media type labels are inferred only from Windows-provided model or description text.",
        ),
    );

    let mut live_span = (i32::MAX, i32::MIN);
    for (card, rows, note) in [
        (Card::Processor, &rows.cpu, None),
        (
            Card::Graphics,
            &rows.graphics,
            Some(
                "Firmware zone names are not proof of a GPU temperature and cannot be matched to an adapter. Fan speeds and clocks are not attributed.",
            ),
        ),
        (
            Card::NeuralProcessing,
            &rows.neural,
            Some(
                "Windows lists compute accelerators, which are not necessarily NPUs. Firmware zones are not per-device readings; fan speeds and clocks are not attributed.",
            ),
        ),
        (Card::Memory, &rows.memory, None),
        (Card::Network, &rows.network, None),
        (Card::Bluetooth, &rows.bluetooth, None),
    ] {
        if let Some(body) = board.rows(card, rows, note) {
            live_span.0 = live_span.0.min(body.top + app.scroll);
            live_span.1 = live_span.1.max(body.bottom + app.scroll);
        }
    }
    app.live_span.set(live_span);
    board.rows(
        Card::App,
        &process_rows(app.process.as_ref(), app.elevated, &rows.numbers),
        app.process.is_some().then_some(MEMORY_NOTE),
    );
    let mut y = board.columns.bottom();
    for warning in &app.snapshot.warnings {
        y += s(8);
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
        y += height;
    }

    board.popup(client);
    draw_menu_bar(&painter, resources, palette, app, client.right);

    // Add the scroll offset back so the result is the absolute content height.
    y + app.scroll
}

fn draw_custom_layout(dc: HDC, client: RECT, app: &App, hints: &mut Hints) -> i32 {
    let Some(resources) = app.resources.as_ref() else {
        return 0;
    };
    let palette = app.palette();
    let s = |value| scale(value, app.dpi);
    let painter = Painter {
        dc,
        visible_height: client.bottom - client.top,
    };
    // SAFETY: plain state change on a DC owned by this paint pass.
    unsafe { SetBkMode(dc, TRANSPARENT as i32) };
    painter.fill(&client, resources.background);

    let margin = s(MARGIN);
    let left = margin;
    let right = (client.right - margin).max(left + s(100));
    let status = reorder_status(app);
    let status_height = status.as_ref().map_or(0, |_| s(32));
    hints.buttons.clear();
    hints.sections.clear();
    hints.popup = None;
    let mut board = Dashboard {
        painter: &painter,
        resources,
        palette,
        dpi: app.dpi,
        hints,
        show_unavailable: app.settings.show_unavailable,
        layout: &app.section_layout,
        keyboard_reorder: app.keyboard_reorder.as_ref(),
        label_alignment: app.settings.label_alignment,
        columns: Columns::new(
            client.right,
            s(menu::BAR_HEIGHT + MARGIN) + status_height - app.scroll,
            s,
        ),
    };
    let rows = app.dashboard_rows();
    let live_span = draw_ordered_sections(&mut board, app, &rows);
    app.live_span.set(live_span);
    let mut y = board.columns.bottom();
    for warning in &app.snapshot.warnings {
        y += s(8);
        let message = format!("Warning: {warning}");
        let height = painter.wrapped_height(resources.small, &message, right - left);
        let mut bounds = RECT {
            left,
            top: y,
            right,
            bottom: y + height,
        };
        painter.text(
            resources.small,
            palette.hot,
            &message,
            &mut bounds,
            DT_WORDBREAK,
        );
        y += height;
    }
    if let Some(status) = status {
        let top = s(menu::BAR_HEIGHT);
        let status_rect = RECT {
            left: 0,
            top,
            right: client.right,
            bottom: top + status_height,
        };
        painter.fill(&status_rect, resources.card);
        let mut text = RECT {
            left: s(MARGIN),
            top: top + s(4),
            right,
            bottom: status_rect.bottom - s(4),
        };
        painter.text(
            resources.small,
            palette.accent,
            &status,
            &mut text,
            DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
        );
    }
    if let Some(target) = app.drop_target
        && let Some(hit) = board
            .hints
            .sections
            .iter()
            .find(|hit| hit.section == target.section)
    {
        let edge = if target.after {
            hit.bounds.bottom
        } else {
            hit.bounds.top
        };
        let thickness = s(3).max(1);
        painter.fill(
            &RECT {
                left: hit.bounds.left + s(8),
                top: edge - thickness / 2,
                right: hit.bounds.right - s(8),
                bottom: edge + thickness / 2 + 1,
            },
            resources.accent,
        );
    }
    board.popup(client);
    draw_menu_bar(&painter, resources, palette, app, client.right);
    y + app.scroll
}

/// The menu bar across the top: the "Settings" and "About" items, each
/// highlighted while the mouse is over it or its drop-down is open. Drawn last
/// so that content scrolling up passes underneath it.
fn draw_menu_bar(
    painter: &Painter,
    resources: &Resources,
    palette: &Palette,
    app: &App,
    width: i32,
) {
    let s = |value: i32| scale(value, app.dpi);
    let bar_height = s(menu::BAR_HEIGHT);
    painter.fill(
        &RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: bar_height,
        },
        resources.card,
    );
    painter.fill(
        &RECT {
            left: 0,
            top: bar_height - 1,
            right: width,
            bottom: bar_height,
        },
        resources.border,
    );

    for menu in BarMenu::ALL {
        let item = menu::bar_item(menu, s);
        let mut rect = RECT {
            left: item.left,
            top: item.top,
            right: item.right,
            bottom: item.bottom,
        };
        if app.bar_hot == Some(menu) || app.open_menu == Some(menu) {
            fill_rounded(painter.dc, &rect, resources.track, s(8));
        }
        painter.text(
            resources.body,
            palette.text,
            menu.title(),
            &mut rect,
            SINGLE_LINE | DT_CENTER,
        );
    }
}

#[cfg(test)]
#[path = "tests/window.rs"]
mod tests;
