//! Independent Rust host. No browser state, downloads or site history.
use lorica_sdk::scriptlets::{Action::*, Binding, Catalog, Document, Rule, Target::*};
use std::num::NonZeroU128;

const ORIGIN: &str = "https://news.test/";
const LIVE: Document<'static> = Document {
    token: NonZeroU128::MIN,
    origin: ORIGIN,
    active_top_level: true,
    isolated_world: true,
    trackers: true,
};
const A: Rule = Rule {
    origin: ORIGIN,
    action: SuppressPings(Anchor),
};
const B: Rule = Rule {
    origin: ORIGIN,
    action: SuppressPings(Area),
};
const EXCLUDE: Rule = Rule {
    origin: ORIGIN,
    action: Exclude(Anchor),
};

fn dispatch(rules: &'static [Rule], document: Document<'_>) -> Option<&'static str> {
    let mut source = None;
    Binding::new(LIVE.token).apply(&Catalog::new(rules)?, document, |code| {
        source = Some(code);
        true
    });
    source
}

#[test]
fn exclusions_win_in_any_order_and_duplicates_do_not_repeat_work() {
    let only_area = dispatch(&[B], LIVE).unwrap();
    assert!(only_area.ends_with("(false, true)"));
    for rules in [&[A, B, EXCLUDE, A], &[EXCLUDE, B, A, B]] {
        assert_eq!(dispatch(rules, LIVE), Some(only_area));
    }
    let both = dispatch(&[B, A], LIVE).unwrap();
    assert_eq!(dispatch(&[A, B, A], LIVE), Some(both));
    assert!(both.ends_with("(true, true)"));
    assert!(!both.contains(ORIGIN));
    assert!(dispatch(&[A], LIVE).unwrap().ends_with("(true, false)"));
}

#[test]
fn disabled_exempt_or_unmatched_sites_never_receive_code() {
    assert_eq!(dispatch(&[], LIVE), None);
    assert_eq!(dispatch(&[EXCLUDE, A], LIVE), None);
    assert_eq!(
        dispatch(
            &[A],
            Document {
                trackers: false,
                ..LIVE
            }
        ),
        None
    );
    for origin in [
        "https://a.news.test/",
        "https://news.test:8443/",
        "https://news.test.evil.test/",
    ] {
        assert_eq!(dispatch(&[A], Document { origin, ..LIVE }), None);
    }
}

#[test]
fn rollback_only_cleans_up_the_bound_document_and_retries_failure() {
    let enabled = Catalog::new(&[A]).unwrap();
    let mut binding = Binding::new(LIVE.token);
    let mut applied = Vec::new();
    binding.apply(&enabled, LIVE, |s| {
        applied.push(s);
        true
    });
    let disabled = Document {
        trackers: false,
        ..LIVE
    };
    binding.apply(
        &enabled,
        Document {
            token: NonZeroU128::new(2).unwrap(),
            ..disabled
        },
        |_| panic!("cleanup targeted a new document"),
    );
    binding.apply(&enabled, disabled, |s| {
        applied.push(s);
        false
    });
    binding.apply(&Catalog::default(), LIVE, |s| {
        applied.push(s);
        true
    });
    binding.apply(&enabled, disabled, |_| panic!("repeated cleanup"));
    assert_eq!(applied.len(), 3);
    assert!(applied[0].ends_with("(true, false)"));
    assert!(applied[1].ends_with(".stop()"));
    assert_eq!(applied[1], applied[2]);
}

#[test]
fn uncertain_install_still_requires_cleanup() {
    let mut binding = Binding::new(LIVE.token);
    binding.apply(&Catalog::new(&[A]).unwrap(), LIVE, |_| false);
    let mut cleanup = None;
    binding.apply(&Catalog::default(), LIVE, |code| {
        cleanup = Some(code);
        true
    });
    assert!(cleanup.unwrap().ends_with(".stop()"));
}

#[test]
fn reject_bad_catalogs_before_any_dispatch() {
    assert!(Catalog::new(&[A; 128]).is_some());
    assert!(Catalog::new(&[A; 129]).is_none());
    const BAD: Rule = Rule {
        origin: "https://news.test/');alert(1)//",
        ..A
    };
    assert!(Catalog::new(&[A, BAD]).is_none());
    const PORT: Rule = Rule {
        origin: "https://news.test:8443/",
        ..A
    };
    assert_eq!(
        dispatch(
            &[PORT],
            Document {
                origin: PORT.origin,
                ..LIVE
            }
        ),
        dispatch(&[A], LIVE)
    );
    const INVALID: &[Rule] = &[
        Rule {
            origin: "null",
            ..A
        },
        Rule {
            origin: "http://news.test/",
            ..A
        },
        Rule {
            origin: "https://user@news.test/",
            ..A
        },
        Rule {
            origin: "https://news.test./",
            ..A
        },
        Rule {
            origin: "https://news.test/path",
            ..A
        },
        Rule {
            origin: "https://news.test/?q",
            ..A
        },
        Rule {
            origin: "https://news.test/#",
            ..A
        },
        Rule {
            origin: "https://news.test/\0",
            ..A
        },
        Rule {
            origin: "https://*.news.test/",
            ..A
        },
        Rule {
            origin: "data:text/html,hello",
            ..A
        },
        Rule {
            origin: "about:blank",
            ..A
        },
        Rule {
            origin: "https://news.test:443/",
            ..A
        },
    ];
    for rule in INVALID {
        let origin = rule.origin;
        assert!(
            Catalog::new(std::slice::from_ref(rule)).is_none(),
            "{origin}"
        );
        assert_eq!(
            dispatch(&[A], Document { origin, ..LIVE }),
            None,
            "{origin}"
        );
    }
}

#[test]
fn reject_subframes_stale_documents_and_page_worlds() {
    for doc in [
        Document {
            token: NonZeroU128::new(2).unwrap(),
            ..LIVE
        },
        Document {
            isolated_world: false,
            ..LIVE
        },
        Document {
            active_top_level: false,
            ..LIVE
        },
    ] {
        assert!(dispatch(&[A], doc).is_none());
    }
}

#[test]
#[ignore = "needs node, playwright-core and Chromium Headless Shell"]
fn local_chromium() {
    use std::process::Command;
    let mut host = Binding::new(LIVE.token);
    let mut commands = Vec::new();
    for catalog in [
        Catalog::new(&[A]).unwrap(),
        Catalog::new(&[B]).unwrap(),
        Catalog::new(&[A, B]).unwrap(),
        Catalog::default(),
    ] {
        host.apply(&catalog, LIVE, |source| {
            commands.push(source);
            true
        });
    }
    assert_eq!(commands.len(), 4);
    let status = Command::new("node")
        .arg("tests/link_pings.cjs")
        .env("LORICA_FIXTURE", serde_json::to_string(&commands).unwrap())
        .status()
        .unwrap();
    assert!(status.success());
}
