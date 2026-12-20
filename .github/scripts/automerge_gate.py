#!/usr/bin/env python3
"""The auto-merge gate: may this pull request merge with no maintainer?

judge() is a pure function. It takes what the bot read about a PR (its
metadata, its files as git sees them, the checks on its head, and the state
of main) and returns ("auto", []) or ("hold", [reason codes]). Anything it
cannot read or does not understand is a hold. A hold is never a rejection:
the PR waits for a maintainer, who lands it with tools/maintainer/land-pr.sh.

The gate cannot prove that code is not malicious, and does not try to. What
keeps an unreviewed merge safe is what it can never touch: every path with an
owner in .github/CODEOWNERS (the trusted base, .github/, tools/, the site and
the root files) is held here, and GitHub's own branch protection refuses the
bot's merge of an owned path even if this file were wrong.

collect() reads a PR's files from git as data (never from the API's file
list, which truncates) and never runs anything from the PR.

Usage: automerge_gate.py --explain   (print every reason code and its words)
"""
import collections
import fnmatch
import re
import subprocess
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Plain words for each reason, as the bot's comment says them.
REASONS = {
    "off": "auto-merge is switched off",
    "main-red": "the last gate on main failed, so nothing merges until it is green",
    "state": "the PR is a draft, closed, not based on main, or does not merge cleanly",
    "objection": "it carries the `hold` label or a review asks for changes",
    "threads": "a review conversation is still open: resolve it, or a maintainer will",
    "author": "the author is blocked or is a bot",
    "identity": "a commit is authored by someone other than the PR's author",
    "owned": "it touches a path with an owner in .github/CODEOWNERS (the trusted base, CI, tools, site or a root file)",
    "mode": "it adds, removes or changes the mode of a symlink, submodule or executable file",
    "build-file": "it changes a build, dependency or toolchain file",
    "size": "it is larger than the auto-merge size limits",
    "binary": "a file is not plain UTF-8 text with Unix line ends",
    "invisible": "it adds invisible or direction-changing characters",
    "non-ascii": "it adds a letter that looks like a Latin one (Cyrillic, Greek, fullwidth) to code",
    "opaque": "it adds a very long line of code or a long encoded blob",
    "path": "a file name is unusual (non-ASCII, a leading dash, a .git part, or a case clash)",
    "link": "it links to a web host the tree does not already link to",
    "axiom": "it adds an axiom, an unproved escape or a `sorry`",
    "ci": "its checks have not all finished and passed yet",
    "untested": "it changes antt code, and ci-ok does not run its tests: the full landing gate must pass first",
    "too-new": "its latest commit is newer than the waiting period",
    "rate": "the daily auto-merge limit is reached",
    "generated": "the bot's own checklist PR does not match a fresh regeneration",
    "unreadable": "the bot could not read the change",
    "moved": "the PR's head moved while the bot was reading it",
}

# Reasons that clear up on their own: the bot does not comment about them.
TRANSIENT = {"off", "main-red", "ci", "too-new", "rate", "state", "moved"}

REQUIRED_CHECKS = ("ci-ok", "trusted-base")
PASSING = {"success", "skipped", "neutral"}
# Checks that report but do not gate, exactly as ci-ok treats them: the
# Windows lanes are known red until #16/#17, and the landing gate joins ci-ok
# once it has passed three times in a row (#5). Move a name out of here when
# it joins ci-ok.
ADVISORY = {"release build (Windows x86-64)", "release build (Windows arm64)",
            "devloop --landing (Linux x86-64)"}

BUILD_NAMES = {
    "Cargo.toml", "Cargo.lock", "build.rs", "BUILD", "BUILD.bazel", ".bazelrc", ".bazelversion",
    "package.json", "package-lock.json", "lake-manifest.json", "lean-toolchain",
    "antt-project.json", "Makefile", "GNUmakefile", "pyproject.toml", "setup.py", "setup.cfg",
    "conftest.py", "Containerfile", "Dockerfile", "go.mod", "go.sum",
}
BUILD_GLOBS = ("rust-toolchain*", "*.bzl", "MODULE.bazel*", "WORKSPACE*", "REPO.bazel",
               "lakefile.*", "*.mk", "requirements*.txt", "Dockerfile.*", "Containerfile.*")
BUILD_DIRS = {".cargo"}

# The bot's own checklist PR.
RECONCILE_BRANCH = "bot/redtest-checklist"
RECONCILE_FILE = "REDTEST-CHECKLIST.yaml"
# Regenerated after every merge, so a contributor's copy never stays.
GENERATED = {RECONCILE_FILE}

LINK = re.compile(r"https?://([A-Za-z0-9.-]+)")
OPAQUE = re.compile(r"[A-Za-z0-9+/=_-]{120,}")
AXIOM = re.compile(r"^\s*(pub\s+)?axiom\b|\"axioms\"|--unproved|\bsorry\b")
MAX_LINE = 500


# ---------- policy and CODEOWNERS ----------

def load_policy(text):
    """Read .github/automerge.yaml: `key: int | true | false | [ints]` lines."""
    out = {}
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        key, sep, val = line.partition(":")
        key, val = key.strip(), val.strip()
        if not sep or not re.fullmatch(r"[a-z_]+", key):
            raise ValueError(f"automerge.yaml line {n}: not `key: value`")
        if val in ("true", "false"):
            out[key] = val == "true"
        elif re.fullmatch(r"\d+", val):
            out[key] = int(val)
        elif re.fullmatch(r"\[\s*(\d+\s*(,\s*\d+\s*)*)?\]", val):
            out[key] = [int(x) for x in re.findall(r"\d+", val)]
        else:
            raise ValueError(f"automerge.yaml line {n}: {val!r} is not an int, bool or [ints]")
    need = {"enabled", "blocked_ids", "fixup_author_ids", "max_files", "max_changed_lines",
            "max_commits", "max_file_bytes", "min_age_minutes", "author_merges_per_day",
            "repo_merges_per_day", "merges_per_run", "first_time_ci_per_author_per_day",
            "first_time_ci_per_day"}
    missing = need - out.keys()
    if missing:
        raise ValueError(f"automerge.yaml lacks {sorted(missing)}")
    return out


def owner_rules(text):
    """CODEOWNERS as (pattern, has_owner) pairs, in file order."""
    rules = []
    for raw in text.splitlines():
        parts = raw.split("#", 1)[0].split()
        if parts:
            rules.append((parts[0], len(parts) > 1))
    return rules


def _matches(path, pat):
    if pat == "*":
        return True
    if pat.startswith("**/"):
        part = pat[3:]
        if part.endswith("/"):
            return ("/" + path).find("/" + part) >= 0
        return path == part or path.endswith("/" + part)
    if pat.endswith("/"):
        return path.startswith(pat[1:])
    if pat.startswith("/"):
        return path == pat[1:]
    return False  # a form trusted_base.py refuses; never matches, so never clears an owner


def owned(path, rules):
    """GitHub's rule: the last matching line decides; a line with no owner clears it."""
    has = True  # fail closed: a path no line matches is treated as owned
    for pat, owner in rules:
        if _matches(path, pat):
            has = owner
    return has


# ---------- reading a PR from git ----------

def _git(args, cwd=ROOT, text=False):
    return subprocess.run(["git", "-c", "core.quotePath=false", *args], cwd=cwd, check=True,
                          capture_output=True, text=text).stdout


def says_something(run, repo):
    """A push run of main in this repo that was not cancelled."""
    return (run.get("event") == "push" and run.get("head_branch") == "main"
            and (run.get("head_repository") or {}).get("full_name") == repo
            and run.get("conclusion") != "cancelled")


def main_runs(page_of, repo, pages=5):
    """Finished runs of main, newest first, read until one says something.

    page_of(n) is page n of the finished runs. Pushes to main share one
    group, so a push that is still waiting when the next one comes ends
    cancelled; on a busy day one page can hold nothing else, and stopping
    there would call main red though a finished run lies on the next page.
    """
    runs = []
    for n in range(1, pages + 1):
        got = page_of(n)
        runs += got
        if not got or any(says_something(r, repo) for r in got):
            break
    return runs


def main_red(runs, repo, jobs_of):
    """True unless the newest finished push run of main in this repo passed ci-ok.

    runs: workflow runs newest first; jobs_of(run_id) lists a run's jobs.
    Cancelled runs say nothing and are skipped. With no run that says
    anything, main counts as red: the bot pauses rather than guess.
    """
    for run in runs:
        if not says_something(run, repo):
            continue
        for j in jobs_of(run["id"]):
            if j.get("name") == "ci-ok":
                return j.get("conclusion") != "success"
        return run.get("conclusion") != "success"
    return True


def merge_result(base, head, cwd=ROOT):
    """The tree that merging head into base would make. Raises on a conflict.

    A three-dot diff reads from one merge base; with two (a criss-cross
    history) git picks one and can hide files the real merge changes, such as
    a revert of a trusted file. The merged tree has no such blind spot.
    """
    return _git(["merge-tree", "--write-tree", "--no-messages", base, head], cwd).split()[0].decode("ascii")


def collect(base, head, cwd=ROOT, max_files=None):
    """What merging head into base changes, file by file, read as data.

    Returns a list of dicts: path, status, old_mode, new_mode, data (bytes or
    None), old (bytes or None). Raises on anything git cannot answer, a merge
    conflict included; the caller treats that as `unreadable`.
    """
    tree = merge_result(base, head, cwd)
    raw = _git(["diff", "--raw", "--no-abbrev", "-z", "--no-renames", "--no-ext-diff", "--no-textconv",
                base, tree], cwd)
    fields = raw.split(b"\0")
    files = []
    i = 0
    while i < len(fields) - 1:
        meta = fields[i].decode("ascii")
        path = fields[i + 1].decode("utf-8", "surrogateescape")
        i += 2
        old_mode, new_mode, old_sha, new_sha, status = meta.lstrip(":").split()
        files.append({"path": path, "status": status[0], "old_mode": old_mode,
                      "new_mode": new_mode, "old_sha": old_sha, "new_sha": new_sha})
    if max_files is not None and len(files) > max_files:
        return files  # too many to read: `size` holds it without reading blobs
    for f in files:
        f["data"] = _blob(f["new_sha"], f["new_mode"], cwd)
        f["old"] = _blob(f["old_sha"], f["old_mode"], cwd)
    return files


def _blob(sha, mode, cwd):
    if set(sha) == {"0"} or mode not in ("100644", "100755", "120000"):
        return None
    return _git(["cat-file", "blob", sha], cwd)


def tree_context(ref="HEAD", cwd=ROOT):
    """What the gate compares a PR with: main's paths and the web hosts it links to."""
    paths = _git(["ls-tree", "-r", "-z", "--name-only", ref], cwd).split(b"\0")
    lower = {}
    for p in paths:
        if p:
            s = p.decode("utf-8", "surrogateescape")
            lower[s.lower()] = s
            # Every folder too, with a trailing slash: `Antt-Core/x.rs` must not
            # pass as a new path when it lands in `antt-core/` on macOS or Windows.
            parts = s.split("/")
            for i in range(1, len(parts)):
                d = "/".join(parts[:i]) + "/"
                lower.setdefault(d.lower(), d)
    hosts = set()
    out = subprocess.run(["git", "grep", "-I", "-h", "-o", "-E", r"https?://[A-Za-z0-9.-]+", ref],
                         cwd=cwd, capture_output=True, text=True, errors="replace").stdout
    for m in LINK.finditer(out):
        hosts.add(m.group(1).lower().rstrip("."))
    return lower, hosts


# ---------- the rules ----------

def _lines(data):
    return data.split("\n") if data else []


def added_lines(f):
    """The lines a file gains, as text (a multiset difference: order does not matter here)."""
    new = f.get("text")
    if new is None:
        return []
    old = f["old"].decode("utf-8", "replace") if f.get("old") is not None else ""
    gained = collections.Counter(_lines(new)) - collections.Counter(_lines(old))
    return list(gained.elements())


def changed_line_count(f):
    new = f.get("text") or ""
    old = f["old"].decode("utf-8", "replace") if f.get("old") is not None else ""
    a, b = collections.Counter(_lines(new)), collections.Counter(_lines(old))
    return sum((a - b).values()) + sum((b - a).values())


def _is_build_file(path):
    parts = path.split("/")
    name = parts[-1]
    if name in BUILD_NAMES or any(fnmatch.fnmatchcase(name, g) for g in BUILD_GLOBS):
        return True
    return any(p in BUILD_DIRS for p in parts[:-1])


def _bad_path(path, tree_lower):
    if not path.isascii() or any(ord(c) < 32 or ord(c) == 127 for c in path):
        return True
    for part in path.split("/"):
        low = part.lower()
        if part in ("", ".", "..") or part.startswith("-") \
                or (low.startswith(".git") and low != ".github"):
            return True
    other = tree_lower.get(path.lower())
    if other is not None and other != path:
        return True
    parts = path.split("/")
    for i in range(1, len(parts)):
        d = "/".join(parts[:i]) + "/"
        other = tree_lower.get(d.lower())
        if other is not None and other != d:
            return True
    return False


def _invisible(line):
    for c in line:
        if c == "\t":
            continue
        cat = unicodedata.category(c)
        if cat in ("Cf", "Co", "Cs", "Cc") or c in "\u2028\u2029":
            return True
    return False


STRING = re.compile(r'"(?:\\.|[^"\\])*"' + r"|'(?:\\.|[^'\\])*'")
COMMENT = re.compile(r"(//|--\s|#\s|/\*).*$")


# Letters that pass for Latin ones in most fonts. Math letters such as the
# Greek lambda or the double-struck N are common in AnTT and pass.
GREEK_LOOKALIKES = set("\u0391\u0392\u0395\u0396\u0397\u0399\u039a\u039c\u039d\u039f\u03a1\u03a4\u03a5\u03a7"
                       "\u03bf\u03bd\u03b9")
LOOKALIKE_SCRIPTS = ("CYRILLIC", "ARMENIAN", "CHEROKEE", "FULLWIDTH LATIN", "LATIN LETTER DOTLESS",
                     "LATIN SMALL LETTER DOTLESS")


def _foreign_letter(line):
    """A letter that looks like a Latin one, in code outside strings and comments.

    That is how two names that read the same can mean different things
    (Cyrillic `a` for Latin `a`). Math letters and symbols pass, and so does
    anything inside quotes or after a comment marker on the same line.
    """
    if line.isascii():
        return False
    code = COMMENT.sub("", STRING.sub('""', line))
    for c in code:
        if c.isascii():
            continue
        if c in GREEK_LOOKALIKES or unicodedata.name(c, "").startswith(LOOKALIKE_SCRIPTS):
            return True
    return False


def file_reasons(f, ctx):
    """Reasons that one file holds the PR. Pure."""
    rules, policy = ctx["owners"], ctx["policy"]
    path = f["path"]
    out = set()
    if owned(path, rules):
        out.add("owned")
    if _bad_path(path, ctx["tree_lower"] if f["status"] == "A" else {}):
        out.add("path")
    modes = {f["old_mode"], f["new_mode"]} - {"000000"}
    kept_executable = f["status"] == "M" and f["old_mode"] == f["new_mode"] == "100755"
    if modes != {"100644"} and not kept_executable:
        out.add("mode")
    if _is_build_file(path):
        out.add("build-file")
    data = f.get("data")
    f["text"] = None
    if data is not None:
        if len(data) > policy["max_file_bytes"]:
            out.add("size")
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError:
            out.add("binary")
            return out
        if "\0" in text or "\r" in text:
            out.add("binary")
            return out
        f["text"] = text
    elif f["status"] != "D":
        out.add("mode")  # a gitlink or something git did not give as a blob
        return out
    is_md = path.endswith(".md")
    for line in added_lines(f):
        if _invisible(line):
            out.add("invisible")
        if not is_md and _foreign_letter(line):
            out.add("non-ascii")
        if path not in GENERATED and ((not is_md and len(line) > MAX_LINE) or OPAQUE.search(line)):
            out.add("opaque")
        for m in LINK.finditer(line):
            if m.group(1).lower().rstrip(".") not in ctx["known_hosts"]:
                out.add("link")
        if not is_md and AXIOM.search(line):
            out.add("axiom")
    return out


def checks_reasons(checks):
    """Every check on the head finished and passed, and the required ones ran in Actions."""
    if not checks:
        return {"ci"}
    for c in checks:
        if c.get("name") in ADVISORY:
            continue
        if c.get("status") != "completed" or c.get("conclusion") not in PASSING:
            return {"ci"}
    for name in REQUIRED_CHECKS:
        if not any(c.get("name") == name and c.get("app") == "github-actions"
                   and c.get("conclusion") == "success" for c in checks):
            return {"ci"}
    return set()


LANDING = "devloop --landing (Linux x86-64)"


def untested(files, checks):
    """True when a change to antt code lacks a passed landing gate.

    ci-ok only builds antt on macOS; the tests run in the landing gate, which
    is advisory (#5). So the bot merges antt code only after that gate passed.
    """
    code = any(f["path"].startswith("antt/") and not f["path"].startswith("antt/docs/")
               and not f["path"].endswith(".md") for f in files)
    return code and not any(c.get("name") == LANDING and c.get("app") == "github-actions"
                            and c.get("conclusion") == "success" for c in checks or [])


def is_reconcile(pr):
    return (pr.get("head_ref") == RECONCILE_BRANCH and pr.get("same_repo")
            and pr.get("author_login") == "github-actions[bot]")


def judge(pr, files, checks, ctx):
    """("auto", []) or ("hold", sorted reason codes). Pure: no I/O."""
    policy = ctx["policy"]
    reasons = set()
    if not policy["enabled"] or ctx.get("switch") != "on":
        reasons.add("off")
    if pr.get("draft") or pr.get("state") != "open" or pr.get("base_ref") != "main" \
            or pr.get("mergeable") is not True:
        reasons.add("state")
    labels = {x.lower() for x in pr.get("labels", [])}
    if "hold" in labels or pr.get("changes_requested"):
        reasons.add("objection")
    if pr.get("open_threads"):
        # Branch protection refuses the merge while a conversation is open.
        reasons.add("threads")
    if pr.get("moved"):
        reasons.add("moved")
    reasons |= checks_reasons(checks)

    if files is None:
        if not pr.get("moved"):
            reasons.add("unreadable")
        return "hold", sorted(reasons)

    if is_reconcile(pr):
        ok = (len(files) == 1 and files[0]["path"] == RECONCILE_FILE
              and files[0]["old_mode"] == files[0]["new_mode"] == "100644"
              and ctx.get("regenerated") is not None and files[0].get("data") == ctx["regenerated"]
              and pr.get("based_on_main"))
        if not ok:
            reasons.add("generated")
        return ("hold", sorted(reasons)) if reasons else ("auto", [])

    if ctx.get("main_red"):
        reasons.add("main-red")
    if pr.get("author_id") in policy["blocked_ids"] or pr.get("author_type") != "User":
        reasons.add("author")
    allowed = {pr.get("author_id")} | set(policy["fixup_author_ids"])
    for cid in pr.get("commit_author_ids", []):
        if cid is not None and cid not in allowed:
            reasons.add("identity")
    if len(files) > policy["max_files"] or pr.get("commits", 0) > policy["max_commits"]:
        reasons.add("size")
        return "hold", sorted(reasons)
    lines = 0
    for f in files:
        reasons |= file_reasons(f, ctx)
        lines += changed_line_count(f)
    if lines > policy["max_changed_lines"]:
        reasons.add("size")
    if untested(files, checks):
        reasons.add("untested")
    if not files:
        reasons.add("state")
    if pr.get("age_minutes", 0) < policy["min_age_minutes"]:
        reasons.add("too-new")
    if ctx.get("author_merges_today", 0) >= policy["author_merges_per_day"] \
            or ctx.get("repo_merges_today", 0) >= policy["repo_merges_per_day"]:
        reasons.add("rate")
    return ("hold", sorted(reasons)) if reasons else ("auto", [])


def ci_reasons(pr, files, ctx):
    """May the bot approve a first-time contributor's CI run for this head? Pure.

    Approving a run only spends runner time (a fork's run has a read-only token
    and no secrets), so this is the cheap subset: no workflow or other owned
    file, nothing opaque, and the caps.
    """
    policy = ctx["policy"]
    reasons = set()
    if pr.get("author_id") in policy["blocked_ids"] or pr.get("author_type") != "User":
        reasons.add("author")
    if files is None:
        return {"unreadable"} | reasons
    if len(files) > policy["max_files"]:
        return reasons | {"size"}
    for f in files:
        r = file_reasons(f, ctx)
        if f["path"].startswith(".github/"):
            reasons.add("owned")
        reasons |= r & {"mode", "binary", "invisible", "opaque", "path", "size"}
    if ctx.get("author_ci_today", 0) >= policy["first_time_ci_per_author_per_day"] \
            or ctx.get("repo_ci_today", 0) >= policy["first_time_ci_per_day"]:
        reasons.add("rate")
    return reasons


def explain(codes):
    return "\n".join(f"- `{c}`: {REASONS.get(c, c)}" for c in codes)


if __name__ == "__main__":
    if sys.argv[1:] == ["--explain"]:
        print(explain(sorted(REASONS)))
        sys.exit(0)
    print(__doc__, file=sys.stderr)
    sys.exit(2)
