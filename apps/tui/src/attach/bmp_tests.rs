use super::*;

/// A 1x1 24-bit red BMP, as in pi's WSLg clipboard conversion test.
fn red_24() -> Vec<u8> {
    let mut bytes = vec![];
    bytes.extend(b"BM");
    bytes.extend(58u32.to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(54u32.to_le_bytes());
    bytes.extend(40u32.to_le_bytes());
    bytes.extend(1i32.to_le_bytes());
    bytes.extend(1i32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(24u16.to_le_bytes());
    bytes.extend(BI_RGB.to_le_bytes());
    bytes.extend(4u32.to_le_bytes());
    bytes.extend([0; 16]);
    bytes.extend([0, 0, 255, 0]); // BGR red, pad to four bytes
    bytes
}

/// A 2x2 32-bit `BI_BITFIELDS` BMP with WSLg's RGB masks.
fn bitfields_32(top_down: bool) -> Vec<u8> {
    let height: i32 = if top_down { -2 } else { 2 };
    let mut bytes = vec![];
    bytes.extend(b"BM");
    bytes.extend(82u32.to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(66u32.to_le_bytes());
    bytes.extend(40u32.to_le_bytes());
    bytes.extend(2i32.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(32u16.to_le_bytes());
    bytes.extend(BI_BITFIELDS.to_le_bytes());
    bytes.extend(16u32.to_le_bytes());
    bytes.extend([0; 16]);
    bytes.extend(0x00ff_0000u32.to_le_bytes());
    bytes.extend(0x0000_ff00u32.to_le_bytes());
    bytes.extend(0x0000_00ffu32.to_le_bytes());
    for row in 0..2 {
        for col in 0..2 {
            let (r, g, b) = match (row, col) {
                (0, 0) => (255, 0, 0),
                (0, 1) => (0, 255, 0),
                (1, 0) => (0, 0, 255),
                _ => (255, 255, 255),
            };
            bytes.extend([b, g, r, 255]);
        }
    }
    bytes
}

/// The PNG's `IDAT` data as raw scanlines (filter byte + pixels), stored uncompressed.
fn scanlines(png: &[u8]) -> Vec<u8> {
    let at = png.windows(4).position(|w| w == b"IDAT").unwrap() + 4;
    let size = u32::from_be_bytes(png[at - 8..at - 4].try_into().unwrap()) as usize;
    let zlib = &png[at..at + size];
    let mut raw = vec![];
    let mut at = 2; // past the zlib header
    while at < zlib.len() - 4 {
        let len = usize::from(u16::from_le_bytes(zlib[at + 1..at + 3].try_into().unwrap()));
        raw.extend_from_slice(&zlib[at + 5..at + 5 + len]);
        at += 5 + len;
    }
    raw
}

#[test]
fn a_24_bit_bmp_becomes_an_rgb_png() {
    let png = to_png(&red_24()).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(&png[16..24], &[0, 0, 0, 1, 0, 0, 0, 1]); // 1x1
    assert_eq!(png[25], 2); // RGB, 8 bits
    assert_eq!(scanlines(&png), [0, 255, 0, 0]);
}

#[test]
fn a_wslg_bitfields_bmp_becomes_an_rgba_png_upright() {
    let png = to_png(&bitfields_32(false)).unwrap();
    assert_eq!(&png[16..24], &[0, 0, 0, 2, 0, 0, 0, 2]);
    assert_eq!(png[25], 6); // RGBA, 8 bits
    assert_eq!(
        scanlines(&png),
        [
            0, 0, 0, 255, 255, 255, 255, 255, 255, // top row: blue, white
            0, 255, 0, 0, 255, 0, 255, 0, 255, // bottom row: red, green
        ]
    );
}

#[test]
fn a_top_down_bitfields_bmp_is_saved_as_it_looks() {
    let png = to_png(&bitfields_32(true)).unwrap();
    assert_eq!(
        scanlines(&png),
        [
            0, 255, 0, 0, 255, 0, 255, 0, 255, // top row: red, green
            0, 0, 0, 255, 255, 255, 255, 255, 255, // bottom row: blue, white
        ]
    );
}

#[test]
fn a_broken_or_compressed_bmp_is_refused() {
    assert_eq!(to_png(b"BMshort"), None);
    let mut compressed = bitfields_32(false);
    compressed[30..34].copy_from_slice(&1u32.to_le_bytes()); // RLE8
    assert_eq!(to_png(&compressed), None);
    assert_eq!(to_png(&red_24()[..30]), None);
}
