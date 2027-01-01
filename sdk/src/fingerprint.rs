//! Session-local protection state. There is no persistent device identifier.
//! A browser context owns its session. Frames and workers borrow their
//! top-level owner's partition and origin, never a script-selected identifier.
use hmac::{Hmac, KeyInit, Mac};
use lorica::advanced::{GraphicsCapabilities, schemeful_site};
use sha2::Sha256;
use std::sync::OnceLock;
use zeroize::Zeroizing;

/// One owner per live profile or private browsing session. Drop on close.
/// A new owner for the same profile deliberately gets a fresh key.
pub struct Session {
    key: Zeroizing<[u8; 32]>,
    private: bool,
}

#[derive(Clone, Copy)]
pub struct Context<'a> {
    /// Nonempty opaque name unique within this profile, including the default partition.
    pub partition: &'a [u8],
    /// Canonical HTTP(S) origin serialized with a trailing slash.
    pub top_origin: &'a str,
    pub private: bool,
}

/// A host can request a surface only when it can enforce the decision across
/// every exposure path, including out-of-process frames and relevant workers.
#[derive(Clone, Copy, Default)]
pub struct Policy {
    pub requested: bool,
    pub site_exception: bool,
    pub documents_and_frames: bool,
    pub workers: bool,
}

impl Policy {
    pub fn enabled(self) -> bool {
        GraphicsCapabilities {
            documents_and_frames: self.documents_and_frames,
            worker_canvases: self.workers,
        }
        .hide_debug_renderer_info(self.requested && !self.site_exception)
    }
}

/// Distinct domains even for APIs backed by the same renderer. All equivalent
/// ways of reading one surface must use the same domain.
#[derive(Clone, Copy)]
pub enum Surface {
    Canvas,
    Graphics,
    Audio,
}

/// Opaque input for SDK transforms. No serialization, debug output, or access
/// to key bytes across the native ABI. Cannot outlive the session.
pub struct Scope<'a> {
    key: Zeroizing<[u8; 32]>,
    owner: &'a Session,
}

impl Scope<'_> {
    /// For checking inherited context, never for producing a public site ID.
    pub fn same_scope(&self, other: &Self) -> bool {
        std::ptr::eq(self.owner, other.owner) && self.key == other.key
    }
}

impl Session {
    pub fn new(private: bool) -> Result<Self, getrandom::Error> {
        let mut key = Zeroizing::new([0; 32]);
        getrandom::fill(key.as_mut())?;
        Ok(Self { key, private })
    }

    pub fn scope(
        &self,
        policy: Policy,
        context: Context<'_>,
        surface: Surface,
    ) -> Option<Scope<'_>> {
        if !policy.enabled()
            || context.private != self.private
            || context.partition.is_empty()
            || context.partition.len() > 4096
        {
            return None;
        }
        let site = schemeful_site(context.top_origin)?;
        let mut mac = Hmac::<Sha256>::new_from_slice(self.key.as_ref()).ok()?;
        mac.update(b"lorica/fingerprint/v1");
        mac.update(&[
            u8::from(self.private),
            match surface {
                Surface::Canvas => 1,
                Surface::Graphics => 2,
                Surface::Audio => 3,
            },
        ]);
        mac.update(&(context.partition.len() as u32).to_be_bytes());
        mac.update(context.partition);
        mac.update(site.as_bytes());
        Some(Scope {
            key: Zeroizing::new(mac.finalize().into_bytes().into()),
            owner: self,
        })
    }
}

/// Engines that expose WebGL support via a renderer startup flag cannot
/// safely vary this value per site. Freeze the first decision until restart.
/// This fixed omission needs no random key or site information.
#[unsafe(no_mangle)]
pub extern "C" fn lorica_webgl_startup(
    requested: bool,
    documents_and_frames: bool,
    workers: bool,
) -> bool {
    static HIDDEN: OnceLock<bool> = OnceLock::new();
    *HIDDEN.get_or_init(|| {
        Policy {
            requested,
            site_exception: false,
            documents_and_frames,
            workers,
        }
        .enabled()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_session_rotates_actual_key_material() {
        let derive = |private| {
            let session = Session::new(private).unwrap();
            session
                .scope(
                    Policy {
                        requested: true,
                        documents_and_frames: true,
                        workers: true,
                        ..Default::default()
                    },
                    Context {
                        top_origin: "https://site.test/",
                        partition: b"main",
                        private,
                    },
                    Surface::Graphics,
                )
                .unwrap()
                .key
        };
        assert!(derive(false) != derive(false));
        assert!(derive(true) != derive(true));
    }
}
