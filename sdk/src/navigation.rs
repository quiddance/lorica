//! The native caller owns both buffers. No URL crosses into settings.
use lorica::navigation::{Navigation, protect};
use std::ffi::{CStr, c_char};

/// # Safety
/// Inputs must be readable NUL-terminated strings and output must point to
/// capacity writable bytes, disjoint from the inputs. Zero means no change.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_navigation(
    source: *const c_char,
    target: *const c_char,
    method: *const c_char,
    top_level: bool,
    user_link: bool,
    trackers: bool,
    output: *mut u8,
    capacity: usize,
) -> usize {
    if !top_level || !user_link || !trackers {
        return 0;
    }
    unsafe { transform_link(source, target, method, output, capacity, protect) }
}

/// # Safety
/// Same buffer requirements as lorica_navigation. Only call for a verified
/// user link with effective tracking protection. The callback must synchronously
/// validate each URL, never retaining its borrowed bytes or unwinding.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_navigation_extended(
    source: *const c_char,
    target: *const c_char,
    method: *const c_char,
    context: *const std::ffi::c_void,
    allowed: Option<unsafe extern "C" fn(*const std::ffi::c_void, *const u8, usize) -> bool>,
    output: *mut u8,
    capacity: usize,
) -> usize {
    let Some(allowed) = allowed else {
        return 0;
    };
    unsafe {
        transform_link(source, target, method, output, capacity, |request| {
            lorica::link_rules::extended(request, |url| allowed(context, url.as_ptr(), url.len()))
        })
    }
}

unsafe fn transform_link(
    source: *const c_char,
    target: *const c_char,
    method: *const c_char,
    output: *mut u8,
    capacity: usize,
    transform: impl FnOnce(Navigation<'_>) -> Option<String>,
) -> usize {
    if source.is_null() || target.is_null() || method.is_null() || output.is_null() {
        return 0;
    }
    let (Ok(source), Ok(target), Ok(method)) = (unsafe {
        (
            CStr::from_ptr(source).to_str(),
            CStr::from_ptr(target).to_str(),
            CStr::from_ptr(method).to_str(),
        )
    }) else {
        return 0;
    };
    let Some(next) = transform(Navigation {
        source,
        target,
        method,
        top_level: true,
        user_link: true,
        trackers: true,
    }) else {
        return 0;
    };
    if next.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(next.as_ptr(), output, next.len()) };
    next.len()
}

/// # Safety
/// The caller supplies a readable NUL-terminated URL for a main-frame GET
/// without an upload. The loader rechecks these conditions before redirecting.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_should_upgrade(target: *const c_char) -> bool {
    !target.is_null()
        && unsafe { CStr::from_ptr(target) }
            .to_str()
            .is_ok_and(|url| lorica::navigation::should_upgrade(url, "GET", true, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_short_buffers_and_non_link_requests() {
        let run = |buffer: &mut [u8], method: &CStr, link| unsafe {
            lorica_navigation(
                c"https://source.example.org/".as_ptr(),
                c"https://shop.example.net/?item=123&gclid=x".as_ptr(),
                method.as_ptr(),
                true,
                link,
                true,
                buffer.as_mut_ptr(),
                buffer.len(),
            )
        };
        let mut out = [7; 256];
        assert_eq!(run(&mut out[..2], c"GET", true), 0);
        assert_eq!(run(&mut out, c"POST", true), 0);
        assert_eq!(run(&mut out, c"GET", false), 0);
        assert_eq!(out, [7; 256]);
        let n = run(&mut out, c"GET", true);
        assert_eq!(&out[..n], b"https://shop.example.net/?item=123");
    }
}
