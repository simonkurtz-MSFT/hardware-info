//! Small GDI and message helpers shared by the main window and its Settings
//! drop-down, and the program's icon as a Windows icon handle.
#![allow(unsafe_code)]

use windows_sys::Win32::Foundation::{COLORREF, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateBitmap, CreateCompatibleDC, CreateFontW,
    CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DT_NOPREFIX, DeleteDC,
    DeleteObject, DrawTextW, FF_DONTCARE, GGI_MARK_NONEXISTING_GLYPHS, GetGlyphIndicesW,
    GetStockObject, GetTextFaceW, HBRUSH, HDC, HFONT, HGDIOBJ, HPEN, NULL_PEN, OUT_DEFAULT_PRECIS,
    PS_SOLID, RoundRect, SelectObject, SetTextColor,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DI_NORMAL, DestroyIcon, DrawIconEx, HICON, ICONINFO,
};

use crate::{glyph, icon, view::Card};
use hardware_info::win::wide;

/// Scales a 96-DPI length to the given DPI, rounding to nearest.
pub fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

pub fn font(dpi: u32, pixels: i32, weight: u32) -> HFONT {
    font_for_face(dpi, pixels, weight, "Segoe UI")
}

fn font_for_face(dpi: u32, pixels: i32, weight: u32, name: &str) -> HFONT {
    let face = wide(name);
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

/// Windows 11's scalable action glyphs; the caller owns the returned font.
pub fn action_font(dpi: u32) -> Option<HFONT> {
    action_font_for_face(dpi, "Segoe Fluent Icons")
}

fn action_font_for_face(dpi: u32, name: &str) -> Option<HFONT> {
    let font = font_for_face(dpi, 24, 400, name);
    if font.is_null() {
        return None;
    }
    // SAFETY: the screen-compatible memory DC is owned and deleted here.
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    if dc.is_null() {
        // SAFETY: font is owned here and was never selected.
        unsafe { DeleteObject(font) };
        return None;
    }
    let mut actual = [0u16; 64];
    let mut glyphs = [0u16; 2];
    let characters = [0xE8C8u16, 0xE946u16];
    // SAFETY: font and DC are live; output buffers cover the specified lengths.
    let supported = unsafe {
        let previous = SelectObject(dc, font);
        let length = GetTextFaceW(dc, actual.len() as i32, actual.as_mut_ptr());
        let count = GetGlyphIndicesW(
            dc,
            characters.as_ptr(),
            characters.len() as i32,
            glyphs.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        );
        if !previous.is_null() {
            SelectObject(dc, previous);
        }
        DeleteDC(dc);
        !previous.is_null()
            && length > 0
            && String::from_utf16_lossy(&actual[..length as usize])
                .trim_end_matches('\0')
                .eq_ignore_ascii_case(name)
            && count == characters.len() as u32
            && !glyphs.contains(&0xFFFF)
    };
    if supported {
        Some(font)
    } else {
        // SAFETY: the font is no longer selected and is owned here.
        unsafe { DeleteObject(font) };
        None
    }
}

/// Fluent icon-font code points for section actions.
pub const COPY_ACTION: &str = "\u{e8c8}";
pub const INFO_ACTION: &str = "\u{e946}";

pub fn brush(color: COLORREF) -> HBRUSH {
    // SAFETY: plain value argument.
    unsafe { CreateSolidBrush(color) }
}

pub fn pen(color: COLORREF) -> HPEN {
    // SAFETY: plain value arguments.
    unsafe { CreatePen(PS_SOLID, 1, color) }
}

/// The dashboard card icons are created with the other DPI-dependent resources,
/// never while painting or sampling.
pub struct DashboardIcons {
    cards: [HICON; glyph::CARDS.len()],
    info: HICON,
    size: i32,
}

impl DashboardIcons {
    pub fn new(dpi: u32) -> Self {
        let size = scale(24, dpi);
        let mut cards = [std::ptr::null_mut(); glyph::CARDS.len()];
        for (card, data) in glyph::CARDS {
            cards[card as usize] =
                icon_from_pixels(size, &glyph::render_card(card, data, size as usize));
        }
        Self {
            cards,
            info: icon_from_pixels(size, &glyph::render(glyph::INFO, size as usize)),
            size,
        }
    }

    pub fn card(&self, dc: HDC, card: Card, x: i32, y: i32) {
        self.draw(dc, self.cards[card as usize], x, y);
    }

    pub fn info(&self, dc: HDC, x: i32, y: i32) -> bool {
        self.draw(dc, self.info, x, y)
    }

    fn draw(&self, dc: HDC, icon: HICON, x: i32, y: i32) -> bool {
        // SAFETY: the paint pass owns the DC and the icon belongs to this cache.
        !icon.is_null()
            && unsafe {
                DrawIconEx(
                    dc,
                    x,
                    y,
                    icon,
                    self.size,
                    self.size,
                    0,
                    std::ptr::null_mut(),
                    DI_NORMAL,
                ) != 0
            }
    }
}

impl Drop for DashboardIcons {
    fn drop(&mut self) {
        for icon in self.cards.iter().copied().chain([self.info]) {
            if !icon.is_null() {
                // SAFETY: each non-shared icon is owned by this cache and destroyed once.
                unsafe { DestroyIcon(icon) };
            }
        }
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
    icon_from_pixels(size, &icon::render(side))
}

fn icon_from_pixels(size: i32, pixels: &[u32]) -> HICON {
    let side = size as usize;
    assert!(size > 0 && pixels.len() == side * side);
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

#[cfg(test)]
#[path = "tests/gdi.rs"]
mod tests;
