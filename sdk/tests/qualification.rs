//! Corpus v1. Only synthetic inputs and pass counts may leave the fixture.
use lorica_sdk::{
    canvas::Format,
    fingerprint::{BrowserSession, Context, Policy, Surface},
    lorica::{
        Categories, Category, Snapshot, Source,
        navigation::{Navigation, protect},
    },
};
const SHOP: &str = "https://shop.test/";
const OWNER: Context = Context {
    top_origin: SHOP,
    partition: b"default",
    private: false,
};
const ON: Policy = Policy {
    requested: true,
    site_exception: false,
    documents_and_frames: true,
    workers: true,
};

fn output(session: &mut BrowserSession, context: Context<'_>, policy: Policy) -> Vec<u8> {
    let mut data: Vec<_> = (1..=128).flat_map(|v| [13, 47, v, 255]).collect();
    let binding = session.bind(policy, context, Surface::Canvas);
    assert_eq!(binding.is_some(), policy.enabled());
    if let Some(id) = binding {
        let p = session.canvas_pattern(id).unwrap();
        assert!(p.apply(&mut data, 128, 1, 512, Format::Rgba8));
        session.retire(id);
        assert!(session.canvas_pattern(id).is_none());
    }
    data
}

#[test]
fn corpus_v1_scope_and_fallback() {
    let mut s = BrowserSession::new(false).unwrap();
    let baseline = output(&mut s, OWNER, Policy::default());
    for policy in [
        Policy {
            workers: false,
            ..ON
        },
        Policy {
            site_exception: true,
            ..ON
        },
    ] {
        assert!(output(&mut s, OWNER, policy) == baseline);
    }
    let first = output(&mut s, OWNER, ON);
    assert!(first != baseline && output(&mut s, OWNER, ON) == first);
    for other in [
        Context {
            top_origin: "https://other.test/",
            ..OWNER
        },
        Context {
            partition: b"synthetic-vpn",
            ..OWNER
        },
    ] {
        let sample = output(&mut s, other, ON);
        assert!(sample != baseline && sample != first);
    }
    let new_session = output(&mut BrowserSession::new(false).unwrap(), OWNER, ON);
    assert!(new_session != baseline && new_session != first);
}

#[test]
#[ignore = "requires two local Chromium headless shells and playwright-core"]
fn corpus_v1_browsers() {
    let base = Snapshot::bundled([(
        Source {
            id: "fixture",
            minimum: 1,
            category: Category::Trackers,
        },
        "||tracking.test^",
    )])
    .unwrap();
    let modes = [false, true, false].map(|on| {
        let blocked = base
            .check(
                "https://tracking.test/pixel",
                SHOP,
                "xmlhttprequest",
                "GET",
                Categories {
                    ads: false,
                    trackers: on,
                },
            )
            .blocked();
        let links = [
            "https://item.test/?id=2&gclid=a",
            "https://bank.test/checkout?gclid=a",
            "https://identity.test/oauth?state=2&gclid=a",
        ]
        .map(|target| {
            protect(Navigation {
                source: SHOP,
                target,
                method: "GET",
                top_level: true,
                user_link: true,
                trackers: on,
            })
            .unwrap_or_else(|| target.into())
        });
        serde_json::json!({"blocked":blocked,"links":links})
    });
    assert!(
        std::process::Command::new("node")
            .arg("tests/qualification.cjs")
            .env("CORPUS", serde_json::to_string(&modes).unwrap())
            .status()
            .unwrap()
            .success()
    );
}
