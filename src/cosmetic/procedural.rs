//! Bounded procedural hiding, separate from ordinary CSS. No JS, regular
//! expressions or arbitrary selectors. No page text or DOM handles survive a pass.
use crate::{Categories, Category, scriptlets::valid_origin};
use std::{
    num::NonZeroU128,
    time::{Duration, Instant},
};

pub const MAX_NODES: usize = 256;
pub const MAX_CHILDREN: usize = 16;
pub const MAX_TEXT: usize = 512;
pub const MAX_CLASSES: usize = 128;
pub const MAX_HIDDEN: usize = 64;
const MAX_RULES: usize = 32;
const PASSES: usize = 20;
const EVALUATIONS: usize = 8192;
const MUTATIONS: usize = 512;

enum Test {
    Text(String),
    Child(String),
}

struct Rule {
    category: Category,
    class: String,
    test: Test,
}

/// One trusted ruleset for one exact origin. Recompile on source updates.
pub struct Program {
    origin: String,
    rules: Vec<Rule>,
}

fn class(s: &str) -> Option<&str> {
    s.strip_prefix('.')
        .filter(|_| s.len() <= 64 && super::sheet::simple(s))
}

impl Program {
    /// Supported syntax: .card:has-text(Sponsored) or .card:has(> .promotion).
    /// Reject the entire set on malformed or unsupported input.
    pub fn compile(origin: &str, lines: &[(Category, &str)]) -> Option<Self> {
        if !valid_origin(origin) || lines.len() > MAX_RULES {
            return None;
        }
        let mut rules = Vec::new();
        for &(category, line) in lines {
            if line.len() > 160 {
                return None;
            }
            let (selector, condition) = line.strip_suffix(')')?.split_once(':')?;
            let test = if let Some(text) = condition.strip_prefix("has-text(") {
                if text.trim().is_empty()
                    || text.len() > 80
                    || text.contains(['(', ')', '\\'])
                    || text.chars().any(char::is_control)
                {
                    return None;
                }
                Test::Text(text.into())
            } else {
                Test::Child(class(condition.strip_prefix("has(> ")?)?.into())
            };
            rules.push(Rule {
                category,
                class: class(selector)?.into(),
                test,
            });
        }
        Some(Self {
            origin: origin.into(),
            rules,
        })
    }
}

/// Only direct text and immediate child class attributes in the light DOM.
/// The adapter must skip protected subtrees and incomplete/oversize facts.
#[derive(Clone, Copy)]
pub struct Candidate<'a> {
    pub classes: &'a str,
    pub text: &'a str,
    pub children: &'a [String],
}

/// Host owns one dedicated, replaceable hide layer. Indices are local to
/// this synchronous call. Never overwrite inline CSS or another hide layer.
pub trait Adapter {
    /// Report overflow as MAX_NODES + 1, without enumerating the remainder.
    fn count(&self) -> usize;
    /// None means ineligible (including modal content, document roots and shadow trees).
    fn candidate(&self, index: usize) -> Option<Candidate<'_>>;
    /// Atomically replace or clear the layer. Drop all temporary node references.
    fn replace(&mut self, indices: &[usize]);
}

#[derive(Clone, Copy)]
pub struct Live<'a> {
    pub token: NonZeroU128,
    pub origin: &'a str,
    pub active_top_level: bool,
    pub auto_hide: bool,
    pub enabled: Categories,
    /// Coalesced external changes. Report overflow rather than truncating.
    pub mutations: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied(usize),
    Cleared,
    Exhausted,
    Stale,
}

pub struct Binding {
    token: NonZeroU128,
    start: Instant,
    passes: usize,
    mutations: usize,
    evaluations: usize,
    has_layer: bool,
}

impl Binding {
    pub fn new(token: NonZeroU128) -> Self {
        Self {
            token,
            start: Instant::now(),
            passes: 0,
            mutations: 0,
            evaluations: 0,
            has_layer: false,
        }
    }

    fn clear(&mut self, host: &mut impl Adapter, reason: Outcome) -> Outcome {
        if self.has_layer {
            host.replace(&[]);
            self.has_layer = false;
        }
        reason
    }

    fn exhaust(&mut self, host: &mut impl Adapter) -> Outcome {
        self.passes = PASSES;
        self.clear(host, Outcome::Exhausted)
    }

    /// Use one binding per document, including across disable/re-enable and SPA
    /// transitions. A stale event must never touch the current document.
    pub fn apply(
        &mut self,
        rules: Option<&Program>,
        live: Live<'_>,
        host: &mut impl Adapter,
    ) -> Outcome {
        if self.token != live.token {
            return Outcome::Stale;
        }
        let Some(program) = rules.filter(|p| p.origin == live.origin && !p.rules.is_empty()) else {
            return self.clear(host, Outcome::Cleared);
        };
        if !live.active_top_level || !live.enabled.blocked() || !live.auto_hide {
            return self.clear(host, Outcome::Cleared);
        }
        let active = program.rules.iter().filter(|rule| match rule.category {
            Category::Ads => live.enabled.ads,
            Category::Trackers => live.enabled.trackers,
        });
        if active.clone().next().is_none() {
            return self.clear(host, Outcome::Cleared);
        }
        let now = Instant::now();
        if now.duration_since(self.start) >= Duration::from_secs(1) {
            self.start = now;
            self.passes = 0;
            self.mutations = 0;
            self.evaluations = 0;
        }
        self.mutations = self.mutations.saturating_add(live.mutations);
        if self.passes >= PASSES || self.mutations > MUTATIONS {
            return self.exhaust(host);
        }
        self.passes += 1;
        let n = host.count();
        if n > MAX_NODES {
            return self.exhaust(host);
        }
        let mut hidden = Vec::new();
        for i in 0..n {
            let Some(node) = host.candidate(i) else {
                continue;
            };
            if node.text.len() > MAX_TEXT
                || node.classes.len() > MAX_CLASSES
                || node.children.len() > MAX_CHILDREN
                || node.children.iter().any(|s| s.len() > MAX_CLASSES)
            {
                continue;
            }
            for rule in active.clone() {
                if self.evaluations >= EVALUATIONS {
                    return self.exhaust(host);
                }
                self.evaluations += 1;
                if !has(node.classes, &rule.class) {
                    continue;
                }
                let matched = match &rule.test {
                    Test::Text(t) => node.text.contains(t),
                    Test::Child(c) => node.children.iter().any(|classes| has(classes, c)),
                };
                if matched {
                    if hidden.len() == MAX_HIDDEN {
                        return self.exhaust(host);
                    }
                    hidden.push(i);
                    break;
                }
            }
        }
        if !hidden.is_empty() || self.has_layer {
            host.replace(&hidden);
            self.has_layer = !hidden.is_empty();
        }
        Outcome::Applied(hidden.len())
    }
}

fn has(classes: &str, wanted: &str) -> bool {
    classes.split_ascii_whitespace().any(|c| c == wanted)
}

#[test]
fn exhausted_window_recovers_without_retaining_page_nodes() {
    struct CountingAdapter(usize);
    impl Adapter for CountingAdapter {
        fn count(&self) -> usize {
            1
        }
        fn candidate(&self, _: usize) -> Option<Candidate<'_>> {
            Some(Candidate {
                classes: "card",
                text: "Ad",
                children: &[],
            })
        }
        fn replace(&mut self, indices: &[usize]) {
            self.0 = indices.len();
        }
    }
    let mut adapter = CountingAdapter(0);
    let origin = "https://news.test/";
    let live = Live {
        token: NonZeroU128::MIN,
        origin,
        active_top_level: true,
        auto_hide: true,
        enabled: Categories::ALL,
        mutations: 0,
    };
    let program = Program::compile(origin, &[(Category::Ads, ".card:has-text(Ad)")]).unwrap();
    let mut binding = Binding::new(live.token);
    for _ in 0..PASSES {
        assert_eq!(
            binding.apply(Some(&program), live, &mut adapter),
            Outcome::Applied(1)
        );
    }
    assert_eq!(
        binding.apply(Some(&program), live, &mut adapter),
        Outcome::Exhausted
    );
    assert_eq!(adapter.0, 0);
    binding.start -= Duration::from_secs(1);
    assert_eq!(
        binding.apply(Some(&program), live, &mut adapter),
        Outcome::Applied(1)
    );
    assert_eq!(adapter.0, 1);
}
