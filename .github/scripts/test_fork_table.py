import unittest

import fork_table as ft


def row(name, ahead, contributors=1, stars=0):
    return {"name": name, "ahead": ahead, "contributors": contributors, "stars": stars}


class ForkTable(unittest.TestCase):
    def test_rank_puts_most_commits_first_then_contributors_then_stars(self):
        rows = ft.rank([row("a/x", 3), row("b/x", 9), row("c/x", 3, 2), row("d/x", 3, 2, 5)])
        self.assertEqual([r["name"] for r in rows], ["b/x", "d/x", "c/x", "a/x"])

    def test_claim_holds_only_when_we_lead(self):
        self.assertEqual(ft.problems([row(ft.OURS, 70), row("o/x", 23)]), [])
        self.assertTrue(ft.problems(ft.rank([row(ft.OURS, 20), row("o/x", 23)])))
        self.assertTrue(ft.problems([]))

    def test_contributors_count_every_page_and_leave_out_bots(self):
        def c(login, email="x@y", kind="User"):
            return {"author": {"login": login, "type": kind} if login else None,
                    "commit": {"author": {"email": email}}}
        pages = [{"ahead_by": 4, "commits": [c("a"), c("a")]},
                 {"ahead_by": 4, "commits": [c("b"), c(None, "Z@q"), c(None, "z@q"),
                                             c("github-actions[bot]", kind="Bot")]}]
        fork = {"pushed_at": "2", "owner": {"login": "o"}, "name": "r", "default_branch": "main",
                "full_name": "o/r", "stargazers_count": 1}
        real = ft.gh_pages
        ft.gh_pages = lambda path: pages
        try:
            got = ft.measure(fork, "1")
        finally:
            ft.gh_pages = real
        self.assertEqual(got["contributors"], 3)  # a, b and z@q; not the bot
        self.assertEqual(got["ahead"], 4)

    def test_another_fork_is_measured_against_our_main_and_ours_against_upstream(self):
        # A fork that merged our main must not be credited with our commits.
        asked = []
        real = ft.gh_pages
        ft.gh_pages = lambda path: asked.append(path) or [{"ahead_by": 1, "commits": []}]
        try:
            for name in ("Zdgsd/rattle", ft.OURS):
                owner, repo = name.split("/")
                ft.measure({"pushed_at": "2", "owner": {"login": owner}, "name": repo, "default_branch": "main",
                            "full_name": name, "stargazers_count": 0}, "1")
        finally:
            ft.gh_pages = real
        self.assertTrue(asked[0].startswith(f"repos/{ft.OURS}/compare/main...Zdgsd:"), asked)
        self.assertTrue(asked[1].startswith(f"repos/{ft.UPSTREAM}/compare/main...openrattleorg:"), asked)

    def test_a_rate_limited_read_waits_and_tries_again(self):
        class Run:
            def __init__(self, code, out="", err=""):
                self.returncode, self.stdout, self.stderr, self.args = code, out, err, []
        answers = [Run(1, err="gh: API rate limit exceeded (HTTP 403)"),
                   Run(0, out='{"resources": {"core": {"reset": 0}}}'),
                   Run(0, out="[[1, 2]]")]
        slept = []
        real_run, real_sleep = ft.subprocess.run, ft.time.sleep
        ft.subprocess.run = lambda *a, **k: answers.pop(0)
        ft.time.sleep = slept.append
        try:
            self.assertEqual(ft.gh_pages("x"), [[1, 2]])
        finally:
            ft.subprocess.run, ft.time.sleep = real_run, real_sleep
        self.assertEqual(len(slept), 1)

    def test_a_count_reads_one_page_only(self):
        class Run:
            returncode, stdout, stderr, args = 0, '{"total_count": 7}', "", []
        calls = []
        real_run = ft.subprocess.run
        ft.subprocess.run = lambda cmd, **k: calls.append(cmd) or Run()
        try:
            self.assertEqual(ft.gh("search/x", every=False), {"total_count": 7})
            ft.subprocess.run = lambda cmd, **k: calls.append(cmd) or type("R", (Run,), {"stdout": "[[1], [2]]"})()
            self.assertEqual(ft.gh("list/x"), [1, 2])
        finally:
            ft.subprocess.run = real_run
        self.assertNotIn("--paginate", calls[0])
        self.assertIn("--paginate", calls[1])

    def test_a_plain_failure_is_not_retried(self):
        class Run:
            returncode, stdout, stderr, args = 1, "", "HTTP 404: Not Found", []
        calls = []
        real_run = ft.subprocess.run
        ft.subprocess.run = lambda *a, **k: calls.append(1) or Run()
        try:
            with self.assertRaises(ft.subprocess.CalledProcessError):
                ft.gh_pages("x")
        finally:
            ft.subprocess.run = real_run
        self.assertEqual(len(calls), 1)

    def test_splice_replaces_only_between_markers_and_escapes(self):
        page = f"head {ft.START}old{ft.END} tail"
        out = ft.splice(page, ft.render([row(ft.OURS, 5), row("<b>/x", 1)]))
        self.assertTrue(out.startswith("head ") and out.endswith(" tail"))
        self.assertNotIn("old", out)
        self.assertIn("&lt;b&gt;/x", out)
        self.assertIn('<tr class="ours"><td>1</td>', out)
        self.assertEqual(out.count(ft.START), 1)

    def test_stats_block_holds_our_numbers_and_the_build_time(self):
        from datetime import datetime, timezone
        now = datetime(2026, 12, 5, 7, 8, 9, tzinfo=timezone.utc)
        block = ft.render_stats(row(ft.OURS, 1028, 22, 24), 433, now)
        for key, n in (("ahead", 1028), ("contributors", 22), ("merged_prs", 433), ("stars", 24)):
            self.assertIn(f'<dd data-stat="{key}">{n}</dd>', block)
        self.assertIn('data-built="2026-12-05T07:08:09Z">as of 5 December 2026</span>', block)
        page = f"a {ft.START}t{ft.END} b {ft.STATS_START}old{ft.STATS_END} c"
        out = ft.splice(page, block, ft.STATS_START, ft.STATS_END)
        self.assertEqual(out, f"a {ft.START}t{ft.END} b {block} c")

    def test_the_committed_page_has_both_blocks_and_they_agree(self):
        import re
        page = (ft.ROOT / "site/index.html").read_text(encoding="utf-8")
        for mark in (ft.START, ft.END, ft.STATS_START, ft.STATS_END):
            self.assertEqual(page.count(mark), 1, mark)
        ours = re.search(r'<tr class="ours"><td>1</td><td>.*?</td><td>(\d+)</td><td>(\d+)</td><td>(\d+)</td></tr>', page)
        self.assertTrue(ours, "our row is first in the committed table")
        stat = dict(re.findall(r'<dd data-stat="(\w+)">(\d+)</dd>', page))
        self.assertEqual((stat["ahead"], stat["contributors"], stat["stars"]), ours.groups())
        self.assertRegex(page, r'data-built="\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ"')


if __name__ == "__main__":
    unittest.main()
