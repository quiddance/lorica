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
pub(crate) fn simple(selector: &str) -> bool {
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

// Share one budget across all selected inputs. Preserve the base layer,
// then the smaller regional sets. Prefer common notice selectors from the
// actual list before spending the remaining space on long-tail variants.
struct Output<'a> {
    css: String,
    limit: usize,
    emitted: HashSet<&'a str>,
    remaining: usize,
}

pub(super) const NOTICE_PRIORITY: &[&str] = &[
    "#onetrust-banner-sdk",
    "#cookie-banner",
    "#cookieBanner",
    ".cc-banner",
    "#cookie-notice",
    ".cookie-notice",
    ".cookie-banner",
    ".cookie-consent",
    "#cookie-consent",
    "#CybotCookiebotDialog",
    "#cookie-law-info-bar",
];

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
        output: &mut Output<'a>,
        allowed: Categories,
        exceptions: &Exceptions<'_>,
        priority: &[&str],
        remember: bool,
    ) {
        if !allowed.blocked() {
            return;
        }
        let mut group = 0;
        let first = priority
            .iter()
            .filter_map(|name| self.selectors.get_key_value(*name));
        for (name, sources) in first.chain(&self.selectors) {
            if output.remaining == 0 {
                break;
            }
            let ads = allowed.ads && sources.ads && !exceptions.ads.contains(name.as_str());
            let trackers = allowed.trackers
                && sources.trackers
                && !exceptions.trackers.contains(name.as_str());
            if (!ads && !trackers) || output.emitted.contains(name.as_str()) {
                continue;
            }
            if output.css.len() + name.len() + 1 + DECLARATION.len() > output.limit {
                break;
            }
            if group != 0 {
                output.css.push(',');
            }
            output.remaining -= 1;
            if remember {
                output.emitted.insert(name.as_str());
            }
            output.css.push_str(name);
            group += 1;
            if group == GROUP {
                output.css.push_str(DECLARATION);
                group = 0;
            }
        }
        if group != 0 {
            output.css.push_str(DECLARATION);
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
        crate::packs::Selection::from(self).stylesheet(base, document)
    }
}

impl crate::packs::Selection<'_> {
    pub fn stylesheet(self, base: &Snapshot, document: Document<'_>) -> String {
        let regions: Vec<_> = self.regions.into_iter().flatten().collect();
        let mut exceptions = Exceptions::default();
        let mut result = base.resolve(document, &mut exceptions, &regions);
        let mut cookie_site = HashSet::new();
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
            for &name in NOTICE_PRIORITY {
                if extra.selectors.contains(name) {
                    cookie_site.insert(name);
                }
            }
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
        let mut output = Output {
            limit: output.len() + MAX_GENERIC_BYTES,
            css: output,
            emitted,
            remaining: MAX_SELECTORS,
        };
        let remember = !regions.is_empty() || self.cookie.is_some();
        for snapshot in std::iter::once(base).chain(regions) {
            snapshot.cosmetic.generic.append(
                &mut output,
                result.generic_allowed,
                &exceptions,
                &[],
                remember,
            );
        }
        if let Some(cookie) = self.cookie {
            let eligible = |name: &str| {
                cookie_site.contains(name)
                    || (cookie_allowed.ads
                        && cookie.cosmetic.generic.selectors.contains_key(name)
                        && !cookie_exceptions.ads.contains(name))
            };
            // Reserve bounded space for the bundled repair in the same sheet.
            if matches!(document.frame, super::Frame::TopLevel)
                && NOTICE_PRIORITY.iter().any(|name| eligible(name))
            {
                output.limit = output
                    .limit
                    .saturating_sub(super::repairs::MAX_BYTES)
                    .max(output.css.len());
            }
            cookie.cosmetic.generic.append(
                &mut output,
                cookie_allowed,
                &cookie_exceptions,
                NOTICE_PRIORITY,
                true,
            );
            // A near-full budget can omit even priority selectors. Intersect
            // again so a notice that stays visible never unlocks the page.
            if let Some(css) = super::repairs::replacement(
                super::repairs::SCROLL_V1,
                "stylesheet",
                document.frame,
                |name| output.emitted.contains(name) && eligible(name),
            ) && output.css.len() + css.len() <= MAX_SITE_BYTES + MAX_GENERIC_BYTES
            {
                output.css.push_str(&css);
            }
        }
        output.css
    }
}
