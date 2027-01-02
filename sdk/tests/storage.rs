use lorica_sdk::storage::*;
use std::{cell::Cell, rc::Rc};
const LOGIN: Context = Context {
    document: Document::MIN,
    top: "https://shop.test/",
    embedded: "https://id.test/",
    private: false,
};
#[derive(Default)]
struct Store {
    cookie: bool,
    dom: bool,
    worker: bool,
    cache: bool,
}
fn store<'a>(s: &'a mut Session<Store>, c: Context<'_>) -> &'a mut Store {
    let Action::Temporary(handle) = s.access(c, Permission::Partition, || Some(Store::default()))
    else {
        panic!()
    };
    handle
}
#[test]
fn sign_in_payment_logout_and_recovery() {
    let mut s = Session::new(false);
    let mut first_party = Store::default();
    *store(&mut s, LOGIN) = Store {
        cookie: true,
        dom: true,
        worker: true,
        cache: true,
    };
    let other = Context {
        top: "https://other.test/",
        ..LOGIN
    };
    let payment = Context {
        embedded: "https://pay.test/",
        ..LOGIN
    };
    for c in [
        other,
        payment,
        Context {
            top: "http://shop.test/",
            ..LOGIN
        },
        Context {
            embedded: "https://id.test:8443/",
            ..LOGIN
        },
    ] {
        let v = store(&mut s, c);
        assert!(!v.cookie && !v.dom && !v.worker && !v.cache);
    }
    store(&mut s, payment).cookie = true;
    let sibling = Context {
        document: Document::new(2).unwrap(),
        top: "https://cart.shop.test/",
        ..LOGIN
    };
    assert!(store(&mut s, sibling).cookie);
    let granted = match s.access(LOGIN, Permission::Granted, || panic!()) {
        Action::Native => &mut first_party,
        _ => panic!("missing explicit sign-in grant"),
    };
    granted.cookie = true;
    assert!(matches!(
        s.access(LOGIN, Permission::Blocked, || panic!()),
        Action::Deny
    ));
    assert!(s.forget(LOGIN));
    assert!(!store(&mut s, sibling).cookie);
    assert!(store(&mut s, payment).cookie);
    assert!(!store(&mut Session::new(false), payment).cookie);
    let private = Context {
        private: true,
        ..payment
    };
    assert!(matches!(
        s.access(private, Permission::Granted, || panic!()),
        Action::Deny
    ));
    assert!(!store(&mut Session::new(true), private).cookie);
    drop(s);
    assert!(!store(&mut Session::new(false), payment).cookie);
    assert!(first_party.cookie);
}
#[test]
fn close_retires_last_reference_only() {
    struct Handle(Rc<Cell<u32>>);
    impl Drop for Handle {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let count = Rc::new(Cell::new(0));
    let mut s = Session::new(false);
    for id in [1, 2] {
        assert!(matches!(
            s.access(
                Context {
                    document: Document::new(id).unwrap(),
                    ..LOGIN
                },
                Permission::Partition,
                || Some(Handle(count.clone()))
            ),
            Action::Temporary(_)
        ));
    }
    for id in [1, 1, 2] {
        s.close(Document::new(id).unwrap());
        assert_eq!(count.get(), if id == 2 { 1 } else { 0 });
    }
    assert!(matches!(
        s.access(LOGIN, Permission::Partition, || None),
        Action::Deny
    ));
    for embedded in ["null", "https://shop.test/", "https://id.test/path"] {
        assert!(matches!(
            s.access(
                Context { embedded, ..LOGIN },
                Permission::Granted,
                || panic!()
            ),
            Action::Deny
        ));
    }
}

#[test]
fn bounded_without_evicting_active_stores() {
    let mut s = Session::new(false);
    for id in 1..=257 {
        let c = Context {
            document: Document::new(id).unwrap(),
            ..LOGIN
        };
        assert_eq!(
            matches!(
                s.access(c, Permission::Partition, || Some(())),
                Action::Temporary(_)
            ),
            id <= 256
        );
    }
    for i in 1..=256 {
        let c = Context {
            embedded: &format!("https://id{i}.test/"),
            ..LOGIN
        };
        assert_eq!(
            matches!(
                s.access(c, Permission::Partition, || Some(())),
                Action::Temporary(_)
            ),
            i < 256
        );
    }
    assert!(matches!(
        s.access(LOGIN, Permission::Partition, || panic!()),
        Action::Temporary(_)
    ));
}

#[test]
fn delayed_logout_cannot_erase_a_reopened_store() {
    let mut s = Session::new(false);
    let b = Context {
        document: Document::new(2).unwrap(),
        ..LOGIN
    };
    store(&mut s, LOGIN).cookie = true;
    s.close(LOGIN.document);
    assert!(!store(&mut s, b).cookie);
    store(&mut s, b).cookie = true;
    assert!(!s.forget(LOGIN));
    assert!(store(&mut s, b).cookie);
    assert!(s.revoke(b.top, b.embedded));
    assert!(!store(&mut s, b).cookie);
}
