//! Local compatibility responses for a narrow set of already blocked requests.
//! No network, cache, list parser, caller-supplied bytes or runtime code generation.
use crate::{Categories, Category, navigation::web, scriptlets::valid_origin};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ClassicScript,
    Stylesheet,
    Other,
}

#[derive(Debug)]
pub struct Asset {
    pub id: &'static str,
    pub kind: Kind,
    pub mime: &'static str,
    pub body: &'static [u8],
    pub sha256: [u8; 32],
}

impl Asset {
    fn verified(&self) -> bool {
        !self.body.is_empty()
            && self.body.len() <= 4096
            && Sha256::digest(self.body)[..] == self.sha256
    }
}

// First-party Apache-2.0 assets. Any change to type or payload needs a new ID.
static ASSETS: [Asset; 2] = [
    Asset {
        id: "empty-script-v1",
        kind: Kind::ClassicScript,
        mime: "text/javascript",
        body: b"/* Lorica empty classic script v1 */",
        sha256: [
            0xbb, 0x8e, 0x62, 0xf0, 0xee, 0xa8, 0x00, 0x3e, 0xfe, 0x34, 0x67, 0xba, 0x86, 0x89,
            0xc5, 0x5f, 0xfc, 0xd1, 0x80, 0x71, 0x85, 0x13, 0x7e, 0x54, 0x0e, 0x24, 0x0a, 0xc7,
            0xe1, 0xd3, 0xf8, 0xe6,
        ],
    },
    Asset {
        id: "empty-style-v1",
        kind: Kind::Stylesheet,
        mime: "text/css",
        body: b"/* Lorica empty stylesheet v1 */",
        sha256: [
            0xc9, 0xfe, 0x9d, 0x85, 0xfe, 0x1a, 0x01, 0xbb, 0x9e, 0xfe, 0xdf, 0x9c, 0xf5, 0x9c,
            0xfb, 0x81, 0x63, 0x4c, 0x32, 0xa2, 0xc6, 0x49, 0x9e, 0xa6, 0x2f, 0x85, 0xa8, 0xdd,
            0x41, 0x2d, 0x77, 0x4d,
        ],
    },
];

/// Local, reviewed host configuration only. One grant per origin/destination pair.
#[derive(Clone, Copy, Debug)]
pub struct Grant {
    pub initiator: &'static str,
    pub destination: &'static str,
    pub category: Category,
    pub asset: &'static str,
}

/// Effective facts at response time. A missing initiator or policy is ineligible.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub initiator: &'a str,
    pub destination: &'a str,
    pub kind: Kind,
    pub method: &'a str,
    pub active_top_level: bool,
    pub redirected: bool,
    pub integrity_present: bool,
    /// Host has verified the request is eligible for a local no-CORS response.
    pub permitted: bool,
    /// Final network decision after exceptions, temporary repairs and switches.
    pub blocked: Categories,
}

#[derive(Default)]
pub struct Catalog(Vec<(Grant, &'static Asset)>);

impl Catalog {
    /// Fail closed on ambiguous configuration or an invalid embedded asset.
    pub fn new(grants: &[Grant]) -> Option<Self> {
        if grants.len() > 128 {
            return None;
        }
        let mut catalog = Self::default();
        for grant in grants {
            let asset = ASSETS.iter().find(|a| a.id == grant.asset)?;
            let url = web(grant.destination)?;
            if !asset.verified()
                || !valid_origin(grant.initiator)
                || !valid_origin(&format!("{}/", url.origin().ascii_serialization()))
                || url.fragment().is_some()
                || url.query().is_some()
                || url.path() == "/"
                || catalog.find(grant.initiator, grant.destination).is_some()
            {
                return None;
            }
            catalog.0.push((*grant, asset));
        }
        Some(catalog)
    }

    fn find(&self, origin: &str, url: &str) -> Option<&(Grant, &'static Asset)> {
        self.0
            .iter()
            .find(|(g, _)| g.initiator == origin && g.destination == url)
    }

    /// None always preserves the original decision. Never retry a block remotely.
    pub fn resolve(&self, r: Request<'_>) -> Option<&'static Asset> {
        if !r.active_top_level
            || !r.permitted
            || r.method != "GET"
            || r.redirected
            || r.integrity_present
        {
            return None;
        }
        let (grant, asset) = self.find(r.initiator, r.destination)?;
        let only = Categories {
            ads: grant.category == Category::Ads,
            trackers: grant.category == Category::Trackers,
        };
        (r.blocked == only && r.kind == asset.kind).then_some(*asset)
    }

    /// Withdraw this version across all sites immediately for subsequent resolutions.
    pub fn revoke(&mut self, id: &str) {
        self.0.retain(|(_, a)| a.id != id);
    }
}

#[test]
fn malformed_payloads_are_unusable() {
    for body in [&b""[..], &b"modified"[..], &[0; 4097]] {
        assert!(!Asset { body, ..ASSETS[0] }.verified());
    }
    assert!(ASSETS.iter().all(Asset::verified));
}
