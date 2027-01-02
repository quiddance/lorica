//! Process-wide disclosure policy for hosts with complete document and worker
//! coverage. Decisions only restrict existing information or pass it through.
//! No persistent identity, site key or raw device inventory is needed.

#[derive(Clone, Copy, Debug)]
pub struct Signals {
    pub enabled: bool,
}

impl Signals {
    /// This list is deliberately small. A permitted name still has to resolve
    /// natively. Downloaded faces and generic/script fallback bypass this test.
    pub fn font(self, family: &str, generic: bool) -> bool {
        const COMMON: &[&str] = &[
            "Arial",
            "Arial Black",
            "Comic Sans MS",
            "Courier",
            "Courier New",
            "Georgia",
            "Helvetica",
            "Helvetica Neue",
            "Impact",
            "Lucida Grande",
            "Times",
            "Times New Roman",
            "Trebuchet MS",
            "Verdana",
            "Apple Color Emoji",
            "Segoe UI Emoji",
            "Noto Color Emoji",
        ];
        !self.enabled || generic || COMMON.iter().any(|name| family.eq_ignore_ascii_case(name))
    }

    /// Input is the engine's normalized preference list, after any stricter
    /// private-mode policy. Keep the entire primary tag, including script
    /// and region. Do not change explicit Intl arguments or saved preferences.
    pub fn languages(self, list: &str) -> &str {
        if !self.enabled {
            return list;
        }
        list.split(',')
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("")
    }

    /// Never claim more capacity than the engine reports.
    pub fn processors(self, native: u32) -> u32 {
        if !self.enabled {
            return native;
        }
        match native {
            0..=1 => native,
            2..=3 => 2,
            4..=7 => 4,
            _ => 8,
        }
    }

    /// Input is already the engine's approximate device memory in GiB.
    pub fn memory(self, native: f32) -> f32 {
        if self.enabled && native > 8.0 {
            8.0
        } else {
            native
        }
    }

    pub fn display(self, detailed: bool, monochrome: bool) -> Display {
        let reduce = self.enabled && !detailed;
        Display {
            hide_work_area: reduce,
            color_bits: if reduce && !monochrome { 8 } else { 0 },
        }
    }

    /// These predicates filter the host's *already authorized* inventory.
    /// They never grant access, select hardware or change audio routing.
    pub fn device(self, browser_granted: bool, selected_output: bool) -> bool {
        !self.enabled || browser_granted || selected_output
    }

    pub fn voice(self, is_default: bool) -> bool {
        !self.enabled || is_default
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub hide_work_area: bool,
    /// RGB bits per component. Zero keeps the native report.
    pub color_bits: u32,
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_signal_processors(enabled: bool, native: u32) -> u32 {
    Signals { enabled }.processors(native)
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_signal_memory(enabled: bool, native: f32) -> f32 {
    Signals { enabled }.memory(native)
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_signal_display(
    enabled: bool,
    detailed: bool,
    monochrome: bool,
) -> Display {
    Signals { enabled }.display(detailed, monochrome)
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_signal_voice(enabled: bool, is_default: bool) -> bool {
    Signals { enabled }.voice(is_default)
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_signal_device(
    enabled: bool,
    granted: bool,
    selected_output: bool,
) -> bool {
    Signals { enabled }.device(granted, selected_output)
}

/// # Safety
/// A non-null pointer must reference length readable, immutable bytes for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_signal_font(
    enabled: bool,
    generic: bool,
    data: *const u8,
    length: usize,
) -> bool {
    if !enabled || generic {
        return true;
    }
    if data.is_null() || length > isize::MAX as usize {
        return false;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    std::str::from_utf8(bytes).is_ok_and(|name| Signals { enabled }.font(name, false))
}

#[repr(C)]
#[derive(Default)]
pub struct LanguageRange {
    pub start: usize,
    pub length: usize,
}

/// # Safety
/// A non-null pointer must reference length readable, immutable bytes for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_signal_languages(
    enabled: bool,
    data: *const u8,
    length: usize,
) -> LanguageRange {
    if data.is_null() || length > isize::MAX as usize {
        return LanguageRange::default();
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    let Ok(input) = std::str::from_utf8(bytes) else {
        return LanguageRange::default();
    };
    let tag = Signals { enabled }.languages(input);
    if tag.is_empty() {
        return LanguageRange::default();
    }
    LanguageRange {
        start: tag.as_ptr() as usize - input.as_ptr() as usize,
        length: tag.len(),
    }
}
