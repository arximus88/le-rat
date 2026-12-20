# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Install a ui-pwa app in headless Chrome, use it offline, then update it.

Drives Chrome over --remote-debugging-pipe with the standard library alone:
1. serve a site whose worker the ui_pwa program wrote, and wait until the
   worker controls the page;
2. stop the server: a reload still shows the app, and a navigation to a page
   that was never cached gets the shell;
3. change app.js, write the worker again and serve it: the page is offered
   the update without reloading, and only applying it shows the new text and
   leaves one cache.
"""

from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import functools
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = Path(__file__).resolve().parent
STACK = HERE.parent

INDEX = """<!doctype html>
<link rel="manifest" href="manifest.webmanifest">
<main id="out">loading</main>
<script type="module">
import { register } from "./pwa.js";
import { text } from "./app.js";
document.getElementById("out").textContent = text;
register("./sw.js", (apply) => { window.apply = apply; });
</script>
"""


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
            preexec_fn=fds, pass_fds=(3, 4), stdout=subprocess.DEVNULL, stderr=None if os.environ.get("PWA_DEBUG") else subprocess.DEVNULL)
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
        """The value of expression in the page, awaited; None while it reloads."""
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


class Site:
    """A folder served on one port, which can be stopped and served again."""

    def __init__(self, folder):
        self.folder = folder
        self.port = 0
        self.start()

    def start(self):
        handler = functools.partial(Quiet, directory=str(self.folder))
        self.server = ThreadingHTTPServer(("127.0.0.1", self.port), handler)
        self.port = self.server.server_address[1]
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def stop(self):
        self.server.shutdown()
        self.server.server_close()


class Quiet(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def write_worker(program, site):
    subprocess.run([program, str(site), "Open Rattle PWA test", "index.html",
                    "index.html", "app.js", "pwa.js"], check=True, stdout=subprocess.DEVNULL)


def main():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        out = tmp / "out"
        subprocess.run([str(STACK / "test.sh"), "ui-pwa"], check=True, stdout=subprocess.DEVNULL,
                       env={**os.environ, "STACK_OUT": str(out)})
        program = out / "ui_pwa"
        site = tmp / "site"
        site.mkdir()
        (site / "index.html").write_text(INDEX)
        (site / "app.js").write_text('export const text = "v1";\n')
        shutil.copy(HERE / "pwa.js", site / "pwa.js")
        write_worker(program, site)

        server = Site(site)
        chrome = Chrome(tmp / "profile")
        try:
            origin = f"http://127.0.0.1:{server.port}"
            chrome.page("Runtime.enable")
            chrome.page("Page.navigate", {"url": f"{origin}/index.html"})
            chrome.wait("document.getElementById('out')?.textContent", "v1", "first load")
            chrome.evaluate("window.stay = true")
            chrome.wait("navigator.serviceWorker.ready.then(() => !!navigator.serviceWorker.controller)",
                        True, "worker controls the page")
            chrome.wait("window.stay === true", True, "no reload on the first install")
            print("ok installed and controlling")

            server.stop()
            chrome.page("Page.reload")
            chrome.wait("document.getElementById('out')?.textContent", "v1", "offline reload")
            chrome.page("Page.navigate", {"url": f"{origin}/never-cached"})
            chrome.wait("document.getElementById('out')?.textContent", "v1", "offline shell fallback")
            print("ok offline reload and shell fallback")

            (site / "app.js").write_text('export const text = "v2";\n')
            write_worker(program, site)
            server.start()
            chrome.page("Page.navigate", {"url": f"{origin}/index.html"})
            chrome.wait("document.getElementById('out')?.textContent", "v1", "cached until applied")
            chrome.evaluate("window.stay = true")
            chrome.evaluate("navigator.serviceWorker.getRegistration().then((r) => r.update()).then(() => true)")
            chrome.wait("typeof window.apply", "function", "update offered")
            chrome.wait("window.stay === true", True, "no reload before apply")
            chrome.evaluate("window.apply(), true")
            chrome.wait("document.getElementById('out')?.textContent", "v2", "applied update")
            chrome.wait("caches.keys().then((k) => k.length)", 1, "old cache deleted")
            print("ok update offered, applied, old cache deleted")
        finally:
            chrome.close()
            server.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
