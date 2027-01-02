use lorica_sdk::hops::*;
use std::{num::NonZeroU128, rc::Rc};
const SOURCE: &str = "https://shop.test/";
const HOP: Hop = Hop {
    navigation: NonZeroU128::MIN,
    index: 1,
    target: "https://track.test/go",
    method: "GET",
    automatic_tracker: true,
};

#[test]
fn each_hop_is_fresh_and_old_callbacks_cannot_replay() {
    let mut chain = Chain::new(HOP.navigation, SOURCE).unwrap();
    let first = Rc::new(());
    assert!(matches!(
        chain.advance(HOP, || Some(first.clone())),
        Route::Temporary(_)
    ));
    for stale in [
        HOP,
        Hop { index: 3, ..HOP },
        Hop {
            index: 2,
            navigation: NonZeroU128::new(2).unwrap(),
            ..HOP
        },
    ] {
        assert!(matches!(chain.advance(stale, || panic!()), Route::Ignore));
        assert_eq!(Rc::strong_count(&first), 2);
    }
    let second = Rc::new(());
    assert!(matches!(
        chain.advance(
            Hop {
                index: 2,
                target: "https://hop.test/",
                ..HOP
            },
            || Some(second.clone())
        ),
        Route::Temporary(_)
    ));
    assert_eq!(Rc::strong_count(&first), 1);
    assert!(chain.retain(HOP.navigation, 1).is_none());
    let destination = Hop {
        index: 3,
        target: "https://destination.test/",
        automatic_tracker: false,
        ..HOP
    };
    assert!(matches!(
        chain.advance(destination, || panic!()),
        Route::Native
    ));
    assert_eq!(Rc::strong_count(&second), 1);
    assert!(matches!(
        chain.advance(Hop { index: 4, ..HOP }, || panic!()),
        Route::Ignore
    ));
}

#[test]
fn interaction_transfers_only_the_live_store_to_its_document() {
    let mut chain = Chain::new(HOP.navigation, SOURCE).unwrap();
    let Route::Temporary(data) = chain.advance(HOP, || Some(Vec::new())) else {
        panic!()
    };
    data.push("checkout");
    let other = NonZeroU128::new(2).unwrap();
    assert!(chain.retain(other, 1).is_none());
    let kept = chain.retain(HOP.navigation, 1).unwrap();
    assert!(chain.retain(HOP.navigation, 1).is_none());
    assert!(matches!(
        chain.advance(Hop { index: 2, ..HOP }, || panic!()),
        Route::Ignore
    ));
    drop(chain);
    let mut tab = Chain::new(other, SOURCE).unwrap();
    let Route::Temporary(fresh) = tab.advance(
        Hop {
            navigation: other,
            ..HOP
        },
        || Some(Vec::<&str>::new()),
    ) else {
        panic!()
    };
    assert!(fresh.is_empty());
    drop(tab);
    assert_eq!(kept, ["checkout"]);
}

#[test]
fn deliberate_sensitive_and_unsupported_flows_stay_native() {
    for hop in [
        Hop {
            method: "POST",
            ..HOP
        },
        Hop {
            automatic_tracker: false,
            ..HOP
        },
        Hop {
            target: "https://shop.test/path",
            ..HOP
        },
        Hop {
            target: "https://id.test/oauth",
            ..HOP
        },
        Hop {
            target: "https://id.test/?state=abc",
            ..HOP
        },
        Hop {
            target: "https://bank.test/checkout",
            ..HOP
        },
        Hop {
            target: "https://cdn.test/download",
            ..HOP
        },
        Hop {
            target: "custom:app",
            ..HOP
        },
    ] {
        let mut chain = Chain::<()>::new(HOP.navigation, SOURCE).unwrap();
        assert!(matches!(chain.advance(hop, || panic!()), Route::Native));
    }
    assert!(Chain::<()>::new(HOP.navigation, "https://shop.test/login").is_none());
    let mut unavailable = Chain::<()>::new(HOP.navigation, SOURCE).unwrap();
    assert!(matches!(unavailable.advance(HOP, || None), Route::Native));
}

#[test]
fn bounded_cleanup_on_exit_and_cancellation() {
    let handle = Rc::new(());
    for end in [1, MAX_HOPS + 1] {
        let mut chain = Chain::new(HOP.navigation, SOURCE).unwrap();
        for index in 1..=end {
            let route = chain.advance(Hop { index, ..HOP }, || Some(handle.clone()));
            assert_eq!(matches!(route, Route::Temporary(_)), index <= MAX_HOPS);
            assert_eq!(
                Rc::strong_count(&handle),
                if index <= MAX_HOPS { 2 } else { 1 }
            );
        }
        drop(chain);
        assert_eq!(Rc::strong_count(&handle), 1);
    }
}
