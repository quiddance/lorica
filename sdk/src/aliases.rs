//! Browser resolver hooks for one otherwise allowed request hop.
//! No DNS client, cache, retry or independent transport.
use crate::{Response, lorica_accept_aliases};
use lorica::{Categories, Snapshot, advanced::AliasRequest, packs::Selection};
use std::{num::NonZeroU128, time::Instant};

/// Browser-owned generation tokens. Rotate on every corresponding change.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub hop: NonZeroU128,
    pub profile: NonZeroU128,
    pub private: bool,
    pub partition: NonZeroU128,
    /// Effective transport, including proxy or tunnel selection and reconnects.
    pub route: NonZeroU128,
    pub resolver: NonZeroU128,
    /// Includes document lifetime, site policy and list selection.
    pub policy: NonZeroU128,
}

/// Borrow the engine's answer for this exact hop. A DNS cache hit must have
/// passed the engine's own partition, route, resolver and freshness checks.
pub struct Resolution<'a> {
    pub scope: Scope,
    pub url: &'a str,
    pub names: &'a [&'a str],
    pub valid_until: Instant,
}

/// The host chooses the phase at the enforcement point, never at DNS start.
#[derive(Clone, Copy)]
pub enum Phase {
    BeforeSend,
    ResponseOnly,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Unavailable,
    NoBlock,
    CancelBeforeSend(Categories),
    SuppressResponse(Categories),
}

pub struct Request<'a> {
    pub scope: Scope,
    pub url: &'a str,
    pub top: &'a str,
    pub initiator: &'a str,
    pub method: &'a str,
    pub kind: &'a str,
    pub enabled: Categories,
    /// Live network eligibility. Cached means an HTTP cache hit, not cached DNS.
    pub facts: Response,
}
impl Request<'_> {
    /// Apply synchronously on the network sequence, after ordinary checks.
    pub fn evaluate(
        &self,
        phase: Phase,
        answer: Option<Resolution<'_>>,
        base: &Snapshot,
        lists: Selection<'_>,
    ) -> Decision {
        let Some(answer) = answer else {
            return Decision::Unavailable;
        };
        if self.scope != answer.scope
            || self.url.len() > 8192
            || self.url != answer.url
            || !lorica_accept_aliases(self.facts, answer.names.len())
            || answer.names.iter().any(|n| n.is_empty() || n.len() > 254)
            || Instant::now() >= answer.valid_until
        {
            return Decision::Unavailable;
        }
        let hits = AliasRequest {
            url: self.url,
            top: self.top,
            initiator: self.initiator,
            method: self.method,
            kind: self.kind,
            names: answer.names,
        }
        .matches(base, lists, self.enabled);
        if !hits.blocked() {
            return Decision::NoBlock;
        }
        if Instant::now() >= answer.valid_until {
            return Decision::Unavailable;
        }
        match phase {
            Phase::BeforeSend => Decision::CancelBeforeSend(hits),
            Phase::ResponseOnly => Decision::SuppressResponse(hits),
        }
    }
}
