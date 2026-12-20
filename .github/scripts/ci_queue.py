#!/usr/bin/env python3
"""Keep the queue of workflow runs short: cancel the runs nobody waits for.

All pull requests and main share 20 free runners. A run nobody needs still
stands in the queue, and enough of them stop every pull request (#793).
Concurrency groups cancel what they can the moment it happens; this script
is the sweep for everything a group cannot reach: runs of workflows that
live outside this repository's files (code scanning), runs whose pull
request closed while they waited, and the `always()` job a cancelled run
still waits to start.

  sweep        cancel, among the runs that are waiting or running:
               1. runs of a pull request that is closed, or whose commit is
                  no longer the head of an open one;
               2. on main, each run that has not started while a newer run
                  of the same workflow waits (a started run is never touched:
                  the merge bot needs finished runs of main);
               3. runs on a branch of this repository with no open pull
                  request.
  passed-base WORKFLOW
               print the commit of the newest finished run of WORKFLOW
               on main if its ci-ok passed, or exit 1. A push to main is
               judged by what it changes from that commit, so a push that
               leaves antt/ and stack/ alone starts none of their jobs.

Run by .github/workflows/ci-sweep.yml and antt.yml from a checkout of main,
with GITHUB_TOKEN in GH_TOKEN. It reads runs and pull requests as API data
and never checks out or runs a file from a pull request.

Environment: GH_REPO (owner/name), DRY_RUN (`true` to only report),
GITHUB_RUN_ID (this run, never cancelled), GITHUB_STEP_SUMMARY (optional).
"""
from __future__ import annotations

import datetime as dt
import json
import os
import re
import subprocess
import sys
import time

# A run is "active" in any of these states. `queued` does not mean "not
# started": a run goes back to queued each time its next job waits for a
# runner, so only its jobs tell (see started()).
ACTIVE = ("queued", "in_progress", "pending", "requested", "waiting")
PULL_REF = re.compile(r"^refs/pull/\d+/(head|merge)$")
# How old a run must be before the absence of an open pull request counts
# against it: a pull request opened or pushed a moment ago may not be in the
# list yet. A pull request that the list shows closed needs no wait.
PULL_GRACE = dt.timedelta(minutes=10)
# upstream-sync starts the gate on its branch just before it opens the PR.
BRANCH_GRACE = dt.timedelta(minutes=30)
# GITHUB_TOKEN has 1000 API calls an hour for the whole repository, and the
# merge bot spends from the same budget.
MAX_CANCELS = 100
MAX_JOB_READS = 30
SETTLE_SECONDS = 20


def when(stamp: str) -> dt.datetime:
    return dt.datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def kind(run: dict, repo: str) -> str | None:
    """`pull`, `main`, `branch`, or None for a run the sweep leaves alone.

    Scheduled runs, runs started by another run, and runs for issues and
    comments are never swept: each has a group of its own or is one small job.
    """
    event = run.get("event")
    branch = run.get("head_branch") or ""
    if event in ("pull_request", "pull_request_target"):
        return "pull"
    # A workflow from outside the repository's files (code scanning) runs for
    # a pull request on refs/pull/N/head and for main on `main`.
    if event == "dynamic" and PULL_REF.match(branch):
        return "pull"
    if event not in ("push", "dynamic", "workflow_dispatch"):
        return None
    if (run.get("head_repository") or {}).get("full_name") != repo or not branch:
        return None
    if branch == "main":
        # A dispatched run on main is the merge bot's own gate run.
        return None if event == "workflow_dispatch" else "main"
    return "branch"


def started(jobs: list[dict]) -> bool:
    """True once any job of a run got a runner (or finished with a verdict)."""
    for job in jobs:
        if job.get("status") == "in_progress":
            return True
        if job.get("status") == "completed" and job.get("conclusion") not in ("skipped", "cancelled"):
            return True
    return False


def plan(runs, open_prs, closed_prs, repo, now, has_started, own=None):
    """The runs to cancel, oldest first: a list of (run id, reason, force).

    runs: active workflow runs; open_prs: every open pull request;
    closed_prs: the pull requests closed most recently; has_started(run) says
    whether any job of a run has started; own: the id of the run doing the
    sweep. `force` marks a run that may be force-cancelled if it still waits
    after a plain cancel (only runs no open pull request needs).
    """
    heads = {p["head"]["sha"] for p in open_prs}
    branches = {p["head"]["ref"] for p in open_prs
                if (p["head"].get("repo") or {}).get("full_name") == repo}
    closed: dict[str, dt.datetime] = {}
    for p in closed_prs:
        if p.get("closed_at"):
            sha, at = p["head"]["sha"], when(p["closed_at"])
            closed[sha] = max(at, closed.get(sha, at))
    live = [r for r in runs if r.get("status") != "completed" and r["id"] != own]
    live.sort(key=lambda r: (r["created_at"], r["id"]))
    newest: dict[object, dict] = {}
    for run in live:
        if kind(run, repo) == "main":
            newest[run.get("workflow_id")] = run
    out = []
    for run in live:
        what = kind(run, repo)
        made = when(run["created_at"])
        if what == "pull":
            sha = run.get("head_sha")
            if sha in heads:
                continue
            # A run made after the pull request closed belongs to another
            # one with the same commit, perhaps opened a moment ago.
            if sha in closed and made <= closed[sha]:
                out.append((run["id"], "its pull request is closed", True))
            elif now - made > PULL_GRACE:
                out.append((run["id"], "no open pull request has this commit as its head", True))
        elif what == "branch":
            if run["head_branch"] not in branches and now - made > BRANCH_GRACE:
                out.append((run["id"], "its branch has no open pull request", False))
        elif what == "main":
            if newest[run.get("workflow_id")] is run or run.get("status") == "in_progress":
                continue
            if not has_started(run):
                out.append((run["id"], "a newer run of this workflow waits on main", False))
    return out


def on_main(run, repo):
    """A run of main in this repo that a push or the merge bot started."""
    return (run.get("head_branch") == "main" and run.get("event") in ("push", "workflow_dispatch")
            and (run.get("head_repository") or {}).get("full_name") == repo)


def passed_base(runs, repo, jobs_of):
    """The head of the newest finished run of main, if its ci-ok passed; else None.

    runs: finished runs newest first; jobs_of(run_id) lists a run's jobs.
    A cancelled run tested nothing and is passed over. The newest run that
    says anything decides, as it does for the merge bot: after a red run the
    next push runs every job again. ci-ok decides, not the run's own result,
    because the landing gate is not yet part of ci-ok (#5).
    """
    for run in runs:
        if not on_main(run, repo) or run.get("conclusion") in ("cancelled", "skipped"):
            continue
        ok = any(j.get("name") == "ci-ok" and j.get("conclusion") == "success" for j in jobs_of(run["id"]))
        return run["head_sha"] if ok else None
    return None


# ---------- the API ----------

def gh(*args, check=True):
    done = subprocess.run(["gh", "api", "-H", "Accept: application/vnd.github+json", *args],
                          check=check, capture_output=True, text=True)
    if done.returncode != 0:
        return None
    return json.loads(done.stdout) if done.stdout.strip() else {}


def gh_pages(path):
    out = subprocess.run(["gh", "api", "--paginate", "--slurp", path], check=True,
                         capture_output=True, text=True).stdout
    items = []
    for page in json.loads(out):
        items.extend(page if isinstance(page, list) else page.get("workflow_runs", []))
    return items


def log(msg):
    print(msg, flush=True)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as fh:
            fh.write(msg + "\n")


def active_runs(repo, pages=gh_pages):
    runs = {}
    for status in ACTIVE:
        for run in pages(f"repos/{repo}/actions/runs?status={status}&per_page=100"):
            runs[run["id"]] = run
    return list(runs.values())


def sweep(repo, dry_run, own=None, now=None, api=gh, pages=gh_pages, sleep=time.sleep):
    # The runs are read before the pull requests: every run in the list was
    # made before the pull requests were read, so its pull request is in them.
    runs = active_runs(repo, pages)
    open_prs = pages(f"repos/{repo}/pulls?state=open&per_page=100")
    closed_prs = api(f"repos/{repo}/pulls?state=closed&sort=updated&direction=desc&per_page=100") or []
    reads = 0

    def has_started(run):
        nonlocal reads
        if run.get("status") == "pending":   # held by its concurrency group
            return False
        if reads >= MAX_JOB_READS:
            return True   # not known, so not cancelled
        reads += 1
        jobs = api(f"repos/{repo}/actions/runs/{run['id']}/jobs?per_page=100", check=False)
        return True if jobs is None else started(jobs.get("jobs", []))

    todo = plan(runs, open_prs, closed_prs, repo, now or dt.datetime.now(dt.timezone.utc), has_started, own)
    by_id = {r["id"]: r for r in runs}
    log(f"sweep: {len(runs)} run(s) waiting or running, {len(todo)} nobody waits for"
        + (f"; cancelling the first {MAX_CANCELS}" if len(todo) > MAX_CANCELS else ""))
    todo = todo[:MAX_CANCELS]
    if todo:
        log("| run | workflow | branch | why |\n|---|---|---|---|")
    for run_id, why, _ in todo:
        run = by_id[run_id]
        log(f"| {run_id} | {run.get('name')} | {run.get('head_branch')} | {why} |")
        if not dry_run:
            api(f"repos/{repo}/actions/runs/{run_id}/cancel", "-X", "POST", check=False)
    forced = {run_id for run_id, _, force in todo if force}
    if dry_run or not forced:
        return 0
    # A cancelled run still waits for a runner when a job of it says
    # `if: always()` (ci-ok does, so a cancelled run reports as failed, not
    # as skipped). For a run no open pull request needs, that wait is waste.
    sleep(SETTLE_SECONDS)
    for run in active_runs(repo, pages):
        if run["id"] in forced:
            log(f"sweep: {run['id']} still waits after the cancel; force-cancelling")
            api(f"repos/{repo}/actions/runs/{run['id']}/force-cancel", "-X", "POST", check=False)
    return 0


def main(argv):
    repo = os.environ.get("GH_REPO", "")
    if not repo:
        sys.exit("GH_REPO is not set")
    if argv[1:] == ["sweep"]:
        own = os.environ.get("GITHUB_RUN_ID", "")
        return sweep(repo, os.environ.get("DRY_RUN") == "true", int(own) if own.isdigit() else None)
    if len(argv) == 3 and argv[1] == "passed-base":
        # Most finished runs of main are ones a newer push replaced while
        # they waited; read on until a run that says something.
        runs = []
        for page in range(1, 6):
            got = (gh(f"repos/{repo}/actions/workflows/{argv[2]}/runs?branch=main&status=completed"
                      f"&per_page=100&page={page}", check=False) or {}).get("workflow_runs", [])
            runs += got
            if not got or any(on_main(r, repo) and r.get("conclusion") not in ("cancelled", "skipped")
                              for r in got):
                break
        sha = passed_base(runs, repo, lambda run_id: (gh(
            f"repos/{repo}/actions/runs/{run_id}/jobs?per_page=100", check=False) or {}).get("jobs", []))
        if not sha:
            return 1
        print(sha)
        return 0
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv))
