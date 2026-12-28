"""Prepare, verify and promote the two-list v1 channel. Run in a clean staging directory."""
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
CHANNEL = "list-channel"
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
               f"https://github.com/quiddance/lorica/releases/download/lists-v1-{revision}/lorica.bin")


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


def prepare(correction):
    revision = int(time.time())
    lists = {}
    if correction:
        previous = verify(download(correction))
        require(previous["schema"] == 1 and previous["revision"] == int(correction) < revision,
                "wrong recovery revision")
        lists = {item["id"]: item["text"].encode() for item in previous["lists"]}
        require(set(lists) == {"easylist", "easyprivacy"}, "wrong source set")
    receipts = {}
    args = []
    for title in SOURCES:
        name = title.lower()
        url = f"https://easylist.to/easylist/{name}.txt"
        data = lists[name] if correction else run(
            "curl", "-fsS", "--proto", "=https", "--max-time", "60",
            "--max-filesize", "3000000", "--retry", "3", url)
        receipts[name] = {"url": url, **validate(title, data, correction)}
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
        "EasyList and EasyPrivacy by [The EasyList authors](https://easylist.to/), "
        "unchanged under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). "
        "[Source terms](https://easylist.to/pages/licence.html)\n\n"
        + (f"Correction from revision {correction}.\n\n" if correction else "")
        + "\x60\x60\x60json\n" + json.dumps(receipts, indent=2) + "\n\x60\x60\x60\n")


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
        require(verify(base64.b64decode(current["content"]))["revision"] < revision, "stale sequence")
        old = ["-f", "sha=" + current["sha"]]
    tag = f"lists-v1-{revision}"
    run("gh", "release", "create", tag, "lorica.bin", "--target", head, "--prerelease",
        "--latest=false", "--title", f"Lorica lists {revision}", "--notes-file", "notes.md")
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
