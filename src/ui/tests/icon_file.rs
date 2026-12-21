use super::*;

// Positive tests: the fixed-size encoder has no user input or error path.
#[test]
fn explorer_images_contain_the_same_pixels_as_the_running_icon() {
    let bytes = encode();
    assert_eq!(&bytes[..6], &[0, 0, 1, 0, 5, 0]);
    for (index, size) in SIZES.into_iter().enumerate() {
        let entry = 6 + index * 16;
        assert_eq!(bytes[entry], size as u8);
        assert_eq!(bytes[entry + 1], size as u8);
        let length = u32::from_le_bytes(bytes[entry + 8..entry + 12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(bytes[entry + 12..entry + 16].try_into().unwrap()) as usize;
        assert!(offset + length <= bytes.len());
        let stride = size.div_ceil(32) as usize * 4;
        assert_eq!(
            length,
            40 + size as usize * size as usize * 4 + stride * size as usize
        );
        assert_eq!(
            u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()),
            size
        );
        assert_eq!(
            u32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap()),
            size * 2
        );
        let pixels = icon::render(size as usize);
        for row in 0..size as usize {
            for column in 0..size as usize {
                let position = offset + 40 + (row * size as usize + column) * 4;
                let pixel = u32::from_le_bytes(bytes[position..position + 4].try_into().unwrap());
                assert_eq!(
                    pixel,
                    pixels[(size as usize - 1 - row) * size as usize + column]
                );
                let mask = bytes
                    [offset + 40 + size as usize * size as usize * 4 + row * stride + column / 8];
                assert_eq!(mask & (0x80 >> (column % 8)) != 0, pixel >> 24 == 0);
            }
        }
    }
}
