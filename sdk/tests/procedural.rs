use lorica_sdk::{
    lorica::{Categories, Category::*},
    procedural::*,
};
use std::num::NonZeroU128;
const NEWS: &str = "https://news.test/";
const LIVE: Live = Live {
    token: NonZeroU128::MIN,
    origin: NEWS,
    active_top_level: true,
    auto_hide: true,
    enabled: Categories::ALL,
    mutations: 1,
};
const AD: Candidate = Candidate {
    classes: "item card",
    text: "Sponsored story",
    children: &[],
};
fn program() -> Program {
    Program::compile(
        NEWS,
        &[
            (Ads, ".card:has-text(Sponsored)"),
            (Trackers, ".item:has(> .promotion)"),
        ],
    )
    .unwrap()
}
#[derive(Default)]
struct Page<'a> {
    nodes: Vec<Option<Candidate<'a>>>,
    layer: Vec<usize>,
    writes: usize,
}
impl Adapter for Page<'_> {
    fn count(&self) -> usize {
        self.nodes.len()
    }
    fn candidate(&self, i: usize) -> Option<Candidate<'_>> {
        self.nodes[i]
    }
    fn replace(&mut self, indices: &[usize]) {
        self.layer = indices.to_owned();
        self.writes += 1;
    }
}

#[test]
fn narrow_grammar() {
    for bad in [
        ".card:has-text()",
        ".card:has-text( )",
        ".card:has-text(x):has-text(y)",
        ".card:has-text(x){}",
        "*:has(> .a)",
        ".card:has(.a)",
        ".card:has(> div)",
        ".x:has(> .a,.b)",
        ".x:has(> .a .b)",
        ".x:has-text(\\d)",
    ] {
        assert!(
            Program::compile(NEWS, &[(Ads, ".x:has-text(ok)"), (Ads, bad)]).is_none(),
            "{bad}"
        );
    }
    assert!(Program::compile("https://*.test/", &[]).is_none());
    assert!(Program::compile(NEWS, &[(Ads, ".x:has-text(x)"); 33]).is_none());
}

#[test]
fn policy_changes_clear_only_the_automatic_layer() {
    let rules = program();
    let child = ["a promotion".to_owned()];
    let many = vec![String::new(); MAX_CHILDREN + 1];
    let long_text = "x".repeat(MAX_TEXT + 1);
    let mut page = Page {
        nodes: vec![
            Some(AD),
            None,
            Some(Candidate {
                text: "",
                children: &child,
                ..AD
            }),
            Some(Candidate {
                classes: "cardish",
                ..AD
            }),
            Some(Candidate {
                children: &many,
                ..AD
            }),
            Some(Candidate {
                text: &long_text,
                ..AD
            }),
        ],
        ..Default::default()
    };
    let mut b = Binding::new(LIVE.token);
    for live in [
        Live {
            active_top_level: false,
            ..LIVE
        },
        Live {
            origin: "https://other.test/",
            ..LIVE
        },
        Live {
            enabled: Categories::default(),
            ..LIVE
        },
        Live {
            auto_hide: false,
            ..LIVE
        },
    ] {
        assert_eq!(b.apply(Some(&rules), LIVE, &mut page), Outcome::Applied(2));
        assert_eq!(page.layer, [0, 2]);
        assert_eq!(b.apply(Some(&rules), live, &mut page), Outcome::Cleared);
        assert!(page.layer.is_empty());
    }
    b.apply(
        Some(&rules),
        Live {
            enabled: Categories {
                ads: false,
                trackers: true,
            },
            ..LIVE
        },
        &mut page,
    );
    assert_eq!(page.layer, [2]);
    assert_eq!(
        b.apply(
            None,
            Live {
                token: NonZeroU128::new(2).unwrap(),
                ..LIVE
            },
            &mut page
        ),
        Outcome::Stale
    );
    assert_eq!(page.layer, [2]);
    let next = Program::compile(NEWS, &[(Ads, ".card:has-text(Other)")]).unwrap();
    assert_eq!(b.apply(Some(&next), LIVE, &mut page), Outcome::Applied(0));
    assert!(page.layer.is_empty());
}

#[test]
fn budgets_drop_partial_results_and_limit_writes() {
    let rules = program();
    let expensive = Program::compile(NEWS, &[(Ads, ".item:has-text(No)"); 32]).unwrap();
    for (nodes, mutations, p) in [
        (MAX_NODES + 1, 1, &rules),
        (MAX_HIDDEN + 1, 1, &rules),
        (1, usize::MAX, &rules),
        (MAX_NODES, 1, &expensive),
    ] {
        let mut b = Binding::new(LIVE.token);
        let mut page = Page {
            nodes: vec![Some(AD)],
            ..Default::default()
        };
        b.apply(Some(&rules), LIVE, &mut page);
        page.nodes.resize(nodes, Some(AD));
        assert_eq!(
            b.apply(Some(p), Live { mutations, ..LIVE }, &mut page),
            Outcome::Exhausted
        );
        assert!(page.layer.is_empty());
        assert_eq!(b.apply(Some(p), LIVE, &mut page), Outcome::Exhausted);
        assert_eq!(page.writes, 2);
    }
}

#[test]
#[ignore = "requires node, playwright-core and Chromium Headless Shell"]
fn local_chromium() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
    };
    let mut child = Command::new("node")
        .arg("tests/procedural.cjs")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut binding = Binding::new(LIVE.token);
    let program = program();
    let mut passes = 0;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        type Row = (String, String, Vec<String>);
        let (enabled, mutations, nodes): (bool, usize, Vec<Option<Row>>) =
            serde_json::from_str(&line.unwrap()).unwrap();
        let mut page = Page::default();
        for row in &nodes {
            page.nodes
                .push(row.as_ref().map(|(classes, text, children)| Candidate {
                    classes,
                    text,
                    children,
                }));
        }
        binding.apply(
            enabled.then_some(&program),
            Live { mutations, ..LIVE },
            &mut page,
        );
        let patch = (page.writes > 0).then_some(page.layer);
        writeln!(stdin, "{}", serde_json::to_string(&patch).unwrap()).unwrap();
        passes += 1;
    }
    assert!(child.wait().unwrap().success());
    assert!(passes > 10);
}

#[test]
fn disabled_rules_do_not_scan_or_starve_other_categories() {
    let mut page = Page {
        nodes: vec![Some(AD); MAX_NODES + 1],
        ..Default::default()
    };
    let mut b = Binding::new(LIVE.token);
    let live = Live {
        enabled: Categories {
            ads: false,
            trackers: true,
        },
        ..LIVE
    };
    let mut lines = [(Ads, ".card:has-text(Sponsored)"); 32];
    let ads = Program::compile(NEWS, &lines).unwrap();
    // A scan would exhaust both the node and mutation budgets.
    assert_eq!(
        b.apply(
            Some(&ads),
            Live {
                mutations: usize::MAX,
                ..live
            },
            &mut page
        ),
        Outcome::Cleared
    );
    page.nodes.pop();
    lines[31] = (Trackers, ".item:has-text(Tracker)");
    page.nodes[0] = Some(Candidate {
        text: "Tracker",
        ..AD
    });
    let mixed = Program::compile(NEWS, &lines).unwrap();
    for _ in 0..2 {
        assert_eq!(b.apply(Some(&mixed), live, &mut page), Outcome::Applied(1));
        assert_eq!(page.layer, [0]);
    }
    assert_eq!(b.apply(Some(&ads), live, &mut page), Outcome::Cleared);
    assert!(page.layer.is_empty());
}
