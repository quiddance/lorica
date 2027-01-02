//! Standalone embedder. No renderer, production lists, browser UI or network.
use lorica_sdk::{
    Config,
    fingerprint::{Context, Policy, Session, Surface, lorica_webgl_startup},
    install,
    lorica::{Category, Snapshot, Source},
    lorica_check_now, lorica_list_status, lorica_packs_supported, lorica_select_packs,
    lorica_site_policy,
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
    let request = |ads, allowed| {
        let p = lorica_site_policy(ads, true, allowed, false);
        lorica_sdk::check(
            "https://ads.example.org/a.js",
            "https://news.example.org/",
            "script",
            "GET",
            lorica_sdk::lorica::Categories {
                ads: p.ads,
                trackers: p.trackers,
            },
        )
    };
    assert_eq!(request(true, 0), 0);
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
    assert_eq!(request(true, 0), 1);
    assert_eq!(request(true, 1), 0);
    assert!(!lorica_packs_supported());
    assert!(!lorica_check_now());
    let state = lorica_list_status();
    assert_eq!(
        (state.ready, state.automatic, state.checking, state.failed),
        (0, 0, 0, 0)
    );
    assert_eq!(
        (state.last_success, state.next_attempt, state.extra_lists),
        (0, 0, 0)
    );
    lorica_select_packs(2, false, None);
    assert!(!lorica_site_policy(false, false, 0, false).ads);
    assert_eq!(request(false, 0), 0);
    lorica_select_packs(0, true, None);
    assert_eq!(request(true, 0), 1);
}

#[test]
fn document_lifetime_spaces_private_close_and_restart() {
    use lorica_sdk::fingerprint::BrowserSession;
    let mut regular = BrowserSession::new(false).unwrap();
    let mut private = BrowserSession::new(true).unwrap();
    let mut bind = |ctx| regular.bind(ON, ctx, Surface::Graphics).unwrap();
    let page = bind(OWNER);
    let reload = bind(OWNER);
    let different = bind(Context {
        top_origin: "https://example.net/",
        ..OWNER
    });
    let space = bind(Context {
        partition: b"second",
        ..OWNER
    });
    let incognito = Context {
        private: true,
        ..OWNER
    };
    let other = private.bind(ON, incognito, Surface::Graphics).unwrap();
    assert!(regular.same_scope(page, reload));
    for unavailable in [0, different, space, other] {
        assert!(!regular.same_scope(page, unavailable));
    }
    assert!(private.same_scope(other, other));
    drop(private);
    let mut reopened = BrowserSession::new(true).unwrap();
    let fresh = reopened.bind(ON, incognito, Surface::Graphics).unwrap();
    assert!(!reopened.same_scope(other, fresh));
    regular.retire(page);
    assert!(!regular.same_scope(page, reload));
    let restored = regular.bind(ON, OWNER, Surface::Graphics).unwrap();
    assert!(regular.same_scope(reload, restored));
    drop(regular);
    let mut restarted = BrowserSession::new(false).unwrap();
    let first = restarted.bind(ON, OWNER, Surface::Graphics).unwrap();
    assert!(!restarted.same_scope(restored, first));
}

#[test]
fn canvas_uses_only_live_top_level_scopes() {
    use lorica_sdk::fingerprint::BrowserSession;
    let mut regular = BrowserSession::new(false).unwrap();
    let page = regular.bind(ON, OWNER, Surface::Graphics).unwrap();
    let read = |host: &BrowserSession, id| host.canvas_pattern(id).map(|p| p.choices());
    let pattern = read(&regular, page);
    assert!(pattern.is_some());
    let audio = regular.bind(ON, OWNER, Surface::Audio).unwrap();
    assert!(regular.canvas_pattern(audio).is_none());
    let sibling = regular
        .bind(
            ON,
            Context {
                top_origin: "https://docs.example.org/",
                ..OWNER
            },
            Surface::Graphics,
        )
        .unwrap();
    assert!(pattern == read(&regular, sibling));
    for other in [
        Context {
            partition: b"other",
            ..OWNER
        },
        Context {
            top_origin: "https://example.net/",
            ..OWNER
        },
    ] {
        let id = regular.bind(ON, other, Surface::Graphics).unwrap();
        assert!(pattern != read(&regular, id));
    }
    for private in [false, true] {
        let mut new = BrowserSession::new(private).unwrap();
        let id = new
            .bind(ON, Context { private, ..OWNER }, Surface::Graphics)
            .unwrap();
        assert!(pattern != read(&new, id));
        assert!(read(&new, page).is_none());
    }
    regular.retire(page);
    assert!(read(&regular, page).is_none());
    assert!(pattern == read(&regular, sibling));
}
