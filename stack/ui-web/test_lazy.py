# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Split an app into two Wasm chunks and load the second only on first use."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading

from build import HERE, build
from test import browser

MARKER = b"Settings chunk 5e1d"

PAGE = """<!doctype html><meta charset="utf-8"><main></main>
<script type="module">
import {mount} from "./ui.js";
import "./lazy.js";
async function requests() {
    return Number(await (await fetch("count?" + Math.random())).text());
}
async function ready(host) {
    const lazy = host.querySelector("ui-lazy");
    if (!lazy) throw new Error("no ui-lazy after navigating");
    if (!lazy.shadowRoot.firstElementChild) {
        await new Promise(done => lazy.addEventListener("ui-ready", done, {once: true}));
    }
    return lazy;
}
try {
    const host = document.querySelector("main");
    const shell = await WebAssembly.instantiateStreaming(fetch("shell.wasm"));
    mount(host, shell.instance.exports);
    await new Promise(done => setTimeout(done, 50));
    if (await requests() !== 0) throw new Error("settings.wasm loaded before the route showed");
    host.querySelector("#settings").click();
    let lazy = await ready(host);
    if (!lazy.shadowRoot.textContent.includes("Settings chunk 5e1d")) throw new Error("chunk did not render");
    // The chunk is a live app: its own handler runs in its shadow root.
    lazy.shadowRoot.querySelector("button").click();
    if (lazy.shadowRoot.querySelector("button").textContent !== "Dark") throw new Error("chunk did not update");
    host.querySelector("#home").click();
    await new Promise(done => setTimeout(done, 0));
    if (host.querySelector("ui-lazy")) throw new Error("route left the chunk behind");
    host.querySelector("#settings").click();
    lazy = await ready(host);
    // A fresh instance: the state starts over, but nothing is fetched again.
    if (lazy.shadowRoot.querySelector("button").textContent !== "Light") throw new Error("chunk kept old state");
    if (await requests() !== 1) throw new Error("settings.wasm fetched " + await requests() + " times");
    document.body.textContent = "passed";
} catch (error) {
    document.body.textContent = error.stack;
}
</script>"""


class Counting(SimpleHTTPRequestHandler):
    chunks = 0

    def do_GET(self):
        if self.path.startswith("/count?"):
            body = str(Counting.chunks).encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path == "/settings.wasm":
            Counting.chunks += 1
        super().do_GET()

    def log_message(self, *_):
        pass


def run(directory):
    site = directory / "site"
    site.mkdir()
    build(HERE / "examples/shell.rs", site / "shell.wasm")
    build(HERE / "examples/settings.rs", site / "settings.wasm")
    shell, settings = (site / "shell.wasm").read_bytes(), (site / "settings.wasm").read_bytes()
    if MARKER in shell or MARKER not in settings:
        raise SystemExit("the settings code must be in settings.wasm and not in shell.wasm")
    for wasm in (shell, settings):
        if os.fsencode(HERE.parent) in wasm:
            raise SystemExit("a chunk includes the local checkout path")
    for name in ("ui.js", "element.js", "lazy.js"):
        shutil.copyfile(HERE / name, site / name)
    (site / "index.html").write_text(PAGE, encoding="utf-8")
    handler = partial(Counting, directory=str(site))
    handler.extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm",
                              ".js": "text/javascript"}
    Counting.extensions_map = handler.extensions_map
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            url = f"http://127.0.0.1:{server.server_address[1]}/index.html"
            result = subprocess.run([browser(), "--headless", "--dump-dom", "--no-first-run",
                                     "--disable-background-networking", "--virtual-time-budget=10000",
                                     f"--user-data-dir={directory / 'profile'}", url],
                                    capture_output=True, timeout=60)
        finally:
            server.shutdown()
    if result.returncode or b"<body>passed</body>" not in result.stdout:
        raise SystemExit(result.stdout[:800] + result.stderr[-500:])
    print(f"lazy chunk: shell {len(shell)} bytes, settings {len(settings)} bytes, fetched once, on first use")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        run(Path(work))
