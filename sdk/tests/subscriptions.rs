use lorica_sdk::{
    lorica::{Categories, Category::*, Snapshot, Source, packs::Selection},
    subscriptions::*,
};
use std::io;

const URL: &str = "https://lists.example.com/personal/list.txt";
const RULE: &str = "||ads.example.com^";
const LIVE: Subresource = Subresource {
    url: "https://cdn.ads.example.com/banner.png",
    top: "https://news.test/",
    initiator: "https://news.test/",
    kind: "image",
    method: "GET",
    enabled: Categories::ALL,
};

fn base(text: &str) -> Snapshot {
    Snapshot::bundled([(
        Source {
            id: "base",
            category: Ads,
            minimum: 1,
        },
        text,
    )])
    .unwrap()
}
fn ok(body: &str) -> Response<&[u8]> {
    Response {
        status: 200,
        final_url: URL.into(),
        redirects: 0,
        body: body.as_bytes(),
    }
}

#[test]
fn slots_are_explicit_bounded_and_atomic() {
    let mut f = Filters::default();
    let s = base("||other.test^");
    let ads = |f: &Filters| f.matches(&s, Selection::default(), LIVE).ads;
    assert!(!ads(&f));
    assert_eq!(f.local(0, Ads, RULE), Err(Error::Slot));
    assert_eq!(f.local(SLOTS + 1, Ads, RULE), Err(Error::Slot));
    f.local(1, Ads, RULE).unwrap();
    assert!(ads(&f));
    assert_eq!(
        f.local(2, Ads, "! Hello\r\n||ADS.example.com^\n||ads.example.com^"),
        Err(Error::Duplicate)
    );
    for line in [
        "||com^",
        "||127.0.0.1^",
        "||-host.com^",
        "||*.com^",
        "||ad.test^$redirect=noop",
        "@@||test.com^",
        "news.test##+js(foo)",
        "news.test##.card",
        "/regex/",
        "\0",
    ] {
        assert_eq!(
            f.local(1, Ads, &format!("{RULE}\n{line}")),
            Err(Error::Rules),
            "{line}"
        );
        assert!(ads(&f));
    }
    for text in [
        "".into(),
        "!".repeat(513),
        "\n".repeat(4096) + RULE,
        "!\n".repeat(MAX_BYTES / 2) + RULE,
    ] {
        assert_eq!(f.local(1, Ads, &text), Err(Error::Rules));
    }
    let rules: String = (0..MAX_RULES).map(|i| format!("||a{i}.test^\n")).collect();
    f.local(1, Ads, &rules).unwrap();
    assert_eq!(f.local(1, Ads, &(rules + RULE)), Err(Error::Rules));
    assert!(!ads(&f));
    f.enable(1, false).unwrap();
    f.local(1, Ads, RULE).unwrap();
    assert!(!ads(&f));
    f.enable(1, true).unwrap();
    assert!(ads(&f));
    assert!(f.remove(1));
    assert!(!ads(&f));
    assert!(f.save(1).is_err());
}

#[test]
fn reject_bad_endpoints_and_redirects_before_install() {
    let mut f = Filters::default();
    for bad in [
        "http://lists.example.com/x",
        "https://127.0.0.1/x",
        "https://[::1]/",
        "https://localhost/",
        "https://x.local/",
        "https://x.test/",
        "https://user@lists.example.com/",
        "https://example.com/?token=a",
        "https://example.com/#f",
        "https://example.com:8080/",
        "https://example.com/%2e/x",
        "https://example.com/../b",
        "https://example.com/a\\b",
    ] {
        assert_eq!(f.subscribe(1, Ads, bad), Err(Error::Url), "{bad}");
    }
    f.subscribe(1, Ads, URL).unwrap();
    assert_eq!(f.subscribe(2, Trackers, URL), Err(Error::Duplicate));
    for reply in [
        Response {
            status: 302,
            ..ok(RULE)
        },
        Response {
            redirects: 1,
            ..ok(RULE)
        },
        Response {
            final_url: "https://evil.example.com/".into(),
            ..ok(RULE)
        },
    ] {
        assert_eq!(f.refresh(1, |_| Ok(reply)), Err(Error::Download));
    }
    assert!(f.details("").contains("Update failed"));
    let mut unlimited = io::Cursor::new(vec![b'!'; MAX_BYTES * 2]);
    assert_eq!(
        f.refresh(1, |_| Ok(Response {
            body: &mut unlimited,
            status: 200,
            final_url: URL.into(),
            redirects: 0,
        })),
        Err(Error::Rules)
    );
    assert_eq!(unlimited.position(), MAX_BYTES as u64 + 1);
    f.enable(1, false).unwrap();
    assert_eq!(
        f.refresh::<&[u8]>(1, |_| panic!("no network")),
        Err(Error::Inactive)
    );
}

#[test]
fn offline_restore_validates_cache_and_never_misattributes_rules() {
    let mut f = Filters::default();
    let s = base("||other.test^");
    let hits = |f: &Filters| f.matches(&s, Selection::default(), LIVE);
    f.local(1, Ads, "||other.com^").unwrap();
    f.enable(1, false).unwrap();
    f.subscribe(2, Trackers, URL).unwrap();
    assert!(!hits(&f).blocked());
    f.refresh(2, |url| {
        assert_eq!(url, URL);
        Ok(ok(RULE))
    })
    .unwrap();
    assert!(f.details("").contains("Updated"));
    let mut next = f.clone();
    next.refresh(2, |_| Ok(ok("||new.example.net^"))).unwrap();
    assert!(hits(&f).trackers);
    assert!(!hits(&next).blocked());
    next.refresh(2, |_| Ok(ok(RULE))).unwrap();
    assert!(hits(&next).trackers);
    let mut restored = Filters::default();
    for id in [1, 2] {
        restored.restore(id, &f.save(id).unwrap()).unwrap();
    }
    assert!(restored.details("").contains("Cached"));
    assert_eq!(
        restored.refresh::<&[u8]>(2, |_| Err(io::ErrorKind::NotConnected.into())),
        Err(Error::Download)
    );
    assert_eq!(
        restored.details("EasyList · Verified"),
        include_str!("user-details.txt").trim_end()
    );
    assert_eq!(
        restored.refresh(2, |_| Ok(ok("||good.test^\nnews.test##+js(inject)"))),
        Err(Error::Rules)
    );
    assert!(hits(&restored).trackers);
    assert_eq!(
        restored.restore(2, &vec![0; MAX_RECORD + 1]),
        Err(Error::Record)
    );
    let mut bad: serde_json::Value = serde_json::from_slice(&f.save(2).unwrap()).unwrap();
    bad["text"] = "||ok.com^\n##+js(foo)".into();
    assert_eq!(
        restored.restore(2, &serde_json::to_vec(&bad).unwrap()),
        Err(Error::Rules)
    );
    assert!(hits(&restored).trackers);
    restored
        .subscribe(2, Trackers, "https://new.example.com/list")
        .unwrap();
    assert!(!hits(&restored).blocked());
    assert!(restored.details("").contains("Pending"));
    assert!(restored.remove(2));
    assert!(!restored.details("").contains("subscription"));
}

#[test]
fn respect_site_policy_request_boundaries_and_official_exceptions() {
    let mut f = Filters::default();
    f.local(1, Ads, RULE).unwrap();
    f.local(2, Trackers, RULE).unwrap();
    let s = base("||other.test^");
    let hit = |r| f.matches(&s, Selection::default(), r);
    assert_eq!(hit(LIVE), Categories::ALL);
    for r in [
        Subresource {
            enabled: Categories::default(),
            ..LIVE
        },
        Subresource {
            kind: "document",
            ..LIVE
        },
        Subresource {
            method: "POST",
            ..LIVE
        },
        Subresource {
            initiator: "https://other.test/",
            ..LIVE
        },
        Subresource {
            url: "https://badads.example.com/",
            ..LIVE
        },
        Subresource {
            url: "https://news.test/",
            ..LIVE
        },
        Subresource {
            url: "data:text/html,foo",
            ..LIVE
        },
        Subresource {
            top: "https://example.com/",
            initiator: "https://example.com/",
            ..LIVE
        },
    ] {
        assert!(!hit(r).blocked());
    }
    let trackers = Categories {
        ads: false,
        trackers: true,
    };
    assert_eq!(
        hit(Subresource {
            enabled: trackers,
            ..LIVE
        }),
        trackers
    );
    let exempt = base("@@||ads.example.com^$image");
    assert_eq!(f.matches(&exempt, Selection::default(), LIVE), trackers);
    let mut packs = Selection::default();
    packs.regions[0] = Some(&exempt);
    assert_eq!(f.matches(&s, packs, LIVE), trackers);
}
