use ed25519_dalek::{Signer, SigningKey};
use lorica_sdk::{
    link_rules::*,
    lorica::{
        Error,
        navigation::{Navigation, protect},
    },
};
use std::num::NonZeroU128;
const ID: NonZeroU128 = NonZeroU128::MIN;
const URL: &str = "https://shop.example.org/items?id=a+b&wbraid=1&id=%2f&Wbraid=2#part";
const RESULT: &str = "https://shop.example.org/items?id=a+b&id=%2f#part";
fn request(target: &str) -> Navigation<'_> {
    Navigation {
        source: "https://news.example.com/",
        target,
        method: "GET",
        user_link: true,
        top_level: true,
        trackers: true,
    }
}
fn key() -> SigningKey {
    SigningKey::from_bytes(&[47; 32])
}
fn catalog() -> Catalog {
    Catalog::new(key().verifying_key().to_bytes(), 0).unwrap()
}
fn signed(revision: u64, clicks: &[&str], depth: u8) -> Vec<u8> {
    let bytes=serde_json::to_vec(&serde_json::json!({"schema":"lorica-links-v1","revision":revision,"issued_at":500,"clicks":clicks,"depth":depth})).unwrap();
    let mut wire = key().sign(&bytes).to_bytes().to_vec();
    wire.extend(bytes);
    wire
}
#[test]
fn rollback_and_failed_updates_preserve_the_last_trusted_decision() {
    let mut c = catalog();
    let first = signed(1, &["wbraid"], 1);
    assert!(c.plan(ID, request(URL), |_| true).is_none());
    c.install(&first, 500).unwrap();
    assert_eq!(c.plan(ID, request(URL), |_| true).unwrap().target(), RESULT);
    let second = signed(2, &["yclid"], 2);
    let mut altered = second.clone();
    altered[64] ^= 1;
    assert!(matches!(c.install(&altered, 500), Err(Error::Signature)));
    for invalid in [
        signed(2, &["sig"], 1),
        signed(2, &["wbraid", "wbraid"], 1),
        signed(2, &[], 3),
        vec![0; MAX_BYTES + 1],
    ] {
        assert!(c.install(&invalid, 500).is_err());
    }
    assert!(c.install(&second, 2_000_000).is_err());
    assert!(c.install(&second, 1).is_err());
    assert_eq!(c.revision(), 1);
    c.install(&second, 500).unwrap();
    assert!(c.plan(ID, request(URL), |_| true).is_none());
    assert!(c.rollback());
    assert!(!c.rollback());
    assert_eq!(c.revision(), 1);
    assert_eq!(c.highest(), 2);
    assert!(matches!(c.install(&second, 500), Err(Error::Stale)));
    assert_eq!(c.plan(ID, request(URL), |_| true).unwrap().target(), RESULT);
    let mut restart = Catalog::new(key().verifying_key().to_bytes(), c.highest()).unwrap();
    assert!(matches!(restart.install(&first, 500), Err(Error::Stale)));
}
fn wrap(prefix: &str, inner: &str) -> String {
    let mut out = String::from(prefix);
    for b in inner.bytes() {
        if b.is_ascii_alphanumeric() || b == b'.' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
const REDDIT: &str = "https://out.reddit.com/?url=";
const TUMBLR: &str = "https://t.umblr.com/redirect?z=";
#[test]
fn nested_links_require_every_exception_check_and_retry_only_once() {
    let mut c = catalog();
    let inner = wrap(TUMBLR, URL);
    let outer = wrap(REDDIT, &inner);
    assert!(protect(request(&outer)).is_none());
    c.install(&signed(1, &["wbraid"], 2), 500).unwrap();
    for excluded in [request(URL).source, &outer, &inner, URL, RESULT] {
        assert!(c.plan(ID, request(&outer), |u| u != excluded).is_none());
    }
    assert!(
        c.plan(ID, request(&wrap(TUMBLR, &outer)), |_| true)
            .is_none()
    );
    let mut plan = c.plan(ID, request(&outer), |_| true).unwrap();
    assert_eq!(plan.target(), RESULT);
    for landing in [Landing::Redirected, Landing::Failed] {
        let mut failed = c.plan(ID, request(&outer), |_| true).unwrap();
        assert_eq!(failed.retry(ID, RESULT, landing, true), None);
        assert_eq!(failed.retry(ID, RESULT, Landing::DirectSettled, true), None);
    }
    assert_eq!(plan.retry(ID, RESULT, Landing::Pending, true), None);
    assert_eq!(plan.retry(ID, RESULT, Landing::DirectSettled, false), None);
    assert_eq!(plan.retry(ID, URL, Landing::DirectSettled, true), None);
    assert_eq!(
        plan.retry(
            NonZeroU128::new(2).unwrap(),
            RESULT,
            Landing::DirectSettled,
            true
        ),
        None
    );
    assert_eq!(
        plan.retry(ID, RESULT, Landing::DirectSettled, true),
        Some(outer)
    );
    assert_eq!(plan.retry(ID, RESULT, Landing::DirectSettled, true), None);
}
#[test]
fn exempt_targets_remain_exact() {
    let mut c = catalog();
    c.install(&signed(1, &["wbraid"], 2), 500).unwrap();
    for target in [
        "app:open?wbraid=2",
        "https://shop.example.org/?wbraid=2&signature=%2f",
        "https://shop.example.org/?wbraid=1&%73ig=2",
        "https://shop.example.org/?wbraid=1#access_token=abc",
        "https://shop.example.org/checkout?wbraid=1",
        "https://shop.example.org/?wbraid=1&X-Amz-Signature=123",
    ] {
        for raw in [target.to_owned(), wrap(REDDIT, &wrap(TUMBLR, target))] {
            assert!(c.plan(ID, request(&raw), |_| true).is_none(), "{raw}");
        }
    }
    assert!(
        c.plan(
            ID,
            Navigation {
                method: "POST",
                ..request(URL)
            },
            |_| true
        )
        .is_none()
    );
    assert!(
        c.plan(
            ID,
            Navigation {
                user_link: false,
                ..request(URL)
            },
            |_| true
        )
        .is_none()
    );
}

#[test]
fn packaged_hook_requires_each_site_and_can_be_withdrawn() {
    use lorica_sdk::{lorica_navigation, lorica_navigation_extended};
    use std::ffi::{CString, c_void};
    unsafe extern "C" fn allow(p: *const c_void, data: *const u8, n: usize) -> bool {
        let excluded = unsafe { &*p.cast::<String>() };
        unsafe { std::slice::from_raw_parts(data, n) != excluded.as_bytes() }
    }
    let inner = wrap(TUMBLR, URL);
    let outer = wrap(REDDIT, &inner);
    let original = CString::new(outer.as_str()).unwrap();
    let source = c"https://news.example.com/";
    let mut out = [0; 8192];
    for extended in [false, true, false] {
        let len = if extended {
            for exempt in [request(URL).source, &outer, &inner, URL, RESULT] {
                let exempt = exempt.to_string();
                let n = unsafe {
                    lorica_navigation_extended(
                        source.as_ptr(),
                        original.as_ptr(),
                        c"GET".as_ptr(),
                        std::ptr::from_ref(&exempt).cast(),
                        Some(allow),
                        out.as_mut_ptr(),
                        out.len(),
                    )
                };
                assert_eq!(n, 0);
            }
            let none = String::new();
            unsafe {
                lorica_navigation_extended(
                    source.as_ptr(),
                    original.as_ptr(),
                    c"GET".as_ptr(),
                    std::ptr::from_ref(&none).cast(),
                    Some(allow),
                    out.as_mut_ptr(),
                    out.len(),
                )
            }
        } else {
            unsafe {
                lorica_navigation(
                    source.as_ptr(),
                    original.as_ptr(),
                    c"GET".as_ptr(),
                    true,
                    true,
                    true,
                    out.as_mut_ptr(),
                    out.len(),
                )
            }
        };
        assert_eq!(&out[..len], if extended { RESULT.as_bytes() } else { &[] });
    }
    let n = unsafe {
        lorica_navigation_extended(
            source.as_ptr(),
            original.as_ptr(),
            c"GET".as_ptr(),
            std::ptr::null(),
            None,
            out.as_mut_ptr(),
            out.len(),
        )
    };
    assert_eq!(n, 0);
}
