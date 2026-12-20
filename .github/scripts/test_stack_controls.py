"""The shortcuts of stack/controls.py: what stack/test.sh rebuilds for one control.

A control plants one bug, and the test run that must catch it rebuilds only the
crates the bug can reach. These tests pin that choice down with a stand-in for
rustc that only writes down what it was asked to build.
"""
import importlib.util
import os
import re
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

STACK = Path(__file__).resolve().parents[2] / "stack"
FAKE_RUSTC = """#!/bin/sh
# Writes down "KIND crate_name" and an output file that does nothing.
kind=bin; name=; out=
while [ $# -gt 0 ]; do
  case $1 in
    --test) kind=test ;;
    --crate-type) shift; [ "$1" = rlib ] && kind=rlib ;;
    --crate-name) shift; name=$1 ;;
    -o) shift; out=$1 ;;
  esac
  shift
done
echo "$kind $name" >> "$BUILT"
printf '#!/bin/sh\\nexit 0\\n' > "$out"
chmod +x "$out"
"""


def load_controls():
    spec = importlib.util.spec_from_file_location("stack_controls", STACK / "controls.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def crate_graph():
    """{folder: (crate name, [dependency crate names])}, as test.sh lists them."""
    text = (STACK / "test.sh").read_text()
    return {folder: (name, [d for d in deps.split(",") if d])
            for folder, name, deps in re.findall(r'^  "([^:"]+):([^:"]+):([^"]*)"$', text, re.M)}


def reach(graph, folder):
    """The folders whose code a crate is built from: itself and its dependencies."""
    by_name = {name: f for f, (name, _) in graph.items()}
    seen, todo = set(), [folder]
    while todo:
        f = todo.pop()
        if f not in seen:
            seen.add(f)
            todo += [by_name[d] for d in graph[f][1]]
    return seen


CONTROLS_PER_PART = 300


class EveryControlIsReachable(unittest.TestCase):
    def test_each_control_changes_a_crate_that_its_test_is_built_from(self):
        graph = crate_graph()
        for crate, path, *_ in load_controls().CONTROLS:
            self.assertIn(crate, graph, f"{path}: {crate} is not a crate of test.sh")
            self.assertIn(path.split("/")[0], reach(graph, crate),
                          f"{path} changes code that the tests of {crate} are not built from")


@unittest.skipIf(sys.platform == "win32", "test.sh runs in bash with symbolic links")
class WhatTestShBuilds(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        (root / "bin").mkdir()
        rustc = root / "bin" / "rustc"
        rustc.write_text(FAKE_RUSTC)
        rustc.chmod(rustc.stat().st_mode | stat.S_IEXEC)
        # Only the script: it does not look at the sources, the stand-in does not either.
        (root / "stack").mkdir()
        (root / "stack" / "test.sh").write_bytes((STACK / "test.sh").read_bytes())
        self.root = root
        self.log = root / "built"

    def run_test_sh(self, *args, out="out", **env):
        self.log.write_text("")
        result = subprocess.run(
            ["bash", str(self.root / "stack" / "test.sh"), *args], capture_output=True, text=True,
            env=dict(os.environ, PATH=f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}",
                     BUILT=str(self.log), STACK_OUT=str(self.root / out), **env))
        built = [tuple(line.split()) for line in self.log.read_text().splitlines()]
        return result, built

    def clean_build(self):
        result, built = self.run_test_sh(out="clean", STACK_BUILD_ONLY="1")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual({kind for kind, _ in built}, {"rlib"}, "a clean build runs no tests")
        return {name for _, name in built}

    def test_only_the_named_crates_and_what_they_use_are_built(self):
        result, built = self.run_test_sh("ui-state", "http")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(built, [("rlib", "ui"), ("rlib", "ui_state"), ("test", "ui_state"),
                                 ("rlib", "http"), ("test", "http")])

    def test_all_crates_are_built_and_tested_without_names(self):
        result, built = self.run_test_sh()
        self.assertEqual(result.returncode, 0, result.stderr)
        graph = crate_graph()
        self.assertEqual({n for k, n in built if k == "rlib"}, {name for name, _ in graph.values()})
        self.assertEqual({n for k, n in built if k == "test"}, {name for name, _ in graph.values()})

    def test_only_the_changed_crate_and_what_uses_it_are_rebuilt(self):
        self.clean_build()
        # session uses crypto and server, and server uses http: a change in http
        # reaches session through server, and crypto is taken from the clean build.
        result, built = self.run_test_sh("session", STACK_REUSE=str(self.root / "clean"), STACK_DIRTY="http")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(built, [("rlib", "http"), ("rlib", "server"), ("rlib", "session"), ("test", "session")])
        self.assertTrue((self.root / "out" / "libcrypto.rlib").is_symlink())
        self.assertFalse((self.root / "out" / "libhttp.rlib").is_symlink())

    def test_a_named_crate_that_the_change_cannot_reach_is_an_error_not_a_pass(self):
        self.clean_build()
        result, built = self.run_test_sh("server", STACK_REUSE=str(self.root / "clean"), STACK_DIRTY="json")
        self.assertEqual(result.returncode, 2)
        self.assertIn("does not reach server", result.stderr)
        self.assertNotIn(("test", "server"), built)

    def test_a_reuse_without_a_changed_folder_is_an_error_for_the_named_crate(self):
        self.clean_build()
        result, built = self.run_test_sh("http", STACK_REUSE=str(self.root / "clean"))
        self.assertEqual(result.returncode, 2)
        self.assertNotIn(("test", "http"), built)


class Parts(unittest.TestCase):
    def test_the_parts_of_a_run_are_all_of_it_and_no_control_is_in_two(self):
        module = load_controls()
        controls = module.CONTROLS
        for parts in range(1, 8):
            seen = [c for part in range(1, parts + 1) for c in module.shard(controls, part, parts)]
            self.assertEqual(sorted(map(id, seen)), sorted(map(id, controls)), f"{parts} parts")

    def test_a_part_that_cannot_be_run_is_an_error_not_an_empty_run(self):
        for value in ("0/2", "3/2", "1/0", "x", "2", "1/2/3", ""):
            result = subprocess.run([sys.executable, "-B", str(STACK / "controls.py"), "--shard", value],
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 2, f"--shard {value!r}: {result.stdout}{result.stderr}")
        result = subprocess.run([sys.executable, "-B", str(STACK / "controls.py"), "--shard"],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)

    def test_the_workflow_runs_every_part_through_one_key_of_a_matrix(self):
        workflow = (STACK.parent / ".github" / "workflows" / "antt.yml").read_text()
        job = re.search(r"^  stack:\n(.*?)^  \w", workflow, re.M | re.S).group(1)
        # job-total counts every job of the matrix, so a second key would make parts of it.
        keys = re.search(r"^      matrix:\n((?:        .*\n)+)", job, re.M).group(1)
        self.assertEqual(re.findall(r"^        (\w+):", keys, re.M), ["part"], keys)
        self.assertIn('--shard "$(( ${{ strategy.job-index }} + 1 ))/${{ strategy.job-total }}"', job)
        self.assertIn("fail-fast: false", job)

    def test_the_matrix_has_a_part_for_every_300_controls(self):
        # 580 controls on one runner ran out of the job's 15 minutes on three PRs
        # (#748). After that PR's rebuild shortcut a part of 300 takes about 3
        # minutes; past it, add a part to the matrix before the job times out.
        workflow = (STACK.parent / ".github" / "workflows" / "antt.yml").read_text()
        job = re.search(r"^  stack:\n(.*?)^  \w", workflow, re.M | re.S).group(1)
        parts = len(re.search(r"^        part: \[([^\]]*)\]", job, re.M).group(1).split(","))
        count = len(load_controls().CONTROLS)
        need = -(-count // CONTROLS_PER_PART)
        self.assertGreaterEqual(parts, need, f"{count} controls need {need} parts of at most "
                                f"{CONTROLS_PER_PART}: add parts to `part:` of the stack job in antt.yml")


class RunPassesTheChangedFolder(unittest.TestCase):
    def test_a_control_rebuilds_from_its_changed_folder_and_the_clean_build(self):
        module = load_controls()
        seen = {}

        def fake_run(command, env, **kwargs):
            seen.update(command=command, env=env)
            return subprocess.CompletedProcess(command, 0, "", "")

        with tempfile.TemporaryDirectory() as work:
            (Path(work) / "ui" / "src").mkdir(parents=True)
            (Path(work) / "ui" / "src" / "diff.rs").write_text("let a = 1;")
            real = module.subprocess.run
            module.subprocess.run = fake_run
            try:
                module.run(("ui-server", "ui/src/diff.rs", "a = 1", "a = 2", "a_test"), work, "/clean")
            finally:
                module.subprocess.run = real
            self.assertEqual(Path(work, "ui", "src", "diff.rs").read_text(), "let a = 1;")
        self.assertEqual(seen["command"][1:], ["ui-server"])
        self.assertEqual(seen["env"]["STACK_DIRTY"], "ui")
        self.assertEqual(seen["env"]["STACK_REUSE"], "/clean")


if __name__ == "__main__":
    unittest.main()
