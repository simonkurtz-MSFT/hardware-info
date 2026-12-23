//! Build-time ICO encoding of the same thermometer used by the running window.

use crate::icon;

const SIZES: [u32; 6] = [16, 32, 48, 64, 256, 512];

fn u16_le(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn u32_le(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

/// Encodes bottom-up 32-bit DIB images and transparency masks for Explorer.
pub fn encode() -> Vec<u8> {
    let mut result = Vec::new();
    u16_le(&mut result, 0);
    u16_le(&mut result, 1);
    u16_le(&mut result, SIZES.len() as u16);
    let mut offset = 6 + 16 * SIZES.len() as u32;
    for size in SIZES {
        let mask_stride = size.div_ceil(32) * 4;
        let length = 40 + size * size * 4 + mask_stride * size;
        result.extend_from_slice(&[size as u8, size as u8, 0, 0]);
        u16_le(&mut result, 1);
        u16_le(&mut result, 32);
        u32_le(&mut result, length);
        u32_le(&mut result, offset);
        offset += length;
    }
    for size in SIZES {
        let mask_stride = size.div_ceil(32) * 4;
        u32_le(&mut result, 40);
        u32_le(&mut result, size);
        u32_le(&mut result, size * 2);
        u16_le(&mut result, 1);
        u16_le(&mut result, 32);
        for value in [0, size * size * 4, 0, 0, 0, 0] {
            u32_le(&mut result, value);
        }
        let pixels = icon::render(size as usize);
        for row in (0..size as usize).rev() {
            for pixel in &pixels[row * size as usize..(row + 1) * size as usize] {
                u32_le(&mut result, *pixel);
            }
        }
        // The AND mask is used by consumers that do not support alpha.
        for row in (0..size as usize).rev() {
            let mut mask = vec![0u8; mask_stride as usize];
            for column in 0..size as usize {
                if pixels[row * size as usize + column] >> 24 == 0 {
                    mask[column / 8] |= 0x80 >> (column % 8);
                }
            }
            result.extend_from_slice(&mask);
        }
    }
    result
}

#[cfg(test)]
#[path = "tests/icon_file.rs"]
mod tests;
