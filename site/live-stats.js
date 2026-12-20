// Copyright 2026 Open Rattle contributors. Apache-2.0.
// Live numbers for the page. The page ships with the numbers of its last
// build. A scheduled GitHub Action (tools/site-stats) reads GitHub every
// five minutes and writes one file, stats.json; this script reads that file
// and nothing else, and writes its numbers into the page as text. It never
// calls GitHub. Whatever goes wrong (no file, no network, a file in another
// shape, a file older than the page), the built numbers stay.
//
// The fork table is rewritten only when the file says every fork was looked
// at and its rows are in rank order; the line "updated N min ago" comes from
// the file's own date.
(() => {
  const URL = "https://raw.githubusercontent.com/openrattleorg/stats/main/stats.json";
  const OURS = "openrattleorg/rattle";
  const NAME = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})\/[A-Za-z0-9._-]{1,100}$/;
  const STAMP = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/;
  const STATS = ["stars", "forks", "ahead", "contributors", "merged_prs"];
  const EVERY = 5 * 60 * 1000; // how often the file changes
  const SKEW = 5 * 60 * 1000; // a visitor's clock may be a little off

  const isCount = (v) => typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
  const isObject = (v) => typeof v === "object" && v !== null && !Array.isArray(v);
  const time = (v) => (typeof v === "string" && STAMP.test(v) ? Date.parse(v) : NaN);

  // Most commits ahead first, then contributors, then stars, then name.
  const before = (a, b) =>
    b.ahead - a.ahead || b.contributors - a.contributors || b.stars - a.stars || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);

  // What the page may use from the file: {at, repo, rows}, or null. `rows`
  // is null unless the table is whole and its order holds.
  const read = (doc, now) => {
    if (!isObject(doc) || doc.version !== 1 || !isObject(doc.repo) || doc.repo.name !== OURS) return null;
    const at = time(doc.as_of);
    if (Number.isNaN(at) || at > now + SKEW) return null;
    if (!STATS.every((k) => isCount(doc.repo[k]))) return null;
    let rows = null;
    const f = doc.forks;
    if (isObject(f) && f.complete === true && Array.isArray(f.rows) && f.rows.length >= 1 && f.rows.length <= 10) {
      const ok = f.rows.every((r) => isObject(r) && typeof r.name === "string" && NAME.test(r.name) &&
        isCount(r.ahead) && r.ahead > 0 && isCount(r.contributors) && isCount(r.stars));
      const sorted = ok && f.rows.every((r, i) => i === 0 || before(f.rows[i - 1], r) < 0);
      const mine = ok && f.rows.find((r) => r.name === OURS);
      // Our row must say what the numbers above say.
      if (sorted && mine && mine.ahead === doc.repo.ahead && mine.contributors === doc.repo.contributors &&
          mine.stars === doc.repo.stars) {
        rows = f.rows.map((r) => ({ name: r.name, ahead: r.ahead, contributors: r.contributors, stars: r.stars }));
      }
    }
    return { at, repo: doc.repo, rows };
  };

  // "updated 3 min ago", from the file's date and the visitor's clock.
  const ago = (at, now) => {
    const min = Math.floor((now - at) / 60000);
    if (min < 1) return "updated just now";
    if (min < 60) return `updated ${min} min ago`;
    const hours = Math.floor(min / 60);
    if (hours < 48) return `updated ${hours} h ago`;
    return `updated ${Math.floor(hours / 24)} days ago`;
  };

  const put = (node, text) => {
    if (node && node.textContent !== text) node.textContent = text;
  };

  const table = (doc, rows) => {
    const t = doc.querySelector("table.forks");
    if (!t) return;
    const heads = [...t.querySelectorAll("thead th")].map((th) => th.textContent.trim());
    const cols = ["#", "Fork", "Own commits", "Contributors", "Stars"];
    if (heads.length !== cols.length || heads.some((h, i) => h !== cols[i])) return;
    const trs = [...t.querySelectorAll("tbody tr")];
    const parts = trs.map((tr) => ({ tr, cells: [...tr.querySelectorAll("td")], link: tr.querySelector("a") }));
    if (parts.some((p) => p.cells.length !== cols.length || !p.link)) return;
    parts.forEach(({ tr, cells, link }, i) => {
      const r = rows[i];
      tr.hidden = !r; // fewer forks than rows: the spare rows are hidden
      if (!r) return;
      put(cells[0], String(i + 1));
      put(link, r.name);
      const href = `https://github.com/${r.name}`;
      if (link.getAttribute("href") !== href) link.setAttribute("href", href);
      put(cells[2], String(r.ahead));
      put(cells[3], String(r.contributors));
      put(cells[4], String(r.stars));
      const cls = r.name === OURS ? "ours" : "";
      if (tr.className !== cls) tr.className = cls;
    });
    // The page says we are the most active fork. If the rows say otherwise,
    // each such sentence falls back to the wording it carries for that case.
    for (const node of doc.querySelectorAll("[data-unless-first]")) {
      if (rows[0].name !== OURS) put(node, node.getAttribute("data-unless-first"));
    }
  };

  // Before the file's table is whole, only our own row is brought up to date,
  // and only if it then still sorts where it stands among the built rows.
  const ownRow = (doc, repo) => {
    const t = doc.querySelector("table.forks");
    if (!t) return;
    const rows = [...t.querySelectorAll("tbody tr")].map((tr) => {
      const cells = [...tr.querySelectorAll("td")];
      const link = tr.querySelector("a");
      const n = cells.slice(2, 5).map((c) => (/^\d{1,15}$/.test(c.textContent) ? Number(c.textContent) : NaN));
      return { cells, name: link ? link.textContent.trim() : "", ahead: n[0], contributors: n[1], stars: n[2] };
    });
    if (rows.some((r) => r.cells.length !== 5 || !r.name || [r.ahead, r.contributors, r.stars].some(Number.isNaN))) return;
    const i = rows.findIndex((r) => r.name === OURS);
    if (i < 0) return;
    const next = rows.map((r, k) => (k === i ? { ...r, ahead: repo.ahead, contributors: repo.contributors, stars: repo.stars } : r));
    if (!next.every((r, k) => k === 0 || before(next[k - 1], r) < 0)) return;
    put(rows[i].cells[2], String(repo.ahead));
    put(rows[i].cells[3], String(repo.contributors));
    put(rows[i].cells[4], String(repo.stars));
  };

  // Writes a file's numbers into the page. Returns the date used, or null
  // when the file is not usable or is older than the page itself.
  const show = (doc, file, now) => {
    const got = read(file, now);
    const when = doc.querySelector("[data-stats-when]");
    if (!got || !when) return null;
    const built = time(when.getAttribute("data-built"));
    if (Number.isNaN(built) || got.at < built) return null;
    for (const node of doc.querySelectorAll("[data-stat]")) {
      const key = node.getAttribute("data-stat");
      if (STATS.includes(key)) put(node, String(got.repo[key]));
    }
    if (got.rows) table(doc, got.rows);
    else ownRow(doc, got.repo);
    put(when, ago(got.at, now));
    return got.at;
  };

  const load = async (doc, get, now) => {
    try {
      const answer = await get(URL, { credentials: "omit", referrerPolicy: "no-referrer" });
      if (!answer.ok) return null;
      return show(doc, await answer.json(), now());
    } catch {
      return null;
    }
  };

  // In a browser: read once, then keep the "N min ago" line true and read
  // again every five minutes while the tab is in view.
  const start = (doc, get, now, every) => {
    let at = null;
    let asked = 0;
    const tick = async () => {
      const when = doc.querySelector("[data-stats-when]");
      if (at !== null && when) put(when, ago(at, now()));
      if (doc.visibilityState === "hidden" || now() - asked < EVERY) return;
      asked = now();
      at = (await load(doc, get, now)) ?? at;
    };
    tick();
    every(tick, 60000);
  };

  if (typeof module === "object" && module.exports) {
    module.exports = { URL, read, ago, show, load, start }; // for the tests
  } else if (typeof fetch === "function" && document.querySelector("[data-stats-when]")) {
    start(document, (url, init) => fetch(url, init), () => Date.now(), (f, ms) => setInterval(f, ms));
  }
})();
