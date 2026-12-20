# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Run the Wasm counter in Chrome and check the total gzip size."""

import base64
import gzip
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from build import HERE, build, counter

LIMIT = 50_000


def browser():
    if os.environ.get("CHROME"):
        return os.environ["CHROME"]
    for name in ["google-chrome", "chromium", "chromium-browser", "chrome",
                 "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"]:
        if path := shutil.which(name):
            return path
    raise SystemExit("Set CHROME to a Chrome or Chromium executable.")


def run(directory):
    counter(directory)
    counter_wasm = (directory / "counter.wasm").read_bytes()
    if os.fsencode(HERE.parent) in counter_wasm:
        raise SystemExit("counter includes the local checkout path")
    # Count the three files as separately transferred resources. Only the
    # local test harness below uses base64, so it needs no server or network.
    size = sum(len(gzip.compress(p.read_bytes(), mtime=0)) for p in directory.iterdir())
    print(f"counter (Wasm, JS and HTML): {size} bytes gzipped")
    if size >= LIMIT:
        raise SystemExit(f"counter must stay below {LIMIT} bytes gzipped")
    wasm = base64.b64encode(counter_wasm).decode()
    profile = directory / "profile.wasm"
    build(HERE / "examples/profile.rs", profile)
    profile_wasm = profile.read_bytes()
    if os.fsencode(HERE.parent) in profile_wasm:
        raise SystemExit("profile includes the local checkout path")
    form = base64.b64encode(profile_wasm).decode()
    greeting = HERE / "examples/greeting.rs"
    server = directory / "server"
    build(greeting, server, native=True)
    markup = subprocess.check_output([server, 'Ü & "🐍" <b>名</b>'], text=True, encoding="utf-8")
    markup += subprocess.check_output([server, "", "🐍 "], text=True, encoding="utf-8")
    client = directory / "greeting.wasm"
    build(greeting, client)
    client_wasm = client.read_bytes()
    if os.fsencode(HERE.parent) in client_wasm:
        raise SystemExit("greeting includes the local checkout path")
    snapshot = base64.b64encode(client_wasm).decode()
    dial = directory / "dial.wasm"
    build(HERE / "examples/dial.rs", dial)
    dial_wasm = base64.b64encode(dial.read_bytes()).decode()
    scripts = directory / "scripts.wasm"
    build(HERE / "examples/scripts.rs", scripts)
    scripts_wasm = base64.b64encode(scripts.read_bytes()).decode()
    # element.js imports ui.js, which the page inlines just above it.
    element = "\n".join(line for line in (HERE / "element.js").read_text(encoding="utf-8").splitlines()
                         if not line.startswith("import "))
    page = directory / "test.html"
    page.write_text(f"""<!doctype html><meta charset="utf-8"><main></main>{markup}
<script type="module">
{(directory / 'ui.js').read_text(encoding='utf-8')}
{(HERE / 'hydrate.js').read_text(encoding='utf-8')}
{element}
{(HERE / 'tests.js').read_text(encoding='utf-8')}
try {{
    const host = document.querySelector("main");
    const bytes = Uint8Array.from(atob("{wasm}"), c => c.charCodeAt(0));
    counter_updates_in_browser(host, new WebAssembly.Module(bytes));
    const profile = Uint8Array.from(atob("{form}"), c => c.charCodeAt(0));
    controlled_profile(host, new WebAssembly.Module(profile));
    patch_kinds_preserve_nodes(host);
    svg_chart_builds_in_its_namespace(host);
    svg_integration_points_and_html_attributes(host);
    rendering_cannot_trigger_another_dispatch(host);
    const client = Uint8Array.from(atob("{snapshot}"), c => c.charCodeAt(0));
    const [plain, joined] = document.querySelectorAll("[data-ui-state]");
    const wasm = new WebAssembly.Module(client);
    hydrate_and_click(plain, wasm);
    hydrate_joined_text(joined, wasm);
    initial_edits_follow_input_rules();
    const dial = Uint8Array.from(atob("{dial_wasm}"), c => c.charCodeAt(0));
    await custom_elements_in_and_out(new WebAssembly.Module(dial));
    const scripts = Uint8Array.from(atob("{scripts_wasm}"), c => c.charCodeAt(0));
    await scripts_talk_both_ways(new WebAssembly.Module(scripts));
    document.body.textContent = "passed";
}} catch (error) {{
    document.body.textContent = error.stack;
}}
</script>""", encoding="utf-8")
    result = subprocess.run([browser(), "--headless", "--dump-dom", "--no-first-run",
                             "--disable-background-networking", f"--user-data-dir={directory / 'profile'}",
                             page.as_uri()], capture_output=True, timeout=60)
    dom = result.stdout.decode()
    if result.returncode or "<body>passed</body>" not in dom:
        raise SystemExit(dom[:500] + result.stderr.decode(errors="replace")[-500:])
    print("counter, forms, patches, SVG, SVG integration points, nested dispatch, hydration, text boundaries, early edits, custom elements and scripts passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        run(Path(work))
