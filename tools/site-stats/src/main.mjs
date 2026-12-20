// Copyright 2026 Open Rattle contributors. Apache-2.0.
// One run of the stats job: `node main.mjs FILE`. Reads the last FILE, if
// any, asks GitHub, and writes FILE again only when the run succeeded, so a
// failed run leaves the last good file in place. The GitHub token, if set,
// comes from GITHUB_TOKEN and is never printed.
import { readFile, writeFile } from "node:fs/promises";
import { run } from "./stats.js";

const file = process.argv[2];
if (!file) {
  console.error("usage: node main.mjs FILE");
  process.exit(2);
}
let previous = null;
try {
  previous = JSON.parse(await readFile(file, "utf8"));
} catch {
  previous = null; // no file yet, or an unreadable one: the next good run replaces it
}
const got = await run({
  fetch: (url, init) => fetch(url, init),
  token: process.env.GITHUB_TOKEN || "",
  previous,
  now: new Date(),
});
if (!got.ok) {
  console.log(`stats: kept the last file (${got.reason}); ${got.calls} GitHub calls`);
  process.exit(0);
}
await writeFile(file, JSON.stringify(got.doc, null, 1) + "\n");
console.log(`stats: wrote ${file}; ${got.calls} GitHub calls`);
