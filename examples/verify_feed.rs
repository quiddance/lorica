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
    let mut worker = Updater::open(&instance, &[EASYLIST, EASYPRIVACY], key, dir.path()).unwrap();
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
    let check = |url, source, kind| current.check(url, source, kind, "GET", Categories::ALL);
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
