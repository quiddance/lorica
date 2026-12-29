//! Write a validated, unsigned bundle to stdout. Send it to an independent signer.
use lorica::{
    EASYLIST, EASYLIST_COOKIE, EASYLIST_GERMANY, EASYPRIVACY, FANBOY_ANNOYANCE, Snapshot,
    update::{Bundle, List, MAX_BYTES, read_limited},
};
use std::{
    env,
    fs::File,
    io::{self, Write},
    time::{SystemTime, UNIX_EPOCH},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let revision: u64 = args
        .next()
        .ok_or("expected revision and id=path pairs")?
        .parse()?;
    if revision == 0 {
        return Err("revision must be positive".into());
    }
    let mut lists = Vec::new();
    let mut sources = Vec::new();
    let mut remaining = MAX_BYTES - 64;
    for pair in args {
        let (id, path) = pair.split_once('=').ok_or("expected id=path")?;
        let source = [
            EASYLIST,
            EASYPRIVACY,
            EASYLIST_GERMANY,
            lorica::packs::EASYLIST_ITALY,
            FANBOY_ANNOYANCE,
            EASYLIST_COOKIE,
        ]
        .into_iter()
        .chain(lorica::packs::Pack::ALL.map(|pack| pack.source()))
        .find(|s| s.id == id)
        .ok_or("unknown source")?;
        let data = read_limited(File::open(path)?)?;
        remaining = remaining.checked_sub(data.len()).ok_or("input too large")?;
        let text = String::from_utf8(data)?;
        if !text.starts_with("[Adblock Plus ") {
            return Err("missing list header".into());
        }
        sources.push(source);
        lists.push(List {
            id: id.to_owned(),
            text,
        });
    }
    Snapshot::bundled(
        sources
            .into_iter()
            .zip(lists.iter().map(|l| l.text.as_str())),
    )?;
    let bundle = Bundle {
        schema: 1,
        revision,
        issued_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        lists,
    };
    let body = serde_json::to_vec(&bundle)?;
    if body.len() + 64 > MAX_BYTES {
        return Err("encoded bundle too large".into());
    }
    io::stdout().lock().write_all(&body)?;
    Ok(())
}
