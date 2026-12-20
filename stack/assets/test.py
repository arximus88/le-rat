# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Load a site built by the assets program in headless Chrome.

Drives Chrome over --remote-debugging-pipe with the standard library alone:
1. build a folder with modules that import each other by their plain
   relative names, and sheets that import each other and name an image;
2. serve the page with the import map that `assets --import-map` prints
   and the hashed URLs of the manifest, and the hashed folder at /assets;
3. the modules ran (each import found its hashed file through the import
   map), the imported sheet styled the page, the image loaded, and every
   request under /assets was a hashed name and was answered 200.
"""

from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import functools
import json
import os
from pathlib import Path
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib

HERE = Path(__file__).resolve().parent
STACK = HERE.parent


def browser():
    if os.environ.get("CHROME"):
        return os.environ["CHROME"]
    mac = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    if os.path.exists(mac):
        return mac
    for name in ["google-chrome", "chromium", "chromium-browser", "chrome"]:
        if path := shutil.which(name):
            return path
    raise SystemExit("Set CHROME to a Chrome or Chromium executable.")


class Chrome:
    """One headless Chrome, one page, spoken to over the debugging pipe."""

    def __init__(self, profile):
        to_chrome_r, self.to_chrome = os.pipe()
        self.from_chrome, from_chrome_w = os.pipe()

        def fds():
            os.dup2(to_chrome_r, 3)
            os.dup2(from_chrome_w, 4)

        self.process = subprocess.Popen(
            [browser(), "--headless=new", "--remote-debugging-pipe", "--no-first-run",
             "--no-default-browser-check", f"--user-data-dir={profile}", "about:blank"],
            preexec_fn=fds, pass_fds=(3, 4), stdout=subprocess.DEVNULL,
            stderr=None if os.environ.get("ASSETS_DEBUG") else subprocess.DEVNULL)
        os.close(to_chrome_r)
        os.close(from_chrome_w)
        self.buffer = b""
        self.next_id = 0
        target = self.send("Target.createTarget", {"url": "about:blank"})["targetId"]
        self.session = self.send("Target.attachToTarget", {"targetId": target, "flatten": True})["sessionId"]

    def send(self, method, params=None, session=None, timeout=30):
        self.next_id += 1
        message = {"id": self.next_id, "method": method, "params": params or {}}
        if session:
            message["sessionId"] = session
        os.write(self.to_chrome, json.dumps(message).encode() + b"\0")
        deadline = time.monotonic() + timeout
        while True:
            while b"\0" in self.buffer:
                raw, self.buffer = self.buffer.split(b"\0", 1)
                reply = json.loads(raw)
                if reply.get("id") == self.next_id:
                    if "error" in reply:
                        raise RuntimeError(f"{method}: {reply['error']}")
                    return reply["result"]
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([self.from_chrome], [], [], left)[0]:
                raise TimeoutError(method)
            chunk = os.read(self.from_chrome, 1 << 16)
            if not chunk:
                raise RuntimeError("Chrome closed the pipe")
            self.buffer += chunk

    def page(self, method, params=None):
        return self.send(method, params, self.session)

    def evaluate(self, expression):
        """The value of expression in the page, awaited; None on an exception."""
        try:
            result = self.page("Runtime.evaluate", {
                "expression": expression, "awaitPromise": True, "returnByValue": True})
        except RuntimeError:
            return None
        if "exceptionDetails" in result:
            return None
        return result["result"].get("value")

    def wait(self, expression, want, what, timeout=30):
        deadline = time.monotonic() + timeout
        got = None
        while time.monotonic() < deadline:
            got = self.evaluate(expression)
            if got == want:
                return
            time.sleep(0.1)
        raise SystemExit(f"FAIL {what}: {expression} gave {got!r}, wanted {want!r}")

    def close(self):
        self.process.kill()
        self.process.wait()


class Logged(SimpleHTTPRequestHandler):
    """Serves the site, and notes each request and its status."""

    seen = []

    def log_request(self, code="-", size="-"):
        Logged.seen.append((self.path, int(code) if str(code).isdigit() else code))

    def log_message(self, *args):
        pass


def png():
    """A 1x1 opaque PNG."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    header = struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(b"\x00\x10\x20\x30")) + chunk(b"IEND", b""))


SOURCE = {
    "js/app.js": 'import { word } from "./util.js";\nimport { more } from "../lib/more.mjs";\n'
                 'document.getElementById("out").textContent = word + more;\n',
    "js/util.js": 'export const word = "hashed";\n',
    "lib/more.mjs": 'export const more = "-ok";\n',
    "css/app.css": '@import "theme.css";\n'
                   '#box { width: 4px; height: 4px; background-image: url(../img/dot.png); }\n',
    "css/theme.css": "#out { color: rgb(1, 2, 3); }\n",
}

PAGE = """<!doctype html>
<script type="importmap">{import_map}</script>
<link rel="stylesheet" href="{sheet}">
<main id="out">loading</main>
<div id="box"></div>
<script type="module" src="{app}"></script>
"""


def main():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        out = tmp / "out"
        subprocess.run([str(STACK / "test.sh"), "assets"], check=True, stdout=subprocess.DEVNULL,
                       env={**os.environ, "STACK_OUT": str(out)})
        source = tmp / "source"
        for name, text in SOURCE.items():
            (source / name).parent.mkdir(parents=True, exist_ok=True)
            (source / name).write_text(text)
        (source / "img").mkdir()
        (source / "img" / "dot.png").write_bytes(png())
        site = tmp / "site"
        subprocess.run([str(out / "assets"), str(source), str(site / "assets")], check=True,
                       stdout=subprocess.DEVNULL)
        manifest = json.loads((site / "assets" / "assets.json").read_text())
        assert sorted(manifest) == sorted([*SOURCE, "img/dot.png"]), manifest
        import_map = subprocess.run([str(out / "assets"), "--import-map", "/assets", str(site / "assets" / "assets.json")],
                                    check=True, capture_output=True, text=True).stdout.strip()
        (site / "index.html").write_text(PAGE.format(
            import_map=import_map,
            sheet=f"/assets/{manifest['css/app.css']}", app=f"/assets/{manifest['js/app.js']}"))

        server = ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Logged, directory=str(site)))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        chrome = Chrome(tmp / "profile")
        try:
            origin = f"http://127.0.0.1:{server.server_address[1]}"
            chrome.page("Page.navigate", {"url": f"{origin}/index.html"})
            chrome.wait("document.getElementById('out')?.textContent", "hashed-ok", "modules through the import map")
            print("ok modules found each other through the import map")
            chrome.wait("getComputedStyle(document.getElementById('out')).color", "rgb(1, 2, 3)", "imported sheet")
            print("ok the imported sheet styled the page")
            dot = f"/assets/{manifest['img/dot.png']}"
            chrome.wait(f"performance.getEntriesByType('resource').some((e) => e.name.endsWith({dot!r}))",
                        True, "image named by the sheet loaded")
            chrome.wait(f"new Promise((done) => {{ const i = new Image(); i.onload = () => done(i.width); "
                        f"i.onerror = () => done(0); i.src = {dot!r}; }})", 1, "image decodes")
            print("ok the sheet's image loaded")
            hashed = {f"/assets/{name}" for name in manifest.values()}
            asked = [(path, code) for path, code in Logged.seen if path.startswith("/assets/")]
            wrong = [(path, code) for path, code in asked if path not in hashed or code != 200]
            if wrong or len({path for path, _ in asked}) != len(hashed):
                raise SystemExit(f"FAIL requests under /assets: {asked}")
            print(f"ok all {len(hashed)} files were asked for by their hashed names, and none other")
        finally:
            chrome.close()
            server.shutdown()
            server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
