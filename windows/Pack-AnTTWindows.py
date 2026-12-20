"""Package the most recent checked native build with ordinary files in place of links."""

import hashlib
import json
import os
import re
import subprocess
import sys
import zipfile
from pathlib import Path


ROOT = Path(__file__).resolve().parent
REPO = next(it for it in (ROOT / "repo", ROOT.parent) if (it / "rattle").is_dir())
ANTT = REPO / "antt"
LICENSE_PREFIXES = ("LICENSE", "LICENCE", "NOTICE", "COPYING", "COPYRIGHT")
PACKAGE = "AnTT-windows-x64"


def output(*command):
    return subprocess.check_output(command, cwd=ANTT, encoding="utf-8").strip()


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_support_files():
    # Use the dependency tree for this target, not every crate in the local registry.
    registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
    deps = output(
        "cargo", "tree", "--offline", "--locked", "-e", "normal,build",
        "-p", "antt", "-p", "antt-core", "--no-dedupe", "--prefix", "none",
    )
    for line in sorted(set(deps.splitlines())):
        match = re.fullmatch(r"([\w-]+) v([\w.+-]+)", line)
        if not match:
            continue
        crate = "-".join(match.groups())
        source, = registry.glob("*/" + crate)
        notices = [p for p in source.rglob("*") if p.is_file() and p.name.startswith(LICENSE_PREFIXES)]
        if not notices:
            raise ValueError(f"Missing license for {crate}")
        for p in notices:
            yield f"licenses/cargo/{crate}/{p.relative_to(source).as_posix()}", p
    rust = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust"
    for p in [rust / "COPYRIGHT-library.html", *(rust / "licenses").glob("*.txt")]:
        yield f"licenses/rust/{p.name}", p


def prepare():
    revision = output("git", "rev-parse", "HEAD")
    if output("git", "status", "--porcelain", "--untracked-files=no", "--", "."):
        raise ValueError("Tracked sources have changed. Review them before packaging.")
    # The archive checks and the builds write different kinds of result.json.
    reports = (ROOT / "runs").glob("[0-9]*/result.json")
    report = max(reports, key=lambda p: p.stat().st_mtime, default=None)
    if report is None:
        raise ValueError("Run Test-AnTTWindows.ps1 before packaging.")
    result = json.loads(report.read_text(encoding="utf-8"))
    if result["commit"] != revision or result["smoke"] != "passed" or result["rustc"] != output("rustc", "--version"):
        raise ValueError("Run Test-AnTTWindows.ps1 for this revision and toolchain first.")
    files = {"NOTICE": REPO / "NOTICE", "FORK-CHANGES.md": REPO / "FORK-CHANGES.md"}
    expected = {Path(f["Path"]).name: f["Hash"].lower() for f in result["files"]}
    for name in ("antt.exe", "antt-core.exe"):
        path = ANTT / "target/release" / name
        if digest(path) != expected[name]:
            raise ValueError(f"Check {name} again before packaging.")
        files[name] = path
    tracked = output("git", "ls-files", "-z", "--", "docs", "lib", "LICENSE", "NOTICE.md", "third_party")
    for name in tracked.rstrip("\0").split("\0"):
        path = ANTT / name
        if name.startswith("third_party/") and not path.name.startswith(LICENSE_PREFIXES):
            continue
        if name.endswith(".sh"):
            continue
        if not path.is_file() or not path.resolve().is_relative_to(ANTT):
            raise ValueError(f"Invalid source file {name}")
        files[name] = path
    files.update(build_support_files())
    return revision, result, files


def main():
    revision, result, files = prepare()
    dest = ROOT / "dist"
    dest.mkdir(exist_ok=True)
    path = dest / f"{PACKAGE}-{revision[:9]}.zip"
    intro = f"""# AnTT для Windows x86-64

Локальна збірка Open Rattle з коміту {revision}.
Інструментарій збірки — {result['rustc']}.

Розпакуй архів повністю. На машині має бути Microsoft Visual C++ Redistributable x64
з VCRUNTIME140.dll та VCRUNTIME140_1.dll. Для запуску Rust і Git не потрібні.
Відкрий PowerShell у теці з antt.exe.

    .\\antt.exe check --no-cache docs/first-proof/src
    .\\antt.exe check --no-cache lib

Перша команда перевіряє приклад із docs/first-proof.md. Друга перевіряє стандартну
бібліотеку. Для цієї версії очікуються {result['cold']['Modules']} модулів і {result['cold']['Declarations']} прийнятих декларацій.

Файл docs/primer.md містить вступ до мови. Для роботи з ядрами дивись docs/core-checker.md.
Бібліотеки розпаковано як звичайні файли. Джерела й повідомлення авторів збережено.
Збірка містить засоби перевірки доказів AnTT. Компілятор Rattle збирається окремо.
"""
    contents = {"README.md": intro.encode("utf-8")}
    contents.update({name: source.read_bytes() for name, source in sorted(files.items())})
    contents["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in contents.items()
    ).encode("utf-8")
    if path.exists():
        with zipfile.ZipFile(path) as existing:
            identical = len(existing.namelist()) == len(contents) and all(
                f"{PACKAGE}/{name}" in existing.namelist()
                and existing.read(f"{PACKAGE}/{name}") == data
                for name, data in contents.items()
            )
        checksum = path.with_suffix(".zip.sha256")
        if identical and checksum.is_file() and checksum.read_text(encoding="ascii").strip() == f"{digest(path)}  {path.name}":
            print(path)
            return
        path = dest / f"{PACKAGE}-{revision[:9]}-{os.urandom(4).hex()}.zip"
    with zipfile.ZipFile(path, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
        for name, data in contents.items():
            archive.writestr(f"{PACKAGE}/{name}", data)
    with zipfile.ZipFile(path) as archive:
        damaged = archive.testzip()
        if damaged:
            raise ValueError(f"ZIP validation failed for {damaged}")
    path.with_suffix(".zip.sha256").write_text(f"{digest(path)}  {path.name}\n", encoding="ascii")
    print(path)


if __name__ == "__main__":
    if sys.platform != "win32":
        raise SystemExit("Run on Windows in the workspace used to build AnTT.")
    main()
