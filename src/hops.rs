//! Temporary storage for unavoidable, known tracking intermediaries.
//! No navigation, persistent store or request replay capability.
use crate::navigation::{fields, sensitive, site, web};
use std::num::NonZeroU128;

pub const MAX_HOPS: u8 = 8;

#[derive(Clone, Copy)]
pub struct Hop<'a> {
    /// Unique navigation token, including across tabs and sessions.
    pub navigation: NonZeroU128,
    /// One-based, consecutive network hop ordinal.
    pub index: u8,
    pub target: &'a str,
    pub method: &'a str,
    /// Confirmed automatic top-level tracking intermediary, with effective
    /// policy enabled. False for interaction, payment, login or download.
    pub automatic_tracker: bool,
}

pub enum Route<'a, T> {
    /// Stale or duplicate event. Do not send anything on its behalf.
    Ignore,
    /// End isolation and continue the existing navigation normally.
    Native,
    /// Use only this fresh handle for the current hop.
    Temporary(&'a mut T),
}

/// One live navigation. Drop on finish, cancellation, timeout or tab close.
pub struct Chain<T> {
    navigation: NonZeroU128,
    source: String,
    index: u8,
    current: Option<T>,
    ended: bool,
}

fn ordinary(raw: &str) -> Option<String> {
    let url = web(raw)?;
    fields(&url)?;
    if url.scheme() != "https" || sensitive(&url) || url.fragment().is_some() {
        return None;
    }
    Some(site(&url)?.into())
}

impl<T> Chain<T> {
    pub fn new(navigation: NonZeroU128, source: &str) -> Option<Self> {
        Some(Self {
            navigation,
            source: ordinary(source)?,
            index: 0,
            current: None,
            ended: false,
        })
    }

    /// Advance only once the previous hop is finished. The host must check
    /// for interaction before advancing and detach a retained handle first.
    pub fn advance(&mut self, hop: Hop<'_>, create: impl FnOnce() -> Option<T>) -> Route<'_, T> {
        if self.ended || self.navigation != hop.navigation || hop.index != self.index + 1 {
            return Route::Ignore;
        }
        self.current = None;
        self.index = hop.index;
        if hop.index <= MAX_HOPS
            && hop.automatic_tracker
            && hop.method == "GET"
            && ordinary(hop.target).is_some_and(|s| s != self.source)
            && let Some(handle) = create()
        {
            return Route::Temporary(self.current.insert(handle));
        }
        self.ended = true;
        Route::Native
    }

    /// A deliberate interaction or auth transition ends automatic cleanup.
    /// Hand the existing isolated store to its current document without merging it.
    pub fn retain(&mut self, navigation: NonZeroU128, index: u8) -> Option<T> {
        if self.navigation != navigation || self.index != index || self.current.is_none() {
            return None;
        }
        self.ended = true;
        self.current.take()
    }
}
