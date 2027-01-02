//! Opt-in, signed additions to the local navigation catalog.
use crate::{
    Error,
    navigation::{Navigation, protect_with},
    update::{fresh, verified_json},
};
use ed25519_dalek::VerifyingKey;
use serde::Deserialize;
use std::num::NonZeroU128;

pub const MAX_BYTES: usize = 4096;

const REVIEWED: &[&str] = &[
    "gbraid",
    "wbraid",
    "srsltid",
    "yclid",
    "li_fat_id",
    "irclickid",
    "epik",
    "sc_click_id",
];

/// Explicit opt-in to the reviewed packaged rules only. No downloaded input.
pub fn extended(request: Navigation<'_>, allowed: impl FnMut(&str) -> bool) -> Option<String> {
    protect_with(request, REVIEWED, 2, allowed)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    schema: String,
    revision: u64,
    issued_at: u64,
    clicks: Vec<String>,
    depth: u8,
}

pub struct Catalog {
    key: VerifyingKey,
    highest: u64,
    active: Rules,
    previous: Option<Rules>,
}

impl Catalog {
    /// Pin a dedicated key. Pass the highest accepted revision from private storage.
    pub fn new(key: [u8; 32], highest: u64) -> Result<Self, Error> {
        let key = VerifyingKey::from_bytes(&key).map_err(|_| Error::Signature)?;
        if key.is_weak() {
            return Err(Error::Signature);
        }
        Ok(Self {
            key,
            highest,
            active: Rules {
                schema: "lorica-links-v1".into(),
                revision: 0,
                issued_at: 0,
                clicks: Vec::new(),
                depth: 1,
            },
            previous: None,
        })
    }
    pub fn revision(&self) -> u64 {
        self.active.revision
    }
    pub fn highest(&self) -> u64 {
        self.highest
    }

    /// Authenticate exact bytes and validate the entire replacement before activation.
    pub fn install(&mut self, wire: &[u8], now: u64) -> Result<(), Error> {
        if wire.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        let (next, _) = verified_json::<Rules>(&self.key, wire)?;
        if next.schema != "lorica-links-v1"
            || !(1..=2).contains(&next.depth)
            || !fresh(next.issued_at, now)
            || next.clicks.len() > 32
            || next.clicks.iter().enumerate().any(|(i, name)| {
                !REVIEWED.contains(&name.as_str()) || next.clicks[..i].contains(name)
            })
        {
            return Err(Error::Bundle);
        }
        if next.revision <= self.highest {
            return Err(Error::Stale);
        }
        self.highest = next.revision;
        self.previous = Some(std::mem::replace(&mut self.active, next));
        Ok(())
    }

    /// Local recovery never lowers the floor for subsequent downloads.
    pub fn rollback(&mut self) -> bool {
        let Some(previous) = self.previous.take() else {
            return false;
        };
        self.active = previous;
        true
    }

    /// The host must check every URL against current site policy without network I/O.
    pub fn plan(
        &self,
        navigation: NonZeroU128,
        request: Navigation<'_>,
        allowed: impl FnMut(&str) -> bool,
    ) -> Option<Plan> {
        let original = request.target;
        let target = protect_with(request, &self.active.clicks, self.active.depth, allowed)?;
        Some(Plan {
            navigation,
            target,
            original: Some(original.into()),
        })
    }
}

/// Live host observation for the primary main frame.
pub enum Landing {
    /// Successful direct commit with no further redirects, loading or pending entry.
    DirectSettled,
    Pending,
    Redirected,
    Failed,
}

/// Private to one navigation. Drop on replacement, cancellation or tab close.
pub struct Plan {
    navigation: NonZeroU128,
    target: String,
    original: Option<String>,
}
impl Plan {
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Consume a trusted user retry once, while the exact result is still current.
    pub fn retry(
        &mut self,
        navigation: NonZeroU128,
        current: &str,
        landing: Landing,
        user_action: bool,
    ) -> Option<String> {
        if navigation != self.navigation {
            return None;
        }
        match landing {
            Landing::Redirected | Landing::Failed => {
                self.original = None;
                return None;
            }
            Landing::Pending => return None,
            Landing::DirectSettled => {}
        }
        if !user_action || self.target != current {
            return None;
        }
        self.original.take()
    }
}
