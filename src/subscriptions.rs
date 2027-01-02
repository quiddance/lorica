//! Profile-local, user-authorized domain blocks. No feed or scriptlet capabilities.
use crate::{
    Categories, Category, Snapshot,
    advanced::{dns_name, eligible},
    navigation::{site, web},
    packs::Selection,
};
use adblock::request::Request;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    io::{self, Read},
};

pub const SLOTS: u8 = 8;
pub const MAX_BYTES: usize = 128 * 1024;
pub const MAX_RULES: usize = 2048;
// Worst case JSON escaping plus URL and metadata.
pub const MAX_RECORD: usize = 6 * MAX_BYTES + 2048;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("missing or invalid user filter slot")]
    Slot,
    #[error("expected a canonical public HTTPS list URL")]
    Url,
    #[error("duplicate subscription or equivalent rules")]
    Duplicate,
    #[error("invalid or excessive domain rules")]
    Rules,
    #[error("subscription unavailable or disabled")]
    Inactive,
    #[error("direct download failed")]
    Download,
    #[error("invalid saved source")]
    Record,
}

/// The host must prevent redirects before following them, vet the peer before
/// sending, and enforce the transport limits documented in the SDK.
pub struct Response<R> {
    pub status: u16,
    pub final_url: String,
    pub redirects: u32,
    pub body: R,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    #[serde(deserialize_with = "Option::deserialize")]
    url: Option<String>,
    category: Category,
    enabled: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    text: Option<String>,
}

#[derive(Clone)]
struct Entry {
    saved: Saved,
    domains: BTreeSet<String>,
    status: &'static str,
}

#[derive(Clone, Default)]
pub struct Filters(BTreeMap<u8, Entry>);

fn endpoint(raw: &str) -> Result<String, Error> {
    let url = web(raw).ok_or(Error::Url)?;
    let host = url.domain().ok_or(Error::Url)?;
    if raw.len() > 1024
        || url.scheme() != "https"
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || dns_name(host).is_none()
        || site(&url).is_none()
        || host.ends_with(".test")
        || !url
            .path()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    {
        return Err(Error::Url);
    }
    Ok(host.to_owned())
}

fn compile(text: &str) -> Result<BTreeSet<String>, Error> {
    if text.len() > MAX_BYTES {
        return Err(Error::Rules);
    }
    let mut domains = BTreeSet::new();
    for (i, line) in text.lines().enumerate() {
        if i >= 4096 || line.len() > 512 || line.contains('\0') {
            return Err(Error::Rules);
        }
        let line = line.trim_ascii();
        if line.is_empty() || line.starts_with('!') {
            continue;
        }
        let host = line
            .strip_prefix("||")
            .and_then(|s| s.strip_suffix('^'))
            .ok_or(Error::Rules)?;
        if dns_name(host) != Some(host) {
            return Err(Error::Rules);
        }
        let host = host.to_ascii_lowercase();
        let url = web(&format!("https://{host}/")).ok_or(Error::Rules)?;
        if site(&url).is_none() {
            return Err(Error::Rules);
        }
        domains.insert(host);
        if domains.len() > MAX_RULES {
            return Err(Error::Rules);
        }
    }
    if domains.is_empty() {
        return Err(Error::Rules);
    }
    Ok(domains)
}

impl Filters {
    fn install(&mut self, slot: u8, saved: Saved, status: &'static str) -> Result<(), Error> {
        if !(1..=SLOTS).contains(&slot) {
            return Err(Error::Slot);
        }
        if let Some(url) = &saved.url {
            endpoint(url)?;
        }
        let domains = match &saved.text {
            Some(text) => compile(text)?,
            None if saved.url.is_some() => BTreeSet::new(),
            None => return Err(Error::Record),
        };
        for (&other, entry) in &self.0 {
            if slot != other
                && ((saved.url.is_some() && entry.saved.url == saved.url)
                    || (!domains.is_empty()
                        && entry.domains == domains
                        && entry.saved.category == saved.category))
            {
                return Err(Error::Duplicate);
            }
        }
        self.0.insert(
            slot,
            Entry {
                saved,
                domains,
                status,
            },
        );
        Ok(())
    }

    /// Add or replace one slot atomically. Editing preserves its enabled state.
    pub fn local(&mut self, slot: u8, category: Category, text: &str) -> Result<(), Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::Rules);
        }
        let enabled = self.0.get(&slot).is_none_or(|e| e.saved.enabled);
        self.install(
            slot,
            Saved {
                url: None,
                category,
                enabled,
                text: Some(text.to_owned()),
            },
            "Saved",
        )
    }

    /// Register without fetching. Changing the endpoint forgets the old rules.
    pub fn subscribe(&mut self, slot: u8, category: Category, url: &str) -> Result<(), Error> {
        endpoint(url)?;
        if let Some(entry) = self.0.get(&slot)
            && entry.saved.url.as_deref() == Some(url)
            && entry.saved.category == category
        {
            return Ok(());
        }
        let enabled = self.0.get(&slot).is_none_or(|e| e.saved.enabled);
        self.install(
            slot,
            Saved {
                url: Some(url.to_owned()),
                category,
                enabled,
                text: None,
            },
            "Pending",
        )
    }

    pub fn enable(&mut self, slot: u8, enabled: bool) -> Result<(), Error> {
        self.0.get_mut(&slot).ok_or(Error::Slot)?.saved.enabled = enabled;
        Ok(())
    }

    pub fn remove(&mut self, slot: u8) -> bool {
        self.0.remove(&slot).is_some()
    }

    /// One explicit, synchronous attempt on a host worker. Failure retains the last good rules.
    pub fn refresh<R: Read>(
        &mut self,
        slot: u8,
        get: impl FnOnce(&str) -> io::Result<Response<R>>,
    ) -> Result<(), Error> {
        let entry = self.0.get_mut(&slot).ok_or(Error::Slot)?;
        let url = entry
            .saved
            .url
            .as_deref()
            .filter(|_| entry.saved.enabled)
            .ok_or(Error::Inactive)?;
        entry.status = if entry.saved.text.is_some() {
            "Update failed, cached rules available"
        } else {
            "Update failed"
        };
        let response = get(url).map_err(|_| Error::Download)?;
        if response.status != 200 || response.redirects != 0 || response.final_url != url {
            return Err(Error::Download);
        }
        let mut text = String::new();
        response
            .body
            .take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|_| Error::Download)?;
        let saved = Saved {
            url: Some(url.to_owned()),
            category: entry.saved.category,
            enabled: true,
            text: Some(text),
        };
        self.install(slot, saved, "Updated")
    }

    /// Private host storage only. Never pass these records to the official updater.
    pub fn save(&self, slot: u8) -> Result<Vec<u8>, Error> {
        serde_json::to_vec(&self.0.get(&slot).ok_or(Error::Slot)?.saved).map_err(|_| Error::Record)
    }

    /// Restore one bounded record at startup without authorizing a download.
    pub fn restore(&mut self, slot: u8, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > MAX_RECORD {
            return Err(Error::Record);
        }
        let saved: Saved = serde_json::from_slice(bytes).map_err(|_| Error::Record)?;
        let status = match (&saved.url, &saved.text) {
            (None, _) => "Saved",
            (_, None) => "Pending",
            _ => "Cached",
        };
        self.install(slot, saved, status)
    }

    /// Compose the optional Eidos Lists.details value from fresh official details.
    pub fn details(&self, official: &str) -> String {
        let mut out = official.to_owned();
        for (slot, entry) in &self.0 {
            let saved = &entry.saved;
            let source = match &saved.url {
                None => "Local rules".to_owned(),
                Some(url) => format!(
                    "User subscription · {}",
                    endpoint(url).expect("validated URL")
                ),
            };
            let state = if saved.enabled { "On" } else { "Off" };
            write!(
                out,
                "\n{slot}. {source} · {:?} · {state} · {}",
                saved.category, entry.status
            )
            .unwrap();
        }
        out
    }

    /// Additional block bits only. Supply live policy after site exceptions and pauses.
    pub fn matches(&self, base: &Snapshot, lists: Selection<'_>, r: Subresource<'_>) -> Categories {
        let mut hits = Categories::default();
        if self.0.is_empty()
            || !r.enabled.blocked()
            || r.method != "GET"
            || !matches!(
                r.kind,
                "image" | "stylesheet" | "script" | "font" | "media" | "xmlhttprequest"
            )
        {
            return hits;
        }
        let (Some(top), Some(url), Some(source)) = (web(r.top), web(r.url), web(r.initiator))
        else {
            return hits;
        };
        let (Some(first), Some(target)) = (site(&top), site(&url)) else {
            return hits;
        };
        if first == target || site(&source) != Some(first) {
            return hits;
        }
        let Some(mut host) = url.domain().and_then(dns_name) else {
            return hits;
        };
        loop {
            for entry in self.0.values() {
                if entry.saved.enabled && entry.domains.contains(host) {
                    match entry.saved.category {
                        Category::Ads => hits.ads = r.enabled.ads,
                        Category::Trackers => hits.trackers = r.enabled.trackers,
                    }
                }
            }
            if host == target {
                break;
            }
            let Some((_, parent)) = host.split_once('.') else {
                break;
            };
            host = parent;
        }
        if !hits.blocked() {
            return hits;
        }
        let Ok(request) = Request::new(r.url, r.initiator, r.kind, r.method) else {
            return Categories::default();
        };
        eligible(base, lists, &request, hits)
    }
}

/// Engine facts for an otherwise allowed, ordinary page subresource.
#[derive(Clone, Copy)]
pub struct Subresource<'a> {
    pub url: &'a str,
    pub top: &'a str,
    pub initiator: &'a str,
    pub kind: &'a str,
    pub method: &'a str,
    pub enabled: Categories,
}
