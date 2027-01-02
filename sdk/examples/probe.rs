//! Minimal browser embedding for the independent ABI and cost probe.
use ed25519_dalek::{Signer, SigningKey};
use lorica_sdk::{
    Config, install,
    lorica::{
        Category, Snapshot, Source,
        update::{Bundle, List, Updater},
    },
};

const SOURCES: [Source; 2] = [
    Source {
        id: "ads",
        category: Category::Ads,
        minimum: 1,
    },
    Source {
        id: "tracking",
        category: Category::Trackers,
        minimum: 1,
    },
];

fn rules(prefix: &str) -> String {
    (0..256).map(|i| format!("||{prefix}{i}.test^\n")).collect()
}

#[unsafe(no_mangle)]
pub extern "C" fn probe_install() {
    install(
        || {
            Snapshot::bundled([
                (SOURCES[0], rules("ads").as_str()),
                (SOURCES[1], rules("track").as_str()),
            ])
            .unwrap()
        },
        Config::default(),
    );
}

#[unsafe(no_mangle)]
pub extern "C" fn probe_update() -> bool {
    let key = SigningKey::from_bytes(&[31; 32]);
    let data = serde_json::to_vec(&Bundle {
        schema: 1,
        revision: 1,
        issued_at: 1,
        lists: vec![
            List {
                id: "ads".into(),
                text: rules("ads"),
            },
            List {
                id: "tracking".into(),
                text: rules("updated"),
            },
        ],
    })
    .unwrap();
    let mut wire = key.sign(&data).to_bytes().to_vec();
    wire.extend(data);
    let dir = tempfile::tempdir().unwrap();
    let filter = install(|| unreachable!(), Config::default());
    let mut updater =
        Updater::open(filter, &SOURCES, key.verifying_key().to_bytes(), dir.path()).unwrap();
    updater.apply(&wire, 1).unwrap()
}
