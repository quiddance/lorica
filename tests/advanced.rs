#![cfg(feature = "advanced")]
use lorica::{
    Categories, Category, Snapshot, Source,
    advanced::{AliasRequest, GraphicsCapabilities},
    packs::Selection,
};

fn rules(ads: &str, trackers: &str) -> Snapshot {
    let source = |id, category| Source {
        id,
        category,
        minimum: 1,
    };
    Snapshot::bundled([
        (source("ads", Category::Ads), ads),
        (source("privacy", Category::Trackers), trackers),
    ])
    .unwrap()
}

fn request<'a>(names: &'a [&'a str]) -> AliasRequest<'a> {
    AliasRequest {
        url: "https://media.shop.test/pixel.js?v=3",
        top: "https://shop.test/",
        initiator: "https://static.shop.test/",
        kind: "script",
        method: "GET",
        names,
    }
}
const QUERY: &str = "media.shop.test";
const CHAIN: &[&str] = &[
    "relay.external.test.",
    QUERY,
    "EVENTS.vendor.test",
    "events.vendor.test",
];

#[test]
fn unordered_chain_keeps_rule_context_and_independent_gates() {
    let base = rules(
        "||relay.external.test/pixel.js?v=3$script,third-party",
        "||events.vendor.test^$domain=static.shop.test",
    );
    let mut r = request(CHAIN);
    for enabled in [
        Categories::ALL,
        Categories::default(),
        Categories {
            ads: false,
            trackers: true,
        },
        Categories {
            ads: true,
            trackers: false,
        },
    ] {
        assert_eq!(r.matches(&base, Selection::default(), enabled), enabled);
    }
    r.kind = "image";
    assert_eq!(
        r.matches(&base, Selection::default(), Categories::ALL),
        Categories {
            ads: false,
            trackers: true
        }
    );
    r.initiator = "https://elsewhere.test/";
    assert!(
        !r.matches(&base, Selection::default(), Categories::ALL)
            .blocked()
    );
}

#[test]
fn original_and_target_exceptions_and_optional_lists() {
    let base = rules(
        "||relay.external.test^",
        "||events.vendor.test^\n@@||media.shop.test^$script",
    );
    let region = rules("@@||media.shop.test^", "||unused.test^");
    let target = rules("@@||relay.external.test^", "||unused.test^");
    let extra = rules("||events.vendor.test^", "||unused.test^");
    let r = request(CHAIN);
    let check = |s| r.matches(&base, s, Categories::ALL);
    assert_eq!(
        check(Selection::default()),
        Categories {
            ads: true,
            trackers: false
        }
    );
    let mut lists = Selection::default();
    for allow in [&region, &target] {
        lists.regions[0] = Some(allow);
        assert!(!check(lists).blocked());
    }
    lists.regions[1] = Some(&extra);
    assert!(check(lists).ads);
    lists.regions[1] = None;
    lists.cookie = Some(&extra);
    assert!(!check(lists).blocked());
}

#[test]
fn mixed_cookie_feeds_skip_only_alias_ads() {
    let mixed = Snapshot::bundled([
        (lorica::EASYLIST_COOKIE, "||relay.external.test^"),
        (
            Source {
                id: "trackers",
                category: Category::Trackers,
                minimum: 1,
            },
            "||events.vendor.test^",
        ),
    ])
    .unwrap();
    let r = request(CHAIN);
    let hits = r.matches(&mixed, Selection::default(), Categories::ALL);
    assert_eq!(
        hits,
        Categories {
            ads: false,
            trackers: true
        }
    );
    assert!(
        mixed
            .check(
                "https://relay.external.test/pixel.js",
                r.initiator,
                r.kind,
                r.method,
                Categories::ALL
            )
            .ads
    );
    let mut lists = Selection::default();
    lists.regions[0] = Some(&mixed);
    let base = rules("||unused.test^", "||events.vendor.test^");
    assert_eq!(r.matches(&base, lists, Categories::ALL), hits);
}

#[test]
fn unrelated_or_unbound_answers_cannot_leak_into_the_next_hop() {
    let base = rules(
        "||relay.external.test^\n||cdn.shop.test^",
        "||events.vendor.test^",
    );
    let check = |r: AliasRequest| {
        r.matches(&base, Selection::default(), Categories::ALL)
            .blocked()
    };
    assert!(check(request(CHAIN)));
    for names in [
        &[][..],
        &[QUERY],
        &["relay.external.test", "events.vendor.test"],
        &[
            QUERY,
            "cdn.shop.test",
            "shared.cdn.test",
            "192.0.2.1",
            "events.vendor.test/path",
            "events.vendor.test:80",
        ],
        &[
            QUERY,
            "events.vendor.test",
            QUERY,
            QUERY,
            QUERY,
            QUERY,
            QUERY,
            QUERY,
            QUERY,
        ],
    ] {
        assert!(!check(request(names)));
    }
    for url in [
        "https://other.shop.test/",
        "https://me@media.shop.test/",
        "ftp://media.shop.test/",
        "data:,x",
    ] {
        assert!(!check(AliasRequest {
            url,
            ..request(CHAIN)
        }));
    }
    assert!(!check(AliasRequest {
        top: "https://other.test/",
        ..request(CHAIN)
    }));
}

#[test]
fn graphics_requires_opt_in_and_full_context_coverage() {
    for flags in 0..8 {
        let engine = GraphicsCapabilities {
            documents_and_frames: flags & 1 != 0,
            worker_canvases: flags & 2 != 0,
        };
        assert_eq!(engine.hide_debug_renderer_info(flags & 4 != 0), flags == 7);
    }
}
