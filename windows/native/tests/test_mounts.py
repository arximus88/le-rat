"""Tests of mounts.py. They write only into native/build/mount-test and temporary folders.

    python -B -m unittest discover -s native/tests -p test_mounts.py -v

The equivalence tests compare with repo/rattle/build, as Git for Windows Bash made it from upstream's
scripts, and are skipped without it. They only read it.
"""
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
NATIVE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(NATIVE))
import mounts  # noqa: E402

OUT = NATIVE / "build/mount-test"


def run(*arguments):
    return subprocess.run([sys.executable, "-B", str(NATIVE / "mounts.py"), *map(str, arguments)],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")


def snapshot(folder: Path):
    """Everything under a folder: a link's text, a file's bytes, or None for a folder."""
    result = {}
    for parent, dirs, names in os.walk(folder):
        for name in dirs + names:
            path = Path(parent) / name
            key = path.relative_to(folder).as_posix()
            if path.is_symlink():
                result[key] = ("link", os.readlink(path))
            elif path.is_dir():
                result[key] = ("folder", None)
            else:
                result[key] = ("file", path.read_bytes())
    return result


class Units(unittest.TestCase):
    def test_license_header_is_split_off(self):
        data = b"-- Copyright X\n-- SPDX-License-Identifier: Apache-2.0\n-- About.\nbody\n"
        self.assertEqual(mounts.model_split(data),
                         (b"-- Copyright X\n-- SPDX-License-Identifier: Apache-2.0\n", b"-- About.\nbody\n"))
        for without in (b"-- About.\n-- SPDX-License-Identifier: x\n", b"-- Copyright X\ncode\n",
                        b"-- Copyright X\r\n-- Modified by Y\r\n"):
            self.assertEqual(mounts.model_split(without), (b"", without))

    def test_lock_sum_is_of_the_body(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / "x86/antt/X86").mkdir(parents=True)
            source = folder / "x86/antt/X86/A.antt"
            source.write_bytes(b"-- Copyright X\n-- Modified by Y\nbody\n")
            lock = folder / "model.lock"
            lock.write_bytes(f"{sha256(b'body' + bytes([10])).hexdigest()}  x86/antt/X86/A.antt\n".encode())
            self.assertEqual(len(list(mounts.locked_files(lock, folder))), 1)
            source.write_bytes(b"-- Copyright X\n-- Modified by Y\nchanged\n")
            with self.assertRaisesRegex(mounts.Invalid, "differs"):
                list(mounts.locked_files(lock, folder))
            lock.write_bytes(b"0" * 64 + b"  x86/antt/X86/../A.antt\n")
            with self.assertRaisesRegex(mounts.Invalid, "bad line"):
                list(mounts.locked_files(lock, folder))

    def test_reference_check_wants_exact_bytes(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "Lib.antt"
            path.write_bytes(b"-- license\n-- Written by generate.sh.\n\nx\n")
            mounts.check_module(path, "x\n")
            for body in ("y\n", "x\ny\n"):
                with self.assertRaises(mounts.Invalid):
                    mounts.check_module(path, body)

    def test_arithmetic_is_that_of_bash(self):
        self.assertEqual(mounts.arithmetic("((1<<62)-1+(1<<62))", {}), 2**63 - 1)
        self.assertEqual(mounts.arithmetic("(0 - 7) / A", {"A": 2}), -3)
        self.assertEqual(mounts.arithmetic("1 << 63", {}), -2**63)
        for bad in ("010", "B + 1", "1 < 2", "1 / 0"):
            with self.assertRaises(mounts.Invalid):
                mounts.arithmetic(bad, {})

    def test_out_cannot_reach_the_sources(self):
        # --check writes nothing, even if the refusal were to fail.
        repository = mounts.ROOT.parent
        for out in (repository, mounts.ROOT, repository / "x86-model"):
            result = run("--check", "--out", out)
            self.assertEqual(result.returncode, 1, out)
            self.assertIn("--out", result.stderr)


class Generation(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.before = {tree: snapshot(mounts.BUILD / tree) for tree in mounts.TREES}
        result = run("--out", OUT)
        if result.returncode:
            raise AssertionError(result.stderr)

    @unittest.skipUnless((mounts.BUILD / "mounts").is_dir(), "no upstream build to compare with")
    def test_equals_upstream_build(self):
        counts = {"file": 0, "link": 0, "folder": 0}
        for tree in mounts.TREES:
            theirs, ours = snapshot(mounts.BUILD / tree), snapshot(OUT / tree)
            self.assertEqual(sorted(theirs), sorted(ours), tree)
            for key, (kind, content) in theirs.items():
                counts[kind] += 1
                self.assertEqual(kind, ours[key][0], key)
                if kind != "link":
                    self.assertEqual(content, ours[key][1], key)
                    continue
                # The text differs only because OUT is elsewhere: both lead to one file, and seen
                # from the baseline's place ours is spelled exactly as theirs.
                target = (OUT / tree / key).resolve(strict=True)
                self.assertEqual((mounts.BUILD / tree / key).resolve(strict=True), target, key)
                self.assertEqual(os.path.relpath(target, (mounts.BUILD / tree / key).parent), content, key)
        print(f"\nsame as upstream: {counts}")

    def test_second_run_keeps_folders_and_check_finds_changes(self):
        stamps = lambda: [(OUT / tree).stat().st_ino for tree in mounts.TREES]
        first = stamps()
        self.assertEqual(run("--out", OUT).returncode, 0)
        self.assertEqual(stamps(), first)
        self.assertEqual(run("--check", "--out", OUT).returncode, 0)
        changed = OUT / "mounts/listing/src/Lib.antt"
        changed.write_bytes(b"changed\n")
        result = run("--check", "--out", OUT)
        self.assertEqual(result.returncode, 1)
        self.assertIn("listing/src/Lib.antt", result.stderr)
        self.assertEqual(changed.read_bytes(), b"changed\n")
        self.assertEqual(run("--out", OUT).returncode, 0)
        self.assertEqual(run("--check", "--out", OUT).returncode, 0)

    @classmethod
    def tearDownClass(cls):
        after = {tree: snapshot(mounts.BUILD / tree) for tree in mounts.TREES}
        if after != cls.before:
            raise AssertionError("repo/rattle/build changed during the tests")


if __name__ == "__main__":
    unittest.main()
