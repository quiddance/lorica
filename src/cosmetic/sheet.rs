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

    fn append(
        &self,
        output: &mut String,
        allowed: Categories,
        emitted: &HashSet<&str>,
        exceptions: Exceptions<'_>,
    ) {
        if !allowed.blocked() {
            return;
        }
        output.reserve(self.bytes);
        let mut group = 0;
        for (name, sources) in &self.selectors {
            let ads = allowed.ads && sources.ads && !exceptions.ads.contains(name.as_str());
            let trackers = allowed.trackers
                && sources.trackers
                && !exceptions.trackers.contains(name.as_str());
            if (!ads && !trackers) || emitted.contains(name.as_str()) {
                continue;
            }
            if group != 0 {
                output.push(',');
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
        let mut exceptions = Exceptions::default();
        let result = self.resolve(document, &mut exceptions);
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
        self.cosmetic
            .generic
            .append(&mut output, result.generic_allowed, &emitted, exceptions);
        output
    }
}
