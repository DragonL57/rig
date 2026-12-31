//! Windows and WSLg put screenshots on the clipboard as BMP, often with `BI_BITFIELDS` masks.
//! Convert them to PNG so rig's picture reader can send them inline (L1-INPUT, L2-STORAGE).

/// The smallest `BITMAPINFOHEADER` file's header: 14 file bytes + 40 DIB bytes.
const HEADER: usize = 54;
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

/// `bytes` as an RGB or RGBA PNG, when they are an uncompressed BMP this can read.
pub(super) fn to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < HEADER || !bytes.starts_with(b"BM") {
        return None;
    }
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
        ))
    };
    let u16_at = |at: usize| -> Option<u16> {
        Some(u16::from_le_bytes(
            bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
        ))
    };
    let offset = usize::try_from(u32_at(10)?).ok()?;
    if u32_at(14)? < 40 {
        return None;
    }
    let width = u32_at(18)?;
    let height = i32::from_le_bytes(bytes.get(22..26)?.try_into().ok()?);
    let top_down = height < 0;
    let height = height.unsigned_abs();
    let bpp = u16_at(28)?;
    let compression = u32_at(30)?;
    if width == 0 || height == 0 || width > 1 << 15 || height > 1 << 15 {
        return None;
    }
    let (channels, masks) = match (compression, bpp) {
        (BI_RGB, 24) => (3u32, None),
        (BI_RGB, 32) => (4, None),
        // Three RGB masks follow the 40-byte header, or sit at the start of a V4/V5 header.
        (BI_BITFIELDS, 32) => (4, Some([u32_at(54)?, u32_at(58)?, u32_at(62)?])),
        _ => return None,
    };
    let stride = width.checked_mul(channels)?.div_ceil(4).checked_mul(4)?;
    let end = offset.checked_add(usize::try_from(stride.checked_mul(height)?).ok()?)?;
    if end > bytes.len() {
        return None;
    }
    let mut raw = vec![];
    for y in 0..height {
        let row = if top_down { y } else { height - 1 - y };
        let at = offset + usize::try_from(row.checked_mul(stride)?).ok()?;
        raw.push(0); // PNG filter: none
        for x in 0..width {
            let start = usize::try_from(x.checked_mul(channels)?).ok()?;
            let from =
                at + usize::try_from(x.checked_mul(channels)?.checked_add(channels)?).ok()?;
            let pixel = bytes.get(at + start..from)?;
            match masks {
                None => raw.extend([pixel.get(2)?, pixel.get(1)?, pixel.first()?]),
                Some([r, g, b]) => {
                    let word = u32::from_le_bytes(pixel.try_into().ok()?);
                    raw.extend([bits(word, r), bits(word, g), bits(word, b)]);
                }
            }
            if channels == 4 {
                raw.push(255); // clipboard BMPs carry no useful alpha
            }
        }
    }
    png(width, height, channels, &raw)
}

/// The 8-bit value of a channel selected by `mask` in a 32-bit pixel word.
fn bits(word: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let low = mask.trailing_zeros();
    let width = mask.count_ones();
    let taken = (word >> low) & (mask >> low);
    let scaled = if width >= 8 {
        taken >> (width - 8)
    } else {
        (taken * 255) / ((1u32 << width) - 1)
    };
    u8::try_from(scaled.min(255)).unwrap_or(255)
}

/// `raw` PNG scanlines as a PNG file of `width` by `height` and `channels` bytes per pixel.
fn png(width: u32, height: u32, channels: u32, raw: &[u8]) -> Option<Vec<u8>> {
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend(width.to_be_bytes());
    ihdr.extend(height.to_be_bytes());
    ihdr.extend([8, if channels == 3 { 2 } else { 6 }, 0, 0, 0]);
    let compressed = zlib(raw)?;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, *b"IHDR", &ihdr);
    chunk(&mut out, *b"IDAT", &compressed);
    chunk(&mut out, *b"IEND", &[]);
    Some(out)
}

/// A zlib stream holding `raw` in uncompressed DEFLATE stored blocks.
fn zlib(raw: &[u8]) -> Option<Vec<u8>> {
    let parts: Vec<_> = raw.chunks(65535).collect();
    let mut out = Vec::with_capacity(raw.len() + parts.len() * 5 + 6);
    out.extend([0x78, 0x01]);
    for (at, part) in parts.iter().enumerate() {
        let len = u16::try_from(part.len()).ok()?;
        out.push(u8::from(at + 1 == parts.len())); // BFINAL on the last block
        out.extend(len.to_le_bytes());
        out.extend((!len).to_le_bytes());
        out.extend_from_slice(part);
    }
    out.extend(adler32(raw).to_be_bytes());
    Some(out)
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in parts.iter().flat_map(|part| part.iter().copied()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend(u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend(kind);
    out.extend_from_slice(data);
    out.extend(crc32(&[&kind, data]).to_be_bytes());
}

#[cfg(test)]
#[path = "bmp_tests.rs"]
mod tests;
