"""The queue of workflow runs stays bounded (#793).

Three parts: what ci_queue.py cancels, what a push to main is judged by, and
what the workflow files themselves must keep (their groups, their triggers,
the required check). The workflow tests fill in each concurrency group as
GitHub would for a given event, so they check what a group does, not how it
is spelled.
"""
import datetime as dt
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import ci_queue as Q

WORKFLOWS = Path(__file__).resolve().parents[1] / "workflows"
REPO = "o/r"
NOW = dt.datetime(2026, 12, 20, 16, 0, tzinfo=dt.timezone.utc)


# ---------- reading workflow files ----------

def workflow_texts():
    return {p.name: p.read_text(encoding="utf-8") for p in sorted(WORKFLOWS.glob("*.yml"))}


def triggers(text):
    """The events under `on:`, each with the lines nested under it."""
    block = re.search(r"^on:\n((?:(?: .*)?\n)+)", text, re.M)[1]
    found, name = {}, None
    for line in block.splitlines():
        m = re.match(r"^  ([a-z_]+):", line)
        if m:
            name = m[1]
            found[name] = ""
        elif name and line.startswith("    "):
            found[name] += line + "\n"
    return found


def concurrency(text):
    """(group, cancel-in-progress) as written at the top level, or None."""
    m = re.search(r"^concurrency:\n  group: (.+)\n(?:  #.*\n)*(?:  cancel-in-progress: (.+)\n)?", text, re.M)
    return (m[1].strip(), (m[2] or "false").strip()) if m else None


def jobs(text):
    """Each job's id with its own lines."""
    body = text[re.search(r"^jobs:\n", text, re.M).end():]
    return {m[1]: m[2] for m in re.finditer(r"^  ([\w-]+):\n((?:(?:    .*|\s*#.*)?\n)*)", body, re.M)}


# ---------- GitHub's expressions, as far as the groups use them ----------

TOKEN = re.compile(r"\s*(?:(\|\||&&|==|!=|!|\(|\)|,)|'((?:[^']|'')*)'|(\d+)|([A-Za-z_][\w.]*))")


class Expression:
    def __init__(self, text, context):
        self.tokens, self.context, at = [], context, 0
        text = text.strip()
        while at < len(text):
            m = TOKEN.match(text, at)
            if not m:
                raise ValueError(f"cannot read {text[at:]!r}")
            op, string, number, word = m.groups()
            self.tokens.append(("op", op) if op else ("str", string.replace("''", "'")) if string is not None
                               else ("num", int(number)) if number else ("word", word))
            at = m.end()
        self.at = 0

    def peek(self):
        return self.tokens[self.at] if self.at < len(self.tokens) else (None, None)

    def take(self, op=None):
        token = self.peek()
        if op is not None and token != ("op", op):
            raise ValueError(f"expected {op}, got {token}")
        self.at += 1
        return token

    def value(self):
        result = self.either()
        if self.at != len(self.tokens):
            raise ValueError(f"left over: {self.tokens[self.at:]}")
        return result

    def either(self):
        left = self.both()
        while self.peek() == ("op", "||"):
            self.take()
            right = self.both()
            left = left if truthy(left) else right
        return left

    def both(self):
        left = self.equal()
        while self.peek() == ("op", "&&"):
            self.take()
            right = self.equal()
            left = right if truthy(left) else left
        return left

    def equal(self):
        left = self.unary()
        if self.peek() in (("op", "=="), ("op", "!=")):
            op = self.take()[1]
            right = self.unary()
            return (left == right) == (op == "==")
        return left

    def unary(self):
        if self.peek() == ("op", "!"):
            self.take()
            return not truthy(self.unary())
        kind, token = self.take()
        if kind == "op" and token == "(":
            inner = self.either()
            self.take(")")
            return inner
        if kind in ("str", "num"):
            return token
        if kind != "word":
            raise ValueError(f"unexpected {token}")
        if self.peek() == ("op", "("):
            self.take()
            args = []
            while self.peek() != ("op", ")"):
                args.append(self.either())
                if self.peek() == ("op", ","):
                    self.take()
            self.take(")")
            if token != "format":
                raise ValueError(f"unknown function {token}")
            return re.sub(r"\{(\d+)\}", lambda m: shown(args[1 + int(m[1])]), args[0])
        if token in ("true", "false", "null"):
            return {"true": True, "false": False, "null": None}[token]
        at = self.context
        for part in token.split("."):
            at = at.get(part) if isinstance(at, dict) else None
        return at


def truthy(value):
    return value not in (None, False, "", 0)


def shown(value):
    return "" if value is None else str(value).lower() if isinstance(value, bool) else str(value)


def fill(template, context):
    """A workflow string with each ${{ }} filled in for one event."""
    return re.sub(r"\$\{\{(.*?)\}\}", lambda m: shown(Expression(m[1], context).value()), template)


def group_of(text, context):
    """(group, cancels a run in progress) of a workflow for one event."""
    group, cancel = concurrency(text)
    return fill(group, context), fill(cancel, context) == "true"


def event(name, ref="refs/heads/main", number=None, action=None, sha="a" * 40, pr_input=None):
    payload = {"action": action}
    if number is not None:
        payload["pull_request"] = {"number": number}
    return {"github": {"event_name": name, "ref": ref, "sha": sha, "event": payload},
            "inputs": {"pr": pr_input} if pr_input else {}}


def pull(number, action="synchronize", ref=None):
    return event("pull_request", ref or f"refs/pull/{number}/merge", number, action)


# ---------- what the sweep cancels ----------

def ago(minutes):
    return (NOW - dt.timedelta(minutes=minutes)).strftime("%Y-%m-%dT%H:%M:%SZ")


def a_run(id, event="pull_request", branch="topic", sha="s1", minutes=60, status="queued", repo=REPO, workflow=1):
    return {"id": id, "event": event, "head_branch": branch, "head_sha": sha, "created_at": ago(minutes),
            "status": status, "workflow_id": workflow, "name": f"w{workflow}",
            "head_repository": {"full_name": repo}}


def a_pr(number, sha="s1", ref="topic", repo=REPO, closed=None):
    return {"number": number, "head": {"sha": sha, "ref": ref, "repo": {"full_name": repo}},
            "closed_at": ago(closed) if closed is not None else None}


def planned(runs, open_prs=(), closed_prs=(), started=(), own=None):
    return {i: (why, force) for i, why, force in Q.plan(
        runs, list(open_prs), list(closed_prs), REPO, NOW, lambda r: r["id"] in started, own)}


class Sweep(unittest.TestCase):
    def test_a_closed_pull_requests_runs_are_cancelled(self):
        runs = [a_run(1, minutes=3),                                               # its gate run
                a_run(2, "dynamic", "refs/pull/7/head", minutes=3),                # code scanning's run for it
                a_run(3, minutes=3, status="in_progress"),                         # running counts too
                a_run(4, minutes=3, repo="fork/r"),                                # a fork's pull request
                a_run(5, minutes=3, repo=None)]                                    # the fork is deleted
        runs[4]["head_repository"] = None
        got = planned(runs, closed_prs=[a_pr(7, closed=2)])
        self.assertEqual(sorted(got), [1, 2, 3, 4, 5])
        # Such a run may be force-cancelled: nobody needs its `always()` job.
        self.assertTrue(all(force for _, force in got.values()))

    def test_an_open_pull_requests_head_is_never_cancelled(self):
        runs = [a_run(1, minutes=500), a_run(2, "dynamic", "refs/pull/7/head", minutes=500)]
        self.assertEqual(planned(runs, open_prs=[a_pr(7)]), {})
        # Not even when a closed pull request has the same commit (a land
        # branch and the contributor's branch can share one).
        self.assertEqual(planned(runs, open_prs=[a_pr(7)], closed_prs=[a_pr(8, closed=1)]), {})

    def test_a_commit_no_pull_request_has_waits_out_the_grace_period(self):
        # Superseded, or closed too long ago to be in the list: only age
        # tells, and a pull request opened a moment ago may not be listed yet.
        young, old = a_run(1, sha="gone", minutes=9), a_run(2, sha="gone", minutes=11)
        self.assertEqual(sorted(planned([young, old], open_prs=[a_pr(7)])), [2])

    def test_a_run_made_after_the_close_is_not_taken_for_the_closed_one(self):
        # PR 8 closed five minutes ago; a run made two minutes ago with the
        # same commit belongs to a pull request opened since.
        self.assertEqual(planned([a_run(1, minutes=2)], closed_prs=[a_pr(8, closed=5)]), {})

    def test_on_main_an_older_run_that_has_not_started_is_cancelled(self):
        runs = [a_run(1, "push", "main", minutes=30), a_run(2, "push", "main", minutes=20),
                a_run(3, "push", "main", minutes=10)]
        got = planned(runs)
        self.assertEqual(sorted(got), [1, 2])
        self.assertFalse(any(force for _, force in got.values()))
        # Code scanning's runs on main are swept the same way.
        self.assertEqual(sorted(planned([a_run(1, "dynamic", "main", minutes=30),
                                         a_run(2, "dynamic", "main", minutes=5)])), [1])

    def test_a_started_run_on_main_is_never_cancelled(self):
        runs = [a_run(1, "push", "main", minutes=30, status="in_progress"),
                a_run(2, "push", "main", minutes=20),   # reads `queued`, yet a job of it has run
                a_run(3, "push", "main", minutes=10)]
        self.assertEqual(planned(runs, started={2}), {})

    def test_queued_does_not_mean_not_started(self):
        # A run is `queued` again whenever its next job waits for a runner.
        self.assertFalse(Q.started([]))
        self.assertFalse(Q.started([{"status": "queued", "conclusion": None}]))
        self.assertFalse(Q.started([{"status": "completed", "conclusion": "skipped"}]))
        self.assertTrue(Q.started([{"status": "completed", "conclusion": "success"},
                                   {"status": "queued", "conclusion": None}]))
        self.assertTrue(Q.started([{"status": "in_progress", "conclusion": None}]))

    def test_each_workflow_on_main_keeps_its_newest_run(self):
        runs = [a_run(1, "push", "main", minutes=30, workflow=1), a_run(2, "push", "main", minutes=20, workflow=2)]
        self.assertEqual(planned(runs), {})

    def test_other_runs_on_main_are_left_alone(self):
        runs = [a_run(i, kind, "main", minutes=500 - i) for i, kind in enumerate(
            ["schedule", "workflow_run", "workflow_dispatch", "issues", "issue_comment"], 1)]
        runs += [a_run(9, "schedule", "main", minutes=1), a_run(10, "workflow_dispatch", "main", minutes=1)]
        self.assertEqual(planned(runs), {})

    def test_a_branch_without_an_open_pull_request_runs_nothing(self):
        runs = [a_run(1, "workflow_dispatch", "land-7", minutes=31), a_run(2, "push", "land-7", minutes=31),
                a_run(3, "workflow_dispatch", "land-7", minutes=29),      # the PR may be opened next
                a_run(4, "workflow_dispatch", "upstream-sync", minutes=90),
                a_run(5, "workflow_dispatch", "land-7", minutes=90, repo="fork/r")]
        got = planned(runs, open_prs=[a_pr(3, ref="upstream-sync"), a_pr(4, ref="land-7", repo="fork/r")])
        self.assertEqual(sorted(got), [1, 2])

    def test_the_sweep_never_cancels_itself_or_a_finished_run(self):
        runs = [a_run(1, sha="gone"), a_run(2, sha="gone", status="completed")]
        self.assertEqual(planned(runs, own=1), {})

    def fake(self, runs, still=(), open_prs=(), closed_prs=()):
        """An API with `runs` active; after the cancels only `still` are."""
        calls, state = [], {"runs": runs}
        quiet = mock.patch.object(Q, "log", lambda msg: None)   # not into the job's summary
        quiet.start()
        self.addCleanup(quiet.stop)

        def pages(path):
            if "/pulls?" in path:
                return list(open_prs)
            status = re.search(r"status=(\w+)", path)[1]
            return [r for r in state["runs"] if r["status"] == status]

        def api(path, *args, check=True):
            if "-X" in args:
                calls.append(path.rsplit("/", 2)[-2:])
                return {}
            if path.endswith("/jobs?per_page=100"):
                return {"jobs": []}
            return list(closed_prs)

        def sleep(seconds):
            state["runs"] = [r for r in runs if r["id"] in still]
        return calls, dict(api=api, pages=pages, sleep=sleep, now=NOW)

    def test_a_cancelled_run_that_still_waits_is_force_cancelled(self):
        # Run 1 keeps waiting for its `always()` job; run 2 went away.
        runs = [a_run(1, sha="gone"), a_run(2, sha="gone")]
        calls, fake = self.fake(runs, still={1})
        Q.sweep(REPO, False, **fake)
        self.assertEqual(calls, [["1", "cancel"], ["2", "cancel"], ["1", "force-cancel"]])

    def test_a_run_on_main_is_never_force_cancelled(self):
        runs = [a_run(1, "push", "main", minutes=30), a_run(2, "push", "main", minutes=5)]
        calls, fake = self.fake(runs, still={1, 2})
        Q.sweep(REPO, False, **fake)
        self.assertEqual(calls, [["1", "cancel"]])

    def test_a_dry_run_cancels_nothing(self):
        calls, fake = self.fake([a_run(1, sha="gone")], still={1})
        Q.sweep(REPO, True, **fake)
        self.assertEqual(calls, [])

    def test_one_sweep_spends_a_bounded_share_of_the_api_budget(self):
        runs = [a_run(i, sha="gone") for i in range(1, Q.MAX_CANCELS + 50)]
        calls, fake = self.fake(runs)
        Q.sweep(REPO, False, **fake)
        self.assertEqual(len(calls), Q.MAX_CANCELS)
        # Six sweeps an hour, each cancel and job read one call, the token has 1000.
        self.assertLessEqual(6 * (2 * Q.MAX_CANCELS + Q.MAX_JOB_READS), 1500)

    def test_past_the_job_read_limit_a_run_counts_as_started(self):
        runs = [a_run(i, "push", "main", minutes=1000 - i) for i in range(1, Q.MAX_JOB_READS + 20)]
        calls, fake = self.fake(runs)
        Q.sweep(REPO, False, **fake)
        self.assertEqual(len(calls), Q.MAX_JOB_READS)


# ---------- what a push to main is judged by ----------

def main_run(id, conclusion="failure", event="push", sha=None, branch="main", repo=REPO):
    return {"id": id, "conclusion": conclusion, "event": event, "head_branch": branch,
            "head_sha": sha or f"sha{id}", "head_repository": {"full_name": repo}}


class PassedBase(unittest.TestCase):
    # The landing gate is advisory and red on main, so a run whose ci-ok
    # passed still ends `failure`: the job decides, not the run.
    JOBS = {1: [{"name": "ci-ok", "conclusion": "success"}, {"name": "landing", "conclusion": "failure"}],
            2: [{"name": "ci-ok", "conclusion": "failure"}]}

    def base(self, runs):
        return Q.passed_base(runs, REPO, lambda i: self.JOBS.get(i, []))

    def test_the_newest_finished_run_decides(self):
        self.assertEqual(self.base([main_run(1), main_run(2)]), "sha1")
        # After a red run every job runs again: an older green one is not used.
        self.assertIsNone(self.base([main_run(2), main_run(1)]))
        self.assertIsNone(self.base([]))

    def test_cancelled_runs_tested_nothing(self):
        self.assertEqual(self.base([main_run(9, "cancelled"), main_run(1)]), "sha1")
        self.assertIsNone(self.base([main_run(1, "cancelled")]))

    def test_only_runs_of_main_in_this_repo_count(self):
        for other in (main_run(1, branch="topic"), main_run(1, repo="fork/r"), main_run(1, event="pull_request")):
            self.assertIsNone(self.base([other, main_run(2)]), other)
        self.assertEqual(self.base([main_run(1, event="workflow_dispatch")]), "sha1")


def step_script(workflow, step_id):
    """The `run:` text of one step, as the runner would get it."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8")
    block = re.search(rf"^      - id: {step_id}\n(?:        .*\n)*?        run: \|\n((?:(?:          .*)?\n)+)", text, re.M)[1]
    return "".join(line[10:] if line.strip() else "\n" for line in block.splitlines(keepends=True))


STUB = "import os, sys\nb = os.environ.get('STUB_BASE')\n" \
       "if sys.argv[1:] != ['passed-base', 'antt.yml'] or not b: sys.exit(1)\nprint(b)\n"


class WhatAPushToMainStarts(unittest.TestCase):
    """Runs the `changes` job's own script from antt.yml in a small repository."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)
        self.git("init", "-q", "-b", "main")
        (self.dir / "run.sh").write_text(step_script("antt.yml", "diff"))
        self.first = self.commit({"antt/a.rs": "1", "stack/s.rs": "1", "docs/d.md": "1",
                                  ".github/scripts/ci_queue.py": STUB, ".gitignore": "run.sh\nout\n"})

    def git(self, *args):
        env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@t", GIT_COMMITTER_NAME="t",
                   GIT_COMMITTER_EMAIL="t@t", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_SYSTEM=os.devnull)
        return subprocess.run(["git", *args], cwd=self.dir, env=env, check=True,
                              capture_output=True, text=True).stdout.strip()

    def commit(self, files):
        for path, data in files.items():
            (self.dir / path).parent.mkdir(parents=True, exist_ok=True)
            (self.dir / path).write_text(data)
        self.git("add", "-A")
        self.git("commit", "-qm", "c")
        return self.git("rev-parse", "HEAD")

    def outputs(self, event="push", ref="main", passed=None, base="", head=""):
        out = self.dir / "out"
        out.write_text("")
        env = {k: v for k, v in os.environ.items() if k != "STUB_BASE"}
        env.update(EVENT=event, REF=ref, BASE=base, HEAD=head, GITHUB_OUTPUT=str(out))
        if passed:
            env["STUB_BASE"] = passed
        subprocess.run(["bash", "-e", "run.sh"], cwd=self.dir, env=env, check=True, capture_output=True)
        return dict(line.split("=") for line in out.read_text().split())

    def test_a_push_of_only_pages_and_docs_starts_no_heavy_job(self):
        self.commit({"docs/d.md": "2", "site/index.html": "2", "rfcs/r.md": "2", "README.md": "2"})
        self.assertEqual(self.outputs(passed=self.first), {"antt": "false", "stack": "false"})
        self.assertEqual(self.outputs("workflow_dispatch", passed=self.first), {"antt": "false", "stack": "false"})

    def test_a_push_that_touches_code_starts_its_jobs(self):
        self.commit({"antt/a.rs": "2"})
        self.assertEqual(self.outputs(passed=self.first), {"antt": "true", "stack": "false"})
        self.commit({"stack/s.rs": "2"})
        self.assertEqual(self.outputs(passed=self.first), {"antt": "true", "stack": "true"})

    def test_a_change_whose_own_run_was_replaced_is_still_tested(self):
        # The push that changed antt/ never ran: a docs push took its place
        # in the queue. Judged by its own parent, that docs push would start
        # nothing, and the antt change would never be tested on main.
        self.commit({"antt/a.rs": "2"})
        self.commit({"docs/d.md": "2"})
        self.assertEqual(self.outputs(passed=self.first), {"antt": "true", "stack": "false"})

    def test_with_no_commit_that_passed_everything_runs(self):
        self.commit({"docs/d.md": "2"})
        self.assertEqual(self.outputs(), {"antt": "true", "stack": "true"})
        self.assertEqual(self.outputs(passed="0" * 40), {"antt": "true", "stack": "true"})
        self.git("checkout", "-q", "--orphan", "other")
        aside = self.commit({"docs/x.md": "1"})
        self.git("checkout", "-q", "main")
        self.assertEqual(self.outputs(passed=aside), {"antt": "true", "stack": "true"})

    def test_a_pull_request_is_judged_by_its_merge(self):
        self.git("checkout", "-q", "-b", "topic")
        docs = self.commit({"docs/d.md": "2"})
        code = self.commit({"stack/s.rs": "2"})
        # A pull request never asks which commit passed: STUB_BASE is unset.
        self.assertEqual(self.outputs("pull_request", "7/merge", base=self.first, head=docs),
                         {"antt": "false", "stack": "false"})
        self.assertEqual(self.outputs("pull_request", "7/merge", base=self.first, head=code),
                         {"antt": "false", "stack": "true"})
        # A pull request whose branch is named main is still a pull request.
        self.assertEqual(self.outputs("pull_request", "main", base=self.first, head=docs),
                         {"antt": "false", "stack": "false"})


# ---------- what the workflow files must keep ----------

class Workflows(unittest.TestCase):
    def setUp(self):
        self.texts = workflow_texts()
        self.on = {name: triggers(text) for name, text in self.texts.items()}

    def test_the_expression_reader_reads_what_the_groups_use(self):
        ctx = pull(7)
        self.assertEqual(fill("a-${{ github.ref }}", ctx), "a-refs/pull/7/merge")
        self.assertEqual(fill("${{ github.event_name == 'push' && format('-{0}', github.sha) || '' }}", ctx), "")
        self.assertEqual(fill("${{ github.event.pull_request.number || inputs.pr }}", event("workflow_dispatch", pr_input="9")), "9")
        self.assertEqual(fill("${{ github.event_name == 'pull_request' }}", ctx), "true")
        self.assertEqual(fill("${{ !(github.event_name != 'pull_request') && format('pr-{0}', github.event.pull_request.number) }}", ctx), "pr-7")
        with self.assertRaises(ValueError):
            fill("${{ github.ref ? 1 }}", ctx)

    def test_main_pushes_share_one_group_and_are_never_cancelled(self):
        pushed = [name for name, on in self.on.items() if "push" in on]
        self.assertIn("antt.yml", pushed)
        for name in pushed:
            first = group_of(self.texts[name], event("push", sha="a" * 40))
            second = group_of(self.texts[name], event("push", sha="b" * 40))
            # One group: one run goes on, the newest push waits, and a push
            # that was still waiting is replaced. Never cancel-in-progress:
            # the merge bot needs a finished run of main.
            self.assertEqual(first[0], second[0], name)
            self.assertFalse(first[1], name)

    def test_only_main_starts_runs_on_a_push(self):
        for name, on in self.on.items():
            if "push" in on:
                self.assertRegex(on["push"], r"(?m)^    branches: \[main\]$", name)
                self.assertNotIn("tags", on["push"], name)

    def test_a_pull_request_keeps_one_run_per_workflow(self):
        seen = {}
        for name, on in self.on.items():
            if "pull_request" not in on or name == "pr-closed.yml":
                continue
            text = self.texts[name]
            mine, cancels = group_of(text, pull(7))
            self.assertTrue(cancels, f"{name}: a newer push to a pull request must cancel its older run")
            self.assertNotEqual(mine, group_of(text, pull(8))[0], name)
            # No two workflows share a group (they would cancel each other),
            # and a pull request never lands in a group main uses.
            self.assertNotIn(mine, seen, name)
            seen[mine] = name
            for main in (event("push"), event("workflow_dispatch"), event("schedule")):
                self.assertNotEqual(mine, group_of(text, main)[0], name)
            if "closed" in on["pull_request"]:
                # On a merged pull request's closed event the ref is the base branch.
                self.assertEqual(mine, group_of(text, pull(7, "closed", "refs/heads/main"))[0], name)
        self.assertGreaterEqual(len(seen), 4)

    def test_every_workflow_that_can_pile_up_has_a_group(self):
        for name, on in self.on.items():
            if set(on) & {"push", "pull_request", "schedule", "workflow_run"}:
                self.assertIsNotNone(concurrency(self.texts[name]), f"{name} has no concurrency group")

    def test_the_required_checks_always_report(self):
        # Never a path filter on the workflow of a required check: the check
        # would not report on a pull request the filter leaves out, and the
        # pull request could never merge. The jobs skip themselves instead.
        self.assertEqual(self.on["antt.yml"]["pull_request"], "")
        self.assertNotIn("paths", self.on["trusted-base.yml"]["pull_request"])
        ci_ok = jobs(self.texts["antt.yml"])["ci-ok"]
        # always(): a cancelled run reports ci-ok as failed, never as skipped
        # (a skipped required check reads as passed).
        self.assertIn("    if: always()\n", ci_ok)
        needs = re.search(r"^    needs: \[(.+)\]$", ci_ok, re.M)[1].split(", ")
        self.assertLessEqual({"changes", "macos", "stack", "repo"}, set(needs))

    def test_the_repo_checks_job_runs_these_tests(self):
        repo = jobs(self.texts["antt.yml"])["repo"]
        self.assertIn("python3 -B -m unittest discover -s .github/scripts -p 'test_*.py'", repo)
        self.assertNotIn("\n    if:", repo)

    def test_a_run_on_main_asks_which_commit_passed(self):
        changes = jobs(self.texts["antt.yml"])["changes"]
        self.assertIn("ci_queue.py passed-base antt.yml", changes)
        self.assertIn("      actions: read", changes)


if __name__ == "__main__":
    unittest.main()
