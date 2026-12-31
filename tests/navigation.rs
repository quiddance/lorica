#![cfg(feature = "navigation")]

use lorica::navigation::{Navigation, protect, protected};

fn link(target: &str) -> Navigation<'_> {
    Navigation {
        source: "https://news.example.com/",
        target,
        method: "GET",
        top_level: true,
        user_link: true,
        trackers: true,
    }
}

#[test]
fn crosses_sites_without_reserializing_the_query() {
    let url = "https://shop.example.net/books?id=%2f%26&FBCLID=a&flag&gclid=b&id=a+b&empty=&gclid=d&utm_source=manual#part";
    assert_eq!(
        protect(link(url)).as_deref(),
        Some("https://shop.example.net/books?id=%2f%26&flag&id=a+b&empty=&utm_source=manual#part")
    );
    for key in ["gclid", "fbclid", "msclkid", "dclid", "ttclid", "twclid"] {
        assert_eq!(
            protect(link(&format!("https://example.net/?{key}=123#"))).as_deref(),
            Some("https://example.net/#")
        );
    }
    assert!(protect(link("http://sub.example.com:3000/a?gclid=1")).is_none());
    assert!(protect(link("https://other.example.co.uk/?gclid=x")).is_some());
    assert!(
        protect(Navigation {
            source: "https://shop.example.co.uk/",
            ..link("https://other.example.co.uk/?gclid=x")
        })
        .is_none()
    );
    assert!(protect(link("https://example.net/?utm_medium=m&ref=123")).is_none());
}

#[test]
fn requires_an_eligible_link() {
    let url = "https://shop.example.net/?gclid=x";
    for attempt in [
        Navigation {
            top_level: false,
            ..link(url)
        },
        Navigation {
            trackers: false,
            ..link(url)
        },
        Navigation {
            user_link: false,
            ..link(url)
        },
        Navigation {
            method: "POST",
            ..link(url)
        },
        Navigation {
            source: "data:,x",
            ..link(url)
        },
        Navigation {
            source: "https://login.example.com/",
            ..link(url)
        },
    ] {
        assert!(protect(attempt).is_none());
    }
}

#[test]
fn refuses_ambiguous_and_sensitive_links() {
    for field in [
        "sig",
        "TOKEN",
        "OAuth_Signature",
        "X-amz-Credential",
        "X-Goog-Signature",
        "SAMLRequest",
        "RelayState",
        "state",
        "code",
        "client_id",
        "id_token",
        "payment",
        "unsubscribe",
        "download",
        "file_sig",
        "foo-signature",
    ] {
        assert!(protected(field));
        assert!(protect(link(&format!("https://example.net/?fbclid=1&{field}=2"))).is_none());
    }
    for path in [
        "login",
        "checkout",
        "download/file",
        "unsubscribe",
        "saml",
        "oauth",
        "pay",
        "callback",
        "authorize",
        "%61uth",
    ] {
        assert!(protect(link(&format!("https://example.net/{path}?gclid=x"))).is_none());
    }
    for rest in [
        "?gclid=1;&a=b",
        "?gclid=1&&a=b",
        "?gclid=1&=b",
        "?gclid=1&%73ig=2",
        "?gclid=1?x",
        "?gclid=1#access_token=x",
        "?gclid=1&sig+=x",
        "?gclid=1&foo=%ZZ",
        "?gclid=1&",
    ] {
        assert!(
            protect(link(&format!("https://example.net/{rest}"))).is_none(),
            "{rest}"
        );
    }
    for bad in [
        "https://user@example.net/?gclid=x",
        "http://127.0.0.1/?gclid=x",
        "data:,?gclid=x",
        "https://example.net./?gclid=x",
    ] {
        assert!(protect(link(bad)).is_none());
    }
    assert!(
        protect(link(&format!(
            "https://example.net/?gclid={}",
            "x".repeat(8300)
        )))
        .is_none()
    );
}

#[test]
fn one_known_hop_decoded_exactly_once() {
    for prefix in [
        "https://out.reddit.com/?url=",
        "https://t.umblr.com/redirect?z=",
    ] {
        let url =
            format!("{prefix}https%3A%2F%2Fexample.org%2Fa%3Fkeep%3D%252F%26fbclid%3Dx%23here");
        assert_eq!(
            protect(link(&url)).as_deref(),
            Some("https://example.org/a?keep=%2F#here")
        );
        for dest in [
            "javascript%3Aalert(1)",
            "http%3A%2F%2Fexample.org%2F",
            "https%3A%2F%2F127.0.0.1%2F",
            "https%3A%2F%2Fexample.com%2F",
            "https%3A%2F%2Fuser%40example.org%2F",
            "https%3A%2F%2Fexample.org%2Fcheckout",
            "https%3A%2F%2Fexample.org%2F%3Fsig%3Dx",
            "https%3A%2F%2Fexample.org%2F&url=x",
            "https%3A%2F%2Fexample.org%2F#x",
            "https%3A%2F%2Fout.reddit.com%2F%3Furl%3Dx",
            "https%3A%2F%2Ft.umblr.com%2Fredirect%3Fz%3Dx",
            "https%3A%2F%2Fexample.org%2F&token=x",
            "https%3A%2F%2Fexample.org%2F%0A",
        ] {
            assert!(
                protect(link(&format!("{prefix}{dest}"))).is_none(),
                "{dest}"
            );
        }
    }
    for host in [
        "out.reddit.com.example.net",
        "other.reddit.com",
        "out.reddit.com:8443",
    ] {
        assert!(
            protect(link(&format!(
                "https://{host}/?url=https%3A%2F%2Fexample.org%2F"
            )))
            .is_none()
        );
    }
}

#[test]
fn protects_fragment_flows_and_sensitive_sources() {
    let target = "https://shop.example.net/?gclid=x";
    for suffix in ["#/checkout", "#!/payment", "#/login", "#saml"] {
        assert!(protect(link(&format!("{target}{suffix}"))).is_none());
    }
    assert!(
        protect(link(
            "https://out.reddit.com/?url=https%3A%2F%2Fexample.net%2F%23%2Fcheckout"
        ))
        .is_none()
    );
    for source in ["https://example.com/?code=x", "https://example.com/?x&&y=1"] {
        assert!(
            protect(Navigation {
                source,
                ..link(target)
            })
            .is_none()
        );
    }
}

#[test]
fn upgrades_only_canonical_http_documents_without_uploads() {
    use lorica::navigation::should_upgrade;
    let url = "http://shop.example.com:8443/a?x=%23#id";
    assert!(should_upgrade(url, "GET", true, false));
    assert!(!should_upgrade(url, "POST", true, false));
    assert!(!should_upgrade(url, "GET", true, true));
    assert!(!should_upgrade(url, "GET", false, false));
    for excluded in [
        "http://localhost/",
        "http://a.localhost/",
        "http://camera.local/",
        "http://127.0.0.1/",
        "http://[::1]/",
        "http://login@shop.example.com/",
        "http://shop.example.com/%xx",
        "file:///example",
        "https://example.com/",
    ] {
        assert!(!should_upgrade(excluded, "GET", true, false));
    }
}
