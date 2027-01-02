//! Optional, document-scoped element hiding. The browser owns styles and document lifetimes.
#[cfg(feature = "advanced")]
pub mod procedural;
mod repairs;
mod sheet;
use crate::{Categories, Category, Snapshot};
use adblock::lists::{ParseOptions, ParsedLine, RuleTypes, parse_filter};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};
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
    /// Categories eligible for generic matching after $generichide exceptions.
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
        self.resolve(document, &mut sheet::Exceptions::default(), &[])
    }

    fn resolve<'a>(
        &'a self,
        document: Document<'_>,
        exceptions: &mut sheet::Exceptions<'a>,
        regions: &[&'a Snapshot],
    ) -> Hiding {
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
        let scopes = document_scopes(&url);
        if document.enabled.ads {
            result.generic_allowed.ads = true;
            for snapshot in std::iter::once(self).chain(regions.iter().copied()) {
                result.generic_allowed.ads &= !snapshot
                    .ads
                    .url_cosmetic_resources(url.as_str())
                    .generichide;
                snapshot
                    .cosmetic
                    .ads
                    .collect(&scopes, &mut result.selectors, &mut exceptions.ads);
            }
            result
                .selectors
                .retain(|name| !exceptions.ads.contains(name.as_str()));
        }
        if document.enabled.trackers {
            result.generic_allowed.trackers = !self
                .trackers
                .url_cosmetic_resources(url.as_str())
                .generichide;
            self.cosmetic.trackers.collect(
                &scopes,
                &mut result.selectors,
                &mut exceptions.trackers,
            );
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
        self.cosmetic.counts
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

// Treat literal hostnames and entities as distinct keys. A rule for
// news.example must never match the entity news.example.* on news.example.org.
fn document_scopes(url: &Url) -> HashSet<String> {
    let Some(host) = url.host_str() else {
        return HashSet::new();
    };
    let host = host.trim_end_matches('.');
    let mut keys = HashSet::new();
    if url.domain().is_none() {
        keys.insert(host.to_owned());
        return keys;
    }
    if host.len() > 253 {
        return keys;
    }
    let entity = addr::parse_domain_name(host)
        .ok()
        .and_then(|domain| host.strip_suffix(domain.suffix())?.strip_suffix('.'));
    for (value, suffix) in [(Some(host), ""), (entity, ".*")] {
        let mut next = value;
        while let Some(name) = next {
            keys.insert(format!("{name}{suffix}"));
            next = name.split_once('.').map(|(_, tail)| tail);
        }
    }
    keys
}

#[derive(Default)]
pub(crate) struct Index {
    ads: Rules,
    trackers: Rules,
    counts: CosmeticCounts,
    generic: sheet::Generic,
}

#[derive(Default)]
struct Rules(HashMap<String, Vec<Arc<Rule>>>);

struct Rule {
    selector: String,
    excluded: Vec<String>,
    unhide: bool,
}

impl Rules {
    fn collect<'a>(
        &'a self,
        scopes: &HashSet<String>,
        output: &mut BTreeSet<String>,
        exceptions: &mut HashSet<&'a str>,
    ) {
        let mut hide = HashSet::new();
        for rule in scopes.iter().filter_map(|key| self.0.get(key)).flatten() {
            // A negated domain excludes only this rule. An explicit unhide
            // instead cancels every matching hide in this category.
            if rule.excluded.iter().any(|name| scopes.contains(name)) {
                continue;
            }
            if rule.unhide {
                exceptions.insert(rule.selector.as_str());
            } else {
                hide.insert(rule.selector.as_str());
            }
        }
        output.extend(hide.difference(exceptions).map(|s| (*s).to_owned()));
    }
}

// Reject mixed unsupported scopes as a unit so an ignored exclusion never
// broadens a rule. Keep ASCII case normalization separate from CSS parsing.
fn valid_scope(scope: &str) -> bool {
    scope.split(',').all(|part| {
        let name = part.strip_prefix('~').unwrap_or(part);
        let name = name.strip_suffix(".*").unwrap_or(name);
        name.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    })
}

impl Index {
    pub(crate) fn add_rules(&mut self, category: Category, text: &str) {
        let counts = &mut self.counts;
        let index = match category {
            Category::Ads => &mut self.ads,
            Category::Trackers => &mut self.trackers,
        };
        let options = ParseOptions {
            rule_types: RuleTypes::CosmeticOnly,
            ..Default::default()
        };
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
                self.generic.add(category, selector);
                counts.deferred += 1;
                continue;
            }
            if !matches!(marker, "" | "@") || !plain(selector) {
                counts.skipped += 1;
                continue;
            }
            if !valid_scope(scope) {
                counts.skipped += 1;
                continue;
            }
            let Ok(ParsedLine::Cosmetic(rule)) = parse_filter(line, false, options) else {
                counts.skipped += 1;
                continue;
            };
            let Some(selector) = rule
                .plain_css_selector()
                .filter(|s| rule.action.is_none() && plain(s))
            else {
                counts.skipped += 1;
                continue;
            };
            if rule.hostnames.is_none() && rule.entities.is_none() {
                counts.deferred += 1;
                continue;
            }
            if marker == "@" {
                counts.unhide += 1;
            } else {
                counts.hide += 1;
            }
            let scope = scope.to_ascii_lowercase();
            let rule = Arc::new(Rule {
                selector: selector.to_owned(),
                excluded: scope
                    .split(',')
                    .filter_map(|part| part.strip_prefix('~').map(str::to_owned))
                    .collect(),
                unhide: marker == "@",
            });
            for name in scope.split(',').filter(|part| !part.starts_with('~')) {
                index
                    .0
                    .entry(name.to_owned())
                    .or_default()
                    .push(Arc::clone(&rule));
            }
        }
    }
}
