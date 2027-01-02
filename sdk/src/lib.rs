//! Process-lifetime browser bindings. The core library remains safe Rust.
//! Embedders provide the offline snapshot and platform cache location.
mod advanced;
mod cosmetic;
mod navigation;
mod packs;
use lorica::{Categories, Filter, Snapshot};
use std::{
    ffi::{CStr, c_char},
    sync::OnceLock,
};

#[cfg(feature = "list-updates")]
mod updates;

pub use advanced::*;
pub use cosmetic::*;
pub use lorica;
pub use lorica::cosmetic::procedural;
pub use lorica::hops;
pub use lorica::link_rules;
pub use lorica::replacements;
pub use lorica::scriptlets;
pub use lorica::subscriptions;
pub use navigation::*;
pub use packs::{
    lorica_pack_revision, lorica_packs_supported, lorica_select_packs, lorica_suggest_pack,
};
pub mod aliases;
pub mod canvas;
pub mod fingerprint;
pub mod media;
mod policy;
pub mod signals;
pub mod storage;
pub use policy::*;

/// Trusted embedding configuration. The default feed uses Lorica's public key.
/// None for the cache path disables disk and network updates entirely.
#[derive(Default)]
pub struct Config {
    pub cache: Option<std::path::PathBuf>,
    pub feed: Option<&'static str>,
    pub public_key: Option<&'static str>,
    pub extra_lists: Option<&'static str>,
}

struct Runtime {
    filter: Filter,
    config: Config,
}
static RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// Install one immutable catalog configuration for this process. Repeated
/// calls reuse the original instance. Call before setting preferences.
/// Keep the embedding library loaded until exit when using background updates.
pub fn install(base: impl FnOnce() -> Snapshot, config: Config) -> &'static Filter {
    let runtime = RUNTIME.get_or_init(|| Runtime {
        filter: Filter::new(base()),
        config,
    });
    #[cfg(feature = "list-updates")]
    updates::start(&runtime.filter, &runtime.config);
    &runtime.filter
}

fn filter() -> Option<&'static Filter> {
    RUNTIME.get().map(|r| &r.filter)
}

fn mask(result: Categories) -> u8 {
    u8::from(result.ads) | (u8::from(result.trackers) << 1)
}

/// The host supplies its persisted preference. No network before the first opt-in.
#[cfg(any(feature = "list-updates", not(windows)))]
#[unsafe(no_mangle)]
pub extern "C" fn lorica_automatic_updates(enabled: bool) {
    #[cfg(feature = "list-updates")]
    updates::enable(enabled);
    #[cfg(not(feature = "list-updates"))]
    let _ = enabled;
}

/// Process-local list status. Timestamps are Unix seconds, zero if unknown.
#[repr(C)]
#[derive(Default)]
pub struct ListStatus {
    pub ready: u64,
    pub automatic: u64,
    pub checking: u64,
    pub failed: u64,
    pub last_success: u64,
    pub next_attempt: u64,
    pub extra_lists: u64,
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_list_status() -> ListStatus {
    #[cfg(feature = "list-updates")]
    return updates::status();
    #[cfg(not(feature = "list-updates"))]
    ListStatus::default()
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_check_now() -> bool {
    #[cfg(feature = "list-updates")]
    return updates::request();
    #[cfg(not(feature = "list-updates"))]
    false
}

/// Zero denotes the local packaged fallback.
#[unsafe(no_mangle)]
pub extern "C" fn lorica_revision() -> u64 {
    filter().map_or(0, |f| f.current().revision())
}

/// # Safety
/// All pointers must address readable NUL-terminated strings for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_matches(
    url: *const c_char,
    source: *const c_char,
    kind: *const c_char,
    method: *const c_char,
    ads: bool,
    trackers: bool,
) -> u8 {
    if url.is_null()
        || source.is_null()
        || kind.is_null()
        || method.is_null()
        || (!ads && !trackers)
    {
        return 0;
    }
    let strings = unsafe {
        (
            CStr::from_ptr(url),
            CStr::from_ptr(source),
            CStr::from_ptr(kind),
            CStr::from_ptr(method),
        )
    };
    let (Ok(url), Ok(source), Ok(kind), Ok(method)) = (
        strings.0.to_str(),
        strings.1.to_str(),
        strings.2.to_str(),
        strings.3.to_str(),
    ) else {
        return 0;
    };
    check(url, source, kind, method, Categories { ads, trackers })
}

/// Safe Rust entry point for a request with effective site gates.
/// The low two result bits are the advertising and tracking counts.
pub fn check(url: &str, source: &str, kind: &str, method: &str, enabled: Categories) -> u8 {
    let Categories { ads, trackers } = enabled;
    let Some(filter) = filter() else { return 0 };
    packs::with_selection(ads, trackers, |layers, enabled| {
        let result = layers.check(&filter.current(), url, source, kind, method, enabled);
        // Preserve the two existing count buckets. Banner matches contribute
        // to the ad bucket once, even when the same ad rule also matched.
        mask(result.categories) | u8::from(result.cookie)
    })
}
