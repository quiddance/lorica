//! Canvas protection acts on caller-owned, unpremultiplied output buffers.
//! Round only opaque pixels to avoid accumulating premultiplication errors.
//! Reapplying the transform to its own output is idempotent.
use super::fingerprint::BrowserSession;

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Format {
    Rgba8,
    Bgra8,
    RgbaF16,
    RgbaF32,
}

/// A public pattern of rounding choices, separate from the private session
/// key. The renderer receives neither the binding nor the key.
#[derive(Clone, Copy)]
pub struct CanvasPattern(pub(crate) u64);

impl CanvasPattern {
    pub fn from_choices(bits: u64) -> Option<Self> {
        (bits != 0).then_some(Self(bits))
    }

    pub fn choices(self) -> u64 {
        self.0
    }

    // Keep exact black, white, saturated endpoints and transparent padding.
    // The decision depends only on the coarse color, never on image geometry.
    #[inline]
    fn adjust(self, rgb: [u8; 3]) -> Option<(usize, u8)> {
        let pairs = rgb.map(|v| v.saturating_sub(1) / 2);
        let slot =
            (u32::from(pairs[0]) * 17 + u32::from(pairs[1]) * 37 + u32::from(pairs[2]) * 53) & 63;
        let channel = [2, 0, 1]
            .into_iter()
            .find(|&c| (1..255).contains(&rgb[c]))?;
        let target = pairs[channel] * 2 + 1 + ((self.0 >> slot) & 1) as u8;
        (target != rgb[channel]).then_some((channel, target))
    }

    /// Transform only active bytes. Reject an invalid layout before any write.
    pub fn apply(
        self,
        data: &mut [u8],
        width: usize,
        height: usize,
        stride: usize,
        format: Format,
    ) -> bool {
        let pixel = match format {
            Format::Rgba8 | Format::Bgra8 => 4,
            Format::RgbaF16 => 8,
            Format::RgbaF32 => 16,
        };
        let Some(row) = width.checked_mul(pixel) else {
            return false;
        };
        if row == 0
            || height == 0
            || stride < row
            || (height - 1)
                .checked_mul(stride)
                .and_then(|n| n.checked_add(row))
                .is_none_or(|n| n > data.len())
        {
            return false;
        }
        for line in data.chunks_mut(stride).take(height) {
            match format {
                Format::Rgba8 | Format::Bgra8 => {
                    let swap = if matches!(format, Format::Bgra8) {
                        2
                    } else {
                        0
                    };
                    for p in line[..row].chunks_exact_mut(4) {
                        if p[3] != 255 {
                            continue;
                        }
                        if let Some((channel, value)) = self.adjust([p[swap], p[1], p[2 - swap]]) {
                            p[if channel == 1 { 1 } else { channel ^ swap }] = value;
                        }
                    }
                }
                Format::RgbaF32 => {
                    for p in line[..row].chunks_exact_mut(16) {
                        let channel =
                            |i: usize| f32::from_ne_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
                        if channel(12) != 1.0 {
                            continue;
                        }
                        let rgb = [channel(0), channel(4), channel(8)];
                        if !rgb.iter().all(|v| (0.0..=1.0).contains(v)) {
                            continue;
                        }
                        let bytes = rgb.map(|v| (v * 255.0).round() as u8);
                        if let Some((i, value)) = self.adjust(bytes) {
                            p[4 * i..4 * i + 4]
                                .copy_from_slice(&(f32::from(value) / 255.0).to_ne_bytes());
                        }
                    }
                }
                Format::RgbaF16 => {
                    for p in line[..row].chunks_exact_mut(8) {
                        let bits = |i: usize| u16::from_ne_bytes([p[i], p[i + 1]]);
                        if bits(6) != 0x3c00 {
                            continue;
                        }
                        let [r, g, b] = [bits(0), bits(2), bits(4)];
                        // Leave extended-range and non-finite colors intact.
                        if (r | g | b) & 0x8000 != 0 || r.max(g).max(b) > 0x3c00 {
                            continue;
                        }
                        if let Some((channel, value)) = self.adjust([r, g, b].map(half_to_byte)) {
                            p[2 * channel..2 * channel + 2]
                                .copy_from_slice(&byte_to_half(value).to_ne_bytes());
                        }
                    }
                }
            }
        }
        true
    }
}

// Only nonnegative IEEE binary16 values in [0,1] enter this conversion.
fn half_to_byte(bits: u16) -> u8 {
    let exponent = bits >> 10;
    let significand = u32::from(bits & 1023) + if exponent == 0 { 0 } else { 1024 };
    let shift = 25 - exponent.max(1);
    ((significand * 255 + (1 << (shift - 1))) >> shift) as u8
}

fn byte_to_half(value: u8) -> u16 {
    if value == 0 {
        return 0;
    }
    // Nonzero UNORM8 values are normal in binary16. Division by 255
    // never lands exactly halfway between two representable values.
    let bits = (f32::from(value) / 255.0).to_bits();
    ((bits - (112 << 23) + (1 << 12)) >> 13) as u16
}

/// # Safety
/// Pass a live session on the browser sequence or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_canvas_choices(owner: *const BrowserSession, binding: u64) -> u64 {
    unsafe { owner.as_ref() }
        .and_then(|o| o.canvas_pattern(binding))
        .map_or(0, CanvasPattern::choices)
}

/// # Safety
/// The caller supplies an exclusive writable readback buffer of length len
/// for this call. Never pass a live drawing surface.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_canvas_read(
    choices: u64,
    pixels: *mut u8,
    len: usize,
    width: usize,
    height: usize,
    stride: usize,
    format: u8,
) -> bool {
    let Some(pattern) = CanvasPattern::from_choices(choices) else {
        return false;
    };
    if pixels.is_null() || len > isize::MAX as usize {
        return false;
    }
    let layout = match format {
        0 => Format::Rgba8,
        1 => Format::Bgra8,
        2 => Format::RgbaF16,
        3 => Format::RgbaF32,
        _ => return false,
    };
    pattern.apply(
        unsafe { std::slice::from_raw_parts_mut(pixels, len) },
        width,
        height,
        stride,
        layout,
    )
}

#[test]
fn half_roundtrip() {
    for value in 0..=255 {
        assert_eq!(half_to_byte(byte_to_half(value)), value);
    }
}
