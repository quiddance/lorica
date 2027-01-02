//! Conservative, local link protection. No network requests or URL retention.
use url::Url;

/// Lowercase exact names, prefixes ending in * and suffixes starting with *.
/// Hosts can consume this same catalog for manual clean-link commands.
pub const PROTECTED: &str = include_str!("protected.txt");

pub fn protected(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    PROTECTED.split_ascii_whitespace().any(|pattern| {
        if let Some(prefix) = pattern.strip_suffix('*') {
            name.starts_with(prefix)
        } else if let Some(suffix) = pattern.strip_prefix('*') {
            name.ends_with(suffix)
        } else {
            name == pattern
        }
    })
}

/// Derive these facts from the browser, never from a page or a filter list.
/// A redirect, history traversal, form, download or retry isn't a fresh link.
pub struct Navigation<'a> {
    pub source: &'a str,
    pub target: &'a str,
    pub method: &'a str,
    pub top_level: bool,
    pub user_link: bool,
    pub trackers: bool,
}

const CLICKS: &[&str] = &["fbclid", "gclid", "dclid", "msclkid", "ttclid", "twclid"];

pub(crate) fn web(raw: &str) -> Option<Url> {
    if raw.len() > 8192 || !raw.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return None;
    }
    if raw
        .split('%')
        .skip(1)
        .any(|part| part.len() < 2 || !part.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit))
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.as_str() != raw
        || !url.username().is_empty()
        || url.password().is_some()
        || url.domain()?.ends_with('.')
    {
        return None;
    }
    Some(url)
}

pub(crate) fn site(url: &Url) -> Option<&str> {
    let host = url.domain()?;
    let domain = addr::parse_domain_name(host).ok()?;
    // Reserved test names are also useful to hosts running isolated fixtures.
    if !domain.has_known_suffix() && !host.ends_with(".test") {
        return None;
    }
    domain.root()
}

pub(crate) fn sensitive(url: &Url) -> bool {
    // Don't try to interpret encoded routes or fragment-based identity flows.
    let path = url.path().to_ascii_lowercase();
    let host = url.host_str().unwrap_or_default();
    let fragment = url.fragment().unwrap_or_default().to_ascii_lowercase();
    path.contains(['%', ';'])
        || url.fragment().is_some_and(|s| s.contains(['=', '%']))
        || [
            "oauth",
            "saml",
            "login",
            "signin",
            "sign-in",
            "auth",
            "callback",
            "checkout",
            "payment",
            "pay",
            "cart",
            "unsubscribe",
            "download",
            "logout",
            "reset-password",
            "verify",
            "account",
            "sso",
            "authorize",
        ]
        .iter()
        .any(|word| {
            path.contains(word)
                || fragment.contains(word)
                || host.split('.').any(|label| label == *word)
        })
}

pub(crate) fn fields(url: &Url) -> Option<Vec<(&str, &str)>> {
    let Some(query) = url.query() else {
        return Some(Vec::new());
    };
    if query.contains([';', '?']) {
        return None;
    }
    let mut pairs = Vec::new();
    for field in query.split('&') {
        let key = field.split('=').next()?;
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            || protected(key)
        {
            return None;
        }
        pairs.push((field, key));
    }
    Some(pairs)
}

fn wrapper(url: &Url) -> Option<&'static str> {
    match (url.domain()?, url.path()) {
        ("out.reddit.com", "/") => Some("url"),
        ("t.umblr.com", "/redirect") => Some("z"),
        _ => None,
    }
}

fn destination(url: &Url, key: &str) -> Option<Url> {
    if url.scheme() != "https" || url.port().is_some() || url.fragment().is_some() {
        return None;
    }
    let pairs = fields(url)?;
    let [(field, name)] = pairs.as_slice() else {
        return None;
    };
    let raw = field.strip_prefix(key)?.strip_prefix('=')?;
    if *name != key || raw.contains('+') || !raw.to_ascii_lowercase().starts_with("https%3a%2f%2f")
    {
        return None;
    }
    let (_, decoded) = url.query_pairs().next()?;
    let target = web(&decoded)?;
    if target.scheme() != "https"
        || target.port().is_some()
        || site(&target)? == site(url)?
        || !addr::parse_domain_name(target.domain()?)
            .ok()?
            .has_known_suffix()
    {
        return None;
    }
    Some(target)
}

/// Return a proposed destination only. Apply the host's exceptions for the
/// source, wrapper and result, then use normal browser navigation checks.
pub fn protect(request: Navigation<'_>) -> Option<String> {
    protect_with(request, &[] as &[&str], 1, |_| true)
}

pub(crate) fn protect_with(
    request: Navigation<'_>,
    extra: &[impl AsRef<str>],
    depth: u8,
    mut allowed: impl FnMut(&str) -> bool,
) -> Option<String> {
    if !request.trackers || !request.top_level || !request.user_link || request.method != "GET" {
        return None;
    }
    let source = web(request.source)?;
    let original = web(request.target)?;
    fields(&source)?;
    let from = site(&source)?;
    if from == site(&original)? || sensitive(&source) {
        return None;
    }
    if !allowed(request.source) {
        return None;
    }
    let mut target = original;
    let mut remaining = depth;
    loop {
        if from == site(&target)? || sensitive(&target) || !allowed(target.as_str()) {
            return None;
        }
        let Some(key) = wrapper(&target) else { break };
        remaining = remaining.checked_sub(1)?;
        target = destination(&target, key)?;
    }
    let mut kept = Vec::new();
    let mut removed = false;
    for (field, name) in fields(&target)? {
        if CLICKS.iter().any(|click| name.eq_ignore_ascii_case(click))
            || extra
                .iter()
                .any(|click| name.eq_ignore_ascii_case(click.as_ref()))
        {
            removed = true;
        } else {
            kept.push(field);
        }
    }
    let mut result = target.as_str().to_owned();
    if removed {
        let start = result.find('?')?;
        let end = result.find('#').unwrap_or(result.len());
        let query = if kept.is_empty() {
            String::new()
        } else {
            format!("?{}", kept.join("&"))
        };
        result.replace_range(start..end, &query);
        if !allowed(&result) {
            return None;
        }
    }
    (result != request.target).then_some(result)
}

/// Eligible initial browser navigations for an additional HTTPS upgrade.
/// Call after checking profile and destination exceptions. The browser owns
/// the redirect and TLS checks. Do not replay an upload or fall back to HTTP.
pub fn should_upgrade(target: &str, method: &str, top_level: bool, has_body: bool) -> bool {
    if !top_level || method != "GET" || has_body {
        return false;
    }
    web(target).is_some_and(|url| {
        url.scheme() == "http"
            && url.domain().is_some_and(|name| {
                name.contains('.') && !name.ends_with(".localhost") && !name.ends_with(".local")
            })
    })
}
