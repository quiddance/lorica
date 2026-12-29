//! The browser's native selector index handles insertion, removal and attribute
//! changes. No DOM snapshots, mutation queue or cross-process element tokens.
use super::{Categories, Category, Document, Snapshot};
use std::collections::{BTreeMap, HashSet};

const DECLARATION: &str = "{display:none!important}\n";
const MAX_SELECTORS: usize = 16_384;
const MAX_GENERIC_BYTES: usize = 256 * 1024;
const MAX_SITE_BYTES: usize = 64 * 1024;
const GROUP: usize = 64;

#[derive(Default)]
pub(super) struct Exceptions<'a> {
    pub ads: HashSet<&'a str>,
    pub trackers: HashSet<&'a str>,
}

#[derive(Default)]
pub(super) struct Generic {
    selectors: BTreeMap<String, Categories>,
    bytes: usize,
}

// Only bare ASCII classes and IDs can enter a selector group. A single
// unsupported or malformed selector must never invalidate its neighbors.
fn simple(selector: &str) -> bool {
    let Some(name) = selector.strip_prefix(['.', '#']) else {
        return false;
    };
    name.as_bytes()
        .first()
        .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

impl Generic {
    pub(super) fn add(&mut self, category: Category, selector: &str) {
        if selector.len() > 256 || !simple(selector) {
            return;
        }
        if !self.selectors.contains_key(selector) {
            // Allow a comma per name and a complete declaration per group.
            let next = self.bytes + selector.len() + 1;
            if self.selectors.len() >= MAX_SELECTORS
                || next + (self.selectors.len() + 1).div_ceil(GROUP) * DECLARATION.len()
                    > MAX_GENERIC_BYTES
            {
                return;
            }
            self.bytes = next;
        }
        let categories = self.selectors.entry(selector.to_owned()).or_default();
        match category {
            Category::Ads => categories.ads = true,
            Category::Trackers => categories.trackers = true,
        }
    }

    fn append<'a>(
        &'a self,
        output: &mut String,
        allowed: Categories,
        emitted: &mut HashSet<&'a str>,
        exceptions: &Exceptions<'_>,
        remember: bool,
    ) {
        if !allowed.blocked() {
            return;
        }
        let limit = MAX_SITE_BYTES + MAX_GENERIC_BYTES;
        let mut group = 0;
        for (name, sources) in &self.selectors {
            let ads = allowed.ads && sources.ads && !exceptions.ads.contains(name.as_str());
            let trackers = allowed.trackers
                && sources.trackers
                && !exceptions.trackers.contains(name.as_str());
            if (!ads && !trackers) || emitted.contains(name.as_str()) {
                continue;
            }
            if output.len() + name.len() + 1 + DECLARATION.len() > limit {
                break;
            }
            if group != 0 {
                output.push(',');
            }
            if remember {
                emitted.insert(name.as_str());
            }
            output.push_str(name);
            group += 1;
            if group == GROUP {
                output.push_str(DECLARATION);
                group = 0;
            }
        }
        if group != 0 {
            output.push_str(DECLARATION);
        }
    }
}

impl Snapshot {
    /// Return a complete, replaceable user stylesheet for one document. Empty
    /// removes the previous automatic layer. Use a native CSS API, never HTML.
    /// The maximum UTF-8 length is 320 KiB including both layers.
    pub fn stylesheet(&self, document: Document<'_>) -> String {
        crate::packs::Supplements::default().stylesheet(self, document)
    }
}

impl crate::packs::Supplements<'_> {
    /// Apply the same frame and automatic hiding constraints to all layers.
    /// Cookie rules do not inherit ad-list exceptions or the global ads switch.
    pub fn stylesheet(self, base: &Snapshot, document: Document<'_>) -> String {
        let regions: Vec<_> = [self.germany, self.italy].into_iter().flatten().collect();
        let mut exceptions = Exceptions::default();
        let mut result = base.resolve(document, &mut exceptions, &regions);
        let mut cookie_exceptions = Exceptions::default();
        let mut cookie_allowed = Categories::default();
        if let Some(cookie) = self.cookie {
            let extra = cookie.resolve(
                Document {
                    enabled: Categories {
                        ads: true,
                        trackers: false,
                    },
                    ..document
                },
                &mut cookie_exceptions,
                &[],
            );
            result.selectors.extend(extra.selectors);
            cookie_allowed = extra.generic_allowed;
        }
        let mut output = String::new();
        let mut emitted = HashSet::new();
        for name in &result.selectors {
            if output.len() + name.len() + DECLARATION.len() > MAX_SITE_BYTES {
                break;
            }
            emitted.insert(name.as_str());
            output.push_str(name);
            output.push_str(DECLARATION);
        }
        let remember = !regions.is_empty() || self.cookie.is_some();
        for snapshot in std::iter::once(base).chain(regions) {
            snapshot.cosmetic.generic.append(
                &mut output,
                result.generic_allowed,
                &mut emitted,
                &exceptions,
                remember,
            );
        }
        if let Some(cookie) = self.cookie {
            cookie.cosmetic.generic.append(
                &mut output,
                cookie_allowed,
                &mut emitted,
                &cookie_exceptions,
                false,
            );
        }
        output
    }
}
