//! Small GDI and message helpers shared by the main window and its Settings
//! drop-down.
#![allow(unsafe_code)]

use windows_sys::Win32::Foundation::{COLORREF, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_NOPREFIX, DrawTextW, FF_DONTCARE, GetStockObject, HBRUSH,
    HDC, HFONT, HGDIOBJ, HPEN, NULL_PEN, OUT_DEFAULT_PRECIS, PS_SOLID, RoundRect, SelectObject,
    SetTextColor,
};

use hardware_info::win::wide;

/// Scales a 96-DPI length to the given DPI, rounding to nearest.
pub fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

pub fn font(dpi: u32, pixels: i32, weight: u32) -> HFONT {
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

pub fn brush(color: COLORREF) -> HBRUSH {
    // SAFETY: plain value argument.
    unsafe { CreateSolidBrush(color) }
}

pub fn pen(color: COLORREF) -> HPEN {
    // SAFETY: plain value arguments.
    unsafe { CreatePen(PS_SOLID, 1, color) }
}

/// The client position carried by a mouse message's `lparam`.
pub fn client_point(lparam: LPARAM) -> (i32, i32) {
    (
        i32::from((lparam & 0xFFFF) as u16 as i16),
        i32::from(((lparam >> 16) & 0xFFFF) as u16 as i16),
    )
}

/// Draws `text` in `font` and `color`; `flags` are `DrawTextW` flags.
pub fn draw_text(dc: HDC, font: HFONT, color: COLORREF, text: &str, rect: &mut RECT, flags: u32) {
    // DrawTextW reads through the pointer even for a zero length, and an
    // empty Vec's pointer is dangling.
    if text.is_empty() {
        return;
    }
    let utf16: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the font is valid; the buffer is valid for `len` elements.
    unsafe {
        SelectObject(dc, font as HGDIOBJ);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            utf16.as_ptr(),
            utf16.len() as i32,
            rect,
            flags | DT_NOPREFIX,
        );
    }
}

/// Fills a rounded rectangle (or, with `radius` equal to its size, a circle)
/// with `brush` and no outline.
pub fn fill_rounded(dc: HDC, rect: &RECT, brush: HBRUSH, radius: i32) {
    // SAFETY: stock objects need no cleanup, and the previous selections are
    // restored before returning.
    unsafe {
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let old_brush = SelectObject(dc, brush as HGDIOBJ);
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius,
            radius,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
}
