use lorica::{Categories, Category, Snapshot, Source};
fn main() -> Result<(), lorica::Error> {
    let source = Source {
        id: "example",
        category: Category::Ads,
        minimum: 1,
    };
    let snapshot = Snapshot::bundled([(source, "||ads.example^$script")])?;
    let hit = snapshot.check(
        "https://ads.example/banner.js",
        "https://news.example/",
        "script",
        "GET",
        Categories::ALL,
    );
    assert!(hit.ads && !hit.trackers);
    println!("Blocked as advertising");
    Ok(())
}
