//! Host preference bits and browser observations become decisions here.
#[repr(C)]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SitePolicy {
    pub ads: bool,
    pub trackers: bool,
    pub player_ads: bool,
}

/// An ad exception or a temporary pause includes cookie notices. Selecting
/// cookie blocking alone must never enable ad filters or media repairs.
#[unsafe(no_mangle)]
pub extern "C" fn lorica_site_policy(
    ads: bool,
    trackers: bool,
    allowed: u8,
    paused: bool,
) -> SitePolicy {
    site_policy(ads, trackers, crate::packs::cookie_only(), allowed, paused)
}

fn site_policy(ads: bool, trackers: bool, cookie: bool, allowed: u8, paused: bool) -> SitePolicy {
    let filter_ads = allowed & 1 == 0 && !paused;
    SitePolicy {
        ads: filter_ads && (ads || cookie),
        trackers: trackers && allowed & 2 == 0,
        player_ads: filter_ads && ads,
    }
}

/// Chromium observations are for this exact network hop only. Never
/// re-evaluate a delayed result with new rules or a different page.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Response {
    pub current: bool,
    pub page_alive: bool,
    pub web: bool,
    pub network: bool,
    pub cached: bool,
    pub service_worker: bool,
    pub prefetched: bool,
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_accept_aliases(facts: Response, count: usize) -> bool {
    facts.current
        && facts.page_alive
        && facts.web
        && facts.network
        && !facts.cached
        && !facts.service_worker
        && !facts.prefetched
        && (2..=lorica::advanced::MAX_NAMES).contains(&count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exceptions_and_repairs() {
        for ads in [true, false] {
            for trackers in [true, false] {
                for allowed in 0..4 {
                    for pause in [true, false] {
                        for cookie in [true, false] {
                            let p = site_policy(ads, trackers, cookie, allowed, pause);
                            assert_eq!(p.ads, (ads || cookie) && !pause && allowed & 1 == 0);
                            assert_eq!(p.player_ads, ads && p.ads);
                            assert_eq!(p.trackers, trackers && allowed & 2 == 0);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn alias_response_provenance() {
        let ok = Response {
            current: true,
            page_alive: true,
            web: true,
            network: true,
            ..Default::default()
        };
        assert!(lorica_accept_aliases(ok, 2));
        for count in [0, 1, 9, usize::MAX] {
            assert!(!lorica_accept_aliases(ok, count));
        }
        for bad in [
            Response {
                current: false,
                ..ok
            },
            Response {
                page_alive: false,
                ..ok
            },
            Response { web: false, ..ok },
            Response {
                network: false,
                ..ok
            },
            Response { cached: true, ..ok },
            Response {
                service_worker: true,
                ..ok
            },
            Response {
                prefetched: true,
                ..ok
            },
        ] {
            assert!(!lorica_accept_aliases(bad, 2));
        }
    }
}
