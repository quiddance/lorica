import base64
import json
import unittest
from pathlib import Path
from unittest.mock import patch

import publish


class Channel(unittest.TestCase):
    def test_truncation_and_stale_input(self):
        head = (b"[Adblock Plus 2.0]\n! Version: 200001010000\n! Title: EasyList\n"
                b"! timestamp\n! expiry\n! Commit: " + b"a" * 40 + b"\n")
        data = head + b" " * 2260000 + b"easylist_adult/adult_allowlist_popup.txt\n"
        publish.validate("EasyList", data, True)
        for candidate, correction in [(data, False), (data[:-100], True),
                                       (data.replace(b"Title: EasyList", b"Title: Other"), True)]:
            with self.assertRaises(ValueError):
                publish.validate("EasyList", candidate, correction)

    def test_current_pointer_is_binary_and_verified(self):
        wire = bytes(range(256))
        sha = publish.run("git", "hash-object", "--stdin", data=wire).decode().strip()
        blob = json.dumps({"sha": sha, "encoding": "base64",
                           "content": base64.encodebytes(wire).decode()})
        with patch.object(publish, "run", side_effect=[blob, sha.encode()]) as run, \
                patch.object(publish, "verify", return_value={"revision": 42}) as verify:
            self.assertEqual(publish.current_pointer(sha)["revision"], 42)
            self.assertEqual(run.call_args_list[0].args[-1], publish.REPO + "/git/blobs/" + sha)
            verify.assert_called_once_with(wire)
        with patch.object(publish, "run", side_effect=[blob, b"different"]):
            with self.assertRaisesRegex(ValueError, "pointer blob mismatch"):
                publish.current_pointer(sha)

    def test_correction_selects_only_numeric_tags(self):
        for value in ("main", "../latest", "0", "1?test"):
            with self.assertRaises(ValueError):
                publish.download(value)

    @patch.dict("os.environ", GITHUB_SHA="main-sha")
    @patch.object(Path, "read_bytes", return_value=b"candidate")
    @patch.object(publish, "verify", return_value={"revision": 2})
    @patch.object(publish, "download", return_value=b"incomplete")
    @patch.object(publish, "run", side_effect=[b"main-sha", json.dumps([]), b""])
    def test_mismatch_never_moves_pointer(self, run, *_):
        with self.assertRaisesRegex(ValueError, "download mismatch"):
            publish.promote()
        self.assertFalse(any("PUT" in c.args for c in run.call_args_list))

    @patch.dict("os.environ", GITHUB_SHA="main-sha")
    @patch.object(Path, "read_bytes", return_value=b"candidate")
    @patch.object(publish, "verify", return_value={"revision": 2})
    @patch.object(publish, "download", return_value=b"candidate")
    @patch.object(publish, "run", side_effect=[b"main-sha", b"[]", b"",
                                              b'{"sha":"blob"}', b'{"sha":"tree"}', OSError()])
    def test_interrupted_bootstrap_has_no_visible_ref(self, run, *_):
        with self.assertRaises(OSError):
            publish.promote()
        self.assertFalse(any(publish.REPO + "/git/refs" in c.args for c in run.call_args_list))

    def test_pack_receipts_and_italian_manifest(self):
        meta = {"sha": "a"*40, "commit": {"tree": {"sha": "b"*40}}}
        blob = publish.run("git", "hash-object", "--stdin", data=b"x"*11800).decode().strip()
        tree = {"sha": "b"*40, "truncated": False, "tree": [
            {"path": f"easylistitaly/easylistitaly_{section}.txt", "size": 11800, "type": "blob", "mode": "100644", "sha": blob}
            for section in publish.ITALY_SECTIONS]}
        with patch.object(publish, "upstream", side_effect=[
                json.dumps(meta), json.dumps(tree), *([b"x"*11800]*14)]):
            source = publish.regional("easylist-italy")
        self.assertEqual(publish.validate_pack("easylist-italy", source, False)["commit"], "a"*40)
        for bad in [source[:-50000], source.replace(b"Licenza", b"Changed"), source.replace(b"Italy", b"Other")]:
            with self.assertRaises(ValueError):
                publish.validate_pack("easylist-italy", bad, True)
        with patch.object(publish, "upstream", side_effect=[json.dumps(meta), json.dumps(tree), b"short"]):
            with self.assertRaises(ValueError):
                publish.regional("easylist-italy")

        with patch.object(publish, "upstream", side_effect=[json.dumps(meta), json.dumps(tree), b"z"*11800]):
            with self.assertRaisesRegex(ValueError, "Git blob"):
                publish.regional("easylist-italy")

    def test_cookie_checksum_and_age(self):
        import hashlib
        import base64
        body = ("[Adblock Plus 2.0]\n! Title: Easylist Cookie List\n! Last modified: 2000-01-01 00:00 UTC\n"
                "! License: http://creativecommons.org/licenses/by/3.0/\n" + "x"*910000 + "\n! International\n")
        checksum = base64.b64encode(hashlib.md5(body.encode(), usedforsecurity=False).digest()).decode().rstrip("=")
        data = body.replace("\n", f"\n! Checksum: {checksum}\n", 1).encode()
        publish.validate_pack("easylist-cookie", data, True)
        for bad, correction in [(data, False), (data[:-8], True), (data.replace(b"xx", b"xy", 1), True)]:
            with self.assertRaises(ValueError):
                publish.validate_pack("easylist-cookie", bad, correction)


    def test_reviewed_regional_manifests(self):
        for name, count in [("china", 1), ("dutch", 12), ("portuguese", 24), ("spanish", 24)]:
            pack = "easylist-" + name
            paths = publish.sections(pack)
            self.assertEqual(len(paths), count)
            self.assertEqual(len(set(paths)), count)
            self.assertTrue(all(p.startswith("easylist" + name) and p.endswith(".txt") for p in paths))
            self.assertIn(publish.AUTHORS[pack], publish.credits(pack))
        with self.assertRaises(ValueError):
            publish.sections("easylist-unknown")
