# The stats job for openrattle.org

The web page shows numbers from GitHub: stars, contributors, commits ahead of upstream, merged pull requests, and the fork table. This job keeps them current, for free, on GitHub alone.

| Part | What it does |
|---|---|
| `src/stats.js` | All the logic: which GitHub calls to make, how to check the answers, what the file looks like |
| `src/main.mjs` | One run: reads the last `stats.json`, asks GitHub, writes the new file only if the run succeeded |
| `stats.yml` | The workflow of the public repo [`openrattleorg/stats`](https://github.com/openrattleorg/stats): every five minutes it runs `src/main.mjs` from this repo's `main` and commits `stats.json` there when it changed |
| [`site/live-stats.js`](../../site/live-stats.js) | The page's side: reads `https://raw.githubusercontent.com/openrattleorg/stats/main/stats.json` and writes the numbers into the page |

## Rules it keeps

- **A page view costs nothing.** Visitors read a static file from GitHub's raw file CDN. No Cloudflare Worker, bucket or KV is involved, so nothing here spends Cloudflare quota.
- **The data has its own repo.** A commit every few minutes would bloat every clone of rattle, so `stats.json` lives in `openrattleorg/stats`, which holds only the workflow and that file. Only its admins and its own Actions token can push there.
- **No secret.** The workflow uses GitHub's built-in token, which reads public data (1,000 calls an hour) and pushes to its own repo. Each run makes at most 39 calls, so an hour of runs stays under 500.
- **A GitHub failure writes nothing.** No answer, a rate limit, a 5xx or an answer in another shape stops the run, and the last good file stays. Its `as_of` date then gets older, and the page says so ("updated 40 min ago").
- **The code is reviewed here.** The workflow runs `tools/site-stats` from rattle's `main`, so a change to the job goes through a rattle pull request. The rattle checkout gets no token.
- **No email address is kept.** People without a GitHub account are counted, never stored.

GitHub runs five-minute schedules late when it is busy, and its raw CDN keeps a file up to five minutes, so the page's numbers can be 10 to 30 minutes old. For stars and commit counts that is fine.

## The file

```json
{
  "version": 1,
  "updated": "2026-12-20T12:10:00Z",
  "as_of": "2026-12-20T12:10:00Z",
  "repo": {"name": "openrattleorg/rattle", "stars": 24, "forks": 17, "ahead": 1028, "contributors": 22, "merged_prs": 433},
  "forks": {"complete": true, "rows": [{"name": "openrattleorg/rattle", "ahead": 1028, "contributors": 22, "stars": 24}]},
  "state": {}
}
```

| Field | Meaning |
|---|---|
| `updated` | When the file was written |
| `as_of` | The oldest check behind any number in it. The page's "updated N min ago" uses this one |
| `repo` | Our own numbers. `null` until the first measure is done |
| `forks.rows` | The top ten forks in rank order: most commits ahead, then contributors, then stars, then name |
| `forks.complete` | `true` once every fork of upstream has been looked at. The page rewrites its table only then |
| `state` | The job's own notes for its next run: the forks it tracks, where the sweep is. The page ignores it |

For Open Rattle, commits ahead is GitHub's `ahead_by` for upstream's default branch against ours, and contributors are the people with commits on ours who have none on upstream's, bots left out. Every other fork is measured against our main instead: a fork that merged our work would otherwise be credited with our commits and our people. Ours holds every upstream commit, so what is left is the fork's own work: its `ahead_by` against our main, and the distinct authors of those commits (an account, else an email held only for the count), bots left out.

## Tests

```sh
python3 -B -m unittest discover -s .github/scripts -p 'test_site_stats.py'
python3 -B -m unittest discover -s .github/scripts -p 'test_live_stats.py'
```

Both need `node`. They run the real code against a made-up GitHub and a made-up page.

## Setting it up (maintainers, once)

1. Create the public repo `openrattleorg/stats` with this `stats.yml` as `.github/workflows/stats.yml`, under the same licence.
2. In its Settings → Actions → General, give the workflow read and write permission.
3. Run the workflow once by hand (Actions → stats → Run workflow); after that the timer takes over.
4. Protect its `main` branch so only admins and its Actions can push.

When `stats.yml` changes here, copy it to `openrattleorg/stats` too.

### Turning it off

Disable the workflow in `openrattleorg/stats`. The last file stays, and the page shows it with its true age; once the file is older than the page's last build, the page shows its built numbers.
