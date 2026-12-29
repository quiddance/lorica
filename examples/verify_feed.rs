//! Verify the complete production pair using the same updater as clients.
use lorica::{
    Categories, Category, EASYLIST, EASYPRIVACY, Filter, Snapshot, Source, update::Updater,
};
use std::{
    env, fs,
    time::{SystemTime, UNIX_EPOCH},
};

fn main() {
    let key: [u8; 32] = fs::read(env::args().nth(1).expect("raw verification key"))
        .unwrap()
        .try_into()
        .unwrap();
    let base = Source {
        id: "fixture",
        category: Category::Ads,
        minimum: 1,
    };
    let instance = Filter::new(Snapshot::bundled([(base, "||example.test^")]).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let channel = env::var("LORICA_CHANNEL").unwrap_or_else(|_| "base".to_string());
    let pack = lorica::packs::Pack::ALL
        .into_iter()
        .find(|p| p.source().id == channel);
    let sources = match pack {
        Some(p) => vec![p.source()],
        None if channel == "base" => vec![EASYLIST, EASYPRIVACY],
        None => panic!("unknown channel"),
    };
    let mut worker = Updater::open(&instance, &sources, key, dir.path()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let index = fs::read("v1.bin").unwrap();
    assert!(
        worker
            .refresh(&index, now, |_| fs::read("lorica.bin"))
            .unwrap()
    );
    let current = instance.current();
    let check = |url: &str, source: &str, kind: &str| {
        current.check(url, source, kind, "GET", Categories::ALL)
    };
    if let Some(pack) = pack {
        use lorica::packs::Pack;
        let (host, selector) = match pack {
            Pack::Germany => ("adnx.de", "#WerbungOben"),
            Pack::Italy => ("ad-hub.it", ".ad-fisso"),
            Pack::China => ("l83ag8vxw.com", "#ADtip"),
            Pack::Dutch => ("crnsgngrpj.nl", "#adBoven"),
            Pack::Portuguese => ("adsmaster.dev", "#ads-recentes-home"),
            Pack::Spanish => ("adzonestatic.com", "#PublicidadSuperior"),
            Pack::Cookie => ("acconsento.click", "#onetrust-banner-sdk"),
        };
        assert!(
            check(
                &format!("https://{host}/fixture.js"),
                "https://news.example/",
                "script"
            )
            .ads
        );
        assert!(
            !check(
                "https://shop.example/checkout.js",
                "https://shop.example/",
                "script"
            )
            .blocked()
        );
        #[cfg(feature = "cosmetic")]
        assert!(
            current
                .stylesheet(lorica::cosmetic::Document {
                    url: "https://news.example/",
                    frame: lorica::cosmetic::Frame::TopLevel,
                    enabled: Categories::ALL,
                    auto_hide: true
                })
                .contains(selector)
        );
        #[cfg(not(feature = "cosmetic"))]
        let _ = selector;
        println!("Verified {channel} revision {}", current.revision());
        return;
    }
    assert!(
        check(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://example.org/",
            "script"
        )
        .ads
    );
    assert!(
        check(
            "https://www.google-analytics.com/analytics.js",
            "https://example.org/",
            "script"
        )
        .trackers
    );
    for (url, source, kind) in [
        (
            "https://shop.example.org/checkout.js",
            "https://shop.example.org/",
            "script",
        ),
        (
            "https://www.youtube.com/s/player/example/base.js",
            "https://www.youtube.com/watch?v=test",
            "script",
        ),
        (
            "https://rr1.googlevideo.com/videoplayback?id=example",
            "https://www.youtube.com/watch?v=test",
            "media",
        ),
    ] {
        assert!(
            !check(url, source, kind).blocked(),
            "unexpected block on {url}"
        );
    }
    println!("Verified revision {}", current.revision());
}
