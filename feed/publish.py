"""Prepare, verify and promote one selected v1 channel. Run in a clean staging directory."""
import base64
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ROOT / "target/release/examples"
REPO = "repos/quiddance/lorica"
# One isolated cache, immutable tag namespace and pointer per pack. An
# unrecognized dispatch must never fall through to the base publisher.
TERMS = "! Licence: https://easylist.to/pages/licence.html"
PACKS = {
    "easylist-china": ("EasyList China", "https://github.com/easylist/easylistchina",
                       494400, "The End", TERMS),
    "easylist-dutch": ("EasyList Dutch", "https://github.com/easylist/easylistdutch",
                       69300, "hide_whitelist.txt", TERMS),
    "easylist-portuguese": ("EasyList Portuguese", "https://github.com/easylist/easylistportuguese",
                            76000, "adult_allowlist_popup.txt", TERMS),
    "easylist-spanish": ("EasyList Spanish", "https://github.com/easylist/easylistspanish",
                         129000, "adult_allowlist_popup.txt", TERMS),
    "easylist-germany": ("EasyList Germany", "https://easylist.to/easylistgermany/easylistgermany.txt",
                         283985, "easylistgermany_allowlist_popup.txt", "! Licence: https://easylist.to/pages/licence.html"),
    "easylist-italy": ("EasyList Italy", "https://github.com/easylist/easylistitaly",
                       190719, "easylistitaly_allowlist_popup.txt", "! Licenza: https://easylist.to/pages/licence.html"),
    "easylist-cookie": ("Easylist Cookie List", "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
                        914904, "! International", "! License: http://creativecommons.org/licenses/by/3.0/"),
}
PACK = os.environ.get("LORICA_CHANNEL", "base")
if PACK != "base" and PACK not in PACKS:
    raise ValueError("unknown list channel")
CHANNEL = "list-channel" if PACK == "base" else "list-" + PACK
PREFIX = "lists-v1" if PACK == "base" else PACK + "-v1"
PATH = f"{REPO}/contents/v1.bin"
SOURCES = {
    "EasyList": ("[Adblock Plus 2.0]", 2260939, "easylist_adult/adult_allowlist_popup.txt"),
    "EasyPrivacy": ("[Adblock Plus 1.1]", 1536596, "---------- Anti-Adblock ----------"),
}


def run(*args, data=None):
    return subprocess.check_output(args, input=data)


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def verify(wire):
    require(64 < len(wire) <= 16 * 1024**2, "unexpected size")
    key = bytes.fromhex((ROOT / "feed/public.hex").read_text())
    Path("key.der").write_bytes(bytes.fromhex("302a300506032b6570032100") + key)
    Path("signature").write_bytes(wire[:64])
    Path("body").write_bytes(wire[64:])
    run("openssl", "pkeyutl", "-verify", "-pubin", "-keyform", "DER", "-rawin",
        "-inkey", "key.der", "-sigfile", "signature", "-in", "body")
    return json.loads(wire[64:])


def download(revision):
    require(re.fullmatch(r"[1-9][0-9]{0,18}", revision), "invalid revision")
    return run("curl", "-fsSL", "--proto", "=https", "--max-time", "90",
               "--max-filesize", "16777216", "--retry", "3",
               f"https://github.com/quiddance/lorica/releases/download/{PREFIX}-{revision}/lorica.bin")


def validate(title, data, correction):
    header, reference, ending = SOURCES[title]
    require(reference * 0.85 <= len(data) <= reference * 1.15, "size outside reviewed range")
    text = data.decode()
    lines = text.splitlines()
    require(lines[0] == header and lines[2] == "! Title: " + title, "unexpected source")
    require(ending in text[-4096:] and text.endswith("\n") and "\0" not in text, "incomplete source")
    require(re.fullmatch("! Commit: [0-9a-f]{40}", lines[5]), "missing commit")
    version = lines[1].removeprefix("! Version: ")
    require(re.fullmatch("[0-9]{12}", version), "bad version")
    stamp = datetime.strptime(version, "%Y%m%d%H%M").replace(tzinfo=timezone.utc)
    require(correction or -300 <= time.time() - stamp.timestamp() <= 4 * 86400, "stale source")
    return {"version": version, "commit": lines[5][10:], "bytes": len(data),
            "sha256": hashlib.sha256(data).hexdigest()}


ITALY_SECTIONS = (
    "general_block", "general_block_popup", "general_hide", "allowlist_general_hide",
    "adservers", "adservers_popup", "thirdparty", "thirdparty_popup", "specific_block",
    "specific_block_popup", "specific_hide", "allowlist", "allowlist_dimensions", "allowlist_popup",
)


def upstream(url):
    return run("curl", "-fsS", "--proto", "=https", "--max-time", "45",
               "--max-filesize", "3000000", "--retry", "3", url)


# Reviewed source paths only. Never interpret upstream include directives.
DUTCH = ("block_general", "block_third_party_server", "block_first_party_server",
         "block_third_party_resource", "block_first_party_resource", "block_third_party_popup",
         "block_first_party_popup", "block_third_party_whitelist", "block_first_party_whitelist",
         "hide_general", "hide_specific", "hide_whitelist")
IBERIAN = ("general_block", "general_block_dimensions", "general_block_popup", "general_hide",
           "allowlist_general_hide", "adservers", "adservers_popup", "thirdparty", "thirdparty_popup",
           "specific_block", "specific_block_popup", "specific_hide", "allowlist", "allowlist_dimensions",
           "allowlist_popup")
ADULT = ("adservers", "adservers_popup", "thirdparty", "thirdparty_popup", "specific_block",
         "specific_block_popup", "specific_hide", "allowlist", "allowlist_popup")
AUTHORS = {"easylist-italy": "The EasyList authors", "easylist-china": "John and Li",
           "easylist-dutch": "Famlam", "easylist-portuguese": "Felippe Santos",
           "easylist-spanish": "Felippe Santos"}


def sections(pack):
    repo = pack.replace("-", "")
    if pack == "easylist-china":
        return ["easylistchina.txt"]
    if pack == "easylist-dutch":
        return [f"{repo}/{name}.txt" for name in DUTCH]
    if pack == "easylist-italy":
        return [f"{repo}/{repo}_{name}.txt" for name in ITALY_SECTIONS]
    require(pack in ("easylist-spanish", "easylist-portuguese"), "unexpected source")
    return ([f"{repo}/{repo}_{name}.txt" for name in IBERIAN] +
            [f"{repo}_adult/adult_{name}.txt" for name in ADULT])


def regional(pack):
    title, url, _, _, terms = PACKS[pack]
    repo = pack.replace("-", "")
    api = f"https://api.github.com/repos/easylist/{repo}"
    meta = json.loads(upstream(api + "/commits/HEAD"))
    commit = meta["sha"]
    require(re.fullmatch("[0-9a-f]{40}", commit), "invalid source revision")
    version = datetime.now(timezone.utc).strftime("%Y%m%d%H%M")
    header = (f"[Adblock Plus 1.1]\n! Version: {version}\n! Title: {title}\n"
              f"! Homepage: {url}\n! Expires: 1 days\n! Commit: {commit}\n{terms}\n"
              f"! Compiled by Lorica from filters by {AUTHORS[pack]}.\n")
    tree_sha = meta["commit"]["tree"]["sha"]
    require(re.fullmatch("[0-9a-f]{40}", tree_sha), "bad tree")
    tree = json.loads(upstream(f"{api}/git/trees/{tree_sha}?recursive=1"))
    files = {e["path"]: e for e in tree["tree"] if e["type"] == "blob" and e["mode"] in ("100644", "100755")}
    require(not tree["truncated"] and tree["sha"] == tree_sha, "incomplete tree")
    parts = [header.encode()]
    for name in sections(pack):
        entry = files[name]
        data = upstream(f"https://raw.githubusercontent.com/easylist/{repo}/{commit}/{name}")
        require(len(data) == entry["size"] < 600000, "unexpected section size")
        require(run("git", "hash-object", "--stdin", data=data).decode().strip() == entry["sha"],
                "section differs from upstream Git blob")
        if pack == "easylist-china":
            require(data.startswith(b"[Adblock Plus 2.0]") and
                    b"! License: https://easylist.to/pages/licence.html" in data[:1024], "unexpected China header")
            data = data.split(b"\n", 1)[1]
        parts.extend([f"! {name}\n".encode(), data, b"\n"])
    return b"".join(parts)


def validate_pack(pack, data, correction):
    title, _, reference, ending, license_line = PACKS[pack]
    require(reference * 0.85 <= len(data) <= reference * 1.15, "size outside reviewed range")
    text = data.decode()
    lines = text.splitlines()
    cookie = pack == "easylist-cookie"
    require(lines[0] == ("[Adblock Plus 2.0]" if cookie else "[Adblock Plus 1.1]")
            and "! Title: " + title in lines[1:5] and license_line in lines[1:10], "unexpected pack or terms")
    require(ending in text[-12000:] and "\0" not in text, "incomplete pack")
    # The Cookie header includes a transport checksum. Signatures authenticate releases.
    if cookie:
        checksum = lines[1].removeprefix("! Checksum: ")
        body = re.sub(r"[\r\n]+", "\n", text.replace(lines[1] + "\n", "", 1))
        actual = base64.b64encode(hashlib.md5(body.encode(), usedforsecurity=False).digest()).decode().rstrip("=")
        require(lines[1].startswith("! Checksum: ") and actual == checksum, "wrong source checksum")
        identity = {"checksum": checksum}
    else:
        require(re.fullmatch("! Commit: [0-9a-f]{40}", lines[5]) and text.endswith("\n"), "missing commit")
        identity = {"commit": lines[5][10:]}
    if cookie:
        stamp = datetime.strptime(lines[3], "! Last modified: %Y-%m-%d %H:%M UTC")
    else:
        version = lines[1]
        stamp = datetime.strptime(version, "! Version: %Y%m%d%H%M")
    age = time.time() - stamp.replace(tzinfo=timezone.utc).timestamp()
    require(correction or -300 <= age <= (14 if cookie else 4) * 86400, "stale source")
    return {"version": stamp.strftime("%Y%m%d%H%M"), **identity, "bytes": len(data),
            "sha256": hashlib.sha256(data).hexdigest()}


def credits(pack):
    if pack == "easylist-cookie":
        return ("EasyList Cookie by [The EasyList authors and Fanboy](https://github.com/easylist/easylist), "
                "unchanged under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).")
    title = "EasyList and EasyPrivacy" if pack == "base" else PACKS[pack][0]
    if pack in AUTHORS:
        return (f"{title} by [{AUTHORS[pack]}]({PACKS[pack][1]}). "
                f"Compiled from {len(sections(pack))} reviewed source files with a Lorica header and separators "
                "under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). "
                "[Source terms](https://easylist.to/pages/licence.html)")
    change = "Unchanged"
    return (title + " by [The EasyList authors](https://easylist.to/), "
            + change + " under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). "
            "[Source terms](https://easylist.to/pages/licence.html)")


def prepare(correction):
    revision = int(time.time())
    sources = ({title.lower(): (title, f"https://easylist.to/easylist/{title.lower()}.txt") for title in SOURCES}
               if PACK == "base" else {PACK: PACKS[PACK][:2]})
    lists = {}
    if correction:
        previous = verify(download(correction))
        require(previous["schema"] == 1 and previous["revision"] == int(correction) < revision,
                "wrong recovery revision")
        lists = {item["id"]: item["text"].encode() for item in previous["lists"]}
        require(set(lists) == set(sources), "wrong source set")
    receipts = {}
    args = []
    for name, (title, url) in sources.items():
        data = lists[name] if correction else regional(name) if name in AUTHORS else upstream(url)
        info = validate(title, data, correction) if PACK == "base" else validate_pack(name, data, correction)
        receipts[name] = {"url": url, **info}
        Path(name + ".txt").write_bytes(data)
        args.append(f"{name}={name}.txt")
    body = run(TOOLS / "prepare", str(revision), *args)
    bundle = json.loads(body)
    for item in bundle["lists"]:
        data = item["text"].encode()
        receipt = receipts[item["id"]]
        require(len(data) == receipt["bytes"] and hashlib.sha256(data).hexdigest() == receipt["sha256"],
                "source bytes changed")
    index = {k: bundle[k] for k in ("schema", "revision", "issued_at")}
    index.update(bytes=len(body) + 64, sha256=list(hashlib.sha256(body).digest()))
    Path("lorica.json").write_bytes(body)
    Path("v1.json").write_text(json.dumps(index))
    Path("public.raw").write_bytes(bytes.fromhex((ROOT / "feed/public.hex").read_text()))
    Path("notes.md").write_text(
        credits(PACK) + "\n\n"
        + (f"Correction from revision {correction}.\n\n" if correction else "")
        + "\x60\x60\x60json\n" + json.dumps(receipts, indent=2) + "\n\x60\x60\x60\n")


def current_pointer(sha):
    # The Contents API can transcode a binary signature. Fetch the exact
    # Git blob named by the same SHA used for the conditional update.
    require(re.fullmatch("[0-9a-f]{40}", sha), "invalid pointer blob")
    blob = json.loads(run("gh", "api", REPO + "/git/blobs/" + sha))
    require(blob["sha"] == sha and blob["encoding"] == "base64", "unexpected pointer blob")
    wire = base64.b64decode(blob["content"])
    require(run("git", "hash-object", "--stdin", data=wire).decode().strip() == sha,
            "pointer blob mismatch")
    return verify(wire)


def promote():
    pointer = Path("v1.bin").read_bytes()
    revision = verify(pointer)["revision"]
    asset = Path("lorica.bin").read_bytes()
    require(verify(asset)["revision"] == revision, "revision mismatch")
    head = os.environ["GITHUB_SHA"]
    require(run("gh", "api", REPO + "/commits/main", "--jq", ".sha").decode().strip() == head,
            "run on current main")
    old = []
    branches = json.loads(run("gh", "api", REPO + "/git/matching-refs/heads/" + CHANNEL))
    if any(b["ref"] == "refs/heads/" + CHANNEL for b in branches):
        current = json.loads(run("gh", "api", PATH + "?ref=" + CHANNEL))
        require(current_pointer(current["sha"])["revision"] < revision, "stale sequence")
        old = ["-f", "sha=" + current["sha"]]
    tag = f"{PREFIX}-{revision}"
    run("gh", "release", "create", tag, "lorica.bin", "--target", head, "--prerelease",
        "--latest=false", "--title", f"Lorica {PACK} lists {revision}", "--notes-file", "notes.md")
    require(download(str(revision)) == asset, "public download mismatch")
    content = base64.b64encode(pointer).decode()
    message = f"Update list channel to {revision}"
    if old:
        run("gh", "api", "-X", "PUT", PATH, "-f", "branch=" + CHANNEL, *old,
            "-f", "message=" + message, "-f", "content=" + content)
    else:
        # Publish an orphan branch only after the complete first commit exists.
        blob = json.loads(run("gh", "api", REPO + "/git/blobs",
                              "-f", "encoding=base64", "-f", "content=" + content))
        entry = {"path": "v1.bin", "mode": "100644", "type": "blob", "sha": blob["sha"]}
        tree = json.loads(run("gh", "api", REPO + "/git/trees", "--input", "-",
                              data=json.dumps({"tree": [entry]}).encode()))
        root = {"message": message, "tree": tree["sha"], "parents": []}
        commit = json.loads(run("gh", "api", REPO + "/git/commits", "--input", "-",
                                data=json.dumps(root).encode()))
        run("gh", "api", REPO + "/git/refs", "-f", "ref=refs/heads/" + CHANNEL,
            "-f", "sha=" + commit["sha"])
    print(f"Published {revision}")


if __name__ == "__main__":
    if sys.argv[1:] == ["prepare"]:
        prepare(os.getenv("CORRECTION", ""))
    elif sys.argv[1:] == ["promote"]:
        promote()
    else:
        sys.exit("expected prepare or promote")
