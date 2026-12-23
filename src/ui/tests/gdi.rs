use super::*;
use windows_sys::Win32::Graphics::Gdi::{
    DT_CENTER, DT_SINGLELINE, DT_VCENTER, FillRect, GetPixel, SetBkMode, TRANSPARENT,
};

// Positive tests
#[test]
fn fluent_action_font_has_both_glyphs_at_supported_dpi_scales() {
    for dpi in [96, 120, 144, 192] {
        let font = action_font(dpi).expect("Windows 11 supplies the Fluent action glyphs");
        // SAFETY: the returned font is owned by this test and was not selected.
        unsafe { DeleteObject(font) };
    }
}

#[test]
fn action_glyphs_render_distinctly_in_light_and_dark_themes() {
    for (background, foreground) in [(0xFFFFFF, 0x0068BE), (0x2B2B2B, 0xFFC374)] {
        for dpi in [96, 192] {
            let size = scale(30, dpi);
            let font = action_font(dpi).expect("Windows 11 supplies the Fluent action glyphs");
            // SAFETY: this test owns the memory DC, bitmap, font and brush until cleanup.
            unsafe {
                let dc = CreateCompatibleDC(std::ptr::null_mut());
                assert!(!dc.is_null());
                let bitmap = CreateBitmap(size, size, 1, 32, std::ptr::null());
                assert!(!bitmap.is_null());
                let old_bitmap = SelectObject(dc, bitmap);
                let old_font = SelectObject(dc, font);
                let background_brush = CreateSolidBrush(background);
                assert!(!background_brush.is_null());
                SetBkMode(dc, TRANSPARENT as i32);
                let mut shapes = Vec::new();
                for glyph in [COPY_ACTION, INFO_ACTION] {
                    let mut bounds = RECT {
                        left: 0,
                        top: 0,
                        right: size,
                        bottom: size,
                    };
                    assert_ne!(FillRect(dc, &bounds, background_brush), 0);
                    assert_eq!(GetPixel(dc, 0, 0), background);
                    draw_text(
                        dc,
                        font,
                        foreground,
                        glyph,
                        &mut bounds,
                        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
                    );
                    let pixels: Vec<_> = (0..size)
                        .flat_map(|y| (0..size).map(move |x| GetPixel(dc, x, y)))
                        .collect();
                    assert!(pixels.iter().any(|pixel| *pixel != background));
                    shapes.push(pixels);
                }
                assert_ne!(shapes[0], shapes[1]);
                SelectObject(dc, old_font);
                SelectObject(dc, old_bitmap);
                DeleteObject(background_brush);
                DeleteObject(bitmap);
                DeleteDC(dc);
                DeleteObject(font);
            }
        }
    }
}

// Negative tests
#[test]
fn substituted_font_does_not_replace_action_glyphs() {
    assert!(action_font_for_face(96, "Hardware Info Missing Test Font").is_none());
}
