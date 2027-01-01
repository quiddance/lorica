//! Standalone embedder. No renderer, production lists, browser UI or network.
use lorica_sdk::{
    Config,
    fingerprint::{Context, Policy, Session, Surface, lorica_webgl_startup},
    install,
    lorica::{Category, Snapshot, Source},
    lorica_check_now, lorica_matches, lorica_packs_supported, lorica_site_policy,
};

const ON: Policy = Policy {
    requested: true,
    site_exception: false,
    documents_and_frames: true,
    workers: true,
};
const OWNER: Context<'static> = Context {
    partition: b"default",
    top_origin: "https://news.example.org/",
    private: false,
};

#[test]
fn scoped_to_the_top_level_owner_not_the_calling_frame() {
    let session = Session::new(false).unwrap();
    let scoped = |context| session.scope(ON, context, Surface::Canvas).unwrap();
    let a = scoped(OWNER);
    let worker = scoped(OWNER);
    assert!(a.same_scope(&worker));
    let reload = scoped(Context {
        top_origin: "https://other.example.org:8080/",
        ..OWNER
    });
    assert!(a.same_scope(&reload));
    for origin in ["https://example.net/", "http://news.example.org/"] {
        assert!(!a.same_scope(&scoped(Context {
            top_origin: origin,
            ..OWNER
        })));
    }
    let tenant = |top_origin| {
        scoped(Context {
            top_origin,
            ..OWNER
        })
    };
    assert!(!tenant("https://a.github.io/").same_scope(&tenant("https://b.github.io/")));
    assert!(!a.same_scope(&scoped(Context {
        partition: b"other",
        ..OWNER
    })));
    assert!(!a.same_scope(&session.scope(ON, OWNER, Surface::Audio).unwrap()));
    let second = Session::new(false).unwrap();
    assert!(!a.same_scope(&second.scope(ON, OWNER, Surface::Canvas).unwrap()));
    let private = Session::new(true).unwrap();
    let incognito = Context {
        private: true,
        ..OWNER
    };
    assert!(private.scope(ON, OWNER, Surface::Canvas).is_none());
    assert!(session.scope(ON, incognito, Surface::Canvas).is_none());
    assert!(!a.same_scope(&private.scope(ON, incognito, Surface::Canvas).unwrap()));
}

#[test]
fn incomplete_coverage_and_ambiguous_owners_are_unavailable() {
    let session = Session::new(false).unwrap();
    for policy in [
        Policy {
            requested: false,
            ..ON
        },
        Policy {
            site_exception: true,
            ..ON
        },
        Policy {
            documents_and_frames: false,
            ..ON
        },
        Policy {
            workers: false,
            ..ON
        },
    ] {
        assert!(session.scope(policy, OWNER, Surface::Canvas).is_none());
    }
    for top_origin in [
        "",
        "null",
        "about:blank",
        "file:///",
        "https://example.org/private",
        "https://u:p@example.org/",
        "https://com/",
        "https://bad.localhost/",
    ] {
        assert!(
            session
                .scope(
                    ON,
                    Context {
                        top_origin,
                        ..OWNER
                    },
                    Surface::Canvas
                )
                .is_none()
        );
    }
    assert!(
        session
            .scope(
                ON,
                Context {
                    partition: b"",
                    ..OWNER
                },
                Surface::Canvas
            )
            .is_none()
    );
    assert!(lorica_webgl_startup(true, true, true));
    assert!(lorica_webgl_startup(false, true, true));
}

#[test]
fn offline_embedder_requires_no_ui_or_update_infrastructure() {
    let request = |allowed| {
        let p = lorica_site_policy(true, true, false, allowed, false);
        unsafe {
            lorica_matches(
                c"https://ads.example.org/a.js".as_ptr(),
                c"https://news.example.org/".as_ptr(),
                c"script".as_ptr(),
                c"GET".as_ptr(),
                p.ads,
                p.trackers,
            )
        }
    };
    assert_eq!(request(0), 0);
    install(
        || {
            Snapshot::bundled([(
                Source {
                    id: "fixture",
                    category: Category::Ads,
                    minimum: 1,
                },
                "||ads.example.org^$script",
            )])
            .unwrap()
        },
        Config::default(),
    );
    assert_eq!(request(0), 1);
    assert_eq!(request(1), 0);
    assert!(!lorica_packs_supported());
    assert!(!lorica_check_now());
}
