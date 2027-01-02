use lorica_sdk::{
    Response,
    aliases::*,
    lorica::{Categories, Category, Snapshot, Source, packs::Selection},
};
use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    num::NonZeroU128,
    time::{Duration, Instant},
};

const ONE: NonZeroU128 = NonZeroU128::MIN;
const TWO: NonZeroU128 = NonZeroU128::new(2).unwrap();
const SCOPE: Scope = Scope {
    hop: ONE,
    profile: ONE,
    private: false,
    partition: ONE,
    route: ONE,
    resolver: ONE,
    policy: ONE,
};
const URL: &str = "https://media.shop.test/pixel.js";
const NAMES: &[&str] = &["media.shop.test", "events.vendor.test"];
const HIT: Categories = Categories {
    ads: false,
    trackers: true,
};
fn rules(text: &str) -> Snapshot {
    Snapshot::bundled([(
        Source {
            id: "privacy",
            category: Category::Trackers,
            minimum: 1,
        },
        text,
    )])
    .unwrap()
}
fn live(scope: Scope) -> Request<'static> {
    Request {
        scope,
        url: URL,
        top: "https://shop.test/",
        initiator: "https://shop.test/",
        kind: "script",
        method: "GET",
        enabled: Categories::ALL,
        facts: Response {
            current: true,
            page_alive: true,
            web: true,
            network: true,
            ..Default::default()
        },
    }
}
fn answer(scope: Scope) -> Resolution<'static> {
    Resolution {
        scope,
        url: URL,
        names: NAMES,
        valid_until: Instant::now() + Duration::from_secs(30),
    }
}

// The synthetic host contacts a literal loopback address only when allowed.
// Use a fresh listener for each measurement. No DNS or external requests.
fn measure(phase: Phase, check: impl FnOnce(Phase) -> Decision) -> (Decision, bool) {
    let target = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    target.set_nonblocking(true).unwrap();
    let send_and_receive = || {
        let mut client = TcpStream::connect(target.local_addr().unwrap()).unwrap();
        client.write_all(b"GET /pixel.js HTTP/1.0\r\n\r\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut stream = loop {
            match target.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1))
                }
                Err(e) => panic!("expected loopback receipt: {e}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut data = [0; 3];
        stream.read_exact(&mut data).unwrap();
        assert_eq!(&data, b"GET");
    };
    if matches!(phase, Phase::ResponseOnly) {
        send_and_receive();
        return (check(phase), true);
    }
    let decision = check(phase);
    if matches!(decision, Decision::CancelBeforeSend(_)) {
        assert_eq!(target.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        (decision, false)
    } else {
        send_and_receive();
        (decision, true)
    }
}
#[test]
fn early_and_late_contact_are_distinct() {
    let base = rules("||events.vendor.test^");
    for (label, scope) in [
        ("ordinary", SCOPE),
        (
            "private",
            Scope {
                private: true,
                ..SCOPE
            },
        ),
        ("redirect", Scope { hop: TWO, ..SCOPE }),
        (
            "proxy",
            Scope {
                route: TWO,
                ..SCOPE
            },
        ),
        (
            "space vpn",
            Scope {
                route: TWO,
                resolver: TWO,
                partition: TWO,
                ..SCOPE
            },
        ),
    ] {
        let r = live(scope);
        let evaluate = |phase| r.evaluate(phase, Some(answer(scope)), &base, Selection::default());
        assert_eq!(
            measure(Phase::BeforeSend, evaluate),
            (Decision::CancelBeforeSend(HIT), false),
            "{label}"
        );
        assert_eq!(
            measure(Phase::ResponseOnly, evaluate),
            (Decision::SuppressResponse(HIT), true),
            "{label}"
        );
    }
    let check = |answer, base: &Snapshot| {
        measure(Phase::BeforeSend, |phase| {
            live(SCOPE).evaluate(phase, answer, base, Selection::default())
        })
    };
    assert_eq!(check(None, &base), (Decision::Unavailable, true));
    let exempt = rules("||events.vendor.test^\n@@||media.shop.test^");
    assert_eq!(
        check(Some(answer(SCOPE)), &exempt),
        (Decision::NoBlock, true)
    );
}
#[test]
fn cached_dns_must_belong_to_the_live_hop_and_policy() {
    let base = rules("||events.vendor.test^");
    let check = |r: Request<'_>, a: Resolution<'_>| {
        r.evaluate(Phase::BeforeSend, Some(a), &base, Selection::default())
    };
    let cached = answer(SCOPE);
    assert_eq!(
        measure(Phase::BeforeSend, |_| check(live(SCOPE), cached)),
        (Decision::CancelBeforeSend(HIT), false)
    );
    for scope in [
        Scope { hop: TWO, ..SCOPE },
        Scope {
            profile: TWO,
            ..SCOPE
        },
        Scope {
            private: true,
            ..SCOPE
        },
        Scope {
            partition: TWO,
            ..SCOPE
        },
        Scope {
            route: TWO,
            ..SCOPE
        },
        Scope {
            resolver: TWO,
            ..SCOPE
        },
        Scope {
            policy: TWO,
            ..SCOPE
        },
    ] {
        assert_eq!(check(live(scope), answer(SCOPE)), Decision::Unavailable);
    }
    for a in [
        Resolution {
            valid_until: Instant::now(),
            ..answer(SCOPE)
        },
        Resolution {
            url: "https://media.shop.test/other",
            ..answer(SCOPE)
        },
        Resolution {
            names: &[],
            ..answer(SCOPE)
        },
        Resolution {
            names: &["media.shop.test"; 9],
            ..answer(SCOPE)
        },
    ] {
        assert_eq!(check(live(SCOPE), a), Decision::Unavailable);
    }
    let mut r = live(SCOPE);
    r.facts.cached = true;
    assert_eq!(check(r, answer(SCOPE)), Decision::Unavailable);
    let mut r = live(SCOPE);
    r.enabled = Categories::default();
    assert_eq!(check(r, answer(SCOPE)), Decision::NoBlock);
}
