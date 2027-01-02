//! A signed revision contains every selected source. A failed update leaves readers alone.
use crate::{Error, Filter, Snapshot, Source};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_AGE: u64 = 14 * 86400;
pub const INTERVAL: Duration = Duration::from_secs(6 * 3600);
pub const RETRY: Duration = Duration::from_secs(30 * 60);

pub const INDEX_LIMIT: usize = 4096;

/// The signed pointer binds an exact JSON payload to a numeric release.
/// The host constructs the URL. The index cannot name another origin.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    pub schema: u32,
    pub revision: u64,
    pub issued_at: u64,
    pub bytes: usize,
    pub sha256: [u8; 32],
}

pub(crate) fn fresh(issued_at: u64, now: u64) -> bool {
    issued_at <= now.saturating_add(300) && now.saturating_sub(issued_at) <= MAX_AGE
}

pub(crate) fn verified_json<T: serde::de::DeserializeOwned>(
    key: &VerifyingKey,
    bytes: &[u8],
) -> Result<(T, Signature), Error> {
    let (sig, body) = bytes.split_at_checked(64).ok_or(Error::Signature)?;
    let signature = Signature::try_from(sig).map_err(|_| Error::Signature)?;
    key.verify_strict(body, &signature)
        .map_err(|_| Error::Signature)?;
    let data = serde_json::from_slice(body).map_err(|_| Error::Bundle)?;
    Ok((data, signature))
}

/// Wire format is 64 bytes of detached Ed25519 signature followed by exact JSON bytes.
/// Use a dedicated signing key for this feed.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub schema: u32,
    pub revision: u64,
    pub issued_at: u64,
    pub lists: Vec<List>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    pub id: String,
    pub text: String,
}

impl Bundle {
    fn compile(&self, sources: &[Source<'_>]) -> Result<Snapshot, Error> {
        if self.schema != 1 || self.revision == 0 || self.lists.len() != sources.len() {
            return Err(Error::Bundle);
        }
        let mut inputs = Vec::new();
        for source in sources {
            let list = self
                .lists
                .iter()
                .find(|l| l.id == source.id)
                .ok_or(Error::Bundle)?;
            inputs.push((*source, list.text.as_str()));
        }
        let mut snapshot = Snapshot::bundled(inputs)?;
        snapshot.revision = self.revision;
        Ok(snapshot)
    }
}

/// Read through a bound even when the transport omits its length.
pub fn read_limited(reader: impl Read) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    reader.take(MAX_BYTES as u64 + 1).read_to_end(&mut data)?;
    if data.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(data)
}

/// Use a separate private directory per feed and selection. Do all disk and
/// transport work on a background thread. One writer owns both cache slots.
pub struct Updater<'a> {
    filter: &'a Filter,
    sources: &'a [Source<'a>],
    key: VerifyingKey,
    directory: PathBuf,
    _lock: File,
    current_slot: Option<usize>,
    _writer: std::sync::MutexGuard<'a, ()>,
}

impl<'a> Updater<'a> {
    /// Recheck both saved signatures on startup. Previously accepted lists remain
    /// usable offline even after the freshness window for new downloads closes.
    pub fn open(
        filter: &'a Filter,
        sources: &'a [Source<'a>],
        key: [u8; 32],
        directory: &Path,
    ) -> Result<Self, Error> {
        let writer = filter.writer.try_lock().map_err(|_| Error::Busy)?;
        let key = VerifyingKey::from_bytes(&key).map_err(|_| Error::Signature)?;
        if key.is_weak() {
            return Err(Error::Signature);
        }
        fs::create_dir_all(directory)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("writer.lock"))?;
        lock.try_lock().map_err(|err| match err {
            std::fs::TryLockError::WouldBlock => Error::Busy,
            std::fs::TryLockError::Error(e) => Error::Io(e),
        })?;
        let mut this = Self {
            filter,
            sources,
            key,
            directory: directory.to_owned(),
            _lock: lock,
            current_slot: None,
            _writer: writer,
        };
        for slot in 0..2 {
            let file = match File::open(this.path(slot)) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            let bytes = match read_limited(file) {
                Ok(bytes) => bytes,
                Err(Error::TooLarge) => continue,
                Err(err) => return Err(err),
            };
            let Ok((bundle, signature)) = this.decode::<Bundle>(&bytes) else {
                continue;
            };
            if filter.current().signature == Some(signature) {
                this.current_slot = Some(slot);
                continue;
            }
            if bundle.revision <= filter.current().revision() {
                continue;
            }
            if let Ok(mut next) = bundle.compile(sources) {
                next.signature = Some(signature);
                if filter.install(next) {
                    this.current_slot = Some(slot);
                }
            }
        }
        Ok(this)
    }

    fn path(&self, slot: usize) -> PathBuf {
        self.directory.join(format!("lists-{slot}.bin"))
    }

    fn decode<T: serde::de::DeserializeOwned>(
        &self,
        bytes: &[u8],
    ) -> Result<(T, Signature), Error> {
        if bytes.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        verified_json(&self.key, bytes)
    }

    /// Authenticate a bounded index before requesting a release. An unchanged
    /// revision costs one small request. Never install a payload before comparing
    /// its size, digest, sequence and issuance time with the signed index.
    pub fn refresh<E>(
        &mut self,
        pointer: &[u8],
        now: u64,
        fetch: impl FnOnce(u64) -> Result<Vec<u8>, E>,
    ) -> Result<bool, RefreshError<E>> {
        use RefreshError::{Transport, Update};
        if pointer.len() > INDEX_LIMIT {
            return Err(Update(Error::TooLarge));
        }
        let (index, _) = self.decode::<Index>(pointer).map_err(Update)?;
        if index.schema != 1
            || index.revision == 0
            || !(65..=MAX_BYTES).contains(&index.bytes)
            || !fresh(index.issued_at, now)
        {
            return Err(Update(Error::Bundle));
        }
        let current = self.filter.current().revision();
        if index.revision < current {
            return Err(Update(Error::Stale));
        }
        if index.revision == current {
            return Ok(false);
        }
        let wire = fetch(index.revision).map_err(Transport)?;
        if wire.len() != index.bytes || Sha256::digest(&wire[64..])[..] != index.sha256 {
            return Err(Update(Error::Bundle));
        }
        let signed = self.decode::<Bundle>(&wire).map_err(Update)?;
        if signed.0.revision != index.revision || signed.0.issued_at != index.issued_at {
            return Err(Update(Error::Bundle));
        }
        self.activate(&wire, now, signed).map_err(Update)
    }

    /// Returns false for an identical revision. Corrections must advance the counter.
    pub fn apply(&mut self, bytes: &[u8], now: u64) -> Result<bool, Error> {
        self.activate(bytes, now, self.decode(bytes)?)
    }

    fn activate(
        &mut self,
        bytes: &[u8],
        now: u64,
        (data, signature): (Bundle, Signature),
    ) -> Result<bool, Error> {
        if !fresh(data.issued_at, now) {
            return Err(Error::Bundle);
        }
        if self.filter.current().signature == Some(signature) {
            return Ok(false);
        }
        if data.revision <= self.filter.current().revision() {
            return Err(Error::Stale);
        }
        let mut next = data.compile(self.sources)?;
        next.signature = Some(signature);
        let slot = if self.current_slot == Some(0) { 1 } else { 0 };
        let pending = self.directory.join("pending.bin");
        // A pending file can survive a power loss. Never truncate through a symlink.
        match fs::remove_file(&pending) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        let mut file = File::create_new(&pending)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(pending, self.path(slot))?;
        if !self.filter.install(next) {
            return Err(Error::Stale);
        }
        self.current_slot = Some(slot);
        Ok(true)
    }

    /// Check immediately, then every six hours. Retry failures after 30 minutes.
    /// Return false from the wait callback to stop. Drop the updater to release both locks.
    pub fn run<E>(
        &mut self,
        mut fetch: impl FnMut() -> Result<Vec<u8>, E>,
        mut wait: impl FnMut(Duration, Result<bool, RefreshError<E>>) -> bool,
    ) {
        loop {
            let result = fetch().map_err(RefreshError::Transport).and_then(|bytes| {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                self.apply(&bytes, now).map_err(RefreshError::Update)
            });
            let delay = if result.is_ok() { INTERVAL } else { RETRY };
            if !wait(delay, result) {
                break;
            }
        }
    }
}

#[derive(Debug)]
pub enum RefreshError<E> {
    Transport(E),
    Update(Error),
}
