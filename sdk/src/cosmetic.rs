//! Synchronous, call-scoped handoff. Only CSS leaves the filter library.
use crate::filter;
use lorica::cosmetic::{Document, Frame};
use std::ffi::{CStr, c_char, c_void};

/// # Safety
/// URL pointers must address NUL-terminated strings. The browser must check the
/// effective origins (including sandbox flags) before admitting a child frame.
/// The callback copies the borrowed bytes before returning and never unwinds.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_stylesheet(
    url: *const c_char,
    top: *const c_char,
    child: bool,
    ads: bool,
    trackers: bool,
    context: *mut c_void,
    copy: extern "C" fn(*mut c_void, *const u8, usize),
) {
    if url.is_null() || top.is_null() || !(ads || trackers) {
        return;
    }
    let (Ok(url), Ok(top)) = (
        unsafe { CStr::from_ptr(url) }.to_str(),
        unsafe { CStr::from_ptr(top) }.to_str(),
    ) else {
        return;
    };
    let frame = if child {
        Frame::SameOriginChild { top_level_url: top }
    } else {
        Frame::TopLevel
    };
    let Some(filter) = filter() else { return };
    let css = crate::packs::with_selection(ads, trackers, |layers, enabled| {
        layers.stylesheet(
            &filter.current(),
            Document {
                url,
                frame,
                enabled,
                auto_hide: true,
            },
        )
    });
    if !css.is_empty() {
        copy(context, css.as_ptr(), css.len());
    }
}
