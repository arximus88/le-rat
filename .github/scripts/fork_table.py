"""Rebuild the site's fork comparison table from the GitHub API.

The page says Open Rattle is the most actively maintained fork of Rattle.
This script keeps that sentence honest: it ranks every fork of
anthropics/rattle by commits on its default branch that upstream lacks,
writes the top rows between the forks markers in the page, and fails
when openrattleorg/rattle is not first, so the deploy stops instead of
publishing a false claim. It also writes our own numbers (commits ahead,
contributors, merged pull requests, stars) and the time of the build
between the stats markers.

These are the numbers the page starts with. In the browser,
site/live-stats.js replaces them with newer ones from stats.json, which
tools/site-stats writes every five minutes, and leaves them alone when
that file is missing or older than the build.

Usage: fork_table.py [PAGE]   (default site/index.html; needs gh, GH_TOKEN)
"""
import html
import json
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
UPSTREAM = "anthropics/rattle"
OURS = "openrattleorg/rattle"
START, END = "<!-- forks:start -->", "<!-- forks:end -->"
STATS_START, STATS_END = "<!-- stats:start -->", "<!-- stats:end -->"
TOP = 10


def gh_pages(path, tries=3, every=True):
    """Every page of a GET (or only the first), retried when GitHub says to wait (rate limit or a 5xx)."""
    for attempt in range(tries):
        run = subprocess.run(["gh", "api", *(["--paginate", "--slurp"] if every else []), path],
                             capture_output=True, text=True)
        if run.returncode == 0:
            return json.loads(run.stdout) if every else [json.loads(run.stdout)]
        print(f"gh api {path}: {run.stderr.strip()[:300]}", file=sys.stderr)
        if attempt + 1 < tries and wait_for(run.stderr):
            continue
        raise subprocess.CalledProcessError(run.returncode, run.args, run.stdout, run.stderr)


def wait_for(err):
    """Sleep until GitHub will answer again; False when the error is not one to wait out."""
    err = err.lower()
    if "rate limit" in err:
        reset = json.loads(subprocess.run(["gh", "api", "rate_limit"], capture_output=True, text=True).stdout
                           or "{}").get("resources", {}).get("core", {}).get("reset", 0)
        delay = min(max(reset - time.time(), 0) + 5, 20 * 60) if reset else 60
    elif any(code in err for code in ("http 500", "http 502", "http 503", "http 504")):
        delay = 15
    else:
        return False
    time.sleep(delay)
    return True


def gh(path, every=True):
    pages = gh_pages(path, every=every)
    return [x for page in pages for x in page] if isinstance(pages[0], list) else pages[0]


def authors(commits):
    """Distinct people who wrote the commits: a linked account, else the email; bots left out."""
    people = set()
    for c in commits:
        user = c.get("author") or {}
        login = user.get("login")
        if user.get("type") == "Bot" or (login or "").endswith("[bot]"):
            continue
        people.add(login or c["commit"]["author"]["email"].lower())
    return people


def measure(fork, upstream_pushed):
    """Commits ahead, distinct authors of them and stars, or None if nothing new."""
    if fork["pushed_at"] <= upstream_pushed:
        return None
    owner, branch = fork["owner"]["login"], fork["default_branch"]
    # Another fork is measured against our main, not upstream's: a fork that
    # merged our work would otherwise be credited with our commits and our
    # contributors. Ours holds every upstream commit, so what is left is the
    # fork's own work. Ours itself is measured against upstream.
    base = UPSTREAM if fork["full_name"] == OURS else OURS
    try:
        # The compare answer pages its commits: read every page, or the
        # count stops at the first hundred commits' authors.
        pages = gh_pages(f"repos/{base}/compare/main...{owner}:{fork['name']}:{branch}?per_page=100")
    except subprocess.CalledProcessError:
        return None
    if not pages or not pages[0]["ahead_by"]:
        return None
    commits = [c for page in pages for c in page["commits"]]
    return {"name": fork["full_name"], "ahead": pages[0]["ahead_by"],
            "contributors": len(authors(commits)), "stars": fork["stargazers_count"]}


def rank(rows):
    return sorted(rows, key=lambda r: (-r["ahead"], -r["contributors"], -r["stars"], r["name"]))


def render(rows):
    lines = [START, "<table class=\"forks\">",
             "<thead><tr><th>#</th><th>Fork</th><th>Own commits</th>"
             "<th>Contributors</th><th>Stars</th></tr></thead>", "<tbody>"]
    for i, r in enumerate(rows, 1):
        name = html.escape(r["name"])
        mine = ' class="ours"' if r["name"] == OURS else ""
        lines.append(f"<tr{mine}><td>{i}</td><td><a href=\"https://github.com/{name}\">{name}</a></td>"
                     f"<td>{r['ahead']}</td><td>{r['contributors']}</td><td>{r['stars']}</td></tr>")
    lines += ["</tbody>", "</table>", END]
    return "\n".join(lines)


def render_stats(ours, merged, now):
    """Our own numbers and when they were read. live-stats.js finds the cells by their data- names."""
    cells = [("Commits ahead of upstream", "ahead", ours["ahead"]), ("Contributors", "contributors", ours["contributors"]),
             ("Pull requests merged", "merged_prs", merged), ("Stars", "stars", ours["stars"])]
    lines = [STATS_START, "<dl class=\"stats\">"]
    lines += [f"<div><dt>{label}</dt><dd data-stat=\"{key}\">{int(n)}</dd></div>" for label, key, n in cells]
    day = f"{now.day} {now:%B %Y}"
    lines += ["</dl>", f"<p class=\"stats-when\">Numbers from GitHub, <span data-stats-when "
              f"data-built=\"{now:%Y-%m-%dT%H:%M:%SZ}\">as of {day}</span>.</p>", STATS_END]
    return "\n".join(lines)


def splice(page, block, start=START, end=END):
    a, b = page.index(start), page.index(end) + len(end)
    return page[:a] + block + page[b:]


def problems(rows):
    if not rows or rows[0]["name"] != OURS:
        lead = rows[0]["name"] if rows else "nobody"
        return [f"{OURS} is not the most active fork ({lead} leads): fix the claim on the page"]
    return []


def main(argv):
    rel = argv[0] if argv else "site/index.html"
    up = gh(f"repos/{UPSTREAM}")
    forks = gh(f"repos/{UPSTREAM}/forks?per_page=100")
    rows = rank([r for f in forks if (r := measure(f, up["pushed_at"]))])[:TOP]
    bad = problems(rows)
    for msg in bad:
        print(f"::error file={rel}::{msg}")
    if bad:
        return 1
    # First page only: the count is in it, and a search may be asked only 30 times a minute.
    merged = gh(f"search/issues?q=repo:{OURS}+is:pr+is:merged&per_page=1", every=False)
    if merged.get("incomplete_results") or not isinstance(merged.get("total_count"), int):
        print(f"::error file={rel}::GitHub gave no count of merged pull requests")
        return 1
    page = ROOT / rel
    text = splice(page.read_text(encoding="utf-8"), render(rows))
    text = splice(text, render_stats(rows[0], merged["total_count"], datetime.now(timezone.utc)), STATS_START, STATS_END)
    page.write_text(text, encoding="utf-8")
    print(f"fork-table: {len(forks)} forks, top {len(rows)} written")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
