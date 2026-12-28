use lorica::{Categories, Category, Error, Snapshot, Source};
fn list(id: &str, category: Category) -> Source<'_> {
    Source {
        id,
        category,
        minimum: 1,
    }
}
#[test]
fn cross_list_exceptions_are_scoped_to_the_category() {
    let filter = Snapshot::bundled([
        (
            list("ads", Category::Ads),
            "||example.test^$script\n||example.test/hard.js$script,important",
        ),
        (
            list("fixes", Category::Ads),
            "@@||example.test/ok.js$script\n@@||example.test/hard.js$script",
        ),
        (list("stats", Category::Trackers), "||example.test^$script"),
    ])
    .unwrap();
    for ads in [true, false] {
        for trackers in [true, false] {
            let enabled = Categories { ads, trackers };
            let check = |path: &str, kind: &str| {
                filter.check(
                    &format!("https://example.test/{path}"),
                    "https://news.test/",
                    kind,
                    "GET",
                    enabled,
                )
            };
            assert_eq!(check("ad.js", "script"), enabled);
            assert_eq!(check("hard.js", "script"), enabled);
            assert_eq!(
                check("ok.js", "script"),
                Categories {
                    ads: false,
                    trackers
                }
            );
            assert!(!check("ad.js", "image").blocked());
        }
    }
}
#[test]
fn invalid_source_and_request_handling() {
    let input = (list("ads", Category::Ads), "||example.test^");
    assert!(matches!(
        Snapshot::bundled([input, input]),
        Err(Error::Catalog)
    ));
    assert!(matches!(
        Snapshot::bundled([(input.0, "! empty\n##.ad")]),
        Err(Error::InsufficientRules(_))
    ));
    let filter = Snapshot::bundled([input]).unwrap();
    assert!(
        !filter
            .check("", "https://news.test/", "script", "GET", Categories::ALL)
            .blocked()
    );
}
