//! LoomTrak application icon.
//!
//! The two canonical pixel-art grids live in `assets/icons/loomtrak-16.txt`
//! and `loomtrak-32.txt`. The PNG/ICO/SVG files beside them are rendered from
//! the same grids for desktop launchers and packaging. At runtime the grids
//! are decoded into the multi-size ARGB buffer that X11 window managers read
//! from `_NET_WM_ICON`.

/// One character per pixel: `.` is transparent, every other character maps to
/// a palette colour in [`pixel_argb`].
pub const ICON16_SOURCE: &str = include_str!("../../assets/icons/loomtrak-16.txt");
pub const ICON32_SOURCE: &str = include_str!("../../assets/icons/loomtrak-32.txt");

pub const ICON16_SIZE: usize = 16;
pub const ICON32_SIZE: usize = 32;

/// Palette colour for a grid character as `0xRRGGBB`. `.` returns `None`.
pub fn pixel_rgb(ch: char) -> Option<u32> {
    match ch {
        '.' => None,
        'B' => Some(0x071022),
        'b' => Some(0x0A1730),
        'l' => Some(0x0D1C3A),
        'R' => Some(0x8CEBFF),
        'r' => Some(0x27C7F2),
        'd' => Some(0x0D6F9F),
        'e' => Some(0x0A3150),
        'E' => Some(0x08243A),
        'C' => Some(0x8CF2FF),
        'c' => Some(0x25C8F2),
        'v' => Some(0x117FAD),
        'Y' => Some(0xFFF0A0),
        'y' => Some(0xFFD23F),
        'O' => Some(0xB98712),
        'M' => Some(0xFF58A8),
        'm' => Some(0xFF83C0),
        'G' => Some(0x7CFF6B),
        'h' => Some(0x031024),
        _ => None,
    }
}

/// Opaque black-alpha ARGB pixel (`0xAARRGGBB`) for a grid character;
/// transparent pixels are `0x00000000`.
pub fn pixel_argb(ch: char) -> Result<u32, String> {
    match ch {
        '.' => Ok(0),
        _ => pixel_rgb(ch)
            .map(|rgb| 0xFF00_0000 | rgb)
            .ok_or_else(|| format!("unknown icon palette character '{ch}'")),
    }
}

/// Decode a square character grid into row-major `0xAARRGGBB` pixels.
pub fn decode_grid(source: &str, expected: usize) -> Result<Vec<u32>, String> {
    let rows: Vec<&str> = source
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    if rows.len() != expected {
        return Err(format!(
            "icon grid has {} rows, expected {expected}",
            rows.len()
        ));
    }
    let mut pixels = Vec::with_capacity(expected * expected);
    for (y, row) in rows.iter().enumerate() {
        let chars: Vec<char> = row.chars().collect();
        if chars.len() != expected {
            return Err(format!(
                "icon grid row {y} has {} columns, expected {expected}",
                chars.len()
            ));
        }
        for (x, ch) in chars.into_iter().enumerate() {
            let px = pixel_argb(ch).map_err(|e| format!("icon grid row {y}, column {x}: {e}"))?;
            pixels.push(px);
        }
    }
    Ok(pixels)
}

/// The embedded 16x16 icon as `0xAARRGGBB` pixels.
pub fn pixels_16() -> Result<Vec<u32>, String> {
    decode_grid(ICON16_SOURCE, ICON16_SIZE)
}

/// The embedded 32x32 icon as `0xAARRGGBB` pixels.
pub fn pixels_32() -> Result<Vec<u32>, String> {
    decode_grid(ICON32_SOURCE, ICON32_SIZE)
}

/// Multi-size X11 `_NET_WM_ICON` buffer: `[16, 16, pixels…, 32, 32, pixels…]`.
/// Each `u64` carries one 32-bit CARDINAL in its low bits, as expected by
/// minifb's `Icon::Buffer`.
pub fn x11_icon_buffer() -> Result<Vec<u64>, String> {
    let mut buf = Vec::with_capacity(2 + ICON16_SIZE * ICON16_SIZE + 2 + ICON32_SIZE * ICON32_SIZE);
    push_icon(&mut buf, ICON16_SIZE, pixels_16()?);
    push_icon(&mut buf, ICON32_SIZE, pixels_32()?);
    Ok(buf)
}

fn push_icon(buf: &mut Vec<u64>, size: usize, pixels: Vec<u32>) {
    buf.push(size as u64);
    buf.push(size as u64);
    buf.extend(pixels.into_iter().map(|px| px as u64));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_grids_decode_to_square_rgba_pixels() {
        let p16 = pixels_16().expect("16px grid");
        let p32 = pixels_32().expect("32px grid");
        assert_eq!(p16.len(), 16 * 16);
        assert_eq!(p32.len(), 32 * 32);
        // Rounded transparent corners, opaque interior pixel with alpha set.
        assert_eq!(p16[0], 0);
        assert_eq!(p32[0], 0);
        assert_eq!(p32[31 * 32 + 31], 0);
        assert_eq!(p16[8 * 16 + 8] >> 24, 0xFF);
        assert_eq!(p32[16 * 32 + 16] >> 24, 0xFF);
        // A known rim pixel from the grid (row 0, centre).
        assert_eq!(p32[16], 0xFF8C_EBFF);
    }

    #[test]
    fn x11_buffer_contains_16_then_32_with_headers() {
        let buf = x11_icon_buffer().expect("icon buffer");
        assert_eq!(buf.len(), 2 + 16 * 16 + 2 + 32 * 32);
        assert_eq!((buf[0], buf[1]), (16, 16));
        let p16 = pixels_16().unwrap();
        assert_eq!(buf[2], p16[0] as u64);
        assert_eq!(buf[2 + p16.len()], 32);
        assert_eq!(buf[3 + p16.len()], 32);
        let p32 = pixels_32().unwrap();
        assert_eq!(buf[4 + p16.len()], p32[0] as u64);
        // minifb's X11 example uses the same 1284-cardinal multi-size layout.
        assert_eq!(buf.len(), 1284);
        assert!(minifb::Icon::try_from(buf.as_slice()).is_ok());
    }

    #[test]
    fn decode_grid_rejects_bad_shape_or_palette() {
        assert!(decode_grid("..\n..\n", 2).is_ok());
        assert!(decode_grid("..\n", 2).is_err());
        assert!(decode_grid("...\n..\n", 2).is_err());
        assert!(decode_grid("..\n.?\n", 2).is_err());
        assert!(pixel_rgb('.').is_none());
        assert_eq!(pixel_argb('.').unwrap(), 0);
    }
}
