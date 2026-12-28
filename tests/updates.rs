use ed25519_dalek::{Signer, SigningKey};
use lorica::{
    Categories, Category, Error, Filter, Snapshot, Source,
    update::{Bundle, List, MAX_BYTES, Updater, read_limited},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
const SOURCE: Source = Source {
    id: "ads",
    category: Category::Ads,
    minimum: 1,
};
const SOURCES: &[Source] = &[SOURCE];

fn filter() -> Filter {
    Filter::new(Snapshot::bundled([(SOURCE, "||fallback.test^")]).unwrap())
}
fn signing() -> SigningKey {
    SigningKey::from_bytes(&[17; 32])
}
fn public() -> [u8; 32] {
    signing().verifying_key().to_bytes()
}
fn signed(revision: u64, at: u64, id: &str, text: &str) -> Vec<u8> {
    let data = serde_json::to_vec(&Bundle {
        schema: 1,
        revision,
        issued_at: at,
        lists: vec![List {
            id: id.into(),
            text: text.into(),
        }],
    })
    .unwrap();
    let mut wire = signing().sign(&data).to_bytes().to_vec();
    wire.extend(data);
    wire
}
fn blocked(current: &Snapshot, host: &str) -> bool {
    current
        .check(
            &format!("https://{host}.test/a.js"),
            "https://page.test",
            "script",
            "GET",
            Categories::ALL,
        )
        .blocked()
}
#[test]
fn atomic_replacement_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let instance = filter();
    let old = instance.current();
    let mut worker = Updater::open(&instance, SOURCES, public(), dir.path()).unwrap();
    assert!(matches!(
        Updater::open(&instance, SOURCES, public(), dir.path()),
        Err(Error::Busy)
    ));
    for n in 1..=3 {
        let bytes = signed(n, 1000, "ads", &format!("||new{n}.test^"));
        assert!(worker.apply(&bytes, 1000).unwrap());
        assert!(!worker.apply(&bytes, 1000).unwrap());
        assert!(blocked(&instance.current(), &format!("new{n}")));
    }
    assert!(blocked(&old, "fallback"));
    assert!(!blocked(&instance.current(), "fallback"));
    drop(worker);
    let restored = filter();
    let worker = Updater::open(&restored, SOURCES, public(), dir.path()).unwrap();
    assert_eq!(restored.current().revision(), 3);
    drop(worker);
    std::fs::write(dir.path().join("lists-0.bin"), b"broken").unwrap();
    let recovered = filter();
    let _worker = Updater::open(&recovered, SOURCES, public(), dir.path()).unwrap();
    assert_eq!(recovered.current().revision(), 2);
    assert!(blocked(&recovered.current(), "new2"));
}

#[test]
fn rejected_inputs_preserve_last_good() {
    let dir = tempfile::tempdir().unwrap();
    let instance = filter();
    let mut worker = Updater::open(&instance, SOURCES, public(), dir.path()).unwrap();
    let now = 2_000_000;
    let good = signed(3, now, "ads", "||good.test^");
    worker.apply(&good, now).unwrap();
    let mut changed = good.clone();
    changed[70] ^= 1;
    for bytes in [
        changed,
        good[..50].to_vec(),
        signed(2, now, "ads", "||old.test^"),
        signed(3, now, "ads", "||other.test^"),
        signed(4, 1, "ads", "||old.test^"),
        signed(4, now + 1000, "ads", "||future.test^"),
        signed(4, now, "other", "||bad.test^"),
        signed(4, now, "ads", "##.ad"),
    ] {
        assert!(worker.apply(&bytes, now).is_err());
        assert!(blocked(&instance.current(), "good"));
    }
    assert!(matches!(
        read_limited(std::io::repeat(0)),
        Err(Error::TooLarge)
    ));
    assert!(read_limited(&vec![0; MAX_BYTES][..]).is_ok());
    std::fs::create_dir(dir.path().join("pending.bin")).unwrap();
    assert!(
        worker
            .apply(&signed(4, now, "ads", "||new.test^"), now)
            .is_err()
    );
    assert_eq!(instance.current().revision(), 3);
}
#[test]
fn automatic_check_retries_offline_and_stops() {
    let dir = tempfile::tempdir().unwrap();
    let instance = filter();
    let mut worker = Updater::open(&instance, SOURCES, public(), dir.path()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut responses = [Err("offline"), Ok(signed(1, now, "ads", "||new.test^"))].into_iter();
    let mut waits = Vec::new();
    worker.run(
        || responses.next().unwrap(),
        |delay, result| {
            waits.push((delay, result.is_ok()));
            waits.len() < 2
        },
    );
    assert_eq!(
        waits,
        [
            (Duration::from_secs(1800), false),
            (Duration::from_secs(21600), true)
        ]
    );
    assert!(blocked(&instance.current(), "new"));
}

#[test]
fn cache_lock_outlives_polling_and_prevents_a_second_writer() {
    let dir = tempfile::tempdir().unwrap();
    let a = filter();
    let b = filter();
    let mut worker = Updater::open(&a, SOURCES, public(), dir.path()).unwrap();
    worker.run(|| Err("offline"), |_, _| false);
    assert!(matches!(
        Updater::open(&b, SOURCES, public(), dir.path()),
        Err(Error::Busy)
    ));
    drop(worker);
    assert!(Updater::open(&b, SOURCES, public(), dir.path()).is_ok());
}
#[test]
fn indexed_download_is_bound_to_signed_metadata() {
    use lorica::update::{INDEX_LIMIT, Index};
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    let instance = filter();
    let mut worker = Updater::open(&instance, SOURCES, public(), dir.path()).unwrap();
    let wire = signed(2, 1000, "ads", "||new.test^");
    let index = |revision, bytes, sha256| {
        let body = serde_json::to_vec(&Index {
            schema: 1,
            revision,
            issued_at: 1000,
            bytes,
            sha256,
        })
        .unwrap();
        let mut signed = signing().sign(&body).to_bytes().to_vec();
        signed.extend(body);
        signed
    };
    let digest: [u8; 32] = Sha256::digest(&wire[64..]).into();
    let pointer = index(2, wire.len(), digest);
    let skip = |_| -> Result<Vec<u8>, ()> { panic!("unexpected download") };
    let fetch = |n| {
        assert_eq!(n, 2);
        Ok::<_, ()>(wire.clone())
    };
    let mut bad = pointer.clone();
    bad[0] ^= 1;
    assert!(worker.refresh(&bad, 1000, skip).is_err());
    assert!(
        worker
            .refresh(&vec![0; INDEX_LIMIT + 1], 1000, skip)
            .is_err()
    );
    assert!(worker.refresh(&pointer, 2_000_000, skip).is_err());
    assert!(worker.refresh(&pointer, 1000, |_| Err("offline")).is_err());
    assert!(worker.refresh(&index(2, 100, digest), 1000, fetch).is_err());
    assert!(
        worker
            .refresh(&index(2, wire.len(), [0; 32]), 1000, fetch)
            .is_err()
    );
    assert!(
        worker
            .refresh(&index(3, wire.len(), digest), 1000, |_| Ok::<_, ()>(
                wire.clone()
            ))
            .is_err()
    );
    assert!(blocked(&instance.current(), "fallback"));
    assert!(worker.refresh(&pointer, 1000, fetch).unwrap());
    assert!(!worker.refresh(&pointer, 1000, skip).unwrap());
    assert!(
        worker
            .refresh(&index(1, wire.len(), digest), 1000, skip)
            .is_err()
    );
    assert!(blocked(&instance.current(), "new"));
}

#[cfg(feature = "cosmetic")]
#[test]
fn cosmetic_rules_follow_the_verified_network_snapshot() {
    use lorica::cosmetic::{Document, Frame};
    let dir = tempfile::tempdir().unwrap();
    let instance = filter();
    let old = instance.current();
    let page = Document {
        url: "https://news.example/",
        frame: Frame::TopLevel,
        enabled: Categories::ALL,
        auto_hide: true,
    };
    let mut worker = Updater::open(&instance, SOURCES, public(), dir.path()).unwrap();
    let bytes = signed(1, 1000, "ads", "||new.test^\nnews.example##.slot");
    worker.apply(&bytes, 1000).unwrap();
    assert!(old.hiding(page).selectors.is_empty());
    let active = instance.current();
    assert!(blocked(&active, "new"));
    assert!(active.hiding(page).selectors.contains(".slot"));
    drop(worker);
    let restored = filter();
    let _worker = Updater::open(&restored, SOURCES, public(), dir.path()).unwrap();
    assert_eq!(restored.current().hiding(page), active.hiding(page));
}
