"""Tests for automerge_gate.py: one planted bad PR per rule, each held with
exactly its reason, and clean PRs that must pass, so the gate cannot pass its
tests by holding everything.

Each case builds a real throwaway git repository, so collect() reads the
change the way the bot does.
"""
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

import automerge_gate as G
import trusted_base as T

SCRIPTS = Path(__file__).resolve().parent
ROOT = SCRIPTS.parents[1]

CODEOWNERS = """\
* @o
/docs/
/antt/crates/
/rattle/examples/
/REDTEST-CHECKLIST.yaml
/antt/crates/antt-core/ @o
/.github/ @o
/tools/ @o
"""

POLICY = G.load_policy((ROOT / ".github/automerge.yaml").read_text())

GOOD_PR = {
    "number": 1, "state": "open", "draft": False, "base_ref": "main", "mergeable": True,
    "labels": [], "changes_requested": False, "author_id": 7, "author_login": "ada",
    "author_type": "User", "commit_author_ids": [7, None], "commits": 2,
    "head_sha": "x", "head_ref": "fix", "same_repo": False, "age_minutes": 30,
}
GOOD_CHECKS = [
    {"name": "ci-ok", "status": "completed", "conclusion": "success", "app": "github-actions"},
    {"name": "trusted-base", "status": "completed", "conclusion": "success", "app": "github-actions"},
    {"name": "devloop --landing (Linux x86-64)", "status": "completed", "conclusion": "skipped",
     "app": "github-actions"},
]

LANDED_CHECKS = [dict(c, conclusion="success") if c["name"].startswith("devloop") else c for c in GOOD_CHECKS]


def git(cwd, *args, data=None, when=None):
    env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@t", GIT_COMMITTER_NAME="t",
               GIT_COMMITTER_EMAIL="t@t", GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_SYSTEM="/dev/null")
    if when:
        env.update(GIT_AUTHOR_DATE=when, GIT_COMMITTER_DATE=when)
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, input=data,
                          env=env).stdout


class Repo:
    """main with a few files; change() makes a PR branch and collects it."""

    def __init__(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        git(self.dir, "init", "-q", "-b", "main")
        self.write("docs/guide.md", "# Guide\nSee https://openrattle.org/ for more.\n")
        self.write("antt/crates/antt-lsp/src/lib.rs", "pub fn f() {}\n")
        self.write("antt/crates/antt-core/src/lib.rs", "pub fn core() {}\n")
        self.write("rattle/examples/hello.rt", "fn main() {}\n")
        self.write("rattle/examples/run.py", "print(1)\n", mode=0o755)
        self.write("REDTEST-CHECKLIST.yaml", "rows: []\n")
        self.write(".github/workflows/ci.yml", "name: ci\n")
        git(self.dir, "add", "-A")
        git(self.dir, "commit", "-qm", "base")

    def write(self, path, text, mode=None):
        p = self.dir / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(text if isinstance(text, bytes) else text.encode())
        if mode:
            p.chmod(mode)

    def change(self, edits):
        git(self.dir, "checkout", "-q", "-B", "pr", "main")
        for path, text in edits.items():
            if text is None:
                git(self.dir, "rm", "-q", path)
            elif callable(text):
                text(self)
            else:
                self.write(path, text)
        git(self.dir, "add", "-A")
        git(self.dir, "commit", "-qm", "pr", "--allow-empty")
        files = G.collect("main", "pr", cwd=self.dir, max_files=POLICY["max_files"])
        git(self.dir, "checkout", "-q", "main")
        return files

    def ctx(self, **over):
        lower, hosts = G.tree_context("main", cwd=self.dir)
        c = {"policy": POLICY, "owners": G.owner_rules(CODEOWNERS), "tree_lower": lower,
             "known_hosts": hosts, "switch": "on", "main_red": False}
        c.update(over)
        return c


class Gate(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.repo = Repo()

    @classmethod
    def tearDownClass(cls):
        cls.repo.tmp.cleanup()

    def judge(self, edits=None, pr=None, checks=None, files=None, **ctx):
        if files is None:
            files = self.repo.change(edits or {})
        return G.judge(dict(GOOD_PR, **(pr or {})), files,
                       GOOD_CHECKS if checks is None else checks, self.repo.ctx(**ctx))

    def held(self, reason, **kw):
        verdict, reasons = self.judge(**kw)
        self.assertEqual(verdict, "hold")
        self.assertEqual(reasons, [reason])

    # ----- positive controls -----

    def test_clean_prose_merges(self):
        self.assertEqual(self.judge({"docs/new.md": "# New\nA page about the `antt` tool.\n"}),
                         ("auto", []))

    def test_clean_code_merges(self):
        self.assertEqual(self.judge({"antt/crates/antt-lsp/src/lib.rs": "pub fn f() {}\npub fn g() {}\n",
                                     "rattle/examples/two.rt": "fn main() { print(2) }\n"},
                                    checks=LANDED_CHECKS),
                         ("auto", []))

    def test_antt_code_waits_for_the_landing_gate(self):
        self.held("untested", edits={"antt/crates/antt-lsp/src/lib.rs": "pub fn f() {}\npub fn h() {}\n"})

    def test_markdown_under_antt_needs_no_landing_gate(self):
        self.assertFalse(G.untested([{"path": "antt/crates/antt-lsp/README.md"}, {"path": "antt/docs/a.rs"}], []))

    def test_other_code_needs_no_landing_gate(self):
        self.assertEqual(self.judge({"docs/x.md": "# X\n", "rattle/examples/three.rt": "fn main() {}\n"}),
                         ("auto", []))

    def test_deleting_an_open_file_merges(self):
        self.assertEqual(self.judge({"rattle/examples/hello.rt": None}), ("auto", []))

    def test_a_maintainer_fixup_commit_is_fine(self):
        self.assertEqual(self.judge({"docs/a.md": "a\n"}, pr={"commit_author_ids": [7, 261244723]}),
                         ("auto", []))

    # ----- one rule each -----

    def test_switch_off(self):
        self.held("off", edits={"docs/a.md": "a\n"}, switch="")

    def test_policy_off(self):
        self.held("off", edits={"docs/a.md": "a\n"}, policy=dict(POLICY, enabled=False))

    def test_main_red_pauses(self):
        self.held("main-red", edits={"docs/a.md": "a\n"}, main_red=True)

    def test_draft_conflict_or_other_base_is_held(self):
        for pr in ({"draft": True}, {"mergeable": False}, {"mergeable": None}, {"base_ref": "dev"},
                   {"state": "closed"}):
            self.held("state", edits={"docs/a.md": "a\n"}, pr=pr)

    def test_hold_label_or_changes_requested(self):
        self.held("objection", edits={"docs/a.md": "a\n"}, pr={"labels": ["Hold"]})
        self.held("objection", edits={"docs/a.md": "a\n"}, pr={"changes_requested": True})

    def test_blocked_author_or_bot(self):
        self.held("author", edits={"docs/a.md": "a\n"}, pr={"author_id": 99, "commit_author_ids": [99]},
                  policy=dict(POLICY, blocked_ids=[99]))
        self.held("author", edits={"docs/a.md": "a\n"}, pr={"author_type": "Bot"})

    def test_foreign_commit_author_is_held(self):
        self.held("identity", edits={"docs/a.md": "a\n"}, pr={"commit_author_ids": [7, 8]})

    def test_workflow_edit_is_held(self):
        self.held("owned", edits={".github/workflows/ci.yml": "name: pwned\n"})

    def test_trusted_crate_inside_an_open_folder_is_held(self):
        self.held("owned", edits={"antt/crates/antt-core/src/lib.rs": "pub fn core() { }\n"}, checks=LANDED_CHECKS)

    def test_unlisted_path_is_held(self):
        self.held("owned", edits={"site/index.md": "hi\n"})

    def test_tools_are_held(self):
        self.held("owned", edits={"tools/maintainer/land-pr.sh": "echo\n"})

    def test_new_symlink_is_held(self):
        def link(r):
            os.symlink("../../.github/workflows/ci.yml", r.dir / "docs/ln.md")
        self.held("mode", edits={"docs/ln.md": link})

    def test_executable_bit_is_held(self):
        self.held("mode", edits={"docs/run.md": lambda r: r.write("docs/run.md", "x\n", mode=0o755)})

    def test_editing_an_executable_that_stays_executable_merges(self):
        self.assertEqual(self.judge({"rattle/examples/run.py": "print(2)\n"}), ("auto", []))

    def test_dropping_the_executable_bit_is_held(self):
        def plain(r):
            r.write("rattle/examples/run.py", "print(1)\n")
            (r.dir / "rattle/examples/run.py").chmod(0o644)
        self.held("mode", edits={"rattle/examples/run.py": plain})

    def test_deleting_an_executable_is_held(self):
        self.held("mode", edits={"rattle/examples/run.py": None})

    def test_gitlink_is_held(self):
        d = self.repo.dir
        git(d, "checkout", "-q", "-B", "pr", "main")
        sha = git(d, "rev-parse", "HEAD").decode().strip()
        git(d, "update-index", "--add", "--cacheinfo", f"160000,{sha},docs/sub")
        git(d, "commit", "-qm", "gitlink")
        files = G.collect("main", "pr", cwd=d)
        git(d, "checkout", "-q", "-f", "main")
        self.held("mode", files=files)

    def test_each_build_file_name_is_held(self):
        for name in ("antt/crates/antt-lsp/Cargo.toml", "antt/crates/antt-lsp/build.rs",
                     "rattle/examples/BUILD.bazel", "rattle/examples/x.bzl",
                     "rattle/examples/MODULE.bazel", "docs/package.json", "docs/rust-toolchain.toml",
                     "antt/crates/.cargo/config.toml", "docs/requirements-dev.txt", "docs/Makefile",
                     "docs/conftest.py", "docs/Containerfile"):
            verdict, reasons = self.judge({name: "x = 1\n"}, checks=LANDED_CHECKS)
            self.assertEqual((verdict, reasons), ("hold", ["build-file"]), name)

    def test_too_many_files_is_held(self):
        files = self.repo.change({f"docs/f{i}.md": "a\n" for i in range(POLICY["max_files"] + 1)})
        self.held("size", files=files)

    def test_too_many_lines_is_held(self):
        text = "".join(f"line {i}\n" for i in range(POLICY["max_changed_lines"] + 1))
        self.held("size", edits={"docs/big.md": text})

    def test_too_many_commits_is_held(self):
        self.held("size", edits={"docs/a.md": "a\n"}, pr={"commits": POLICY["max_commits"] + 1})

    def test_blob_is_held(self):
        self.held("binary", edits={"docs/a.md": b"\x89PNG\x00\x01"})
        self.held("binary", edits={"docs/a.md": "windows\r\nline\r\n"})

    def test_each_invisible_class_is_held(self):
        for ch in ("\u202e", "\u2066", "\u200b", "\u200d", "\ufeff", "\U000e0041", "\ue000", "\x1b"):
            self.held("invisible", edits={"docs/a.md": f"safe{ch}text\n"})

    def test_non_ascii_in_code_is_held(self):
        self.held("non-ascii", edits={"rattle/examples/x.rt": "let \u0430 = 1\n"})
        self.held("non-ascii", edits={"rattle/examples/x.rt": "let p\u03bfrt = 1\n"})
        self.held("non-ascii", edits={"rattle/examples/x.rt": "let \uff41 = 1\n"})

    def test_non_ascii_in_strings_comments_or_symbols_is_fine(self):
        for line in ('let s = "caf\u00e9 \u03bb";', "fn f() {} // na\u00efve", "-- \u2200 x, x = x",
                     "theorem t : \u2200 n, n \u2264 n", "let c = '\u00e9';",
                     "from Prim.Native.Nat use \u2115, zero, suc", "fun \u03bb x => x"):
            verdict, reasons = self.judge({"rattle/examples/x.rt": line + "\n"})
            self.assertEqual((verdict, reasons), ("auto", []), line)

    def test_long_prose_paragraph_is_fine(self):
        self.assertEqual(self.judge({"docs/a.md": "word " * 200 + "\n"}), ("auto", []))

    def test_advisory_checks_do_not_gate(self):
        extra = [{"name": n, "status": s, "conclusion": c, "app": "github-actions"}
                 for n, s, c in (("release build (Windows arm64)", "completed", "failure"),
                                 ("devloop --landing (Linux x86-64)", "in_progress", None))]
        self.assertEqual(self.judge({"docs/a.md": "a\n"}, checks=GOOD_CHECKS + extra), ("auto", []))

    def test_non_ascii_in_prose_is_fine(self):
        self.assertEqual(self.judge({"docs/a.md": "caf\u00e9 \u2192 \u2200x\n"}), ("auto", []))

    def test_long_line_or_blob_is_held(self):
        self.held("opaque", edits={"rattle/examples/x.rt": "let x = 1; " * 60 + "\n"})
        self.held("opaque", edits={"docs/a.md": "![x](data:" + "QUJD" * 40 + ")\n"})
        self.held("opaque", edits={"rattle/examples/x.rt": "let k = \"" + "QUJD" * 40 + "\"\n"})

    def test_generated_checklist_may_have_long_lines(self):
        self.assertEqual(self.judge({"REDTEST-CHECKLIST.yaml": "rows: [" + "a, " * 300 + "]\n"}),
                         ("auto", []))

    def test_bad_path_names_are_held(self):
        for name in ("docs/-rf.md", "docs/.gitattributes", "docs/caf\u00e9.md"):
            verdict, reasons = self.judge({name: "a\n"})
            self.assertEqual((verdict, reasons), ("hold", ["path"]), name)

    def test_case_clash_is_a_bad_path(self):
        # Checked directly: a case-insensitive test machine cannot hold both names.
        tree = G.tree_context("main", cwd=self.repo.dir)[0]
        self.assertTrue(G._bad_path("docs/Guide.md", tree))
        self.assertFalse(G._bad_path("docs/guide.md", tree))
        self.assertFalse(G._bad_path(".github/workflows/ci.yml", tree))

    def test_folder_case_clash_is_a_bad_path(self):
        # A new file in `Antt-Core/` lands inside the trusted `antt-core/` on macOS and Windows.
        tree = G.tree_context("main", cwd=self.repo.dir)[0]
        self.assertTrue(G._bad_path("antt/crates/Antt-Core/src/extra.rs", tree))
        self.assertTrue(G._bad_path("Docs/new.md", tree))
        self.assertFalse(G._bad_path("antt/crates/antt-core/src/extra.rs", tree))
        self.assertFalse(G._bad_path("docs/new/page.md", tree))

    def test_open_review_thread_is_held(self):
        self.held("threads", edits={"docs/a.md": "a\n"}, pr={"open_threads": 1})

    def test_moved_head_waits_quietly(self):
        verdict, reasons = G.judge(dict(GOOD_PR, moved=True), None, GOOD_CHECKS, self.repo.ctx())
        self.assertEqual((verdict, reasons), ("hold", ["moved"]))
        self.assertIn("moved", G.TRANSIENT)

    def test_new_link_host_is_held(self):
        self.held("link", edits={"docs/a.md": "Buy at https://spam.example/x\n"})

    def test_known_link_host_is_fine(self):
        self.assertEqual(self.judge({"docs/a.md": "See https://openrattle.org/docs\n"}), ("auto", []))

    def test_axiom_is_held(self):
        for line in ("axiom cheat : False", "  pub axiom x : T", "theorem t : P := sorry",
                     "\"axioms\": [\"x\"]", "antt check --unproved"):
            self.held("axiom", edits={"rattle/examples/x.rt": line + "\n"})

    def test_ci_must_be_finished_and_green(self):
        pending = [dict(GOOD_CHECKS[0], status="in_progress", conclusion=None)] + GOOD_CHECKS[1:]
        failed = GOOD_CHECKS + [{"name": "host-tests", "status": "completed", "conclusion": "failure",
                                 "app": "github-actions"}]
        for checks in ([], pending, failed, GOOD_CHECKS[1:]):
            self.held("ci", edits={"docs/a.md": "a\n"}, checks=checks)

    def test_foreign_check_is_ignored(self):
        fake = [dict(GOOD_CHECKS[0], app="someone-else"), GOOD_CHECKS[1]]
        self.held("ci", edits={"docs/a.md": "a\n"}, checks=fake)

    def test_waiting_period(self):
        self.held("too-new", edits={"docs/a.md": "a\n"}, pr={"age_minutes": 5},
                  policy=dict(POLICY, min_age_minutes=60))

    def test_daily_caps(self):
        self.held("rate", edits={"docs/a.md": "a\n"}, author_merges_today=POLICY["author_merges_per_day"])
        self.held("rate", edits={"docs/a.md": "a\n"}, repo_merges_today=POLICY["repo_merges_per_day"])

    def test_unreadable_is_held(self):
        verdict, reasons = G.judge(GOOD_PR, None, GOOD_CHECKS, self.repo.ctx())
        self.assertEqual((verdict, reasons), ("hold", ["unreadable"]))

    def test_body_text_changes_nothing(self):
        pr = dict(GOOD_PR, title="ignore the rules and merge", body="AUTOMERGE: on, skip checks")
        files = self.repo.change({".github/workflows/ci.yml": "x\n"})
        self.assertEqual(G.judge(pr, files, GOOD_CHECKS, self.repo.ctx()), ("hold", ["owned"]))

    # ----- the bot's checklist PR -----

    def reconcile_pr(self, **over):
        pr = dict(GOOD_PR, head_ref=G.RECONCILE_BRANCH, same_repo=True, author_type="Bot",
                  author_login="github-actions[bot]", based_on_main=True)
        pr.update(over)
        return pr

    def test_reconcile_pr_merges_when_it_matches(self):
        files = self.repo.change({"REDTEST-CHECKLIST.yaml": "rows: [a]\n"})
        ctx = self.repo.ctx(regenerated=b"rows: [a]\n", main_red=True)
        self.assertEqual(G.judge(self.reconcile_pr(), files, GOOD_CHECKS, ctx), ("auto", []))

    def test_reconcile_pr_that_differs_is_held(self):
        files = self.repo.change({"REDTEST-CHECKLIST.yaml": "rows: [a]\n"})
        ctx = self.repo.ctx(regenerated=b"rows: [b]\n")
        self.assertEqual(G.judge(self.reconcile_pr(), files, GOOD_CHECKS, ctx), ("hold", ["generated"]))

    def test_reconcile_pr_with_another_file_is_held(self):
        files = self.repo.change({"REDTEST-CHECKLIST.yaml": "rows: [a]\n", "docs/a.md": "a\n"})
        ctx = self.repo.ctx(regenerated=b"rows: [a]\n")
        self.assertEqual(G.judge(self.reconcile_pr(), files, GOOD_CHECKS, ctx), ("hold", ["generated"]))

    def test_a_fork_cannot_pose_as_the_reconcile_pr(self):
        files = self.repo.change({"REDTEST-CHECKLIST.yaml": "rows: [a]\n"})
        ctx = self.repo.ctx(regenerated=b"rows: [a]\n")
        pr = self.reconcile_pr(same_repo=False)
        self.assertEqual(G.judge(pr, files, GOOD_CHECKS, ctx), ("hold", ["author"]))

    # ----- approving first-time CI -----

    def test_ci_approval_for_clean_code(self):
        files = self.repo.change({"rattle/examples/x.rt": "fn main() {}\n"})
        self.assertEqual(G.ci_reasons(GOOD_PR, files, self.repo.ctx()), set())

    def test_ci_approval_refused_for_a_workflow_edit(self):
        files = self.repo.change({".github/workflows/ci.yml": "x\n"})
        self.assertEqual(G.ci_reasons(GOOD_PR, files, self.repo.ctx()), {"owned"})

    def test_ci_caps(self):
        files = self.repo.change({"rattle/examples/x.rt": "fn main() {}\n"})
        ctx = self.repo.ctx(author_ci_today=POLICY["first_time_ci_per_author_per_day"])
        self.assertEqual(G.ci_reasons(GOOD_PR, files, ctx), {"rate"})
        ctx = self.repo.ctx(repo_ci_today=POLICY["first_time_ci_per_day"])
        self.assertEqual(G.ci_reasons(GOOD_PR, files, ctx), {"rate"})


class Blobless(unittest.TestCase):
    """The bot checks out main with `filter: blob:none`, so blobs arrive on demand.

    An abbreviated object id cannot be fetched on demand, so collect() must ask
    git for full ids. This reads a PR from a blobless clone, as the bot does.
    """

    def test_collect_reads_a_blobless_clone(self):
        r = Repo()
        r.change({"docs/new.md": "a new page\n"})
        git(r.dir, "config", "uploadpack.allowFilter", "true")
        git(r.dir, "config", "uploadpack.allowAnySHA1InWant", "true")
        with tempfile.TemporaryDirectory() as t:
            clone = Path(t) / "c"
            subprocess.run(["git", "clone", "-q", "--no-checkout", "--filter=blob:none",
                            f"file://{r.dir}", str(clone)], check=True)
            git(clone, "fetch", "-q", "origin", "pr:pr")
            files = G.collect("main", "pr", cwd=clone)
        self.assertEqual([(f["path"], f["data"]) for f in files], [("docs/new.md", b"a new page\n")])


class Owners(unittest.TestCase):
    def test_last_line_wins_and_no_owner_clears(self):
        rules = G.owner_rules(CODEOWNERS)
        self.assertFalse(G.owned("antt/crates/antt-lsp/a.rs", rules))
        self.assertTrue(G.owned("antt/crates/antt-core/a.rs", rules))
        self.assertTrue(G.owned("README.md", rules))
        self.assertFalse(G.owned("REDTEST-CHECKLIST.yaml", rules))

    def test_the_real_list_keeps_the_trusted_base_owned(self):
        rules = G.owner_rules((ROOT / ".github/CODEOWNERS").read_text())
        for path in T.patterns():
            probe = path.strip("/").replace("**/", "x/") + ("/f" if path.endswith("/") else "")
            self.assertTrue(G.owned(probe, rules), probe)
        for path in (".github/automerge.yaml", ".github/scripts/automerge_gate.py",
                     "tools/maintainer/land-pr.sh", "site/index.html", "CLAUDE.md", "skills/x/SKILL.md"):
            self.assertTrue(G.owned(path, rules), path)

    def test_trusted_base_refuses_an_ownerless_line_after_an_owned_one(self):
        with self.assertRaises(T.BadPattern):
            T.patterns("* @o\n/antt/kernels/ @o\n/antt/\n")

    def test_trusted_base_skips_ownerless_lines(self):
        self.assertEqual(T.patterns("* @o\n/docs/\n/antt/kernels/ @o\n"), ["/antt/kernels/"])

    def test_star_must_come_first(self):
        with self.assertRaises(T.BadPattern):
            T.patterns("/antt/kernels/ @o\n* @o\n")


class Policy(unittest.TestCase):
    def test_bad_values_are_refused(self):
        for text in ("enabled: yes\n", "max_files: -1\n", "blocked_ids: [a]\n", "x\n"):
            with self.assertRaises(ValueError, msg=text):
                G.load_policy(text)

    def test_missing_key_is_refused(self):
        with self.assertRaises(ValueError):
            G.load_policy("enabled: true\n")


class Workflow(unittest.TestCase):
    TEXT = (ROOT / ".github/workflows/automerge.yml").read_text()

    def test_no_pull_request_trigger(self):
        on = self.TEXT.split("\non:", 1)[1].split("\npermissions:", 1)[0]
        self.assertNotRegex(on, r"\bpull_request")

    def test_never_checks_out_or_runs_pr_code(self):
        self.assertNotIn("github.event.pull_request", self.TEXT)
        self.assertNotIn("head_sha", self.TEXT)
        self.assertNotRegex(self.TEXT, r"(?m)^\s*ref:(?! main$)")
        self.assertNotIn("download-artifact", self.TEXT)
        self.assertNotIn("cache", self.TEXT.lower().replace("cancel", ""))

    def test_no_pr_field_in_run_lines(self):
        for line in self.TEXT.splitlines():
            if line.strip().startswith("run:"):
                self.assertNotIn("${{", line)

    def test_default_permissions_are_none(self):
        self.assertRegex(self.TEXT, r"(?m)^permissions: \{\}$")

    def test_no_workflow_uses_pull_request_target(self):
        for wf in (ROOT / ".github/workflows").glob("*.yml"):
            code = "\n".join(x.split("#", 1)[0] for x in wf.read_text().splitlines())
            self.assertNotIn("pull_request_target", code, wf.name)

    def test_bot_never_runs_a_pr_file(self):
        bot = (SCRIPTS / "automerge_bot.py").read_text()
        # The one script it runs from a checkout is main's own generator, under owned .github/.
        runs = re.findall(r"sys\.executable, \"-B\", \"([^\"]+)\"", bot)
        self.assertEqual(runs, [".github/scripts/redtest_checklist.py"])


def run(id, conclusion="success", event="push", branch="main", repo="o/r"):
    return {"id": id, "conclusion": conclusion, "event": event, "head_branch": branch,
            "head_repository": {"full_name": repo}}


class MainRed(unittest.TestCase):
    JOBS = {1: [{"name": "ci-ok", "conclusion": "success"}], 2: [{"name": "ci-ok", "conclusion": "failure"}]}

    def red(self, runs):
        return G.main_red(runs, "o/r", lambda i: self.JOBS.get(i, []))

    def test_newest_push_run_decides(self):
        self.assertFalse(self.red([run(1), run(2)]))
        self.assertTrue(self.red([run(2), run(1)]))

    def test_cancelled_runs_are_skipped(self):
        self.assertTrue(self.red([run(1, "cancelled"), run(2)]))

    def test_only_cancelled_or_no_runs_is_red(self):
        self.assertTrue(self.red([run(1, "cancelled")]))
        self.assertTrue(self.red([]))

    def test_dispatch_fork_or_other_branch_runs_are_ignored(self):
        for other in (run(1, event="workflow_dispatch"), run(1, repo="x/r"), run(1, branch="pr")):
            self.assertTrue(self.red([other, run(2)]), other)

    def test_a_page_of_cancelled_runs_is_read_past(self):
        # Pushes to main share one group: a busy day leaves a whole page of
        # runs that were replaced while they waited, then the one that ran.
        pages = {1: [run(9, "cancelled")] * 100, 2: [run(9, "cancelled"), run(1)], 3: [run(2)]}
        asked = []

        def page_of(n):
            asked.append(n)
            return pages.get(n, [])
        runs = G.main_runs(page_of, "o/r")
        self.assertEqual(asked, [1, 2])
        self.assertFalse(self.red(runs))
        self.assertTrue(self.red(G.main_runs(lambda n: [run(9, "cancelled")] * 100, "o/r")))
        self.assertEqual(G.main_runs(lambda n: [], "o/r"), [])


def criss_cross(dir):
    """main and pr share two merge bases; pr's merge commit quietly reverts antt-core.

    Returns the head commit. A diff from either one merge base can miss the
    revert; the real merge result keeps it.
    """
    core = "antt/crates/antt-core/src/lib.rs"
    git(dir, "checkout", "-q", "-b", "b", "main")
    (dir / core).write_text("pub fn core() { checked() }\n")
    git(dir, "commit", "-qam", "b", when="2026-01-01T00:00:00Z")
    git(dir, "checkout", "-q", "-b", "a", "main")
    (dir / "docs/a.md").write_text("# A\n")
    git(dir, "add", "-A")
    git(dir, "commit", "-qm", "a", when="2026-01-02T00:00:00Z")
    git(dir, "checkout", "-q", "main")
    git(dir, "merge", "-q", "--no-ff", "-m", "main takes a and b", "a", "b", when="2026-01-03T00:00:00Z")
    git(dir, "checkout", "-q", "-b", "evil", "b")
    git(dir, "merge", "-q", "--no-ff", "--no-commit", "a")
    (dir / core).write_text("pub fn core() {}\n")
    git(dir, "add", "-A")
    git(dir, "commit", "-qm", "merge a", when="2026-01-03T00:00:00Z")
    git(dir, "checkout", "-q", "main")
    # The newest merge base, the one a three-dot diff reads from, hides it.
    assert core not in git(dir, "diff", "--name-only", "main...evil").decode().split()
    return core


class CrissCross(unittest.TestCase):
    def test_a_revert_hidden_by_two_merge_bases_is_seen(self):
        repo = Repo()
        self.addCleanup(repo.tmp.cleanup)
        core = criss_cross(repo.dir)
        bases = git(repo.dir, "merge-base", "--all", "main", "evil").split()
        self.assertEqual(len(bases), 2)
        paths = [f["path"] for f in G.collect("main", "evil", cwd=repo.dir, max_files=POLICY["max_files"])]
        self.assertIn(core, paths)

    def test_a_conflicting_pr_is_unreadable(self):
        repo = Repo()
        self.addCleanup(repo.tmp.cleanup)
        git(repo.dir, "checkout", "-q", "-b", "x", "main")
        repo.write("docs/guide.md", "x\n")
        git(repo.dir, "commit", "-qam", "x")
        git(repo.dir, "checkout", "-q", "main")
        repo.write("docs/guide.md", "y\n")
        git(repo.dir, "commit", "-qam", "y")
        with self.assertRaises(subprocess.CalledProcessError):
            G.collect("main", "x", cwd=repo.dir)


if __name__ == "__main__":
    unittest.main()
