//! Optional lists. Hold the selected immutable snapshots for the duration of a
//! decision. A host can deselect a list without rebuilding the base snapshot.
use crate::{Categories, Category, EASYLIST_COOKIE, EASYLIST_GERMANY, Filter, Snapshot, Source};
use adblock::{Engine, request::Request};

pub const EASYLIST_ITALY: Source<'static> = Source {
    id: "easylist-italy",
    category: Category::Ads,
    minimum: 1,
};

/// Production thresholds are deliberately higher than the parser examples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pack {
    Germany,
    Italy,
    Cookie,
    China,
    Dutch,
    Portuguese,
    Spanish,
}

impl Pack {
    pub const ALL: [Self; 7] = [
        Self::Germany,
        Self::Italy,
        Self::Cookie,
        Self::China,
        Self::Dutch,
        Self::Portuguese,
        Self::Spanish,
    ];

    pub const fn source(self) -> Source<'static> {
        match self {
            Self::Germany => Source {
                minimum: 1500,
                ..EASYLIST_GERMANY
            },
            Self::Italy => Source {
                minimum: 750,
                ..EASYLIST_ITALY
            },
            Self::China => Source {
                id: "easylist-china",
                category: Category::Ads,
                minimum: 7000,
            },
            Self::Dutch => Source {
                id: "easylist-dutch",
                category: Category::Ads,
                minimum: 250,
            },
            Self::Portuguese => Source {
                id: "easylist-portuguese",
                category: Category::Ads,
                minimum: 175,
            },
            Self::Spanish => Source {
                id: "easylist-spanish",
                category: Category::Ads,
                minimum: 350,
            },
            Self::Cookie => Source {
                minimum: 1300,
                ..EASYLIST_COOKIE
            },
        }
    }

    /// Suggest only. Do not select or fetch anything from the locale.
    pub fn suggested(locale: &str) -> Option<Self> {
        match locale
            .split(['-', '_'])
            .next()?
            .to_ascii_lowercase()
            .as_str()
        {
            "zh" => Some(Self::China),
            "nl" => Some(Self::Dutch),
            "pt" => Some(Self::Portuguese),
            "es" => Some(Self::Spanish),
            "de" => Some(Self::Germany),
            "it" => Some(Self::Italy),
            _ => None,
        }
    }
}

impl Filter {
    /// Empty until the first verified revision. Use a dedicated filter,
    /// cache directory and single-source updater per optional channel.
    pub fn empty() -> Self {
        Self::new(Snapshot {
            revision: 0,
            signature: None,
            #[cfg(feature = "advanced")]
            includes_cookie_list: false,
            ads: Engine::default(),
            trackers: Engine::default(),
            #[cfg(feature = "cosmetic")]
            cosmetic: Default::default(),
        })
    }
}

/// Regional lists share the base ad category. Notice rules use the same
/// source syntax but have independent eligibility and exceptions.
#[derive(Default, Clone, Copy)]
pub struct Supplements<'a> {
    pub germany: Option<&'a Snapshot>,
    pub italy: Option<&'a Snapshot>,
    /// Omit for site ad exemptions and temporary ad pauses, independently of the global ads switch.
    pub cookie: Option<&'a Snapshot>,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Decision {
    pub categories: Categories,
    pub cookie: bool,
}

/// A bounded set of optional inputs. Missing sources never enable themselves.
/// Use the same selection for network decisions and the document sheet.
#[derive(Default, Clone, Copy)]
pub struct Selection<'a> {
    pub regions: [Option<&'a Snapshot>; 6],
    pub cookie: Option<&'a Snapshot>,
}

impl<'a> From<Supplements<'a>> for Selection<'a> {
    fn from(old: Supplements<'a>) -> Self {
        Self {
            regions: [old.germany, old.italy, None, None, None, None],
            cookie: old.cookie,
        }
    }
}

impl Supplements<'_> {
    pub fn check(
        self,
        base: &Snapshot,
        url: &str,
        initiator: &str,
        kind: &str,
        method: &str,
        enabled: Categories,
    ) -> Decision {
        Selection::from(self).check(base, url, initiator, kind, method, enabled)
    }
}

impl Selection<'_> {
    pub fn check(
        self,
        base: &Snapshot,
        url: &str,
        initiator: &str,
        kind: &str,
        method: &str,
        enabled: Categories,
    ) -> Decision {
        if !enabled.blocked() && self.cookie.is_none() {
            return Decision::default();
        }
        let Ok(request) = Request::new(url, initiator, kind, method) else {
            return Decision::default();
        };
        let mut ads = false;
        if enabled.ads && self.regions.iter().all(Option::is_none) {
            ads = base.ads.check_network_request(&request).should_block();
        } else if enabled.ads {
            let mut excepted = false;
            for snapshot in std::iter::once(base).chain(self.regions.into_iter().flatten()) {
                let result = snapshot
                    .ads
                    .check_network_request_subset(&request, false, true);
                if result.important && result.should_block() {
                    ads = true;
                    excepted = false;
                    break;
                }
                excepted |= result.exception.is_some();
                ads |= result.should_block();
            }
            ads &= !excepted;
        }
        Decision {
            categories: Categories {
                ads,
                trackers: enabled.trackers
                    && base.trackers.check_network_request(&request).should_block(),
            },
            cookie: self
                .cookie
                .is_some_and(|s| s.ads.check_network_request(&request).should_block()),
        }
    }
}
