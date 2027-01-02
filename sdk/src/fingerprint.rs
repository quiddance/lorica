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
#[repr(C)]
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
#[derive(Clone, Copy, PartialEq, Eq)]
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

static STARTUP: OnceLock<bool> = OnceLock::new();

/// Browser-side hooks on other sequences must not consult mutable preferences.
#[unsafe(no_mangle)]
pub extern "C" fn lorica_browser_signals_active() -> bool {
    STARTUP.get().copied().unwrap_or(false)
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
    *STARTUP.get_or_init(|| {
        Policy {
            requested,
            site_exception: false,
            documents_and_frames,
            workers,
        }
        .enabled()
    })
}

/// Browser-process owner. A binding is a temporary reference to one active
/// document, never a site identifier. Retire it on replacement or detachment.
pub struct BrowserSession {
    session: Session,
    bindings: std::collections::HashMap<u64, (Surface, Zeroizing<[u8; 32]>)>,
}

impl BrowserSession {
    pub fn new(private: bool) -> Result<Self, getrandom::Error> {
        Ok(Self {
            session: Session::new(private)?,
            bindings: Default::default(),
        })
    }

    pub fn bind(&mut self, policy: Policy, context: Context<'_>, surface: Surface) -> Option<u64> {
        use std::sync::atomic::{AtomicU64, Ordering};
        // Never recycle a stale reference, even across private session close.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let scope = self.session.scope(policy, context, surface)?;
        let id = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .ok()?;
        self.bindings.insert(id, (surface, scope.key));
        Some(id)
    }

    /// Derive public canvas rounding decisions from a live graphics binding.
    pub fn canvas_pattern(&self, binding: u64) -> Option<crate::canvas::CanvasPattern> {
        let (Surface::Graphics | Surface::Canvas, key) = self.bindings.get(&binding)? else {
            return None;
        };
        Self::rounding(key, b"lorica/canvas/rounding/v1").map(crate::canvas::CanvasPattern)
    }

    /// Use an audio-specific binding or the host's combined graphics binding.
    pub fn audio_pattern(&self, binding: u64) -> Option<crate::media::AudioPattern> {
        let (Surface::Graphics | Surface::Audio, key) = self.bindings.get(&binding)? else {
            return None;
        };
        Self::rounding(key, b"lorica/audio/rounding/v1").map(crate::media::AudioPattern)
    }

    fn rounding(key: &[u8; 32], domain: &[u8]) -> Option<u64> {
        let mut mac = Hmac::<Sha256>::new_from_slice(key).ok()?;
        mac.update(domain);
        let output = mac.finalize().into_bytes();
        let bits = u64::from_le_bytes(output[..8].try_into().ok()?);
        Some(bits.max(1))
    }

    pub fn retire(&mut self, binding: u64) {
        self.bindings.remove(&binding);
    }

    /// Compare only in the browser process. Clients may inherit a live
    /// document binding, but cannot supply their own origin or partition.
    pub fn same_scope(&self, first: u64, second: u64) -> bool {
        matches!((self.bindings.get(&first), self.bindings.get(&second)),
                 (Some(a), Some(b)) if a == b)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn lorica_session_open(private: bool) -> *mut BrowserSession {
    BrowserSession::new(private).map_or(std::ptr::null_mut(), |s| Box::into_raw(Box::new(s)))
}

/// # Safety
/// Pass the live result of open exactly once on the owning browser sequence, or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_session_close(session: *mut BrowserSession) {
    if !session.is_null() {
        drop(unsafe { Box::from_raw(session) });
    }
}

/// # Safety
/// Session access must be exclusive on the owning sequence. Origin is a
/// NUL-terminated canonical origin. Partition points to len readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_bind_graphics(
    session: *mut BrowserSession,
    private: bool,
    partition: *const u8,
    len: usize,
    origin: *const std::ffi::c_char,
    policy: Policy,
) -> u64 {
    let Some(owner) = (unsafe { session.as_mut() }) else {
        return 0;
    };
    if partition.is_null() || !(1..=4096).contains(&len) || origin.is_null() {
        return 0;
    }
    let Ok(top_origin) = (unsafe { std::ffi::CStr::from_ptr(origin) }).to_str() else {
        return 0;
    };
    let partition = unsafe { std::slice::from_raw_parts(partition, len) };
    owner
        .bind(
            policy,
            Context {
                partition,
                top_origin,
                private,
            },
            Surface::Graphics,
        )
        .unwrap_or(0)
}

/// # Safety
/// Pass a live, exclusively borrowed session on the owning sequence or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_retire_binding(session: *mut BrowserSession, binding: u64) {
    if let Some(owner) = unsafe { session.as_mut() } {
        owner.retire(binding);
    }
}

/// # Safety
/// Pass a live session on the owning sequence or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lorica_same_scope(session: *const BrowserSession, a: u64, b: u64) -> bool {
    unsafe { session.as_ref() }.is_some_and(|s| s.same_scope(a, b))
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
