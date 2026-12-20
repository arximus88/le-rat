# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Compile the sample and exercise real browser history on a loopback origin."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading

HERE = Path(__file__).resolve().parent


def build(work, output):
    flags = ["rustc", "--edition=2024", "--target=wasm32-unknown-unknown",
             "-Dwarnings", "-Copt-level=s", "-L", work]
    for folder in ["ui", "ui-state"]:
        name = folder.replace("-", "_")
        lib = work / f"lib{name}.rlib"
        source = HERE.parents[1] / folder / "src/lib.rs"
        subprocess.run([*flags, "--crate-type=rlib", "--crate-name", name,
                        source, "-o", lib], check=True)
        flags.extend(["--extern", f"{name}={lib}"])
    subprocess.run([*flags, "--crate-type=cdylib", HERE / "example.rs", "-o", output], check=True)


def browser():
    if os.environ.get("CHROME"):
        return os.environ["CHROME"]
    for name in ["google-chrome", "chromium", "chromium-browser", "chrome",
                 "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"]:
        if path := shutil.which(name):
            return path
    raise SystemExit("Set CHROME to a Chrome or Chromium executable.")


def run(work):
    root = work / "site"
    root.mkdir()
    build(work, root / "pages.wasm")
    for file in ["history.js", "test.html"]:
        shutil.copyfile(HERE / file, root / file)
    handler = partial(SimpleHTTPRequestHandler, directory=root)
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            url = f"http://127.0.0.1:{server.server_port}/test.html"
            result = subprocess.run([browser(), "--headless", "--dump-dom", "--no-first-run",
                                     "--disable-background-networking", "--virtual-time-budget=5000",
                                     f"--user-data-dir={work / 'profile'}", url],
                                    capture_output=True, timeout=60)
        finally:
            server.shutdown()
    dom = result.stdout.decode()
    if result.returncode or "<body>passed</body>" not in dom:
        raise SystemExit(dom[:500] + result.stderr.decode(errors="replace")[-500:])
    print("browser history passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        run(Path(temp))
