use lorica::{
    Categories, Category, Filter, Snapshot, Source,
    packs::{Pack, Supplements},
};

fn rules(text: &str) -> Snapshot {
    Snapshot::bundled([(
        Source {
            id: "fixture",
            category: Category::Ads,
            minimum: 1,
        },
        text,
    )])
    .unwrap()
}

#[test]
fn suggestions_are_local_and_never_activate_rules() {
    assert_eq!(Pack::suggested("de-AT"), Some(Pack::Germany));
    assert_eq!(Pack::suggested("IT_ch"), Some(Pack::Italy));
    assert_eq!(Pack::suggested("en-IT"), None);
    assert_eq!(Pack::suggested(""), None);
    let none = Filter::empty();
    assert_eq!(none.current().revision(), 0);
    assert_eq!(
        Supplements::default().check(
            &none.current(),
            "https://a.test/banner.js",
            "https://page.test",
            "script",
            "GET",
            Categories::ALL
        ),
        Default::default()
    );
}

#[test]
fn regional_exceptions_cross_lists_but_never_disable_notices() {
    let base = rules("||base.test^\n@@||allow.test^\n||both.test^");
    let de = rules("||de.test^\n||allow.test^\n@@||base.test^\n||both.test^");
    let it = rules("||it.test^\n@@||both.test^");
    let cookie = rules("||notice.test^\n||allow.test^\n@@||de.test^");
    let mut packs = Supplements {
        germany: Some(&de),
        italy: Some(&it),
        cookie: Some(&cookie),
    };
    let check = |p: Supplements, host: &str, categories| {
        p.check(
            &base,
            &format!("https://{host}.test/file.js"),
            "https://news.example/",
            "script",
            "GET",
            categories,
        )
    };
    for host in ["de", "it"] {
        assert!(check(packs, host, Categories::ALL).categories.ads);
    }
    for host in ["both", "allow", "base", "other"] {
        assert!(!check(packs, host, Categories::ALL).categories.ads);
    }
    assert!(check(packs, "allow", Categories::ALL).cookie);
    assert!(check(packs, "notice", Categories::default()).cookie);
    assert!(!check(packs, "it", Categories::default()).categories.ads);
    packs.italy = None;
    assert!(check(packs, "both", Categories::ALL).categories.ads);
    assert!(!check(packs, "it", Categories::ALL).categories.ads);
    packs.cookie = None;
    assert!(!check(packs, "notice", Categories::ALL).cookie);
}

#[cfg(feature = "cosmetic")]
#[test]
fn sheets_deduplicate_and_keep_notice_rules_independent() {
    use lorica::cosmetic::{Document, Frame};
    let base = rules("||base.test^\n##.common\nnews.test##.keep");
    let de = rules("||de.test^\n##.common\nnews.test#@#.keep\nnews.test##.regional");
    let cookie =
        rules("||notice.test^\n##.cookie\n##.common\nnews.test##.notice\nnews.test##+js(click)");
    let packs = Supplements {
        germany: Some(&de),
        italy: None,
        cookie: Some(&cookie),
    };
    let mut doc = Document {
        url: "https://news.test/",
        auto_hide: true,
        enabled: Categories::ALL,
        frame: Frame::TopLevel,
    };
    let css = packs.stylesheet(&base, doc);
    assert_eq!(css.matches(".common").count(), 1);
    assert!(!css.contains("keep") && !css.contains("click"));
    assert!(css.contains(".regional") && css.contains(".notice"));
    assert!(base.stylesheet(doc).contains(".keep"));
    doc.enabled = Categories::default();
    let notices = packs.stylesheet(&base, doc);
    assert!(notices.contains(".cookie") && !notices.contains(".regional"));
    doc.auto_hide = false;
    assert!(packs.stylesheet(&base, doc).is_empty());
    doc.auto_hide = true;
    doc.frame = Frame::Excluded;
    assert!(packs.stylesheet(&base, doc).is_empty());
}

#[cfg(feature = "cosmetic")]
#[test]
fn selected_lists_share_one_generic_budget() {
    use lorica::cosmetic::{Document, Frame};
    for length in [1, 20] {
        let layer = |letter: char| {
            let prefix = letter.to_string().repeat(length);
            let mut text = "||example.org^\n".to_owned();
            for n in 0..10000 {
                text.push_str(&format!("##.{prefix}{n}\n"));
            }
            rules(&text)
        };
        let a = layer('a');
        let b = layer('b');
        let packs = Supplements {
            germany: Some(&b),
            ..Default::default()
        };
        let css = packs.stylesheet(
            &a,
            Document {
                url: "https://news.test/",
                frame: Frame::TopLevel,
                auto_hide: true,
                enabled: Categories::ALL,
            },
        );
        assert!(css.len() <= 256 * 1024);
        assert!(css.matches('.').count() <= 16384);
        assert!(css.contains(".a") && css.contains(".b"));
    }
}
