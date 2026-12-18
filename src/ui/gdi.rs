//! Small GDI and message helpers shared by the main window and its Settings
//! drop-down, and the program's icon as a Windows icon handle.
#![allow(unsafe_code)]

use windows_sys::Win32::Foundation::{COLORREF, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateBitmap, CreateFontW, CreatePen, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_NOPREFIX, DeleteObject, DrawTextW, FF_DONTCARE,
    GetStockObject, HBRUSH, HDC, HFONT, HGDIOBJ, HPEN, NULL_PEN, OUT_DEFAULT_PRECIS, PS_SOLID,
    RoundRect, SelectObject, SetTextColor,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

use crate::icon;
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

pub fn pen(color: COLORREF, width: i32) -> HPEN {
    // SAFETY: plain value arguments.
    unsafe { CreatePen(PS_SOLID, width, color) }
}

/// Small vector glyphs in a 24-unit square. All cards share one GDI pen.
pub fn card_glyph(dc: HDC, card: crate::view::Card, x: i32, y: i32, size: i32, stroke: HPEN) {
    use crate::view::Card;
    use windows_sys::Win32::Graphics::Gdi::{Ellipse, LineTo, MoveToEx, NULL_BRUSH};

    let sx = |v: i32| x + (v * size + 12) / 24;
    let sy = |v: i32| y + (v * size + 12) / 24;
    // SAFETY: the DC and pen are live and the prior selections are restored below.
    let (old_pen, old_brush) = unsafe {
        (
            SelectObject(dc, stroke),
            SelectObject(dc, GetStockObject(NULL_BRUSH)),
        )
    };
    let path = |points: &[(i32, i32)]| {
        // SAFETY: these calls draw at integer coordinates in the current DC.
        unsafe {
            MoveToEx(dc, sx(points[0].0), sy(points[0].1), std::ptr::null_mut());
            for &(px, py) in &points[1..] {
                LineTo(dc, sx(px), sy(py));
            }
        }
    };
    let frame = |l, t, r, b| path(&[(l, t), (r, t), (r, b), (l, b), (l, t)]);
    match card {
        Card::System => {
            frame(2, 4, 22, 17);
            path(&[(12, 17), (12, 21)]);
            path(&[(7, 21), (17, 21)]);
        }
        Card::Temperatures => {
            path(&[
                (7, 14),
                (7, 4),
                (9, 2),
                (11, 2),
                (13, 4),
                (13, 14),
                (15, 16),
                (15, 19),
                (12, 22),
                (8, 22),
                (5, 19),
                (5, 16),
                (7, 14),
            ]);
            path(&[(10, 9), (10, 19)]);
            for t in [5, 10] {
                path(&[(16, t), (20, t)]);
            }
        }
        Card::Fans => {
            let mut blade = [(11, 10), (8, 6), (9, 3), (14, 2), (16, 4), (13, 10)];
            for _ in 0..4 {
                path(&blade);
                blade = blade.map(|(x, y)| (24 - y, x));
            }
            // SAFETY: draws the hub into the same DC with a stock hollow brush.
            unsafe { Ellipse(dc, sx(9), sy(9), sx(15) + 1, sy(15) + 1) };
        }
        Card::Processor => {
            frame(5, 5, 19, 19);
            frame(9, 9, 15, 15);
            for p in [8, 12, 16] {
                for (a, b) in [(2, 5), (19, 22)] {
                    path(&[(p, a), (p, b)]);
                    path(&[(a, p), (b, p)]);
                }
            }
        }
        Card::Memory => {
            frame(2, 6, 22, 17);
            for p in [6, 10, 14, 18] {
                path(&[(p, 9), (p, 14)]);
                path(&[(p, 17), (p, 20)]);
            }
        }
        Card::Mainboard => {
            frame(3, 3, 21, 21);
            frame(7, 7, 12, 12);
            path(&[(17, 7), (17, 13)]);
            path(&[(7, 17), (17, 17)]);
        }
        Card::App => {
            frame(2, 4, 22, 20);
            path(&[(2, 8), (22, 8)]);
            path(&[(5, 14), (9, 14), (11, 11), (14, 17), (16, 14), (20, 14)]);
        }
    }
    // SAFETY: restore the original GDI objects before the caller reuses the DC.
    unsafe {
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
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

/// The program's icon at `size` by `size` pixels, or null if Windows could not
/// make it. The caller owns it and frees it with `DestroyIcon`.
pub fn app_icon(size: i32) -> HICON {
    let Ok(side) = usize::try_from(size) else {
        return std::ptr::null_mut();
    };
    if side == 0 {
        return std::ptr::null_mut();
    }
    let pixels = icon::render(side);
    // A monochrome mask has one bit per pixel in rows padded to 16 bits. It is
    // ignored for a color bitmap that carries alpha, but it must exist.
    let mask = vec![0u8; side.div_ceil(16) * 2 * side];
    // SAFETY: both buffers cover exactly the bitmaps described: `size` by
    // `size` pixels of 32 bits, and `size` rows of the mask. The bitmaps are
    // copied by CreateIconIndirect, so they are deleted straight afterwards.
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, pixels.as_ptr().cast());
        let hole = CreateBitmap(size, size, 1, 1, mask.as_ptr().cast());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hole,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color as HGDIOBJ);
        DeleteObject(hole as HGDIOBJ);
        icon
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
