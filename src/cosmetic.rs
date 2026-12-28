//! Optional, site-specific element hiding. The browser owns styles and document lifetimes.
use crate::{Categories, Snapshot};
use adblock::lists::{FilterSet, ParseOptions, ParsedLine, RuleTypes, parse_filter};
use std::{borrow::Cow, collections::BTreeSet};
use url::Url;

/// Only the browser can determine the effective origin of a sandboxed document.
#[derive(Clone, Copy, Debug)]
pub enum Frame<'a> {
    TopLevel,
    /// The browser has confirmed this document shares the top-level origin.
    SameOriginChild {
        top_level_url: &'a str,
    },
    /// Cross-origin, opaque, privileged or otherwise ineligible.
    Excluded,
}

/// Compute this policy from the top-level site, including exact-host exceptions.
/// Manual element choices are separate and should never be passed here.
#[derive(Clone, Copy, Debug)]
pub struct Document<'a> {
    pub url: &'a str,
    pub frame: Frame<'a>,
    pub enabled: Categories,
    pub auto_hide: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hiding {
    /// Deduplicated selectors for a host-owned, fixed display:none declaration.
    pub selectors: BTreeSet<String>,
    /// Categories eligible for future generic matching after $generichide exceptions.
    /// No generic matching is performed by this method.
    pub generic_allowed: Categories,
}

fn web_url(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then_some(url)
}

impl Snapshot {
    /// Recompute on policy, URL, frame or snapshot changes. An empty result clears
    /// the automatic hiding layer, without affecting any manual styles.
    pub fn hiding(&self, document: Document<'_>) -> Hiding {
        let mut result = Hiding::default();
        if !document.auto_hide || !document.enabled.blocked() {
            return result;
        }
        let Some(url) = web_url(document.url) else {
            return result;
        };
        match document.frame {
            Frame::TopLevel => {}
            Frame::SameOriginChild { top_level_url }
                if web_url(top_level_url).is_some_and(|top| top.origin() == url.origin()) => {}
            _ => return result,
        }
        for (enabled, engine, allowed) in [
            (
                document.enabled.ads,
                &self.ads,
                &mut result.generic_allowed.ads,
            ),
            (
                document.enabled.trackers,
                &self.trackers,
                &mut result.generic_allowed.trackers,
            ),
        ] {
            if enabled {
                let rules = engine.url_cosmetic_resources(url.as_str());
                *allowed = !rules.generichide;
                result.selectors.extend(rules.hide_selectors);
            }
        }
        result
    }
}

/// Input line counts before deduplication. Only lines with cosmetic markers
/// are candidates. Generic rules are deferred to a separate matching stage.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CosmeticCounts {
    pub hide: usize,
    pub unhide: usize,
    pub deferred: usize,
    pub skipped: usize,
}

impl Snapshot {
    pub fn cosmetic_counts(&self) -> CosmeticCounts {
        self.cosmetic_counts
    }
}

// Limit the initial subset to ordinary selectors. Exclude declarations, functions,
// comments and escapes before entering the validating CSS parser. This also bounds
// nesting and prevents actions and scriptlets from entering the compiled set.
fn plain(selector: &str) -> bool {
    !selector.is_empty()
        && selector.len() <= 1024
        && !selector.contains(['{', '}', ';', '(', ')', '\\', '@'])
        && !selector.contains("/*")
        && !selector.chars().any(char::is_control)
}

// Keep mixed scopes all-or-nothing. Ignoring an unsupported exclusion could
// broaden the positive part of a rule. Normalize ASCII before hostname hashing.
fn scoped_line<'a>(line: &'a str, scope: &str) -> Option<Cow<'a, str>> {
    for part in scope.split(',') {
        let name = part.strip_prefix('~').unwrap_or(part);
        let name = name.strip_suffix(".*").unwrap_or(name);
        if name.split('.').any(|label| {
            label.is_empty()
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        }) {
            return None;
        }
    }
    let mut normalized = Cow::Borrowed(line);
    if scope.bytes().any(|c| c.is_ascii_uppercase()) {
        normalized.to_mut()[..scope.len()].make_ascii_lowercase();
    }
    Some(normalized)
}

pub(crate) fn add_rules(set: &mut FilterSet, text: &str, counts: &mut CosmeticCounts) {
    let options = ParseOptions {
        rule_types: RuleTypes::CosmeticOnly,
        ..Default::default()
    };
    let mut accepted = String::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with(['!', '|']) || line.starts_with("@@") {
            continue;
        }
        let Some((scope, rest)) = line.split_once('#') else {
            continue;
        };
        let Some((marker, selector)) = rest.split_once('#') else {
            continue;
        };
        if marker.len() > 3 {
            continue;
        }
        if scope.is_empty() && marker.is_empty() {
            counts.deferred += 1;
            continue;
        }
        if !matches!(marker, "" | "@") || !plain(selector) {
            counts.skipped += 1;
            continue;
        }
        let Some(line) = scoped_line(line, scope) else {
            counts.skipped += 1;
            continue;
        };
        let Ok(ParsedLine::Cosmetic(rule)) = parse_filter(&line, false, options) else {
            counts.skipped += 1;
            continue;
        };
        if rule.action.is_some() || !rule.plain_css_selector().is_some_and(plain) {
            counts.skipped += 1;
            continue;
        }
        if rule.hostnames.is_none() && rule.entities.is_none() {
            counts.deferred += 1;
            continue;
        }
        if marker == "@" {
            counts.unhide += 1;
        } else {
            counts.hide += 1;
        }
        accepted.push_str(&line);
        accepted.push('\n');
    }
    if !accepted.is_empty() {
        set.add_filter_list(accepted, options);
    }
}
