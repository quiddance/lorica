//! Opt-in engine experiments. No resolver, cache, identifiers or profile state.
use crate::{
    Categories, Snapshot,
    navigation::{site, web},
    packs::Selection,
};
use adblock::request::Request;

/// A response can carry the queried name and an unordered set of other names.
pub const MAX_NAMES: usize = 8;

/// The host supplies facts for a single request hop from its own network stack.
/// Never populate names from a header or script. Include the requested name.
/// The visited page determines site exceptions, the initiator determines rule context.
pub struct AliasRequest<'a> {
    pub url: &'a str,
    pub top: &'a str,
    pub initiator: &'a str,
    pub kind: &'a str,
    pub method: &'a str,
    pub names: &'a [&'a str],
}

pub(crate) fn dns_name(name: &str) -> Option<&str> {
    let host = name.strip_suffix('.').unwrap_or(name);
    (host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }))
    .then_some(host)
}

pub(crate) fn eligible(
    base: &Snapshot,
    lists: Selection<'_>,
    original: &Request,
    mut enabled: Categories,
) -> Categories {
    // A standalone allow rule can match even when no block matched the original name.
    let excepted = |engine: &adblock::Engine| {
        engine
            .check_network_request_subset(original, true, true)
            .exception
            .is_some()
    };
    // Legacy hosts can mix EasyList Cookie into an ad engine. Its rules
    // are inseparable there, so leave that entire category to direct checks.
    enabled.ads = enabled.ads
        && !base.includes_cookie_list
        && !lists
            .regions
            .iter()
            .flatten()
            .any(|s| s.includes_cookie_list)
        && !excepted(&base.ads)
        && !lists.regions.iter().flatten().any(|s| excepted(&s.ads));
    enabled.trackers = enabled.trackers && !excepted(&base.trackers);
    enabled
}

impl AliasRequest<'_> {
    /// Additional matches for an otherwise allowed first-party request. Run the
    /// usual check first. The return value never authorizes a new fetch or URL
    /// rewrite. Cookie notices are a separate, page-specific policy.
    pub fn matches(
        &self,
        base: &Snapshot,
        mut lists: Selection<'_>,
        mut enabled: Categories,
    ) -> Categories {
        if !(2..=MAX_NAMES).contains(&self.names.len()) || !enabled.blocked() {
            return Categories::default();
        }
        let (Some(mut url), Some(top), Some(source)) =
            (web(self.url), web(self.top), web(self.initiator))
        else {
            return Categories::default();
        };
        let Some(first) = site(&top) else {
            return Categories::default();
        };
        if site(&url) != Some(first)
            || site(&source) != Some(first)
            || !self
                .names
                .iter()
                .filter_map(|name| dns_name(name))
                .any(|name| name.eq_ignore_ascii_case(url.host_str().unwrap_or_default()))
        {
            return Categories::default();
        }
        let Ok(original) = Request::new(self.url, self.initiator, self.kind, self.method) else {
            return Categories::default();
        };
        enabled = eligible(base, lists, &original, enabled);
        lists.cookie = None;
        let mut hits = Categories::default();
        for name in self.names.iter().filter_map(|name| dns_name(name)) {
            if !enabled.blocked() {
                break;
            }
            if url.set_host(Some(name)).is_err() || site(&url).is_none_or(|s| s == first) {
                continue;
            }
            let found = lists
                .check(
                    base,
                    url.as_str(),
                    self.initiator,
                    self.kind,
                    self.method,
                    enabled,
                )
                .categories;
            hits.ads |= found.ads;
            hits.trackers |= found.trackers;
            enabled.ads &= !hits.ads;
            enabled.trackers &= !hits.trackers;
        }
        hits
    }
}

/// Apply one engine-wide rule before exposing any WebGL context. A partial
/// implementation would let workers reveal a value hidden in the document.
#[derive(Default)]
pub struct GraphicsCapabilities {
    pub documents_and_frames: bool,
    pub worker_canvases: bool,
}

impl GraphicsCapabilities {
    /// Omit the optional debug extension from enumeration and lookup. Do not
    /// replace GPU strings, change drawing results or construct per-site IDs.
    pub fn hide_debug_renderer_info(&self, requested: bool) -> bool {
        requested && self.documents_and_frames && self.worker_canvases
    }
}

/// Canonical top-level origin supplied by a browser, never the requesting
/// subframe's URL. Decline opaque origins and unknown registries instead of
/// grouping unrelated sites under a shared fallback key.
pub fn schemeful_site(origin: &str) -> Option<String> {
    let url = web(origin)?;
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    Some(format!("{}://{}", url.scheme(), site(&url)?))
}
