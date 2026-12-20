"""site/live-stats.js shows stats.json's numbers and never anything unproved.

The script is run in node against the cells of the real page and a made-up
stats.json. A fresh file updates the numbers and the "updated N min ago"
line; the fork table is rewritten only when the file says it is whole and
its rows are in rank order; a missing, failed, malformed or too-old file
leaves the built page exactly as it was. The script reads one address, on
our own stats host, and never GitHub.
"""
import json
import os
import re
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SITE = ROOT / "site"
SCRIPT = SITE / "live-stats.js"
OURS = "openrattleorg/rattle"
STATS_URL = "https://raw.githubusercontent.com/openrattleorg/stats/main/stats.json"
MIN = 60 * 1000

# A page made of plain objects: just what the script reads and writes.
# Setting HTML on a node throws, so only text and attributes can change.
HARNESS = r"""
const live = require(process.argv.at(-1));
const job = JSON.parse(require("fs").readFileSync(0, "utf8"));
const node = (text, attrs = {}) => {
  const n = {
    textContent: text, hidden: false, className: attrs.class ?? "", attrs: { ...attrs },
    getAttribute: (k) => (k in n.attrs ? n.attrs[k] : null),
    setAttribute: (k, v) => { n.attrs[k] = String(v); },
  };
  for (const k of ["innerHTML", "outerHTML"]) {
    Object.defineProperty(n, k, { set() { throw new Error("HTML written"); } });
  }
  return n;
};
const heads = job.heads.map((h) => node(h));
const rows = job.rows.map((r) => {
  const tr = node("", { class: r.ours ? "ours" : "" });
  tr.cells = r.cells.map((c) => node(c));
  tr.link = node(r.cells[1], { href: "https://github.com/" + r.cells[1] });
  // the link is the Fork cell's text
  Object.defineProperty(tr.cells[1], "textContent", { get: () => tr.link.textContent, set() { throw new Error("cell overwritten"); } });
  tr.querySelector = (q) => (q === "a" ? tr.link : null);
  tr.querySelectorAll = (q) => (q === "td" ? tr.cells : []);
  return tr;
});
const table = { querySelectorAll: (q) => (q === "thead th" ? heads : q === "tbody tr" ? rows : []) };
const stats = Object.entries(job.stats).map(([k, v]) => node(v, { "data-stat": k }));
const when = node(job.when, { "data-built": job.built });
const claims = job.claims.map((c) => node(c.text, { "data-unless-first": c.unless }));
const doc = {
  visibilityState: "visible",
  querySelector: (q) => (q === "table.forks" ? (job.no_table ? null : table) : q === "[data-stats-when]" ? (job.no_when ? null : when) : null),
  querySelectorAll: (q) => (q === "[data-stat]" ? stats : q === "[data-unless-first]" ? claims : []),
};
const asked = [];
const get = async (url, opts) => {
  asked.push({ url, opts });
  const a = job.answers[Math.min(asked.length, job.answers.length) - 1];
  if (a.throws) throw new Error("no network");
  return { ok: a.status === 200, status: a.status, json: async () => JSON.parse(a.body) };
};
const snap = () => ({
  rows: rows.map((r) => ({ cells: r.cells.map((c) => c.textContent), hidden: r.hidden, ours: r.className === "ours", href: r.link.getAttribute("href") })),
  stats: Object.fromEntries(stats.map((s) => [s.getAttribute("data-stat"), s.textContent])),
  when: when.textContent,
  claims: claims.map((c) => c.textContent),
});
(async () => {
  let now = job.now;
  const steps = [];
  if (job.clock) {
    // the browser loop: a tick at each time given, as the timer would call it
    let tick;
    live.start(doc, get, () => now, (f) => { tick = f; });
    await new Promise((r) => setTimeout(r, 5));
    steps.push({ now, asked: asked.length, ...snap() });
    for (const step of job.clock) {
      now = step.now;
      doc.visibilityState = step.hidden ? "hidden" : "visible";
      await tick();
      steps.push({ now, asked: asked.length, ...snap() });
    }
  } else {
    steps.push({ at: await live.load(doc, get, () => now) });
  }
  console.log(JSON.stringify({ asked, url: live.URL, steps, ...snap() }));
})();
"""


def page_parts():
    """The cells the script works on, cut from the real page."""
    page = (SITE / "index.html").read_text(encoding="utf-8")
    table = page[page.index("<!-- forks:start -->"):page.index("<!-- forks:end -->")]
    heads = re.findall(r"<th>([^<]*)</th>", table)
    rows = [{"ours": 'class="ours"' in attrs, "cells": [re.sub(r"<[^>]+>", "", td) for td in re.findall(r"<td>(.*?)</td>", body)]}
            for attrs, body in re.findall(r"<tr([^>]*)>(<td>.*?)</tr>", table)]
    block = page[page.index("<!-- stats:start -->"):page.index("<!-- stats:end -->")]
    stats = dict(re.findall(r'<dd data-stat="([a-z_]+)">(\d+)</dd>', block))
    built, when = re.search(r'<span data-stats-when data-built="([^"]+)">([^<]*)</span>', block).groups()
    claims = [{"unless": u, "text": t} for u, t in re.findall(r'<[a-z0-9]+ data-unless-first="([^"]+)">([^<]*)<', page)]
    return {"heads": heads, "rows": rows, "stats": stats, "built": built, "when": when, "claims": claims}


def stamp(ms):
    import datetime
    return datetime.datetime.fromtimestamp(ms / 1000, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def ms(text):
    import datetime
    return int(datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc).timestamp() * 1000)


def row(name, ahead, contributors=1, stars=0):
    return {"name": name, "ahead": ahead, "contributors": contributors, "stars": stars}


# Skipped only on a machine without node; CI has it and must run these.
@unittest.skipUnless(shutil.which("node") or os.environ.get("CI"), "node is not installed")
class LiveStats(unittest.TestCase):
    def setUp(self):
        self.page = page_parts()
        self.assertEqual(self.page["heads"], ["#", "Fork", "Own commits", "Contributors", "Stars"])
        self.assertEqual(self.page["rows"][0]["cells"][1], OURS)
        self.assertEqual(set(self.page["stats"]), {"ahead", "contributors", "merged_prs", "stars"})
        self.assertGreaterEqual(len(self.page["claims"]), 2)
        self.built = ms(self.page["built"])
        self.now = self.built + 7 * 24 * 60 * MIN  # a visit a week after the build

    def doc(self, age_min=3, rows=None, complete=True, **repo):
        """A stats.json as tools/site-stats writes it, checked `age_min` minutes before the visit."""
        mine = {"name": OURS, "stars": 31, "forks": 18, "ahead": 1100, "contributors": 25, "merged_prs": 470, **repo}
        if rows is None:
            rows = [row(OURS, mine["ahead"], mine["contributors"], mine["stars"]), row("xymoxy/rattle", 50, 3, 6),
                    row("wcygan/rattle", 34)]
        return {"version": 1, "updated": stamp(self.now - MIN), "as_of": stamp(self.now - age_min * MIN),
                "repo": mine, "forks": {"complete": complete, "rows": rows}, "state": {"turn": 1}}

    def play(self, body=None, status=200, throws=False, answers=None, **more):
        if answers is None:
            answers = [{"status": status, "throws": throws, "body": body if isinstance(body, str) else json.dumps(body)}]
        job = {**self.page, "now": self.now, "answers": answers, **more}
        run = subprocess.run(["node", "-e", HARNESS, str(SCRIPT)], input=json.dumps(job),
                             capture_output=True, text=True, timeout=60)
        self.assertEqual(run.returncode, 0, run.stderr)
        return json.loads(run.stdout)

    def built_page(self):
        return {"rows": [{"cells": r["cells"], "hidden": False, "ours": r["ours"], "href": "https://github.com/" + r["cells"][1]}
                         for r in self.page["rows"]],
                "stats": self.page["stats"], "when": self.page["when"], "claims": [c["text"] for c in self.page["claims"]]}

    def unchanged(self, got):
        self.assertEqual({k: got[k] for k in ("rows", "stats", "when", "claims")}, self.built_page())

    def test_a_fresh_file_updates_the_numbers_the_table_and_the_date(self):
        got = self.play(self.doc())
        self.assertEqual(got["stats"], {"ahead": "1100", "contributors": "25", "merged_prs": "470", "stars": "31"})
        self.assertEqual(got["when"], "updated 3 min ago")
        self.assertEqual([r["cells"] for r in got["rows"][:3]],
                         [["1", OURS, "1100", "25", "31"], ["2", "xymoxy/rattle", "50", "3", "6"], ["3", "wcygan/rattle", "34", "1", "0"]])
        self.assertEqual([r["href"] for r in got["rows"][:3]],
                         [f"https://github.com/{n}" for n in (OURS, "xymoxy/rattle", "wcygan/rattle")])
        self.assertEqual([r["ours"] for r in got["rows"][:3]], [True, False, False])
        # the file has three forks: the page's other rows are hidden, not left with old numbers
        self.assertEqual([r["hidden"] for r in got["rows"]], [False] * 3 + [True] * (len(got["rows"]) - 3))
        self.assertEqual(got["claims"], [c["text"] for c in self.page["claims"]])  # we lead: the claim stands

    def test_it_reads_one_file_from_our_stats_host_and_sends_nothing(self):
        got = self.play(self.doc())
        self.assertEqual([a["url"] for a in got["asked"]], [STATS_URL])
        self.assertEqual(got["url"], STATS_URL)
        self.assertEqual(got["asked"][0]["opts"], {"credentials": "omit", "referrerPolicy": "no-referrer"})

    def test_the_age_line_is_the_files_own_date(self):
        for age, text in ((0, "updated just now"), (1, "updated 1 min ago"), (59, "updated 59 min ago"), (60, "updated 1 h ago"),
                          (5 * 60 + 20, "updated 5 h ago"), (47 * 60, "updated 47 h ago"), (3 * 24 * 60, "updated 3 days ago")):
            with self.subTest(age=age):
                got = self.play(self.doc(age_min=age))
                self.assertEqual(got["when"], text)
                self.assertEqual(got["stats"]["ahead"], "1100")
        # a visitor whose clock is a little slow still gets the file; "just now" is the most it says
        self.assertEqual(self.play(self.doc(age_min=-2))["when"], "updated just now")

    def test_a_file_older_than_the_page_changes_nothing(self):
        stale = self.doc()
        stale["as_of"] = stamp(self.built - MIN)
        stale["updated"] = stale["as_of"]
        self.unchanged(self.play(stale))

    def test_a_file_dated_in_the_future_changes_nothing(self):
        self.unchanged(self.play(self.doc(age_min=-30)))

    def test_a_missing_or_failed_file_changes_nothing(self):
        for case in (dict(status=404, body="Not Found"), dict(status=403, body="{}"), dict(status=500, body="<html>"),
                     dict(status=200, body="not json"), dict(status=200, body=""), dict(status=200, body="null"),
                     dict(status=200, body="[]"), dict(status=200, body='"x"'), dict(throws=True, body="{}")):
            with self.subTest(case=case):
                got = self.play(**case)
                self.unchanged(got)
                self.assertEqual(len(got["asked"]), 1)  # and it does not turn to GitHub instead

    def test_a_file_in_another_shape_changes_nothing(self):
        bad = []
        for change in (dict(version=2), dict(repo=None), dict(repo=[]), dict(as_of=None), dict(as_of="yesterday"),
                       dict(as_of=1797765593), dict(as_of="2026-12-20 12:00:00")):
            bad.append({**self.doc(), **change})
        for key in ("stars", "forks", "ahead", "contributors", "merged_prs"):
            for value in ("24", "<img src=x onerror=alert(1)>", -1, 1.5, 1e21, None, True, [3], {"n": 3}):
                bad.append(self.doc(**{key: value}))
        bad.append(self.doc(name="someone/else"))
        for doc in bad:
            with self.subTest(doc=doc):
                self.unchanged(self.play(doc))

    def test_rows_are_never_reordered_unless_the_file_proves_the_order(self):
        mine = row(OURS, 1100, 25, 31)
        second = self.page["rows"][1]["cells"]
        cases = {
            "not whole yet": dict(complete=False),
            "out of order": dict(rows=[mine, row("wcygan/rattle", 34), row("xymoxy/rattle", 50, 3, 6)]),
            "a tie in the wrong order": dict(rows=[mine, row("b/x", 5), row("a/x", 5)]),
            "a fork twice": dict(rows=[mine, row("b/x", 5), row("b/x", 5)]),
            "our row disagrees with our numbers": dict(rows=[row(OURS, 1099, 25, 31), row("b/x", 5)]),
            "we are not in it": dict(rows=[row("b/x", 5000)]),
            "no rows": dict(rows=[]),
            "too many rows": dict(rows=[mine] + [row(f"u{i}/x", 100 - i) for i in range(10)]),
            "a name that is not a repository": dict(rows=[mine, row("<img src=x onerror=alert(1)>", 5)]),
            "a name with a path in it": dict(rows=[mine, row("evil.example/x/../y", 5)]),
            "a count that is not a number": dict(rows=[mine, row("b/x", "5")]),
            "nothing ahead": dict(rows=[mine, row("b/x", 0)]),
            "rows not a list": dict(rows={"0": mine}),
        }
        for why, change in cases.items():
            with self.subTest(why=why):
                got = self.play(self.doc(**change))
                # our numbers are good, so the status line and our own row follow them...
                self.assertEqual(got["stats"]["ahead"], "1100")
                self.assertEqual(got["rows"][0]["cells"], ["1", OURS, "1100", "25", "31"])
                # ...and every other row stays as built, in place
                self.assertEqual(got["rows"][1:], self.built_page()["rows"][1:])
                self.assertEqual(got["rows"][1]["cells"], second)
                self.assertEqual(got["claims"], [c["text"] for c in self.page["claims"]])

    def test_our_own_row_is_left_alone_if_it_would_no_longer_sort_first(self):
        behind = int(self.page["rows"][1]["cells"][2]) - 1
        got = self.play(self.doc(complete=False, ahead=behind))
        self.assertEqual(got["stats"]["ahead"], str(behind))  # the number is true and shown
        self.assertEqual(got["rows"], self.built_page()["rows"])  # but the built table is not made to lie

    def test_when_another_fork_leads_the_page_stops_saying_we_do(self):
        rows = [row("new/rattle", 2000, 4, 9), row(OURS, 1100, 25, 31), row("xymoxy/rattle", 50, 3, 6)]
        got = self.play(self.doc(rows=rows))
        self.assertEqual([r["cells"][:2] for r in got["rows"][:2]], [["1", "new/rattle"], ["2", OURS]])
        self.assertEqual([r["ours"] for r in got["rows"][:2]], [False, True])
        self.assertEqual(got["claims"], [c["unless"] for c in self.page["claims"]])
        for text in got["claims"]:
            self.assertNotIn("most", text)

    def test_a_page_without_the_status_line_or_table_is_left_alone(self):
        got = self.play(self.doc(), no_when=True)
        self.assertEqual((got["stats"], got["rows"]), (self.built_page()["stats"], self.built_page()["rows"]))
        got = self.play(self.doc(), no_table=True)
        self.assertEqual(got["stats"]["stars"], "31")
        self.assertEqual(got["rows"], self.built_page()["rows"])

    def test_an_open_tab_keeps_the_age_true_and_reads_again_every_five_minutes(self):
        first, later = self.doc(age_min=2), self.doc(age_min=2, stars=40)
        later["as_of"] = stamp(self.now + 4 * MIN)
        later["forks"]["rows"][0]["stars"] = 40
        answers = [{"status": 200, "body": json.dumps(first)}, {"status": 503, "body": "busy"}, {"status": 200, "body": json.dumps(later)}]
        clock = [{"now": self.now + 1 * MIN}, {"now": self.now + 4 * MIN},
                 {"now": self.now + 5 * MIN, "hidden": True},   # not in view: no request
                 {"now": self.now + 6 * MIN},                    # asks; GitHub's numbers could not be read: keeps the last
                 {"now": self.now + 10 * MIN}, {"now": self.now + 11 * MIN}]
        steps = self.play(answers=answers, clock=clock)["steps"]
        self.assertEqual([s["asked"] for s in steps], [1, 1, 1, 1, 2, 2, 3])
        self.assertEqual([s["when"] for s in steps],
                         ["updated 2 min ago", "updated 3 min ago", "updated 6 min ago", "updated 7 min ago",
                          "updated 8 min ago", "updated 12 min ago", "updated 7 min ago"])
        self.assertEqual([s["stats"]["stars"] for s in steps], ["31"] * 6 + ["40"])


class Page(unittest.TestCase):
    def test_script_writes_text_only_and_knows_one_address(self):
        text = SCRIPT.read_text(encoding="utf-8")
        for word in ("innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "eval(", "Function(",
                     "createElement", "localStorage", "cookie", "api.github.com", "Authorization"):
            self.assertNotIn(word, text)
        # the stats file it reads, and the prefix of the links it writes into the table
        self.assertEqual(sorted(set(re.findall(r"https?://[^\s\"'`]+", text))), ["https://github.com/${r.name}", STATS_URL])
        self.assertEqual(re.findall(r"\bget\((\w+)", text), ["URL"])

    def test_page_loads_scripts_from_our_own_origin_with_none_inline(self):
        page = (SITE / "index.html").read_text(encoding="utf-8")
        self.assertRegex(page, r'<script src="/live-stats\.js\?v=[0-9a-f]{10}" defer></script>')
        for tag, body in re.findall(r"<script\b([^>]*)>(.*?)</script>", page, re.S):
            if "application/ld+json" in tag:
                continue  # data, not code
            self.assertRegex(tag, r'\bsrc="/[^/"][^"]*"')
            self.assertEqual(body.strip(), "")
        self.assertNotRegex(page, r"\son[a-z]+=\"")  # no inline handlers either
        self.assertNotIn("api.github.com", page)

    def test_headers_let_scripts_reach_the_stats_file_and_nothing_else(self):
        text = (SITE / "_headers").read_text(encoding="utf-8")
        policies = re.findall(r"^\s*Content-Security-Policy:\s*(.*)$", text, re.M)
        self.assertEqual(policies, [
            "default-src 'self'; script-src 'self'; style-src 'self' https://fonts.googleapis.com; "
            "font-src https://fonts.gstatic.com; img-src 'self' data:; "
            "connect-src 'self' https://raw.githubusercontent.com; frame-ancestors 'none'; base-uri 'self'; "
            "form-action 'none'; object-src 'none'"])
        self.assertNotIn("api.github.com", text)

    def test_no_visitor_path_runs_a_worker(self):
        # A functions/ folder or a _worker.js would run on page views and spend the shared free quota.
        self.assertFalse((ROOT / "functions").exists())
        self.assertFalse((SITE / "functions").exists())
        self.assertFalse((SITE / "_worker.js").exists())
        self.assertFalse((SITE / "_routes.json").exists())

    def test_the_mac_refresh_job_is_gone_and_nothing_points_at_it(self):
        self.assertFalse((ROOT / "tools/maintainer/refresh-site-daily.sh").exists())
        self.assertFalse((ROOT / "tools/maintainer/org.openrattle.refresh-site.plist").exists())
        for rel in ("CLAUDE.md", ".github/workflows/pages.yml", "tools/maintainer/deploy-site.sh", "tools/maintainer/land-pr.sh",
                    "site/_headers", "tools/site-stats/README.md"):
            self.assertNotIn("refresh-site", (ROOT / rel).read_text(encoding="utf-8"), rel)


if __name__ == "__main__":
    unittest.main()
