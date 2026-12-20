# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Tests for buzztail_index.py: the RFC's example rebuilt byte for byte, one vector per refusal, and the hostile inputs.
The archive part (V5 and V6, from `ZIP_CASES` on) builds its hostile zips here from bytes.

The vectors are files in buzztail_index_vectors/ (see its README.md): this test is one reader of them, and
stack/buzztail will be another. Each vector runs twice, on trees in memory and on folders on disk.
"""
import contextlib
import hashlib
import io
import itertools
import json
import os
import random
import re
import stat
import string
import struct
import tempfile
import unittest
import zipfile
import zlib
from pathlib import Path

import buzztail_index as B

HERE = Path(__file__).resolve().parent
VECTORS = HERE / "buzztail_index_vectors"
SOURCE = (HERE / "buzztail_index.py").read_text(encoding="utf-8")
PATH = "packages/ht/http.json"


def read_tree(folder):
    """Every file below `folder`, as {path: bytes}, with the bytes exactly as stored."""
    found = {}
    for here, _, names in os.walk(folder):
        for name in names:
            path = Path(here) / name
            found[path.relative_to(folder).as_posix()] = path.read_bytes()
    return found


VALID = read_tree(VECTORS / "valid")
CASES = json.loads((VECTORS / "cases.json").read_text(encoding="utf-8"))
BUILDS = json.loads((VECTORS / "build.json").read_text(encoding="utf-8"))


def change_files(files, change):
    """`files` ({path: bytes or (bytes, executable)}) with a vector's `change` applied, as a new dict."""
    out = dict(files)
    for path, entry in change.items():
        if entry is None:
            out.pop(path, None)
            continue
        before = out.get(path, b"")
        before, executable = before if isinstance(before, tuple) else (before, False)
        if isinstance(entry, str):
            out[path] = entry.encode("utf-8")
        elif "symlink" in entry:
            out[path] = ("symlink", entry["symlink"])
        else:
            data = before
            if "append" in entry or "append_hex" in entry:
                piece = entry["append"].encode("utf-8") if "append" in entry else bytes.fromhex(entry["append_hex"])
                data = before + piece * entry.get("repeat", 1)
            out[path] = (data, entry.get("executable", executable))
    return out


def case_trees(case):
    old = change_files(VALID, case.get("old_change", {}))
    return old, change_files(old, case["change"])


def run_mem(case):
    old, new = case_trees(case)
    return run_case(case, B.MemTree(old), B.MemTree(new))


def write_disk(root, files):
    for path, content in files.items():
        target = Path(root) / path
        target.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(content, tuple) and content[0] == "symlink":
            os.symlink(content[1], target)
            continue
        data, executable = content if isinstance(content, tuple) else (content, False)
        target.write_bytes(data)
        if executable:
            target.chmod(target.stat().st_mode | stat.S_IXUSR)


def run_disk(case):
    old, new = case_trees(case)
    with tempfile.TemporaryDirectory() as tmp:
        write_disk(Path(tmp) / "old", old)
        write_disk(Path(tmp) / "new", new)
        try:
            trees = B.DirTree(Path(tmp) / "old"), B.DirTree(Path(tmp) / "new")
        except B.Stop as stop:  # a folder tree that cannot be read is refused as it is listed
            return stop.status, stop.code, stop.detail
        return run_case(case, *trees)


def run_case(case, old, new):
    """The (status, code) that the validator gives a vector's trees."""
    try:
        if case.get("command", "check") == "lint":
            verdict = B.lint(new)
        else:
            verdict = B.check(old, new, author=case["author"], approved=case.get("approved", []),
                              recent_new_names=case.get("recent_new_names"), author_login=case.get("author_login"))
    except B.Stop as stop:
        verdict = B.Verdict(stop.status, stop.code, stop.detail)
    return verdict.status, verdict.code, verdict.detail


def can_symlink():
    with tempfile.TemporaryDirectory() as tmp:
        try:
            os.symlink("x", Path(tmp) / "l")
        except (OSError, NotImplementedError):
            return False
    return True


def can_chmod():
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "f"
        path.write_bytes(b"")
        path.chmod(0o755)
        return bool(path.stat().st_mode & stat.S_IXUSR)


class Vectors(unittest.TestCase):
    def test_every_case_in_memory(self):
        for case in CASES:
            if case.get("needs") in ("symlink", "disk"):
                continue
            with self.subTest(case["id"]):
                status, code, detail = run_mem(case)
                self.assertEqual((status, code), (case["expect"]["status"], case["expect"].get("code", "")), detail)

    def test_every_case_on_disk(self):
        for case in CASES:
            needs = case.get("needs")
            if (needs == "symlink" and not can_symlink()) or (needs == "mode" and not can_chmod()):
                continue
            with self.subTest(case["id"]):
                status, code, detail = run_disk(case)
                self.assertEqual((status, code), (case["expect"]["status"], case["expect"].get("code", "")), detail)

    def test_every_code_has_a_vector(self):
        covered = {it["expect"].get("code") for it in CASES} | {it["expect"].get("code") for it in BUILDS}
        self.assertEqual(sorted(set(B.CODES) - covered), [])

    def test_every_code_is_in_the_table(self):
        used = set(re.findall(r'\b(?:refuse|hold)\(\s*"([a-z0-9-]+)"', SOURCE)) | set(re.findall(r'_Bad\(\s*"([a-z0-9-]+)"', SOURCE))
        used |= set(re.findall(r'_whole_number\(.*?, "([a-z0-9-]+)", "', SOURCE))
        self.assertEqual(sorted(used - set(B.CODES)), [])
        self.assertEqual(sorted(set(B.CODES) - used), [])

    def test_each_code_has_the_status_that_its_vectors_expect(self):
        for case in CASES:
            code = case["expect"].get("code")
            if code:
                self.assertEqual(B.CODES[code][1], case["expect"]["status"], case["id"])

    def test_the_vectors_have_unique_ids_and_are_ascii(self):
        ids = [it["id"] for it in CASES]
        self.assertEqual(len(ids), len(set(ids)))
        for name in ("cases.json", "build.json"):
            (VECTORS / name).read_bytes().decode("ascii")

    def test_the_valid_index_is_the_rfc_example(self):
        lines = VALID[PATH].split(b"\n")
        self.assertEqual(len(lines), 5)
        self.assertEqual([len(it) for it in lines[:4]], [58, 304, 304, 89])
        self.assertEqual(VALID["reserved.txt"], b"rattle\nbuzztail\nantt\n")

    def test_a_vector_changes_what_it_says(self):
        """A refusal vector that passes by chance would test nothing: it has to differ from the valid index."""
        for case in CASES:
            if case["id"] not in ("no-change-1", "lint-ok"):
                old, new = case_trees(case)
                self.assertNotEqual(old if case.get("command") != "lint" else VALID, new, case["id"])


class Builder(unittest.TestCase):
    def build(self, vector):
        text = vector["manifest_text"] if "manifest_text" in vector else json.dumps(vector["manifest"])
        return B.build_version(B.read_manifest(text), **vector["args"])

    def test_every_build_vector(self):
        for vector in BUILDS:
            with self.subTest(vector["id"]):
                if "line" in vector["expect"]:
                    self.assertEqual(self.build(vector), vector["expect"]["line"].encode("utf-8"))
                else:
                    with self.assertRaises(B.Stop) as caught:
                        self.build(vector)
                    self.assertEqual(caught.exception.code, vector["expect"]["code"])

    def test_the_rfc_example_lines_are_rebuilt_byte_for_byte(self):
        lines = VALID[PATH].split(b"\n")
        manifest = {"name": "http", "version": "0.1.0", "crates": {"http": {"path": "."}}, "requires": {"ascii": "0.2.0"}}
        args = dict(url="https://github.com/someone/http/releases/download/v0.1.0/http-0.1.0.zip", description="An HTTP/1.1 parser",
                    sha256="53d60abdb42fd37a50a40c2d55ec8ca1a9e049bb4301035c13eafb6fa31753bb", size=48211, license="Apache-2.0")
        self.assertEqual(B.build_version(manifest, **args), lines[1] + b"\n")
        args.update(url=args["url"].replace("0.1.0", "0.1.1"), size=48390,
                    sha256="b2bc88467c1dc2631530efd32d636ecca9c60eb32e458be6627638e58e6e7d86")
        self.assertEqual(B.build_version(dict(manifest, version="0.1.1"), **args), lines[2] + b"\n")
        self.assertEqual(B.build_owners([(1000001, "someone")]), lines[0] + b"\n")
        self.assertEqual(B.build_yank("0.1.0", "unsound contract of Request::parse, fixed in 0.1.1"), lines[3] + b"\n")
        self.assertEqual(B.build_unyank("0.1.0"), b'{"t":"unyank","vers":"0.1.0"}\n')

    def test_the_rfc_example_hashes_are_those_of_its_strings(self):
        import hashlib
        for vers, want in (("0.1.0", "53d60abd"), ("0.1.1", "b2bc8846")):
            self.assertTrue(hashlib.sha256(("http-%s example archive" % vers).encode()).hexdigest().startswith(want))

    def test_what_the_builder_writes_the_validator_accepts(self):
        """Over many forms of the same manifest: the line is canonical, so the validator takes it back as it is."""
        rng = random.Random(7)
        for _ in range(300):
            crates = {"http" + rng.choice(["", "_a", "_b", "_z9"]): {} for _ in range(rng.randint(1, 3))}
            requires = {rng.choice(["ascii", "zlib", "json", "a1b"]): "%d.%d.%d" % (rng.randint(0, 9), rng.randint(0, 99), rng.randint(0, 99))
                        for _ in range(rng.randint(0, 3))}
            manifest = {"name": "http", "version": "%d.%d.%d" % (rng.randint(0, 99), rng.randint(0, 99), rng.randint(0, 99)),
                        "crates": crates, "requires": requires}
            if rng.random() < 0.5:
                manifest["rattle"] = "%040x" % rng.getrandbits(160)
            line = B.build_version(manifest, url="https://example.org/a/b%d.zip" % rng.randint(0, 99), sha256="%064x" % rng.getrandbits(256),
                                   size=rng.randint(22, 32 << 20), license="MIT OR (Apache-2.0 WITH LLVM-exception)",
                                   description=rng.choice([None, "x", "\u00fc\u00df \"q\" \\ /"]))
            self.assertEqual(B.parse_line(line[:-1], "http", "line"), json.loads(line))
            self.assertTrue(line.endswith(b"\n") and line.count(b"\n") == 1)

    def test_the_cli_builds_the_line(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "buzztail.json"
            path.write_text(json.dumps({"name": "http", "version": "0.1.0", "crates": {"http": {"path": "."}}, "requires": {"ascii": "0.2.0"}}, indent=2) + "\n")
            out = io.BytesIO()
            text = io.TextIOWrapper(out, encoding="utf-8", newline="")
            with contextlib.redirect_stdout(text):
                text.buffer  # the CLI writes to sys.stdout.buffer
                code = B.main(["build", str(path), "--url", "https://github.com/someone/http/releases/download/v0.1.0/http-0.1.0.zip",
                               "--sha256", "53d60abdb42fd37a50a40c2d55ec8ca1a9e049bb4301035c13eafb6fa31753bb", "--size", "48211",
                               "--license", "Apache-2.0", "--description", "An HTTP/1.1 parser"])
            text.flush()
        self.assertEqual(code, 0)
        self.assertEqual(out.getvalue(), VALID[PATH].split(b"\n")[1] + b"\n")


class Hostile(unittest.TestCase):
    """Inputs built to hurt: each is refused with a reason from the table and never raises."""

    def verdict(self, tail, **kw):
        old = B.MemTree(VALID)
        new = B.MemTree(change_files(VALID, {PATH: {"append": tail}}))
        return B.check(old, new, author=kw.get("author", 1000001), approved=kw.get("approved", []), recent_new_names=0)

    def test_hostile_lines(self):
        lines = [
            b"", b"\n", b"\r\n", b"{", b"}", b"[", b"null\n", b"1\n", b'""\n', b"\xef\xbb\xbf" + b'{"t":"unyank","vers":"0.1.0"}\n',
            b"\xff\xfe\n", b"\x00\n", b'{"t":"unyank","vers":"0.1.0"}\x00\n', b'{"t":"unyank","vers":"0.1.0"}\r\n',
            b'{"t":"unyank","vers":"0.1.0"}{"t":"unyank","vers":"0.1.0"}\n', b"[" * 100000 + b"\n", b"{" * 100000 + b"\n",
            b'{"a":' * 5000 + b"\n", b'{"t":"unyank","vers":"' + b"9" * 5000 + b'"}\n', b'{"t":"unyank","vers":"0.1.0","x":' + b"1" * 5000 + b"}\n",
            b'{"t":"yank","vers":"0.1.1","reason":' + b"9" * 4300 + b"}\n", b'{"t":"yank","vers":"0.1.1","reason":1e999}\n',
            b'{"t":"yank","vers":"0.1.1","reason":-0}\n', b'{"t":"yank","vers":"0.1.1","reason":Infinity}\n',
            b'{"t":"yank","vers":"0.1.1","reason":"\\ud800\\udc00"}\n', b'{"t":"yank","vers":"0.1.1","reason":"\\udc00"}\n',
            b'{"t":"yank","vers":"0.1.1","reason":"\xed\xa0\x80"}\n', b'{"t":"yank","vers":"0.1.1","reason":"\xc0\x80"}\n',
            b'{"t":"unyank","vers":"0.1.0"}\n' + b"\n", b'\n{"t":"unyank","vers":"0.1.0"}\n', b'{"t":{"t":"x"}}\n', b'{"t":["unyank"]}\n',
            b'{"t":"yank","vers":["0.1.1"],"reason":"x"}\n', b'{"t":"yank","vers":{"a":1},"reason":"x"}\n', b'{"t":"yank","vers":null,"reason":"x"}\n',
            b'{"t":"owners","github":{"id":1}}\n', b'{"t":"owners","github":[[]]}\n', b'{"t":"owners","github":[{"id":true,"login":"a"}]}\n',
            b'{"t":"owners","github":[{"id":1,"login":"a"},{"id":2,"login":"A"}]}\n', b'{"t":"owners","github":[{"id":1,"login":"\xe2\x80\xae"}]}\n',
            b'{"t":"unyank","vers":"0.1.0"}' + b" " * 5000 + b"\n", b"x" * (1 << 21) + b"\n",
        ]
        for raw in lines:
            with self.subTest(raw[:60]):
                verdict = B.check(B.MemTree(VALID), B.MemTree(dict(VALID, **{PATH: VALID[PATH] + raw})), author=1000001, recent_new_names=0)
                self.assertEqual(verdict.status, "refuse")
                self.assertIn(verdict.code, B.CODES)
                self.assertTrue(verdict.detail.isascii() and "\n" not in verdict.detail and "\r" not in verdict.detail)

    def test_text_in_a_reason_cannot_carry_a_line_break_or_close_a_code_block(self):
        """The bot posts reasons into a pull request, in a fenced code block: a name or a field that the author chose
        is quoted and escaped, and has no backtick."""
        evil = 'x\\n::set-output name=a::b\\u202e\\"\\u0000'
        verdict = self.verdict('{"t":"yank","vers":"0.1.1","reason":"%s"}\n' % evil)
        self.assertEqual(verdict.code, "text-form")
        files = {"packages/ev/ev\u202eil.json": ASCII_FILE}
        verdict = B.check(B.MemTree(VALID), B.MemTree(dict(VALID, **files)), author=1000002, recent_new_names=0)
        self.assertEqual(verdict.code, "name-form")
        self.assertTrue(verdict.detail.isascii())
        self.assertNotIn("\u202e", verdict.detail)
        verdict = self.verdict('{"t":"unyank","vers":"0.1.0","```\\n@everyone":1}\n')
        self.assertEqual(verdict.code, "key-unknown")
        self.assertIn('"\\u0060\\u0060\\u0060\\n@everyone"', verdict.detail)
        self.assertNotIn("```", verdict.detail)

    def test_q_quotes_and_cuts(self):
        self.assertEqual(B.q("a\nb"), '"a\\nb"')
        self.assertEqual(B.q("x" * 100), '"' + "x" * 48 + '"...')
        self.assertEqual(B.q("\ud800"), '"\\ud800"')
        self.assertEqual(B.q("a`b"), '"a\\u0060b"')
        self.assertEqual(json.loads(B.q("a`b\\u0060")), "a`b\\u0060")
        self.assertEqual(B.q(None), '"None"')

    def test_the_depth_limit_is_not_the_recursion_limit(self):
        with self.assertRaises(B._Bad) as caught:
            B.loads("[" * 50000)
        self.assertEqual(caught.exception.code, "json-depth")

    def test_a_valid_description_of_many_scripts_is_taken(self):
        line = B.build_version({"name": "http", "version": "0.1.0", "crates": {"http": {}}}, url="https://example.org/x.zip", sha256="0" * 64,
                               size=100, license="MIT", description="\u00fc \u4e2d\u6587 \U0001f600")
        self.assertEqual(B.parse_line(line[:-1], "http", "x")["description"], "\u00fc \u4e2d\u6587 \U0001f600")

    def test_private_use_and_noncharacters_are_refused(self):
        for char in ("\ue000", "\U000f0000", "\ufffe", "\U0001ffff", "\u2028", "\u00ad", "\U000e0001", "\u061c"):
            with self.subTest(hex(ord(char))):
                with self.assertRaises(B.Stop) as caught:
                    B.build_yank("0.1.0", "a%sb" % char)
                self.assertEqual(caught.exception.code, "text-form")

    def test_numbers_of_other_scripts_are_no_digits(self):
        for text in ("\u0660.1.0", "\uff10.1.0", "0.1.\u0663", "0.1.0\n", "0.1.0 ", " 0.1.0"):
            with self.assertRaises(B.Stop):
                B.build_unyank(text)

    def test_the_sha_regex_does_not_take_a_trailing_newline(self):
        with self.assertRaises(B.Stop) as caught:
            B.build_version({"name": "http", "version": "0.1.0", "crates": {"http": {}}}, url="https://example.org/x.zip",
                            sha256="0" * 64 + "\n", size=100, license="MIT")
        self.assertEqual(caught.exception.code, "sha256-form")

    def test_the_limits(self):
        with self.assertRaises(B.Stop) as caught:  # a file one byte over
            B.parse_file(b"x" * (B.MOST_FILE + 1), "http", "f")
        self.assertEqual(caught.exception.code, "file-size")
        B.build_version({"name": "http", "version": "0.1.0", "crates": {"http": {}}}, url="https://example.org/x.zip", sha256="0" * 64,
                        size=32 << 20, license="MIT")  # exactly 32 MiB is allowed, as buzztail.bzl allows it
        B.build_version({"name": "http", "version": "0.1.0", "crates": {"http": {}}}, url="https://example.org/x.zip", sha256="0" * 64,
                        size=22, license="MIT", description="d" * 280)
        with self.assertRaises(B.Stop):
            B.build_version({"name": "http", "version": "0.1.0", "crates": {"http": {}}}, url="https://example.org/x.zip", sha256="0" * 64,
                            size=21, license="MIT")

    def test_a_line_of_exactly_4096_bytes_is_read_and_one_more_is_not(self):
        head = b'{"t":"yank","vers":"0.1.1","reason":"'
        for size, expected in ((4096, "text-form"), (4097, "record-size")):  # the first is past the size check
            line = head + b"a" * (size - len(head) - 2) + b'"}'
            self.assertEqual(len(line), size)
            with self.assertRaises(B.Stop) as caught:
                B.parse_line(line, "http", "x")
            self.assertEqual(caught.exception.code, expected)

    def test_the_tree_file_limit(self):
        old = B.MOST_TREE_FILES
        try:
            B.MOST_TREE_FILES = 3
            with tempfile.TemporaryDirectory() as tmp:
                for number in range(4):
                    (Path(tmp) / ("f%d" % number)).write_bytes(b"")
                with self.assertRaises(B.Stop) as caught:
                    B.DirTree(tmp)
                self.assertEqual(caught.exception.code, "tree-limit")
        finally:
            B.MOST_TREE_FILES = old

    def test_a_dot_git_folder_at_the_top_is_ignored_and_one_below_is_not(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / ".git").mkdir()
            (Path(tmp) / ".git" / "HEAD").write_bytes(b"x")
            (Path(tmp) / "packages").mkdir()
            (Path(tmp) / "packages" / ".git").write_bytes(b"x")
            self.assertEqual(sorted(B.DirTree(tmp).files), ["packages/.git"])

    @unittest.skipUnless(can_symlink(), "this machine makes no symbolic links")
    def test_a_link_is_never_followed(self):
        with tempfile.TemporaryDirectory() as tmp:
            outside = Path(tmp) / "outside"
            outside.mkdir()
            (outside / "secret").write_bytes(b"secret")
            (Path(tmp) / "tree").mkdir()
            os.symlink(outside, Path(tmp) / "tree" / "link")
            with self.assertRaises(B.Stop) as caught:
                B.DirTree(Path(tmp) / "tree")
            self.assertEqual(caught.exception.code, "tree-special")


ASCII_FILE = (b'{"t":"owners","github":[{"id":1000002,"login":"other"}]}\n')


class Names(unittest.TestCase):
    def test_the_confusable_key(self):
        self.assertEqual(B.confusable_key("rnodern"), B.confusable_key("modern"))
        self.assertEqual(B.confusable_key("m0dern"), B.confusable_key("modern"))
        self.assertEqual(B.confusable_key("buzztai1"), "buzztail")
        self.assertEqual(B.confusable_key("rrnn"), "rmn")
        self.assertEqual(B.confusable_key("http"), "http")

    def test_neighbors_are_the_names_one_edit_away(self):
        near = B._neighbors("http")
        for name in ("htp", "httpx", "xhttp", "httq", "htpt", "thtp", "ttp"):
            self.assertIn(name, near)
        for name in ("http", "ht", "hhttpp", "ahttpb"):
            self.assertNotIn(name, near)

    def test_every_windows_device_name_is_refused(self):
        for name in ("con", "prn", "aux", "nul", "com1", "com9", "lpt1", "com0"):
            with self.assertRaises(B.Stop) as caught:
                B.check_name(name, [], [])
            self.assertEqual(caught.exception.code, "name-reserved")

    def test_package_name_reads_a_path(self):
        self.assertEqual(B.package_name("packages/ht/http.json"), "http")
        for path in ("packages/xx/http.json", "packages/ht/Http.json", "packages/ht/http.txt", "packages/ht/http.json/x", "packages/h/http.json",
                     "packages/ht/../http.json", "packages//http.json", "packages/ht/.json", "x/ht/http.json", "packages/ht/http.JSON"):
            self.assertIsNone(B.package_name(path), path)


class Spdx(unittest.TestCase):
    def test_forms(self):
        for good in ("MIT", "Apache-2.0", "Apache-2.0 OR MIT", "MIT AND (Apache-2.0 OR BSD-3-Clause)", "GPL-2.0+", "Apache-2.0 WITH LLVM-exception",
                     "LicenseRef-mine", "DocumentRef-x:LicenseRef-y", "((MIT))", "MIT OR Apache-2.0 OR ISC"):
            self.assertTrue(B._spdx(good), good)
        for bad in ("", " ", "MIT ", " MIT", "MIT  OR ISC", "MIT or ISC", "MIT OR", "OR MIT", "(MIT", "MIT)", "()", "MIT OR()", "MIT AND AND ISC",
                    "MIT WITH", "MIT+ +", "Apache 2.0", "MIT,ISC", "(MIT)ISC", "(MIT)OR ISC", "MIT\n", "AND", "MIT WITH AND", "-MIT", "MIT/ISC",
                    "(" * 20 + "MIT" + ")" * 20, "LicenseRef-", "DocumentRef-x", "DocumentRef-x:foo"):
            self.assertFalse(B._spdx(bad), repr(bad))


class Command(unittest.TestCase):
    def run_cli(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            try:
                code = B.main(list(argv))
            except SystemExit as stop:
                code = stop.code
        return code, out.getvalue(), err.getvalue()

    def trees(self, change, tmp):
        old = Path(tmp) / "old"
        new = Path(tmp) / "new"
        write_disk(old, VALID)
        write_disk(new, change_files(VALID, change))
        return str(old), str(new)

    def test_exit_codes(self):
        with tempfile.TemporaryDirectory() as tmp:
            old, new = self.trees({PATH: {"append": '{"t":"unyank","vers":"0.1.0"}\n'}}, tmp)
            code, out, err = self.run_cli("check", old, new, "--author", "1000001")
            self.assertEqual((code, out.startswith("ok: "), err), (0, True, ""))
            self.assertEqual(self.run_cli("check", old, new, "--author", "7")[0], 1)
            code, out, _ = self.run_cli("check", old, new, "--author", "7", "--json")
            self.assertEqual(json.loads(out), {"status": "refuse", "code": "owner-author", "rule": "V3", "detail": json.loads(out)["detail"]})
            old, new = self.trees({PATH: {"append": B.build_owners([(1000001, "someone"), (1000002, "other")]).decode()}}, tmp)
            code, out, _ = self.run_cli("check", old, new, "--author", "1000001")
            self.assertEqual((code, out.split(":")[0]), (2, "hold owners-approval"))
            self.assertEqual(self.run_cli("check", old, new, "--author", "1000001", "--approved", "1000002")[0], 0)

    def test_unreadable_input_and_bad_arguments_are_no_verdict(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(self.run_cli("check", tmp + "/nope", tmp + "/nope2", "--author", "1")[0], 3)
            self.assertEqual(self.run_cli("check", tmp, tmp)[0], 3)
            self.assertEqual(self.run_cli("check", tmp, tmp, "--author", "-1")[0], 3)
            self.assertEqual(self.run_cli("check", tmp, tmp, "--author", "x")[0], 3)
            self.assertEqual(self.run_cli("nonsense")[0], 3)
            self.assertEqual(self.run_cli()[0], 3)
            self.assertEqual(self.run_cli("build", tmp + "/nope", "--url", "u", "--sha256", "s", "--size", "1", "--license", "MIT")[0], 3)

    def test_a_new_name_needs_the_count_of_recent_names(self):
        case = next(it for it in CASES if it["id"] == "accept-new-name")
        with tempfile.TemporaryDirectory() as tmp:
            old, new = self.trees(case["change"], tmp)
            self.assertEqual(self.run_cli("check", old, new, "--author", "1000002")[0], 3)
            self.assertEqual(self.run_cli("check", old, new, "--author", "1000002", "--recent-new-names", "0")[0], 0)
            self.assertEqual(self.run_cli("check", old, new, "--author", "1000002", "--recent-new-names", "3")[0], 1)
            self.assertEqual(self.run_cli("check", old, new, "--author", "1000002", "--recent-new-names", "0", "--author-login", "nobody")[0], 1)

    def test_a_bug_is_exit_4_and_no_traceback(self):
        original = B.check
        B.check = lambda *a, **k: 1 / 0
        try:
            with tempfile.TemporaryDirectory() as tmp:
                old, new = self.trees({PATH: {"append": '{"t":"unyank","vers":"0.1.0"}\n'}}, tmp)
                code, out, err = self.run_cli("check", old, new, "--author", "1")
        finally:
            B.check = original
        self.assertEqual((code, out), (4, ""))
        self.assertIn("internal error (ZeroDivisionError)", err)
        self.assertNotIn("Traceback", err)

    def test_lint_and_explain(self):
        code, out, _ = self.run_cli("lint", str(VECTORS / "valid"))
        self.assertEqual((code, out), (0, "ok: 1 packages, 2 versions\n"))
        code, out, _ = self.run_cli("--explain")
        self.assertEqual(code, 0)
        self.assertEqual(len(out.splitlines()), len(B.CODES))

    def test_build_refusal_goes_to_stderr_with_exit_1(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "m.json"
            path.write_text('{"name":"http","name":"x"}')
            code, out, err = self.run_cli("build", str(path), "--url", "https://example.org/x.zip", "--sha256", "0" * 64, "--size", "100", "--license", "MIT")
            self.assertEqual((code, out), (1, ""))
            self.assertTrue(err.startswith("refuse json-duplicate-key: "))


class Fuzz(unittest.TestCase):
    """A short, seeded run. The long runs of the review are not part of the test suite."""

    def test_random_mutations_are_taken_or_refused_with_a_known_reason(self):
        rng = random.Random(20261220)
        source = VALID[PATH]
        alphabet = b'{}[]":,\\ \n\r0123456789abcdefxyz.-+eE\xc3\xa4\xff'
        taken = 0
        for _ in range(3000):
            data = bytearray(source)
            for _ in range(rng.randint(1, 4)):
                where = rng.randrange(len(data) + 1)
                action = rng.randrange(4)
                if action == 0 and data:
                    del data[min(where, len(data) - 1)]
                elif action == 1:
                    data.insert(where, rng.choice(alphabet))
                elif action == 2 and data:
                    data[min(where, len(data) - 1)] = rng.choice(alphabet)
                else:
                    start = rng.randrange(len(data) + 1)
                    data[where:where] = data[start:start + rng.randint(0, 50)]
            try:
                state = B.parse_file(bytes(data), "http", "f")
            except B.Stop as stop:
                self.assertIn(stop.code, B.CODES)
                continue
            taken += 1
            self.assertEqual(b"".join(B.line_bytes(it) for it in state.records), bytes(data))
        self.assertGreater(taken, 0)


# ---------------------------------------------------------------------------------------------------------------------
# V5 and V6: hostile zips, built here from bytes (no archive is a file of this repository), and the good archive.

NAME, VERS = "larger", "0.1.0"
PREFIX = NAME + "-" + VERS
REGULAR = 0o100644 << 16
FOLDER = 0o040755 << 16 | 0x10
PACKAGES = HERE.parents[1] / "rattle" / "tests" / "packages"
MANIFEST = {"name": NAME, "version": VERS, "rattle": "347c7abccbaeb4e9160bfd1e9bba4b22986b2ebc",
            "crates": {"larger": {"path": "."}, "larger_again": {"path": "again", "deps": ["std", "larger"], "threads": 2, "const_eval": True}}}
LICENSE, URL = "Apache-2.0", "https://example.org/larger-0.1.0.zip"


def deflate(data, level=9):
    packer = zlib.compressobj(level, zlib.DEFLATED, -15)
    return packer.compress(data) + packer.flush()


def deflate_zeros(count):
    """(the deflate stream, its CRC-32) of `count` zero bytes, made in pieces: the stream is a few hundred KiB."""
    packer, out, crc, block = zlib.compressobj(9, zlib.DEFLATED, -15), bytearray(), 0, bytes(1 << 20)
    for _ in range(count >> 20):
        out += packer.compress(block)
        crc = zlib.crc32(block, crc)
    rest = bytes(count & ((1 << 20) - 1))
    return bytes(out) + packer.compress(rest) + packer.flush(), zlib.crc32(rest, crc)


def entry(name, data=b"", **kw):
    """The description of one entry for `zip_bytes`. Every field can be set to a wrong value: `crc`, `csize`, `usize`
    (what the central directory says), `local_*` (what the local header says), `packed` (the stored bytes)."""
    base = dict(name=name, data=data, method=0, attr=REGULAR, flags=0, made=(3 << 8) | 20, needed=20, extra=b"", local_extra=b"",
                comment=b"", time=0, date=0x21, descriptor=None, gap=b"")
    base.update(kw)
    return base


def zip_bytes(entries, *, comment=b"", before=b"", after=b"", end=None, relative=False, central_gap=b"", reverse=False, between=b""):
    """A zip, byte by byte, as a writer that does what it is told. `end` overrides the fields of the end record."""
    out = bytearray(before)
    central, pieces = bytearray(), []
    for item in entries:
        name = item["name"].encode("latin-1") if isinstance(item["name"], str) else item["name"]
        data = item["data"]
        packed = item["packed"] if "packed" in item else (deflate(data) if item["method"] == 8 else data)
        crc, csize, usize = item.get("crc", zlib.crc32(data)), item.get("csize", len(packed)), item.get("usize", len(data))
        flags = item["flags"] | (8 if item["descriptor"] else 0)
        local = dict(name=name, crc=crc, csize=csize, usize=usize, flags=flags, method=item["method"], time=item["time"], date=item["date"])
        for key in list(local):
            local[key] = item.get("local_" + key, local[key])
        if item["descriptor"]:
            local.update(crc=item.get("local_crc", 0), csize=item.get("local_csize", 0), usize=item.get("local_usize", 0))
        offset = item.get("offset", len(out) - (len(before) if relative else 0))
        out += struct.pack("<4sHHHHHIIIHH", b"PK\x03\x04", item.get("local_needed", item["needed"]), local["flags"], local["method"],
                           local["time"], local["date"],
                           local["crc"], local["csize"], local["usize"], len(local["name"]), len(item["local_extra"]))
        out += local["name"] + item["local_extra"] + packed + item["gap"]
        if item["descriptor"]:
            out += (b"PK\x07\x08" if item["descriptor"] == "sig" else b"") + struct.pack(
                "<III", item.get("desc_crc", crc), item.get("desc_csize", csize), item.get("desc_usize", usize))
        piece = struct.pack("<4sHHHHHHIIIHHHHHII", b"PK\x01\x02", item["made"], item["needed"], flags, item["method"], item["time"],
                            item["date"], crc, csize, usize, len(name), len(item["extra"]), len(item["comment"]), 0, 0, item["attr"], offset)
        pieces.append(piece + name + item["extra"] + item["comment"])
        central += pieces[-1]
    directory = len(out) - (len(before) if relative else 0)
    out += central_gap
    if reverse:
        central = b"".join(reversed(pieces))
    fields = dict(disk=0, directory_disk=0, here=len(entries), total=len(entries), size=len(central), offset=directory, comment=len(comment))
    fields.update(end or {})
    out += central + between + struct.pack("<4sHHHHIIH", b"PK\x05\x06", fields["disk"], fields["directory_disk"], fields["here"], fields["total"],
                                 fields["size"], fields["offset"], fields["comment"]) + comment + after
    return bytes(out)


def manifest_bytes(manifest=MANIFEST):
    return json.dumps(manifest, indent=2).encode("utf-8") + b"\n"


def base(extra=(), method=0, manifest=None):
    return [entry(PREFIX + "/buzztail.json", manifest if manifest is not None else manifest_bytes(), method=method),
            entry(PREFIX + "/src/lib.rt", b"fn main() {}\n", method=method)] + list(extra)


def record_for(data, manifest=MANIFEST, **kw):
    """The record that the builder makes from `manifest` for these bytes (a dict, keys in order)."""
    args = dict(url=URL, sha256=hashlib.sha256(data).hexdigest(), size=max(len(data), 22), license=LICENSE)
    args.update(kw)
    return json.loads(B.build_version(manifest, **args))


def check(data, record=None, name=NAME, vers=VERS):
    return B.check_archive(data, name, vers, record if record is not None else record_for(data))


def refusal(test, data, code, record=None):
    """`data` is refused with `code`, and the reason is one line of ASCII."""
    with test.assertRaises(B.Stop) as caught:
        check(data, record)
    stop = caught.exception
    test.assertEqual((stop.status, stop.code), ("refuse", code), stop.detail)
    test.assertTrue(stop.detail.isascii() and "\n" not in stop.detail and "\r" not in stop.detail and "```" not in stop.detail, stop.detail)
    test.assertTrue(code in B.ARCHIVE_CODES or code in B.CODES)
    return stop


def pack_like_check_sh(folder, top=PREFIX, compression=zipfile.ZIP_STORED, directories=False):
    """The archive of a package folder as `rattle/tests/packages/check.sh` makes it (stored, files only), or as
    `buzztail pack` does (deflated, manifest first)."""
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", compression) as z:
        for here, dirs, files in os.walk(folder):
            for name in sorted(dirs + files):
                path = os.path.join(here, name)
                inside = top + "/" + os.path.relpath(path, folder).replace(os.sep, "/")
                if os.path.isfile(path):
                    z.write(path, inside)
                elif directories and os.path.isdir(path):
                    z.write(path, inside + "/")
    return buffer.getvalue()


class CountingZlib:
    """Stands in for `zlib` in the module, and counts the bytes that were inflated."""

    error = zlib.error
    crc32 = staticmethod(zlib.crc32)

    def __init__(self):
        self.inflated = 0

    def decompressobj(self, *args):
        outer, real = self, zlib.decompressobj(*args)

        class Counting:
            def decompress(self, data, max_length=0):
                out = real.decompress(data, max_length)
                outer.inflated += len(out)
                return out

            def __getattr__(self, name):
                return getattr(real, name)

        return Counting()


ZEROS = {}


def zeros(count):
    if count not in ZEROS:
        ZEROS[count] = deflate_zeros(count)
    return ZEROS[count]


def bomb_entries(count, usize=None, extra=()):
    packed, crc = zeros(count)
    return base([entry(PREFIX + "/zeros", b"", method=8, packed=packed, crc=crc, usize=usize if usize is not None else count)] + list(extra))


def junk_entries():
    """One entry with a name that the case sets: the rest is a package that is fine."""
    return lambda name, **kw: zip_bytes(base([entry(name, b"x", **kw)]))


def swapped(record):
    items = list(record.items())
    items[2], items[3] = items[3], items[2]
    return dict(items)


def with_manifest(text):
    return zip_bytes(base(manifest=text))


def hidden_directory_entry():
    """A third entry in the central directory that the end record does not count: a second name for the bytes of the
    first entry. A reader that walks the directory to its end sees it, and one that counts does not."""
    data = zip_bytes(base())
    end = len(data) - 22
    signature, disk, directory_disk, here, total, size, offset, comment = struct.unpack_from("<4sHHHHIIH", data, end)
    name = (PREFIX + "/buzztail.json").encode()
    first = data[offset:offset + 46 + len(name)]
    assert first[46:] == name
    hidden = first[:46] + (PREFIX + "/hidden-a.json").encode()
    assert len(hidden) == len(first)
    return data[:end] + hidden + struct.pack("<4sHHHHIIH", signature, disk, directory_disk, here, total, size + len(hidden), offset, comment)


# (id, the code that has to refuse it, how it is made: bytes, or (bytes, record)).
def zip_cases():
    good = zip_bytes(base())
    two = base([entry(PREFIX + "/src/two.rt", b"fn two() {}\n")])
    cases = [
        # The end record and the central directory.
        ("cut-short", "zip-structure", lambda: good[:-10]),
        ("a-comment", "zip-structure", lambda: zip_bytes(base(), comment=b"hello")),
        ("bytes-after", "zip-structure", lambda: zip_bytes(base(), after=b"\x00")),
        ("bytes-before-with-true-offsets", "zip-layout", lambda: zip_bytes(base(), before=b"MZjunk")),
        ("bytes-before-with-relative-offsets", "zip-structure", lambda: zip_bytes(base(), before=b"MZjunk", relative=True)),
        ("a-gap-before-the-directory", "zip-structure", lambda: zip_bytes(base(), central_gap=b"padding")),
        ("directory-offset-wrong", "zip-structure", lambda: zip_bytes(base(), end=dict(offset=3))),
        ("directory-size-wrong", "zip-structure", lambda: zip_bytes(base(), end=dict(size=5))),
        ("more-entries-than-there-are", "zip-structure", lambda: zip_bytes(base(), end=dict(total=3, here=3))),
        ("fewer-entries-than-there-are", "zip-structure", lambda: zip_bytes(base(), end=dict(total=1, here=1))),
        ("a-directory-entry-that-is-not-counted", "zip-structure", hidden_directory_entry),
        ("a-comment-length-with-no-comment", "zip-structure", lambda: zip_bytes(base(), end=dict(comment=5))),
        ("directory-signature", "zip-structure", lambda: good.replace(b"PK\x01\x02", b"PK\x01\x03", 1)),
        ("local-signature", "zip-structure", lambda: good.replace(b"PK\x03\x04", b"PK\x03\x05", 1)),
        ("no-entry", "zip-entries", lambda: zip_bytes([])),
        ("10001-entries", "zip-entries", lambda: zip_bytes([entry(PREFIX + "/f%d" % i) for i in range(10001)])),
        ("a-comment-of-an-entry-past-the-end", "zip-structure",
         lambda: zip_bytes([entry(PREFIX + "/buzztail.json", manifest_bytes(), comment=b"x" * 40)]).replace(
            struct.pack("<H", 40) + b"\x00\x00\x00\x00", struct.pack("<H", 60000) + b"\x00\x00\x00\x00", 1)),
        # Things that are not taken.
        ("zip64-end-record", "zip-feature", lambda: zip_bytes(base(), end=dict(total=0xFFFF, here=0xFFFF))),
        ("zip64-directory-offset", "zip-feature", lambda: zip_bytes(base(), end=dict(offset=0xFFFFFFFF))),
        ("zip64-locator", "zip-feature", lambda: zip_bytes(base(), between=b"PK\x06\x07" + bytes(16))),
        ("zip64-extra", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/z", b"x", extra=struct.pack("<HH", 1, 8) + bytes(8))]))),
        ("zip64-sizes", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/z", b"x", csize=0xFFFFFFFF, usize=0xFFFFFFFF, needed=45)]))),
        ("version-needed-45", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/z", b"x", needed=45)]))),
        ("several-disks", "zip-feature", lambda: zip_bytes(base(), end=dict(disk=1))),
        ("several-disks-directory", "zip-feature", lambda: zip_bytes(base(), end=dict(directory_disk=1))),
        ("entries-on-this-disk-differ", "zip-feature", lambda: zip_bytes(base(), end=dict(here=1))),
        ("encrypted", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", flags=1)]))),
        ("strong-encryption", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", flags=0x40)]))),
        ("a-flag-that-is-not-taken", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", flags=0x2000)]))),
        ("bzip2", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", method=12)]))),
        ("lzma", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", method=14)]))),
        ("deflate64", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", method=9)]))),
        ("aes", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", method=99, extra=struct.pack("<HH", 0x9901, 7) + bytes(7))]))),
        ("unicode-path-extra", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", extra=struct.pack("<HH", 0x7075, 5) + bytes(5))]))),
        ("local-unicode-path-extra", "zip-feature", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", local_extra=struct.pack("<HH", 0x7075, 5) + bytes(5))]))),
        ("extra-cut-short", "zip-structure", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", extra=b"\x55\x54\x05")]))),
        ("extra-longer-than-itself", "zip-structure", lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", extra=struct.pack("<HH", 0x5455, 9) + bytes(2))]))),
        ("local-extra-longer-than-itself", "zip-structure",
         lambda: zip_bytes(base([entry(PREFIX + "/s", b"x", local_extra=struct.pack("<HH", 0x5455, 9) + bytes(2))]))),
        # Names.
        ("duplicate-name", "zip-name-duplicate", lambda: zip_bytes(base([entry(PREFIX + "/src/lib.rt", b"other")]))),
        ("duplicate-after-case-folding", "zip-name-duplicate", lambda: zip_bytes(base([entry(PREFIX + "/SRC/LIB.rt", b"other")]))),
        ("a-folder-and-a-file-of-one-name", "zip-name-duplicate",
         lambda: zip_bytes(base([entry(PREFIX + "/src/", b"", attr=0o040755 << 16 | 0x10, method=0), entry(PREFIX + "/SRC", b"x")]))),
        ("a-file-that-is-a-folder-too", "zip-name-conflict", lambda: zip_bytes(base([entry(PREFIX + "/src/lib.rt/deep", b"x")]))),
        ("a-file-that-is-a-folder-too-in-other-case", "zip-name-conflict", lambda: zip_bytes(base([entry(PREFIX + "/SRC/LIB.RT/deep", b"x")]))),
        ("dotdot-first", "zip-name-dots", lambda: zip_bytes(base([entry("../x", b"x")]))),
        ("dotdot-inside", "zip-name-dots", lambda: zip_bytes(base([entry(PREFIX + "/../x", b"x")]))),
        ("dotdot-deep", "zip-name-dots", lambda: zip_bytes(base([entry(PREFIX + "/a/b/../../../x", b"x")]))),
        ("dotdot-last", "zip-name-dots", lambda: zip_bytes(base([entry(PREFIX + "/a/..", b"x")]))),
        ("dot-part", "zip-name-dots", lambda: zip_bytes(base([entry(PREFIX + "/./x", b"x")]))),
        ("empty-part", "zip-name-dots", lambda: zip_bytes(base([entry(PREFIX + "//x", b"x")]))),
        ("trailing-dot", "zip-name-dots", lambda: zip_bytes(base([entry(PREFIX + "/x.", b"x")]))),
        ("trailing-space", "zip-name-dots", lambda: zip_bytes(base([entry(PREFIX + "/x ", b"x")]))),
        ("leading-slash", "zip-name-absolute", lambda: zip_bytes(base([entry("/" + PREFIX + "/x", b"x")]))),
        ("absolute-path", "zip-name-absolute", lambda: zip_bytes(base([entry("/etc/passwd", b"x")]))),
        ("backslash", "zip-name-backslash", lambda: zip_bytes(base([entry(PREFIX + "\\x", b"x")]))),
        ("backslash-dotdot", "zip-name-backslash", lambda: zip_bytes(base([entry(PREFIX + "/..\\..\\x", b"x")]))),
        ("windows-drive", "zip-name-prefix", lambda: zip_bytes(base([entry("C:/x", b"x")]))),
        ("another-top-folder", "zip-name-prefix", lambda: zip_bytes(base([entry("other-0.1.0/x", b"x")]))),
        ("no-top-folder", "zip-name-prefix", lambda: zip_bytes(base([entry("x", b"x")]))),
        ("the-folder-name-as-a-file", "zip-name-prefix", lambda: zip_bytes(base([entry(PREFIX, b"x")]))),
        ("prefix-in-another-case", "zip-name-prefix", lambda: zip_bytes(base([entry("Larger-0.1.0/x", b"x")]))),
        ("prefix-without-the-slash", "zip-name-prefix", lambda: zip_bytes(base([entry(PREFIX + "x/y", b"x")]))),
        ("another-version", "zip-name-prefix", lambda: zip_bytes(base([entry("larger-0.1.1/x", b"x")]))),
        ("empty-name", "zip-name-form", lambda: zip_bytes(base([entry(b"", b"x")]))),
        ("long-name", "zip-name-form", lambda: zip_bytes(base([entry(PREFIX + "/" + "a" * 1100, b"x")]))),
        ("nul-in-name", "zip-name-form", lambda: zip_bytes(base([entry(PREFIX + "/a\x00b", b"x")]))),
        ("newline-in-name", "zip-name-form", lambda: zip_bytes(base([entry(PREFIX + "/a\nb", b"x")]))),
        ("del-in-name", "zip-name-form", lambda: zip_bytes(base([entry(PREFIX + "/a\x7fb", b"x")]))),
        ("utf8-name", "zip-name-form", lambda: zip_bytes(base([entry((PREFIX + "/caf\u00e9").encode("utf-8"), b"x", flags=0x800)]))),
        ("cp437-name", "zip-name-form", lambda: zip_bytes(base([entry(PREFIX.encode() + b"/caf\x82", b"x")]))),
        ("bidi-name", "zip-name-form", lambda: zip_bytes(base([entry((PREFIX + "/a\u202eb").encode("utf-8"), b"x", flags=0x800)]))),
        # Links and special files.
        ("symlink", "zip-symlink", lambda: zip_bytes(base([entry(PREFIX + "/src/link.rt", b"lib.rt", attr=0o120777 << 16)]))),
        ("symlink-to-outside", "zip-symlink", lambda: zip_bytes(base([entry(PREFIX + "/src/link.rt", b"../../../../etc/hostname", attr=0o120777 << 16)]))),
        ("symlink-from-windows-host", "zip-symlink", lambda: zip_bytes(base([entry(PREFIX + "/src/link.rt", b"x", attr=0o120777 << 16, made=20)]))),
        ("symlink-from-mac-host", "zip-symlink", lambda: zip_bytes(base([entry(PREFIX + "/src/link.rt", b"x", attr=0o120777 << 16, made=(19 << 8) | 20)]))),
        ("symlink-deflated", "zip-symlink", lambda: zip_bytes(base([entry(PREFIX + "/src/link.rt", b"lib.rt", attr=0o120777 << 16, method=8)]))),
        ("symlink-to-a-folder", "zip-symlink", lambda: zip_bytes(base([entry(PREFIX + "/src/more", b"../specs", attr=0o120755 << 16 | 0x10)]))),
        ("fifo", "zip-special", lambda: zip_bytes(base([entry(PREFIX + "/pipe", b"", attr=0o010644 << 16)]))),
        ("character-device", "zip-special", lambda: zip_bytes(base([entry(PREFIX + "/null", b"", attr=0o020666 << 16)]))),
        ("socket", "zip-special", lambda: zip_bytes(base([entry(PREFIX + "/sock", b"", attr=0o140755 << 16)]))),
        ("folder-name-with-a-file-mode", "zip-special", lambda: zip_bytes(base([entry(PREFIX + "/dir/", b"", attr=REGULAR)]))),
        ("file-name-with-a-folder-mode", "zip-special", lambda: zip_bytes(base([entry(PREFIX + "/dir", b"x", attr=0o040755 << 16)]))),
        ("file-with-the-dos-folder-bit", "zip-special", lambda: zip_bytes(base([entry(PREFIX + "/dir", b"x", attr=REGULAR | 0x10)]))),
        ("a-folder-with-data", "zip-special", lambda: zip_bytes(base([entry(PREFIX + "/dir/", b"x", attr=0o040755 << 16 | 0x10)]))),
        # Local headers.
        ("local-name-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_name=(PREFIX + "/b.rt").encode())]))),
        ("local-name-is-dotdot", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_name=b"../../a.rt")]))),
        ("local-name-in-another-case", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_name=(PREFIX + "/A.rt").encode())]))),
        ("local-crc-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_crc=1)]))),
        ("local-compressed-size-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"xy", local_csize=1)]))),
        ("local-size-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"xy", local_usize=1)]))),
        ("local-method-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_method=8)]))),
        ("local-flags-differ", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_flags=0x800)]))),
        ("local-time-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_time=5)]))),
        ("local-date-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_date=5)]))),
        ("descriptor-crc-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", descriptor="sig", desc_crc=7)]))),
        ("descriptor-size-differs", "zip-local-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", descriptor="nosig", desc_usize=99)]))),
        ("descriptor-missing", "zip-local-mismatch",
         lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"x", descriptor="sig")])).replace(b"PK\x07\x08", b"PK\x07\x09", 1)),
        ("descriptor-with-sizes-in-the-local-header-that-lie", "zip-local-mismatch",
         lambda: zip_bytes(base([entry(PREFIX + "/a.rt", b"xy", descriptor="sig", local_usize=1)]))),
        ("two-entries-at-one-offset", "zip-layout", lambda: zip_bytes(base([entry(PREFIX + "/other.rt", b"x", offset=0)]))),
        ("gap-between-entries", "zip-layout",
         lambda: zip_bytes([entry(PREFIX + "/buzztail.json", manifest_bytes(), gap=b"hidden"), entry(PREFIX + "/a", b"x")])),
        ("gap-before-the-directory", "zip-layout",
         lambda: zip_bytes([entry(PREFIX + "/buzztail.json", manifest_bytes()), entry(PREFIX + "/a", b"x", gap=b"hidden")])),
        ("data-runs-past-its-place", "zip-layout", lambda: zip_bytes(base([entry(PREFIX + "/a", b"xy", csize=50, usize=50)]))),
        ("entry-offset-in-the-middle-of-another", "zip-layout", lambda: zip_bytes(base([entry(PREFIX + "/a", b"x", offset=10)]))),
        # What is inside the data.
        ("deflate-is-not-deflate", "zip-deflate",
         lambda: zip_bytes(base([entry(PREFIX + "/a", b"x" * 40, method=8, packed=b"\xff" * 20, crc=zlib.crc32(b"x" * 40), usize=40)]))),
        ("deflate-is-cut-short", "zip-deflate",
         lambda: zip_bytes(base([entry(PREFIX + "/a", b"x" * 40, method=8, packed=deflate(b"hello world" * 20)[:-3], usize=220, crc=0)]))),
        ("deflate-then-more-bytes", "zip-deflate", lambda: zip_bytes(base([entry(PREFIX + "/a", b"abc", method=8, packed=deflate(b"abc") + b"junk")]))),
        ("deflate-then-a-second-stream", "zip-deflate",
         lambda: zip_bytes(base([entry(PREFIX + "/a", b"abc", method=8, packed=deflate(b"abc") + deflate(b"def"))]))),
        ("deflate-with-no-data", "zip-deflate", lambda: zip_bytes(base([entry(PREFIX + "/a", b"", method=8, packed=b"", crc=0)]))),
        ("deflate-with-a-zlib-header", "zip-deflate", lambda: zip_bytes(base([entry(PREFIX + "/a", b"abc", method=8, packed=zlib.compress(b"abc"))]))),
        ("stored-sizes-differ", "zip-size-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a", b"abc", usize=2)]))),
        ("deflate-gives-more-than-the-size", "zip-size-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a", b"abcdef", method=8, usize=3)]))),
        ("deflate-gives-less-than-the-size", "zip-size-mismatch", lambda: zip_bytes(base([entry(PREFIX + "/a", b"abc", method=8, usize=30)]))),
        ("crc-differs", "zip-crc", lambda: zip_bytes(base([entry(PREFIX + "/a", b"abc", crc=zlib.crc32(b"abd"))]))),
        ("crc-differs-deflated", "zip-crc", lambda: zip_bytes(base([entry(PREFIX + "/a", b"abc", method=8, crc=0)]))),
        ("crc-of-the-manifest-differs", "zip-crc", lambda: zip_bytes([entry(PREFIX + "/buzztail.json", manifest_bytes(), crc=5)])),
        # Bombs.
        ("a-bomb-by-its-size", "zip-bomb", lambda: zip_bytes(bomb_entries(300 << 20))),
        ("a-bomb-of-three-entries", "zip-bomb",
         lambda: zip_bytes(base([entry(PREFIX + "/z%d" % i, b"", method=8, packed=zeros(100 << 20)[0], crc=zeros(100 << 20)[1],
                                       usize=100 << 20) for i in range(3)]))),
        ("a-bomb-that-lies-about-its-size", "zip-size-mismatch", lambda: zip_bytes(bomb_entries(200 << 20, usize=10))),
        ("a-bomb-over-the-limit-by-one-byte", "zip-bomb",
         lambda: zip_bytes(base([entry(PREFIX + "/z", b"", method=8, packed=zeros(256 << 20)[0], crc=zeros(256 << 20)[1], usize=(256 << 20) + 1)]))),
        # The manifest (V6).
        ("no-manifest", "manifest-missing", lambda: zip_bytes([entry(PREFIX + "/src/lib.rt", b"x")])),
        ("manifest-in-a-folder-below", "manifest-missing", lambda: zip_bytes([entry(PREFIX + "/src/buzztail.json", manifest_bytes())])),
        ("manifest-in-another-case", "manifest-missing", lambda: zip_bytes([entry(PREFIX + "/Buzztail.json", manifest_bytes())])),
        ("manifest-is-a-folder", "manifest-missing", lambda: zip_bytes([entry(PREFIX + "/buzztail.json/", b"", attr=0o040755 << 16 | 0x10)])),
        ("manifest-over-1-mib", "manifest-size", lambda: zip_bytes([entry(PREFIX + "/buzztail.json", b" " * ((1 << 20) + 1), method=8)])),
        ("manifest-duplicate-key", "json-duplicate-key", lambda: with_manifest(b'{"name":"larger","version":"0.1.0","crates":{"larger":{}},"name":"other"}')),
        ("manifest-duplicate-key-inside", "json-duplicate-key",
         lambda: with_manifest(b'{"name":"larger","version":"0.1.0","crates":{"larger":{"path":".","path":"x"}}}')),
        ("manifest-too-deep", "json-depth", lambda: with_manifest(b'{"name":"larger","version":"0.1.0","crates":' + b'{"a":' * 30 + b"1" + b"}" * 30 + b"}")),
        ("manifest-not-json", "json-syntax", lambda: with_manifest(b"{")),
        ("manifest-with-trailing-data", "json-trailing", lambda: with_manifest(manifest_bytes() + b"{}")),
        ("manifest-with-nan", "json-constant", lambda: with_manifest(b'{"name":"larger","version":"0.1.0","crates":{"larger":NaN}}')),
        ("manifest-with-a-float", "json-number", lambda: with_manifest(b'{"name":"larger","version":"0.1.0","crates":{"larger":{"threads":1.5}}}')),
        ("manifest-not-utf8", "utf8", lambda: with_manifest(b'{"name":"larger","version":"0.1.0","crates":{"larger":{}},"x":"\xff"}')),
        ("manifest-with-a-byte-order-mark", "bom", lambda: with_manifest(b"\xef\xbb\xbf" + manifest_bytes())),
        ("manifest-is-a-list", "manifest-form", lambda: with_manifest(b"[]")),
        ("manifest-has-a-key-that-bazel-does-not-take", "manifest-form",
         lambda: with_manifest(b'{"name":"larger","version":"0.1.0","crates":{"larger":{}},"scripts":{}}')),
        ("manifest-has-no-crates", "manifest-form", lambda: with_manifest(b'{"name":"larger","version":"0.1.0"}')),
        ("manifest-names-another-package", "manifest-identity", lambda: with_manifest(manifest_bytes(dict(MANIFEST, name="evil")))),
        ("manifest-names-another-version", "manifest-identity", lambda: with_manifest(manifest_bytes(dict(MANIFEST, version="0.1.1")))),
        ("manifest-version-is-not-text", "manifest-identity", lambda: with_manifest(manifest_bytes(dict(MANIFEST, version=1)))),
        ("record-names-other-crates", "manifest-mismatch", lambda: (zip_bytes(base()), dict(record_for(zip_bytes(base())), crates=["larger"]))),
        ("record-has-another-rattle", "manifest-mismatch", lambda: (zip_bytes(base()), dict(record_for(zip_bytes(base())), rattle="0" * 40))),
        ("record-has-a-requirement-the-manifest-lacks", "manifest-mismatch",
         lambda: (zip_bytes(base()), dict(record_for(zip_bytes(base())), requires={"ascii": "0.2.0"}))),
        ("record-lacks-the-rattle-of-the-manifest", "manifest-mismatch",
         lambda: (zip_bytes(base()), {k: v for k, v in record_for(zip_bytes(base())).items() if k != "rattle"})),
        ("record-has-the-keys-in-another-order", "record-type", lambda: (zip_bytes(base()), dict(reversed(list(record_for(zip_bytes(base())).items()))))),
        ("record-has-two-keys-swapped", "key-order", lambda: (zip_bytes(base()), swapped(record_for(zip_bytes(base()))))),
        ("record-of-an-older-manifest", "manifest-mismatch",
         lambda: (zip_bytes(base()), record_for(zip_bytes(base()), manifest=dict(MANIFEST, rattle="1" * 40)))),
        # V4: the bytes are not what the record says.
        ("another-hash", "dl-hash", lambda: (zip_bytes(base()), dict(record_for(zip_bytes(base())), sha256="0" * 64))),
        ("another-length", "dl-length", lambda: (zip_bytes(base()), dict(record_for(zip_bytes(base())), size=len(zip_bytes(base())) + 1))),
        ("one-byte-over-32-mib", "dl-too-big", lambda: (bytes((32 << 20) + 1), dict(record_for(zip_bytes(base())), size=32 << 20))),
    ]
    del two
    return cases


ZIP_CASES = zip_cases()


class Archive(unittest.TestCase):
    """V5 and V6."""

    def test_the_archive_of_tests_packages_passes_as_check_sh_makes_it(self):
        manifest = json.loads((PACKAGES / "larger" / "buzztail.json").read_text(encoding="utf-8"))
        for how in (dict(), dict(compression=zipfile.ZIP_DEFLATED), dict(directories=True), dict(compression=zipfile.ZIP_DEFLATED, directories=True)):
            with self.subTest(**how):
                data = pack_like_check_sh(PACKAGES / "larger", **how)
                record = record_for(data, manifest=manifest)
                found = check(data, record)
                self.assertEqual(found.manifest, manifest)
                walked = list(os.walk(PACKAGES / "larger"))
                folders = sum(len(dirs) for _, dirs, _ in walked) if how.get("directories") else 0
                self.assertEqual(found.entries, sum(len(files) for _, _, files in walked) + folders)
                self.assertGreater(found.unpacked, 0)

    def test_the_record_made_from_that_manifest_is_the_expected_one(self):
        manifest = json.loads((PACKAGES / "larger" / "buzztail.json").read_text(encoding="utf-8"))
        data = pack_like_check_sh(PACKAGES / "larger")
        line = B.build_version(manifest, url=URL, sha256=hashlib.sha256(data).hexdigest(), size=len(data), license=LICENSE)
        self.assertEqual(line.decode("utf-8"), (
            '{"t":"version","vers":"0.1.0","url":"https://example.org/larger-0.1.0.zip","sha256":"%s","size":%d,"crates":["larger","larger_again"],'
            '"requires":{},"rattle":"347c7abccbaeb4e9160bfd1e9bba4b22986b2ebc","license":"Apache-2.0"}\n') % (hashlib.sha256(data).hexdigest(), len(data)))
        self.assertEqual(check(data, json.loads(line)).manifest["name"], NAME)

    def test_the_command_that_the_rfc_names_for_the_good_archive_is_the_same_archive(self):
        """buzztail pack (deflate, the manifest first) is what authors run: its archive passes too."""
        data = zip_bytes(base(method=8))
        self.assertEqual(check(data).entries, 2)

    def test_what_zipfile_writes_passes_whether_or_not_it_streams(self):
        buffer = io.BytesIO()

        class Stream(io.RawIOBase):  # a file that cannot seek, so that zipfile writes data descriptors
            def writable(self):
                return True

            def write(self, data):
                buffer.write(data)
                return len(data)

        with zipfile.ZipFile(Stream(), "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr(PREFIX + "/buzztail.json", manifest_bytes())
            z.writestr(PREFIX + "/src/lib.rt", b"fn main() {}\n" * 100)
        data = buffer.getvalue()
        self.assertIn(b"PK\x07\x08", data)
        self.assertEqual(check(data).entries, 2)

    def test_data_descriptors_with_and_without_signature_and_with_the_sizes_in_the_header(self):
        for kind in ("sig", "nosig"):
            for sizes in ({}, dict(local_crc=zlib.crc32(b"x"), local_csize=1, local_usize=1)):
                with self.subTest(kind, **sizes):
                    data = zip_bytes(base([entry(PREFIX + "/a.rt", b"x", descriptor=kind, **sizes)]))
                    self.assertEqual(check(data).entries, 3)

    def test_empty_files_are_taken_stored_and_deflated(self):
        for method in (0, 8):
            data = zip_bytes(base([entry(PREFIX + "/empty.rt", b"", method=method)], method=method))
            self.assertEqual(check(data).entries, 3)

    def test_extra_fields_that_are_well_formed_are_taken_and_may_differ_between_the_headers(self):
        timestamp = struct.pack("<HHBI", 0x5455, 5, 1, 0)  # the Info-ZIP timestamp: the local one is longer than the central one
        unix = struct.pack("<HHBBHBH", 0x7875, 7, 1, 2, 1000, 2, 1000)
        data = zip_bytes(base([entry(PREFIX + "/a.rt", b"x", extra=timestamp, local_extra=timestamp + unix),
                               entry(PREFIX + "/b.rt", b"y", extra=b"", local_extra=unix)]))
        self.assertEqual(check(data).entries, 4)

    def test_what_cannot_be_reached_by_a_whole_archive_is_still_refused_by_itself(self):
        with self.assertRaises(B.Stop) as caught:
            B._end_record(b"PK\x05\x06")
        self.assertEqual(caught.exception.code, "zip-structure")
        data = zip_bytes(base(method=8))
        entries, directory = B._central(data, PREFIX)
        B._local(data, entries, directory)
        with self.assertRaises(B.Stop) as caught:
            B._read(data, entries[1], 5, False)  # the running total: 5 bytes are left, and this entry has 13
        self.assertEqual(caught.exception.code, "zip-bomb")
        self.assertEqual(B._read(data, entries[1], 13, False)[1], 13)

    def test_a_deflate_stream_that_makes_no_progress_is_refused(self):
        class Stuck:
            error = zlib.error
            crc32 = staticmethod(zlib.crc32)

            def decompressobj(self, *args):
                class Object:
                    eof = False
                    unconsumed_tail = b"x"

                    def decompress(self, data, max_length=0):
                        return b""
                return Object()
        original, B.zlib = B.zlib, Stuck()
        try:
            refusal(self, zip_bytes(base([entry(PREFIX + "/a", b"abc", method=8)])), "zip-deflate")
        finally:
            B.zlib = original

    def test_the_limits_are_taken_exactly(self):
        many = [entry(PREFIX + "/buzztail.json", manifest_bytes())] + [entry(PREFIX + "/f%d" % i) for i in range(9999)]
        self.assertEqual(check(zip_bytes(many)).entries, 10000)
        rest = (256 << 20) - len(manifest_bytes())
        packed, crc = zeros(rest)
        data = zip_bytes([entry(PREFIX + "/buzztail.json", manifest_bytes()), entry(PREFIX + "/zeros", b"", method=8, packed=packed, crc=crc, usize=rest)])
        self.assertEqual(check(data).unpacked, 256 << 20)

    def test_a_manifest_of_exactly_one_mib_is_read(self):
        text = manifest_bytes()
        text += b" " * ((1 << 20) - len(text))
        self.assertEqual(check(zip_bytes([entry(PREFIX + "/buzztail.json", text, method=8)])).manifest, MANIFEST)

    def test_entries_may_come_in_any_order_and_folders_may_be_listed(self):
        data = zip_bytes([entry(PREFIX + "/src/lib.rt", b"x"), entry(PREFIX + "/src/", b"", attr=0o040755 << 16 | 0x10),
                          entry(PREFIX + "/", b"", attr=0o040755 << 16 | 0x10), entry(PREFIX + "/buzztail.json", manifest_bytes())])
        self.assertEqual(check(data).entries, 4)

    def test_a_directory_in_another_order_than_the_data_is_taken(self):
        self.assertEqual(check(zip_bytes(base(), reverse=True)).entries, 2)

    def test_each_hostile_zip_is_refused_with_its_code(self):
        for case, code, make in ZIP_CASES:
            with self.subTest(case):
                made = make()
                data, record = made if isinstance(made, tuple) else (made, None)
                refusal(self, data, code, record)

    def test_every_code_of_a_zip_or_a_manifest_has_a_hostile_zip(self):
        wanted = {code for code, (rule, _, _) in B.ARCHIVE_CODES.items() if rule in ("V5", "V6")} | {"dl-hash", "dl-length", "dl-too-big"}
        self.assertEqual(sorted(wanted - {code for _, code, _ in ZIP_CASES}), [])
        ids = [case for case, _, _ in ZIP_CASES]
        self.assertEqual(len(ids), len(set(ids)))

    def test_the_hostile_zips_are_not_binary_files_of_the_repository(self):
        self.assertEqual([p for p in HERE.rglob("*") if p.suffix in (".zip", ".jar", ".whl")], [])

    def test_a_reason_names_the_entry_and_quotes_it(self):
        stop = refusal(self, zip_bytes(base([entry(PREFIX + "/../x", b"x")])), "zip-name-dots")
        self.assertIn('"larger-0.1.0/../x"', stop.detail)
        stop = refusal(self, zip_bytes(base([entry(PREFIX + "/`@everyone\u0000", b"x")])), "zip-name-form")
        self.assertNotIn("`", stop.detail)
        self.assertNotIn("\u0000", stop.detail)

    def test_a_bomb_is_refused_before_it_expands(self):
        counter = CountingZlib()
        original, B.zlib = B.zlib, counter
        try:
            refusal(self, zip_bytes(bomb_entries(300 << 20)), "zip-bomb")
            self.assertEqual(counter.inflated, 0)
            refusal(self, zip_bytes(bomb_entries(200 << 20, usize=10)), "zip-size-mismatch")
            self.assertLessEqual(counter.inflated, 10 + 2 * (1 << 16))
            counter.inflated = 0
            refusal(self, zip_bytes(bomb_entries(200 << 20, usize=100 << 20)), "zip-size-mismatch")
            self.assertLessEqual(counter.inflated, (100 << 20) + 2 * (1 << 16))
        finally:
            B.zlib = original

    def test_an_archive_is_never_inflated_past_the_most_whatever_the_directory_says(self):
        """Two entries that each say 128 MiB and really are 200 MiB: the first is refused at 128 MiB and a bit."""
        packed, crc = zeros(200 << 20)
        counter = CountingZlib()
        original, B.zlib = B.zlib, counter
        try:
            data = zip_bytes(base([entry(PREFIX + "/z%d" % i, b"", method=8, packed=packed, crc=crc, usize=128 << 20) for i in range(2)]))
            refusal(self, data, "zip-bomb")
            self.assertEqual(counter.inflated, 0)
            data = zip_bytes(base([entry(PREFIX + "/z%d" % i, b"", method=8, packed=packed, crc=crc, usize=100 << 20) for i in range(2)]))
            refusal(self, data, "zip-size-mismatch")
            self.assertLessEqual(counter.inflated, (100 << 20) + (1 << 16))
        finally:
            B.zlib = original

    def test_the_archive_is_not_read_by_zipfile(self):
        self.assertNotRegex(SOURCE, r"(?m)^\s*(import|from)\s+(zipfile|tarfile|shutil|subprocess|urllib|http|requests)\b")
        self.assertNotIn("zipfile.", SOURCE)

    def test_zipfile_would_have_taken_what_this_refuses(self):
        """The reason for reading the bytes ourselves: each of these opens in zipfile (the last one with a warning)."""
        import warnings
        data = zip_bytes(base([entry(PREFIX + "/src/lib.rt", b"other")]))
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            self.assertEqual(len(zipfile.ZipFile(io.BytesIO(data)).namelist()), 3)
        mismatched = zip_bytes(base([entry(PREFIX + "/a.rt", b"x", local_name=b"../../a.rt")]))
        self.assertEqual(len(zipfile.ZipFile(io.BytesIO(mismatched)).namelist()), 3)

    def test_the_name_of_the_package_and_the_version_come_from_the_caller(self):
        data = zip_bytes(base())
        with self.assertRaises(B.Stop) as caught:
            B.check_archive(data, "other", VERS, record_for(data))
        self.assertIn(caught.exception.code, ("crates-form", "manifest-identity", "zip-name-prefix"))
        with self.assertRaises(ValueError):
            B.check_archive(data, NAME, "0.1.1", record_for(data))
        with self.assertRaises(ValueError):
            B.check_archive(data, NAME, VERS, dict(record_for(data), t="yank"))

    def test_a_record_that_the_index_would_refuse_is_refused(self):
        data = zip_bytes(base())
        with self.assertRaises(B.Stop) as caught:
            B.check_archive(data, NAME, VERS, dict(record_for(data), size=3))
        self.assertEqual(caught.exception.code, "size-range")

    def test_archive_codes_are_apart_from_the_codes_of_the_vectors(self):
        self.assertEqual(set(B.ARCHIVE_CODES) & set(B.CODES), set())
        for code, (rule, status, words) in B.ARCHIVE_CODES.items():
            self.assertIn(rule, ("V4", "V5", "V6"), code)
            self.assertEqual(status, "refuse", code)
            self.assertTrue(words.isascii() and not words.endswith("."), code)
        used = set(re.findall(r'\b_no\(\s*"([a-z0-9-]+)"', SOURCE))
        self.assertEqual(sorted(used - set(B.ARCHIVE_CODES)), [])
        self.assertEqual(sorted(set(B.ARCHIVE_CODES) - used), [])
        self.assertEqual(B.code_rule("zip-crc"), "V5")
        self.assertEqual(B.code_rule("json-depth"), "V1")


class ArchiveCommand(unittest.TestCase):
    """`buzztail_index.py archive`: the same checks from the command line."""

    def run_cli(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            try:
                code = B.main(list(argv))
            except SystemExit as stop:
                code = stop.code
        return code, out.getvalue(), err.getvalue()

    def files(self, tmp, data, record=None):
        zip_path, record_path = Path(tmp) / "larger-0.1.0.zip", Path(tmp) / "record.json"
        zip_path.write_bytes(data)
        record_path.write_bytes(B.line_bytes(record if record is not None else record_for(data)))
        return str(record_path), str(zip_path)

    def test_a_good_archive_is_ok(self):
        with tempfile.TemporaryDirectory() as tmp:
            record, path = self.files(tmp, zip_bytes(base()))
            code, out, err = self.run_cli("archive", NAME, record, "--file", path)
            self.assertEqual((code, err), (0, ""))
            self.assertTrue(out.startswith("ok: the archive of larger 0.1.0 has 2 entries and "), out)
            code, out, _ = self.run_cli("archive", NAME, record, "--file", path, "--json")
            self.assertEqual((code, json.loads(out)["status"]), (0, "ok"))

    def test_a_hostile_archive_is_refused_with_exit_1_and_its_code_and_rule(self):
        with tempfile.TemporaryDirectory() as tmp:
            record, path = self.files(tmp, zip_bytes(base([entry(PREFIX + "/src/link.rt", b"lib.rt", attr=0o120777 << 16)])))
            code, out, err = self.run_cli("archive", NAME, record, "--file", path)
            self.assertEqual((code, err), (1, ""))
            self.assertTrue(out.startswith("refuse zip-symlink: "), out)
            code, out, _ = self.run_cli("archive", NAME, record, "--file", path, "--json")
            self.assertEqual((code, json.loads(out)["code"], json.loads(out)["rule"]), (1, "zip-symlink", "V5"))

    def test_the_other_rules_have_their_rule_in_the_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = zip_bytes(base())
            record, path = self.files(tmp, data, dict(record_for(data), sha256="1" * 64))
            code, out, _ = self.run_cli("archive", NAME, record, "--file", path, "--json")
            self.assertEqual((code, json.loads(out)["code"], json.loads(out)["rule"]), (1, "dl-hash", "V4"))
            data = zip_bytes(base(manifest=manifest_bytes(dict(MANIFEST, rattle="0" * 40))))
            record, path = self.files(tmp, data, record_for(data))
            code, out, _ = self.run_cli("archive", NAME, record, "--file", path, "--json")
            self.assertEqual((code, json.loads(out)["code"], json.loads(out)["rule"]), (1, "manifest-mismatch", "V6"))

    def test_input_that_cannot_be_read_or_used_is_no_verdict(self):
        with tempfile.TemporaryDirectory() as tmp:
            record, path = self.files(tmp, zip_bytes(base()))
            self.assertEqual(self.run_cli("archive", NAME, record, "--file", tmp + "/nope")[0], 3)
            self.assertEqual(self.run_cli("archive", NAME, tmp + "/nope", "--file", path)[0], 3)
            self.assertEqual(self.run_cli("archive", NAME, record)[0], 3)
            Path(record).write_bytes(B.build_yank("0.1.0", "x"))
            code, _, err = self.run_cli("archive", NAME, record, "--file", path)
            self.assertEqual(code, 3)
            self.assertIn("`version` record", err)
            Path(record).write_bytes(b"{\n")
            self.assertEqual(self.run_cli("archive", NAME, record, "--file", path)[0], 1)  # not JSON: a refusal of the record
            Path(record).write_bytes(B.line_bytes(record_for(zip_bytes(base())))[:-1])
            self.assertEqual(self.run_cli("archive", NAME, record, "--file", path)[0], 3)
            Path(record).write_bytes(b"x" * 5000 + b"\n")
            self.assertEqual(self.run_cli("archive", NAME, record, "--file", path)[0], 3)

    def test_nothing_in_the_module_can_reach_the_network_or_run_a_program(self):
        self.assertNotRegex(SOURCE, r"(?m)^\s*(import|from)\s+(socket|ssl|ipaddress|urllib|http|subprocess|requests|shutil)\b")

    def test_explain_archive_lists_each_code_once(self):
        code, out, _ = self.run_cli("--explain-archive")
        self.assertEqual(code, 0)
        lines = out.splitlines()
        self.assertEqual([line.split()[0] for line in lines], list(B.ARCHIVE_CODES))
        self.assertEqual(self.run_cli("--explain")[1].splitlines()[0].split()[0], next(iter(B.CODES)))

# ---------------------------------------------------------------------------------------------------------------------
# Damage and nonsense: the checker only ever says yes or refuses with a code of its own.


NASTY_NAMES = [PREFIX + "/a", PREFIX + "/a/", PREFIX + "/../a", PREFIX + "/A", PREFIX + "/a/b", PREFIX, "../a", "/a", PREFIX + "\\a", "",
               PREFIX + "/buzztail.json", PREFIX + "/buzztail.json/", PREFIX + "/a.", PREFIX + "//a", PREFIX + "/\x00", PREFIX + "/\u00e9"]


def random_entry(rng, data):
    name = rng.choice(NASTY_NAMES)
    kw = dict(method=rng.choice([0, 0, 8, 8, 8, 9, 12, 99]), flags=rng.choice([0, 0, 0, 8, 1, 0x800, 0x2000]),
              attr=rng.choice([REGULAR, REGULAR, 0o120777 << 16, 0o040755 << 16 | 0x10, 0o010644 << 16, 0, 0x10]),
              made=rng.choice([0x031e, 0x031e, 20, 0x1314]), needed=rng.choice([20, 20, 10, 45]))
    if rng.random() < 0.3:
        kw["descriptor"] = rng.choice(["sig", "nosig"])
    for key in ("crc", "csize", "usize", "local_crc", "local_csize", "local_usize", "offset"):
        if rng.random() < 0.05:
            kw[key] = rng.choice([0, 1, 5, 0xFFFFFFFF, rng.getrandbits(32), 22, 1 << 20])
    for key in ("local_method", "local_flags", "local_time", "local_date"):
        if rng.random() < 0.05:
            kw[key] = rng.choice([0, 1, 8, 9, 0x800, 0xFFFF])
    if rng.random() < 0.05:
        kw["local_name"] = rng.choice(NASTY_NAMES).encode("latin-1", "replace")
    if rng.random() < 0.05:
        kw["packed"] = bytes(rng.getrandbits(8) for _ in range(rng.randint(0, 30)))
    if rng.random() < 0.05:
        kw["extra"] = bytes(rng.getrandbits(8) for _ in range(rng.randint(0, 12)))
    if rng.random() < 0.05:
        kw["local_extra"] = bytes(rng.getrandbits(8) for _ in range(rng.randint(0, 12)))
    return entry(name.encode("latin-1", "replace") if isinstance(name, str) else name, data, **kw)


def damaged(rng, data):
    data = bytearray(data)
    for _ in range(rng.choice([1, 1, 1, 2, 3, 8])):
        kind = rng.randrange(7)
        at = rng.randrange(len(data) + 1)
        if rng.random() < 0.6 and len(data) > 22:  # near a header: the first bytes of the archive, or the last 80
            at = rng.choice([rng.randrange(min(len(data), 70)), max(0, len(data) - 1 - rng.randrange(min(len(data), 80)))])
        if kind == 0 and data:
            data[min(at, len(data) - 1)] ^= 1 << rng.randrange(8)
        elif kind == 1 and data:
            data[min(at, len(data) - 1)] = rng.choice([0, 0xFF, 0x50, 0x4B, 1, 2, 3, 4])
        elif kind == 2:
            del data[at:at + rng.randint(1, 12)]
        elif kind == 3:
            data[at:at] = bytes(rng.getrandbits(8) for _ in range(rng.randint(1, 12)))
        elif kind == 4:
            data = data[:at]
        elif kind == 5:
            start = rng.randrange(len(data) + 1)
            data[at:at] = data[start:start + rng.randint(0, 60)]
        elif data:
            data[min(at, len(data) - 1):min(at, len(data) - 1) + 4] = rng.choice([b"\xff\xff\xff\xff", b"\x00\x00\x00\x00", b"PK\x05\x06", b"PK\x03\x04"])
    return bytes(data)


def zip_seeds():
    seeds = [zip_bytes(base()), zip_bytes(base(method=8)), zip_bytes(base([entry(PREFIX + "/d/", b"", attr=0o040755 << 16 | 0x10)])),
             zip_bytes(base([entry(PREFIX + "/a.rt", b"xyz" * 50, descriptor="sig", method=8), entry(PREFIX + "/b.rt", b"x", descriptor="nosig")])),
             pack_like_check_sh(PACKAGES / "larger"), pack_like_check_sh(PACKAGES / "larger", compression=zipfile.ZIP_DEFLATED, directories=True),
             zip_bytes(base([entry(PREFIX + "/z", b"", method=8, packed=zeros(4 << 20)[0], crc=zeros(4 << 20)[1], usize=4 << 20)]))]
    for case, _, make in ZIP_CASES:
        if "bomb" in case or "10001" in case or "32-mib" in case or "1-mib" in case:
            continue
        made = make()
        seeds.append(made[0] if isinstance(made, tuple) else made)
    return seeds


def run_one(test, data):
    """One input: yes, or a refusal with a code of ours and one line of ASCII. Anything else is raised."""
    try:
        found = B.check_archive(data, NAME, VERS, record_for(data))
    except B.Stop as stop:
        test.assertEqual(stop.status, "refuse")
        test.assertTrue(stop.code in B.ARCHIVE_CODES or stop.code in B.CODES, stop.code)
        test.assertTrue(stop.detail.isascii() and "\n" not in stop.detail and "\r" not in stop.detail, stop.detail)
        return None
    # What this accepts, zipfile reads the same way: the names, the bytes and the CRCs.
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        test.assertIsNone(z.testzip())
        names = z.namelist()
        test.assertEqual(len(names), found.entries)
        test.assertEqual(len({n.casefold().rstrip("/") for n in names}), len(names))
        test.assertTrue(all(n.startswith(PREFIX + "/") and ".." not in n.split("/") and "\\" not in n for n in names))
        test.assertEqual(json.loads(z.read(PREFIX + "/buzztail.json").decode("utf-8")), found.manifest)
        test.assertEqual(sum(i.file_size for i in z.infolist()), found.unpacked)
    return found


class Damage(unittest.TestCase):
    def test_the_seeds_are_what_they_say(self):
        seeds = zip_seeds()
        self.assertGreater(len(seeds), 100)
        taken = [it for it in seeds if self.accepted(it)]
        self.assertGreaterEqual(len(taken), 6)

    def accepted(self, data):
        try:
            B.check_archive(data, NAME, VERS, record_for(data))
            return True
        except B.Stop:
            return False

    def test_truncation_at_every_byte_and_a_flip_of_every_byte_of_good_archives(self):
        for seed in (zip_bytes(base()), zip_bytes(base(method=8)), zip_bytes(base([entry(PREFIX + "/a.rt", b"x", descriptor="sig")]))):
            for cut in range(len(seed)):
                run_one(self, seed[:cut])
            for at in range(len(seed)):
                for bit in (0x01, 0x80):
                    run_one(self, seed[:at] + bytes([seed[at] ^ bit]) + seed[at + 1:])

    def test_the_memory_stays_small_whatever_the_input(self):
        import tracemalloc
        inputs = zip_seeds()[:12] + [zip_bytes(bomb_entries(200 << 20, usize=10)), zip_bytes(bomb_entries(300 << 20))]
        for data in inputs:
            record = record_for(data)
            tracemalloc.start()
            try:
                B.check_archive(data, NAME, VERS, record)
            except B.Stop:
                pass
            finally:
                peak = tracemalloc.get_traced_memory()[1]
                tracemalloc.stop()
            self.assertLess(peak, 16 << 20)

    @staticmethod
    def deep_names(count, length=1000):
        """Entries named NAME-VERS/<four letters>/a/a/.../a: no two share a prefix, so a check that makes a string for each
        prefix of each name needs about count * length * length / 4 bytes (the old `_names` took 280 MiB for 1,000)."""
        letters = itertools.product(string.ascii_lowercase, repeat=4)
        names = [PREFIX + "/" + "".join(four) for _, four in zip(range(count), letters)]
        return [entry(PREFIX + "/buzztail.json", manifest_bytes())] + [entry(it + "/a" * ((length - len(it)) // 2)) for it in names]

    def test_names_that_are_deep_and_all_different_need_memory_of_their_own_size_only(self):
        import tracemalloc
        data = zip_bytes(self.deep_names(2000))
        record = record_for(data)
        tracemalloc.start()
        try:
            found = B.check_archive(data, NAME, VERS, record)
        finally:
            peak = tracemalloc.get_traced_memory()[1]
            tracemalloc.stop()
        self.assertEqual(found.entries, 2001)
        self.assertLess(peak, 32 << 20, "peak %d bytes" % peak)

    def test_the_names_are_checked_in_sorted_order_not_by_neighbors(self):
        # `-` sorts before `/`, so `p/a-b` is between `p/a` and `p/a/c`.
        for order in ([PREFIX + "/p/a", PREFIX + "/p/a-b", PREFIX + "/p/a/c"], [PREFIX + "/p/a/c", PREFIX + "/p/a-b", PREFIX + "/p/a"],
                      [PREFIX + "/p/a-b", PREFIX + "/p/a/c", PREFIX + "/p/a"], [PREFIX + "/p/a", PREFIX + "/p/a/c/d"],
                      [PREFIX + "/p/A", PREFIX + "/p/a/c"], [PREFIX + "/p/a/c", PREFIX + "/p/A"]):
            with self.subTest(order=order):
                data = zip_bytes(base([entry(it) for it in order]))
                refusal(self, data, "zip-name-conflict")
        # A file `p/a` and a folder `p/a/` of its own are one name twice, and a folder with something in it is fine.
        refusal(self, zip_bytes(base([entry(PREFIX + "/p/a"), entry(PREFIX + "/p/a/", attr=FOLDER)])), "zip-name-duplicate")
        for order in ([PREFIX + "/p/a/", PREFIX + "/p/a/c"], [PREFIX + "/p/a/c", PREFIX + "/p/a/"], [PREFIX + "/p/a-b", PREFIX + "/p/a/c"]):
            with self.subTest(order=order):
                check(zip_bytes(base([entry(it, attr=FOLDER) if it.endswith("/") else entry(it) for it in order])))

    def test_the_reason_for_a_file_that_is_a_folder_names_both_entries(self):
        reason = refusal(self, zip_bytes(base([entry(PREFIX + "/p/a"), entry(PREFIX + "/p/a-b"), entry(PREFIX + "/p/a/c")])), "zip-name-conflict").detail
        self.assertIn("larger-0.1.0/p/a", reason)
        self.assertIn("larger-0.1.0/p/a/c", reason)

    def test_the_comment_of_an_entry_is_taken_and_the_comment_of_the_archive_is_not(self):
        check(zip_bytes(base([entry(PREFIX + "/c.rt", b"x", comment=b"a comment")])))
        refusal(self, zip_bytes(base(), comment=b"a comment"), "zip-structure")

    def test_a_local_header_that_needs_a_newer_reader_is_refused_like_the_directory_s_copy(self):
        refusal(self, zip_bytes(base([entry(PREFIX + "/c.rt", b"x", local_needed=45)])), "zip-feature")

    def test_random_damage_and_random_archives(self):
        count = int(os.environ.get("BUZZTAIL_FUZZ", "3000"))
        seeds = zip_seeds()
        rng = random.Random(int(os.environ.get("BUZZTAIL_FUZZ_SEED", "20261220")))
        taken = longest = 0
        import time
        for number in range(count):
            if rng.random() < 0.5:
                data = damaged(rng, rng.choice(seeds))
            else:
                data = zip_bytes([random_entry(rng, rng.choice([b"", b"x", manifest_bytes(), b"abc" * 40])) for _ in range(rng.randint(0, 4))] +
                                 ([entry(PREFIX + "/buzztail.json", manifest_bytes(), method=rng.choice([0, 8]))] if rng.random() < 0.7 else []),
                                 comment=b"" if rng.random() < 0.9 else b"c",
                                 end=rng.choice([None, None, None, dict(total=rng.randrange(5)), dict(offset=rng.randrange(300))]))
            started = time.perf_counter()
            taken += run_one(self, data) is not None
            longest = max(longest, time.perf_counter() - started)
        self.assertLess(longest, 5.0)
        if count >= 3000:
            self.assertGreater(taken, 0)


if __name__ == "__main__":
    unittest.main()
