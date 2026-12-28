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
