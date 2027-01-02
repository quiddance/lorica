//! Reviewed, local document actions. This registry has no filter-list parser,
//! URL-to-code interpolation, network transport or page-world fallback.

use crate::navigation::web;
use std::num::NonZeroU128;

/// Only canonical HTTPS origins, including the trailing slash, are accepted.
pub(crate) fn valid_origin(origin: &str) -> bool {
    origin.len() <= 272
        && origin.starts_with("https://")
        && web(origin).is_some_and(|url| {
            url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
                && url.domain().is_some_and(|host| {
                    host.len() <= 253
                        && host.split('.').all(|label| {
                            !label.is_empty()
                                && label.len() <= 63
                                && !label.starts_with('-')
                                && !label.ends_with('-')
                                && label
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                        })
                })
        })
}

/// The two HTML elements that support hyperlink auditing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Anchor,
    Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SuppressPings(Target),
    Exclude(Target),
}

/// Authored by the integrator, never deserialized from remote lists.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub origin: &'static str,
    pub action: Action,
}

#[derive(Default)]
pub struct Catalog {
    rules: &'static [Rule],
}

/// Supply these facts from the live engine immediately before running an action.
#[derive(Clone, Copy, Debug)]
pub struct Document<'a> {
    /// Unique across replacements, including same-origin reloads.
    pub token: NonZeroU128,
    /// The effective security origin, never inferred from the displayed URL.
    pub origin: &'a str,
    pub active_top_level: bool,
    pub isolated_world: bool,
    /// Effective policy including the current site exception and temporary repairs.
    pub trackers: bool,
}

impl Catalog {
    /// Reject the whole catalog, including valid prefixes, on malformed input.
    pub fn new(rules: &'static [Rule]) -> Option<Self> {
        (rules.len() <= 128 && rules.iter().all(|rule| valid_origin(rule.origin)))
            .then_some(Self { rules })
    }

    fn enabled(&self, origin: &str, target: Target) -> bool {
        let mut matched = false;
        for rule in self.rules.iter().filter(|r| r.origin == origin) {
            match rule.action {
                Action::Exclude(t) if t == target => return false,
                Action::SuppressPings(t) if t == target => matched = true,
                _ => {}
            }
        }
        matched
    }
}

/// Owned by a single committed document. Drop with that document, even on
/// same-origin replacement. Never share a binding between tabs or frames.
pub struct Binding {
    token: NonZeroU128,
    needs_cleanup: bool,
}

impl Binding {
    pub fn new(token: NonZeroU128) -> Self {
        Self {
            token,
            needs_cleanup: false,
        }
    }

    /// Call after commit, on activation and after policy changes. Dispatch
    /// synchronously in the document's dedicated isolated world. Return true
    /// from the callback only when execution succeeded. A failed cleanup is
    /// retried when the host next applies the policy.
    pub fn apply(
        &mut self,
        catalog: &Catalog,
        live: Document<'_>,
        run_isolated: impl FnOnce(&'static str) -> bool,
    ) {
        if self.token != live.token
            || !live.active_top_level
            || !live.isolated_world
            || !valid_origin(live.origin)
        {
            return;
        }

        let anchors = live.trackers && catalog.enabled(live.origin, Target::Anchor);
        let areas = live.trackers && catalog.enabled(live.origin, Target::Area);
        // A closed set of static calls. Never append page or policy data.
        let source = match (anchors, areas) {
            (false, false) if !self.needs_cleanup => return,
            (false, false) => "globalThis[Symbol.for('lorica.link-pings.v1')]?.stop()",
            (true, false) => concat!(include_str!("link_pings.js"), "(true, false)"),
            (false, true) => concat!(include_str!("link_pings.js"), "(false, true)"),
            (true, true) => concat!(include_str!("link_pings.js"), "(true, true)"),
        };
        // A failed dispatch can still have installed a listener. Only a
        // confirmed removal releases ownership of a possible installation.
        self.needs_cleanup = true;
        if run_isolated(source) && !anchors && !areas {
            self.needs_cleanup = false;
        }
    }
}
