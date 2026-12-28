#![cfg(feature = "cosmetic")]

use lorica::{
    Categories, Category, Error, Snapshot, Source,
    cosmetic::{Document, Frame, Hiding},
};
use std::collections::BTreeSet;

const ADS: Source = Source {
    id: "ads",
    category: Category::Ads,
    minimum: 1,
};
const TRACKERS: Source = Source {
    id: "stats",
    category: Category::Trackers,
    minimum: 1,
};
const PAGE: Document = Document {
    url: "https://news.example/article",
    frame: Frame::TopLevel,
    enabled: Categories::ALL,
    auto_hide: true,
};

fn selectors(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn site_scope_exclusions_unhide_and_categories() {
    let rules = Snapshot::bundled([
        (
            ADS,
            "||ads.example^
news.example,~PAY.news.example##.slot
news.example###banner
news.example##.both
news.example##.restored",
        ),
        (
            Source { id: "fixes", ..ADS },
            "@@||ads.example/ok\nnews.example#@#.restored\nnews.example#@#.pixel",
        ),
        (
            TRACKERS,
            "||stats.example^\nnews.example##.pixel\nnews.example##.both",
        ),
    ])
    .unwrap();
    assert_eq!(
        rules.hiding(PAGE).selectors,
        selectors(&["#banner", ".slot", ".pixel", ".both"])
    );
    let child = Document {
        url: "https://pay.news.example/",
        ..PAGE
    };
    assert_eq!(
        rules.hiding(child).selectors,
        selectors(&["#banner", ".pixel", ".both"])
    );
    assert!(
        rules
            .hiding(Document {
                url: "https://other.example/",
                ..PAGE
            })
            .selectors
            .is_empty()
    );
    let ads = Categories {
        ads: true,
        trackers: false,
    };
    let trackers = Categories {
        ads: false,
        trackers: true,
    };
    assert_eq!(
        rules
            .hiding(Document {
                enabled: ads,
                ..PAGE
            })
            .selectors,
        selectors(&["#banner", ".slot", ".both"])
    );
    assert_eq!(
        rules
            .hiding(Document {
                enabled: trackers,
                ..PAGE
            })
            .selectors,
        selectors(&[".pixel", ".both"])
    );
    assert_eq!(
        rules.hiding(Document {
            enabled: Categories::default(),
            ..PAGE
        }),
        Hiding::default()
    );
}

#[test]
fn browser_scope_and_origin_must_both_allow_the_document() {
    let rules = Snapshot::bundled([(ADS, "||ads.example^\nnews.example##.slot")]).unwrap();
    let child = Document {
        frame: Frame::SameOriginChild {
            top_level_url: "https://NEWS.example:443/",
        },
        ..PAGE
    };
    assert_eq!(rules.hiding(child).selectors, selectors(&[".slot"]));
    for top in [
        "http://news.example",
        "https://news.example:444",
        "https://other.example",
        "about:blank",
        "invalid",
    ] {
        assert_eq!(
            rules.hiding(Document {
                frame: Frame::SameOriginChild { top_level_url: top },
                ..PAGE
            }),
            Hiding::default()
        );
    }
    for url in [
        "file:///news.example",
        "about:blank",
        "blob:https://news.example/id",
        "invalid",
        "chrome://news.example/",
    ] {
        assert_eq!(rules.hiding(Document { url, ..PAGE }), Hiding::default());
    }
    assert_eq!(
        rules.hiding(Document {
            frame: Frame::Excluded,
            ..PAGE
        }),
        Hiding::default()
    );
    assert_eq!(
        rules.hiding(Document {
            auto_hide: false,
            ..PAGE
        }),
        Hiding::default()
    );
    assert_eq!(rules.hiding(PAGE).selectors, selectors(&[".slot"]));
    assert!(
        rules
            .check(
                "https://ads.example/a.js",
                PAGE.url,
                "script",
                "GET",
                Categories::ALL
            )
            .ads
    );
}

#[test]
fn generic_exceptions_leave_site_specific_rules_in_place() {
    let rules = Snapshot::bundled([
        (ADS, "||ads.example^\n@@||news.example^$generichide\n##.generic\n##div[data-ad]\nnews.example##.local"),
        (TRACKERS, "||stats.example^\n##.other"),
    ]).unwrap();
    let result = rules.hiding(PAGE);
    assert_eq!(
        result.generic_allowed,
        Categories {
            ads: false,
            trackers: true
        }
    );
    assert_eq!(result.selectors, selectors(&[".local"]));
    assert_eq!(
        rules
            .hiding(Document {
                url: "https://other.example/",
                ..PAGE
            })
            .generic_allowed,
        Categories::ALL
    );
    assert_eq!(rules.cosmetic_counts().deferred, 3);
}

#[test]
fn accepts_only_validated_static_selectors() {
    let list = r#"||ads.example^
news.example##section > .sponsor
news.example##[data-placement="ad"]
news.example##.card[
news.example##.broken >
news.example##.ad { background: url(https://assets.example/x) }
news.example##.slot:style(color:red)
news.example##.slot:remove()
news.example##.slot:has-text(Sponsored)
news.example##+js(test)
news.example#$#div {display:none}
news.example##.a} @import "https://assets.example/x"
news.example##.x/*bad
news.example##.bad,,
news.example,~/checkout/##.partial
news.example,~##.empty-exclusion
news.example#?#.extended"#;
    let rules = Snapshot::bundled([(ADS, list)]).unwrap();
    assert_eq!(
        rules.hiding(PAGE).selectors,
        selectors(&["section > .sponsor", r#"[data-placement="ad"]"#])
    );
    assert_eq!(rules.cosmetic_counts().hide, 2);
    assert_eq!(rules.cosmetic_counts().skipped, 14);
    assert!(matches!(
        Snapshot::bundled([(ADS, "news.example##.slot")]),
        Err(Error::InsufficientRules(_))
    ));
}

#[test]
fn hostnames_and_wildcard_entities_have_distinct_scopes() {
    let rules = Snapshot::bundled([(
        ADS,
        "||ads.example^
news.example##.literal
news.example.*##.entity
news.example##.keep
news.example.*#@#.keep
news##.single
news.example.com##.explicit
news.example#@#.explicit",
    )])
    .unwrap();
    let on = |url| rules.hiding(Document { url, ..PAGE }).selectors;
    assert_eq!(
        on("https://news.example.com/"),
        selectors(&[".entity", ".explicit"])
    );
    assert_eq!(
        on("https://www.news.example.co.uk/"),
        selectors(&[".entity"])
    );
    assert_eq!(on(PAGE.url), selectors(&[".literal", ".keep"]));
    assert!(on("https://news.com/").is_empty());
}

#[test]
fn excluded_hosts_only_cancel_their_own_rule() {
    let rules = Snapshot::bundled([(
        ADS,
        "||ads.example^
news.example,~pay.news.example##.slot
pay.news.example##.slot
news.example,~pay.news.example##.excluded
pay.news.example##.restored
news.example#@#.restored",
    )])
    .unwrap();
    assert_eq!(
        rules
            .hiding(Document {
                url: "https://pay.news.example/",
                ..PAGE
            })
            .selectors,
        selectors(&[".slot"])
    );
}
