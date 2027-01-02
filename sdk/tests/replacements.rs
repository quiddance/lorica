use lorica_sdk::{
    lorica::{Categories, Category},
    replacements::*,
};

const SCRIPT: Grant = Grant {
    initiator: "https://news.test/",
    destination: "https://ads.test/metrics.js",
    category: Category::Trackers,
    asset: "empty-script-v1",
};
const STYLE: Grant = Grant {
    destination: "https://ads.test/slot.css",
    category: Category::Ads,
    asset: "empty-style-v1",
    ..SCRIPT
};
const REQUEST: Request = Request {
    initiator: SCRIPT.initiator,
    destination: SCRIPT.destination,
    kind: Kind::ClassicScript,
    method: "GET",
    active_top_level: true,
    redirected: false,
    integrity_present: false,
    permitted: true,
    blocked: Categories {
        ads: false,
        trackers: true,
    },
};
const CSS: Request = Request {
    destination: STYLE.destination,
    kind: Kind::Stylesheet,
    blocked: Categories {
        ads: true,
        trackers: false,
    },
    ..REQUEST
};

#[test]
fn exact_matches_only_and_immediate_revocation() {
    assert!(Catalog::default().resolve(REQUEST).is_none());
    let mut catalog = Catalog::new(&[SCRIPT, STYLE]).unwrap();
    assert_eq!(catalog.resolve(REQUEST).unwrap().mime, "text/javascript");
    for req in [
        Request {
            initiator: "https://news.test:8443/",
            ..REQUEST
        },
        Request {
            initiator: "https://signin.test/",
            ..REQUEST
        },
        Request {
            destination: "https://ads.test/metrics.js?extra",
            ..REQUEST
        },
        Request {
            destination: "https://ads.test/signin.js",
            ..REQUEST
        },
        Request {
            destination: "https://other.test/metrics.js",
            ..REQUEST
        },
        Request {
            kind: Kind::Other,
            ..REQUEST
        },
        Request {
            kind: Kind::Stylesheet,
            ..REQUEST
        },
        Request {
            method: "POST",
            ..REQUEST
        },
        Request {
            active_top_level: false,
            ..REQUEST
        },
        Request {
            redirected: true,
            ..REQUEST
        },
        Request {
            permitted: false,
            ..REQUEST
        },
        Request {
            integrity_present: true,
            ..REQUEST
        },
        Request {
            blocked: Categories::default(),
            ..REQUEST
        },
        Request {
            blocked: Categories::ALL,
            ..REQUEST
        },
        Request {
            blocked: CSS.blocked,
            ..REQUEST
        },
    ] {
        assert!(catalog.resolve(req).is_none(), "{req:?}");
    }
    catalog.revoke(SCRIPT.asset);
    assert!(catalog.resolve(REQUEST).is_none());
    assert_eq!(catalog.resolve(CSS).unwrap().mime, "text/css");
}

#[test]
fn reject_ambiguous_or_malformed_grants() {
    assert!(Catalog::new(&[SCRIPT; 129]).is_none());
    for bad in [
        SCRIPT,
        Grant {
            asset: STYLE.asset,
            ..SCRIPT
        },
        Grant {
            asset: "empty-script-v2",
            ..STYLE
        },
        Grant {
            initiator: "https://a.test/path",
            ..STYLE
        },
    ] {
        assert!(Catalog::new(&[SCRIPT, bad]).is_none());
    }
    for destination in [
        "http://a.test/x",
        "data:,x",
        "https://a.test/",
        "https://a.test/x?y",
        "https://a.test/x#y",
        "https://a.test/a/../x",
        "https://name@a.test/x",
        "https://*.test/x",
    ] {
        assert!(
            Catalog::new(&[
                SCRIPT,
                Grant {
                    destination,
                    ..STYLE
                }
            ])
            .is_none(),
            "{destination}"
        );
    }
}

#[test]
#[ignore = "requires node, playwright-core and Chromium Headless Shell"]
fn local_chromium() {
    let mut c = Catalog::new(&[SCRIPT, STYLE]).unwrap();
    let mut cases = Vec::new();
    for req in [
        REQUEST,
        CSS,
        Request {
            integrity_present: true,
            ..REQUEST
        },
        REQUEST,
    ] {
        let asset = c.resolve(req);
        cases.push(asset.map(|a| (a.mime, std::str::from_utf8(a.body).unwrap())));
        if req.integrity_present {
            c.revoke(SCRIPT.asset);
        }
    }
    assert!(
        std::process::Command::new("node")
            .arg("tests/replacements.cjs")
            .env("LORICA_FIXTURE", serde_json::to_string(&cases).unwrap())
            .status()
            .unwrap()
            .success()
    );
}
