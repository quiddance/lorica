//! Output-only protection. Never call on a live graph, editable source buffer,
//! arbitrary GPU data or a shared destination.
use crate::{
    canvas::{CanvasPattern, Format},
    fingerprint::BrowserSession,
};

/// A device keeps its actual operations, extensions and limits. Only the
/// optional identifying metadata is suppressed, consistently across contexts.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuDisclosure {
    pub debug_renderer: bool,
    pub adapter_identity: bool,
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_gpu_disclosure(protected: bool) -> GpuDisclosure {
    GpuDisclosure {
        debug_renderer: !protected,
        adapter_identity: !protected,
    }
}

/// Pixel-store values from a validated RGBA/UNSIGNED_BYTE default-buffer read.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pack {
    pub alignment: usize,
    pub row_length: usize,
    pub skip_rows: usize,
    pub skip_pixels: usize,
}

impl Pack {
    /// Pass only the view after the destination offset. A short final row
    /// need not include trailing padding.
    pub fn read(
        self,
        pattern: CanvasPattern,
        view: &mut [u8],
        width: usize,
        height: usize,
    ) -> Option<()> {
        let layout = self.layout(view.len(), width, height)?;
        pattern
            .apply(
                view.get_mut(layout.start..)?,
                width,
                height,
                layout.stride,
                Format::Rgba8,
            )
            .then_some(())
    }

    fn layout(self, length: usize, width: usize, height: usize) -> Option<Layout> {
        if !matches!(self.alignment, 1 | 2 | 4 | 8) {
            return None;
        }
        let row = if self.row_length == 0 {
            width
        } else {
            self.row_length
        };
        if self.skip_pixels.checked_add(width)? > row {
            return None;
        }
        let stride = row
            .checked_mul(4)?
            .checked_next_multiple_of(self.alignment)?;
        let start = self
            .skip_rows
            .checked_mul(stride)?
            .checked_add(self.skip_pixels.checked_mul(4)?)?;
        let bytes = width.checked_mul(4)?;
        let last = start.checked_add(height.checked_sub(1)?.checked_mul(stride)?)?;
        (bytes > 0 && last.checked_add(bytes)? <= length).then_some(Layout {
            start,
            stride,
            bytes,
        })
    }
}

/// Active bytes in each row. A zero byte count means the layout was rejected.
#[derive(Default)]
#[repr(C)]
pub struct Layout {
    pub start: usize,
    pub stride: usize,
    pub bytes: usize,
}

/// Validate the entire view before copying any rows into private scratch.
#[unsafe(no_mangle)]
pub extern "C" fn lorica_webgl_layout(
    length: usize,
    width: usize,
    height: usize,
    pack: Pack,
) -> Layout {
    pack.layout(length, width, height).unwrap_or_default()
}

/// Public rounding decisions. Group by the value itself so reads do not
/// depend on channel, position, length, chunk boundaries or call order.
#[derive(Clone, Copy)]
pub struct AudioPattern(pub(crate) u64);

impl AudioPattern {
    pub fn from_choices(bits: u64) -> Option<Self> {
        (bits != 0).then_some(Self(bits))
    }
    pub fn choices(self) -> u64 {
        self.0
    }

    pub fn floats(self, output: &mut [f32]) {
        for sample in output {
            if !sample.is_normal() || sample.abs() == 1.0 {
                continue;
            }
            // Round within groups of 16 adjacent floats. Avoid edges of
            // each group, preserving exact +/-1 and never crossing zero.
            let group = sample.to_bits() >> 4;
            let slot = (group ^ (group >> 7) ^ (group >> 15)) & 63;
            let low = if self.0 >> slot & 1 == 0 { 4 } else { 12 };
            *sample = f32::from_bits((group << 4) | low);
        }
    }

    pub fn bytes(self, output: &mut [u8]) {
        for value in output {
            // Keep endpoints and the time-domain silence midpoint exact.
            if matches!(*value, 0 | 1 | 128 | 129 | 254 | 255) {
                continue;
            }
            let slot = (*value >> 1) & 63;
            *value = (*value & !1) | ((self.0 >> slot) as u8 & 1);
        }
    }
}

/// # Safety
/// A non-null owner must be live on the browser sequence.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_audio_choices(owner: *const BrowserSession, binding: u64) -> u64 {
    unsafe { owner.as_ref() }
        .and_then(|o| o.audio_pattern(binding))
        .map_or(0, AudioPattern::choices)
}

/// # Safety
/// A non-null output must be aligned, initialized and exclusive for count floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_audio_floats(choices: u64, output: *mut f32, count: usize) {
    if let Some(pattern) = AudioPattern::from_choices(choices)
        && !output.is_null()
        && output.is_aligned()
        && count <= isize::MAX as usize / size_of::<f32>()
    {
        pattern.floats(unsafe { std::slice::from_raw_parts_mut(output, count) });
    }
}

/// # Safety
/// A non-null output must be initialized and exclusive for count bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_audio_bytes(choices: u64, output: *mut u8, count: usize) {
    if let Some(pattern) = AudioPattern::from_choices(choices)
        && !output.is_null()
        && count <= isize::MAX as usize
    {
        pattern.bytes(unsafe { std::slice::from_raw_parts_mut(output, count) });
    }
}
