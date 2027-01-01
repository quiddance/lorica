use super::{filter, mask, packs};
use lorica::advanced::{AliasRequest, MAX_NAMES};
use std::ffi::{CStr, c_char};

/// # Safety
/// Non-null strings must be readable through their NUL terminators. `names`
/// must address `count` such pointers for this synchronous call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_aliases(
    url: *const c_char,
    top: *const c_char,
    source: *const c_char,
    kind: *const c_char,
    method: *const c_char,
    ads: bool,
    trackers: bool,
    names: *const *const c_char,
    count: usize,
) -> u8 {
    if names.is_null() || !(2..=MAX_NAMES).contains(&count) || (!ads && !trackers) {
        return 0;
    }
    let decode = |p: *const c_char| {
        if p.is_null() {
            None
        } else {
            unsafe { CStr::from_ptr(p) }.to_str().ok()
        }
    };
    let [
        Some(url),
        Some(top),
        Some(initiator),
        Some(kind),
        Some(method),
    ] = [url, top, source, kind, method].map(decode)
    else {
        return 0;
    };
    let mut hosts = [""; MAX_NAMES];
    for (slot, &p) in hosts
        .iter_mut()
        .zip(unsafe { std::slice::from_raw_parts(names, count) })
    {
        let Some(host) = decode(p) else { return 0 };
        *slot = host;
    }
    let request = AliasRequest {
        url,
        top,
        initiator,
        kind,
        method,
        names: &hosts[..count],
    };
    let Some(filter) = filter() else { return 0 };
    packs::with_selection(ads, trackers, |layers, enabled| {
        mask(request.matches(&filter.current(), layers, enabled))
    })
}
