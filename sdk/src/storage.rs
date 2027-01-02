//! Ephemeral third-party stores. The host owns native permissions and supplies
//! a fresh memory-only handle whose Drop retires just that store.
use lorica::advanced::schemeful_site;
use std::{
    collections::{HashMap, HashSet},
    num::NonZeroU128,
};

pub type Document = NonZeroU128;
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub document: Document,
    pub top: &'a str,
    pub embedded: &'a str,
    pub private: bool,
}

/// Resolve for this exact document, origin and API immediately before access.
#[derive(Clone, Copy)]
pub enum Permission {
    Blocked,
    Partition,
    /// An existing native exception. Never grants new rights.
    Granted,
}

pub enum Action<'a, T> {
    Deny,
    Native,
    Temporary(&'a mut T),
}

#[derive(Hash, Eq, PartialEq)]
struct Key {
    site: String,
    origin: String,
}

struct Entry<T> {
    handle: T,
    owners: HashSet<Document>,
}

/// Own one per profile, native partition and browsing session.
pub struct Session<T> {
    private: bool,
    stores: HashMap<Key, Entry<T>>,
}

fn key(top: &str, origin: &str) -> Option<Key> {
    let site = schemeful_site(top)?;
    (schemeful_site(origin)? != site).then(|| Key {
        site,
        origin: origin.into(),
    })
}

impl<T> Session<T> {
    pub fn new(private: bool) -> Self {
        Self {
            private,
            stores: HashMap::new(),
        }
    }

    /// Only for active cross-site embeds. First-party and ambiguous calls are rejected.
    pub fn access(
        &mut self,
        context: Context<'_>,
        permission: Permission,
        create: impl FnOnce() -> Option<T>,
    ) -> Action<'_, T> {
        if context.private != self.private || matches!(permission, Permission::Blocked) {
            return Action::Deny;
        }
        let Some(key) = key(context.top, context.embedded) else {
            return Action::Deny;
        };
        if matches!(permission, Permission::Granted) {
            return Action::Native;
        }
        if !self.stores.contains_key(&key) && self.stores.len() >= 256 {
            return Action::Deny;
        }
        let entry = match self.stores.entry(key) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let Some(handle) = create() else {
                    return Action::Deny;
                };
                e.insert(Entry {
                    handle,
                    owners: HashSet::new(),
                })
            }
        };
        if entry.owners.len() >= 256 && !entry.owners.contains(&context.document) {
            return Action::Deny;
        }
        entry.owners.insert(context.document);
        Action::Temporary(&mut entry.handle)
    }

    /// A live owner can log out the shared pair. Ignore delayed events after close.
    pub fn forget(&mut self, context: Context<'_>) -> bool {
        let Some(k) = key(context.top, context.embedded) else {
            return false;
        };
        context.private == self.private
            && self
                .stores
                .get(&k)
                .is_some_and(|e| e.owners.contains(&context.document))
            && self.stores.remove(&k).is_some()
    }

    /// Trusted profile-level revocation, independent of any individual document.
    pub fn revoke(&mut self, top: &str, embedded: &str) -> bool {
        key(top, embedded).is_some_and(|k| self.stores.remove(&k).is_some())
    }

    /// On replacement, close or renderer loss, drop only the last owner's stores.
    pub fn close(&mut self, document: Document) {
        self.stores.retain(|_, e| {
            e.owners.remove(&document);
            !e.owners.is_empty()
        });
    }
}
