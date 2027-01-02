//! Category-aware network filtering. The host supplies request context and transport.
#![forbid(unsafe_code)]

use adblock::{
    Engine,
    lists::{FilterSet, ParseOptions, RuleTypes, parse_filter},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, RwLock},
};

#[cfg(feature = "advanced")]
pub mod advanced;
#[cfg(feature = "cosmetic")]
pub mod cosmetic;
#[cfg(feature = "advanced")]
pub mod hops;
#[cfg(feature = "advanced")]
pub mod link_rules;
#[cfg(feature = "navigation")]
pub mod navigation;
pub mod packs;
#[cfg(feature = "advanced")]
pub mod replacements;
#[cfg(feature = "advanced")]
pub mod scriptlets;
#[cfg(feature = "advanced")]
pub mod subscriptions;
pub mod update;

/// A list's category determines both its switch and its exception scope.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Ads,
    Trackers,
}

/// Sources are chosen by the embedding application, never by the downloaded rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Source<'a> {
    pub id: &'a str,
    pub category: Category,
    /// Minimum number of parseable network lines. Allows the host to reject truncation.
    pub minimum: usize,
}

pub const EASYLIST: Source<'static> = Source {
    id: "easylist",
    category: Category::Ads,
    minimum: 40000,
};
pub const EASYPRIVACY: Source<'static> = Source {
    id: "easyprivacy",
    category: Category::Trackers,
    minimum: 40000,
};

/// Additional sources use the same syntax. Network rule minimums apply independently of cosmetic rules.
pub const EASYLIST_COOKIE: Source<'static> = Source {
    id: "easylist-cookie",
    category: Category::Ads,
    minimum: 1,
};
pub const FANBOY_ANNOYANCE: Source<'static> = Source {
    id: "fanboy-annoyance",
    category: Category::Ads,
    minimum: 1,
};
pub const EASYLIST_GERMANY: Source<'static> = Source {
    id: "easylist-germany",
    category: Category::Ads,
    minimum: 1,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("empty, duplicate or invalid source identifier")]
    Catalog,
    #[error("source {0} has too few usable network rules")]
    InsufficientRules(String),
    #[error("bundle exceeds size limit")]
    TooLarge,
    #[error("invalid signature or verification key")]
    Signature,
    #[error("bundle schema, time or source set rejected")]
    Bundle,
    #[error("older revision or conflicting content at the same revision")]
    Stale,
    #[error("another updater owns the cache")]
    Busy,
    #[error("cache operation failed: {0}")]
    Io(#[from] std::io::Error),
}

/// Enabled categories on input, or independently matched categories on output.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Categories {
    pub ads: bool,
    pub trackers: bool,
}
impl Categories {
    pub const ALL: Self = Self {
        ads: true,
        trackers: true,
    };
    pub fn blocked(self) -> bool {
        self.ads || self.trackers
    }
}

/// Immutable decision table. Lists in the same category share exceptions.
pub struct Snapshot {
    revision: u64,
    signature: Option<ed25519_dalek::Signature>,
    #[cfg(feature = "advanced")]
    includes_cookie_list: bool,
    ads: Engine,
    trackers: Engine,
    #[cfg(feature = "cosmetic")]
    cosmetic: cosmetic::Index,
}
impl Snapshot {
    /// Build the local fallback at revision zero. Only pass trusted local inputs.
    pub fn bundled<'a>(
        lists: impl IntoIterator<Item = (Source<'a>, &'a str)>,
    ) -> Result<Self, Error> {
        #[cfg(feature = "cosmetic")]
        let mut cosmetic = cosmetic::Index::default();
        let mut ids = HashSet::new();
        let mut ads = FilterSet::new(false);
        let mut trackers = FilterSet::new(false);
        let options = ParseOptions {
            rule_types: RuleTypes::NetworkOnly,
            ..Default::default()
        };
        for (source, text) in lists {
            if source.id.is_empty()
                || !source
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                || !ids.insert(source.id)
            {
                return Err(Error::Catalog);
            }
            let minimum = source.minimum.max(1);
            if text
                .lines()
                .filter(|line| parse_filter(line, false, options).is_ok())
                .take(minimum)
                .count()
                < minimum
            {
                return Err(Error::InsufficientRules(source.id.into()));
            }
            let set = match source.category {
                Category::Ads => &mut ads,
                Category::Trackers => &mut trackers,
            };
            set.add_filter_list(text.to_owned(), options);
            #[cfg(feature = "cosmetic")]
            cosmetic.add_rules(source.category, text);
        }
        if ids.is_empty() {
            return Err(Error::Catalog);
        }
        Ok(Self {
            #[cfg(feature = "cosmetic")]
            cosmetic,
            revision: 0,
            signature: None,
            #[cfg(feature = "advanced")]
            includes_cookie_list: ids.contains(EASYLIST_COOKIE.id),
            ads: Engine::new_with_filter_set(ads),
            trackers: Engine::new_with_filter_set(trackers),
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Invalid requests and disabled categories never produce a block.
    pub fn check(
        &self,
        url: &str,
        initiator: &str,
        kind: &str,
        method: &str,
        enabled: Categories,
    ) -> Categories {
        packs::Supplements::default()
            .check(self, url, initiator, kind, method, enabled)
            .categories
    }
}

/// Readers retain one consistent revision while a background worker compiles its successor.
pub struct Filter {
    live: RwLock<Arc<Snapshot>>,
    writer: Mutex<()>,
}
impl Filter {
    pub fn new(fallback: Snapshot) -> Self {
        Self {
            live: RwLock::new(Arc::new(fallback)),
            writer: Mutex::new(()),
        }
    }
    pub fn current(&self) -> Arc<Snapshot> {
        Arc::clone(&self.live.read().unwrap_or_else(|e| e.into_inner()))
    }
    fn install(&self, next: Snapshot) -> bool {
        let mut live = self.live.write().unwrap_or_else(|e| e.into_inner());
        if next.revision <= live.revision {
            return false;
        }
        let previous = std::mem::replace(&mut *live, Arc::new(next));
        drop(live);
        drop(previous);
        true
    }
}
