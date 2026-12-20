#!/usr/bin/env python3
# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Check FUNCTIONALITY-CHECKLIST.yaml, so it stays honest.

  --check        fail on any bad row, a wrong total, or a row deleted since BASE
  --fix          rewrite meta.row_count and the state counts from the rows
  --base REF     the git commit to compare with for deleted rows
                 (default: origin/main when it exists)

What it refuses:
  - a state not in meta.allowed_states, or a field it does not know
  - a repeated id, or an area not in meta.areas
  - a "No" row without an issue number
  - a "Yes" row without origin; an upstream one without evidence; a fork one
    without test_file, test_name and achieved_at
  - an evidence path or test_file that git does not track, or a test_file
    that does not contain test_name
  - an owner state without owner_decision, or "Others" without a reason
  - totals that differ from the rows, and an id that BASE had and HEAD lacks
    (the file is append-only; a row that names the old id in renamed_from
    keeps it)

The file is read with a small parser for the one shape it uses (block rows of
`key: value`, flow lists of paths), so it needs nothing outside Python.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NAME = "FUNCTIONALITY-CHECKLIST.yaml"
FIELDS = {
    "id", "area", "feature", "rust", "openrattle", "origin", "evidence",
    "test_file", "test_name", "issue", "reason", "owner_decision", "achieved_at", "renamed_from",
}
OWNER_STATES = {"Owner don't need it", "Owner added function", "Owner override"}
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def scalar(text: str):
    text = text.strip()
    if text.startswith('"'):
        if not text.endswith('"') or len(text) < 2:
            raise ValueError(f"unterminated string: {text}")
        return text[1:-1].replace('\\"', '"')
    if text.startswith("["):
        if not text.endswith("]"):
            raise ValueError(f"unterminated list: {text}")
        return [p.strip() for p in text[1:-1].split(",") if p.strip()]
    if re.fullmatch(r"\d+", text):
        return int(text)
    return text


def parse(text: str) -> tuple[dict, list[dict]]:
    """Return (meta, rows). meta holds allowed_states, areas, row_count and counts."""
    meta: dict = {"allowed_states": [], "areas": [], "counts": {}}
    rows: list[dict] = []
    section = None
    sub = None
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if not line.startswith(" "):
            section = line.split(":", 1)[0]
            sub = None
            continue
        try:
            if section == "meta":
                if line.startswith("  ") and not line.startswith("   "):
                    key, _, value = line.strip().partition(":")
                    sub = key
                    if key == "row_count":
                        meta["row_count"] = int(value)
                    elif key == "areas":
                        meta["areas"] = scalar(value)
                elif sub == "allowed_states":
                    meta["allowed_states"].append(scalar(line.strip()[2:]))
                elif sub == "openrattle_state_counts":
                    key, _, value = line.strip().rpartition(":")
                    meta["counts"][scalar(key)] = int(value)
            elif section == "rows":
                stripped = line.rstrip()
                if stripped.startswith("  - "):
                    rows.append({"_line": number})
                    stripped = "    " + stripped[4:]
                if not stripped.startswith("    ") or not rows:
                    raise ValueError("expected a row field")
                key, sep, value = stripped.strip().partition(":")
                if not sep:
                    raise ValueError("expected key: value")
                if key in rows[-1]:
                    raise ValueError(f"field {key} twice")
                rows[-1][key] = scalar(value)
        except ValueError as e:
            raise ValueError(f"{NAME}:{number}: {e}") from None
    return meta, rows


def tracked() -> set[str]:
    out = subprocess.run(
        ["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, check=True
    ).stdout.decode()
    return {p for p in out.split("\0") if p}


def is_tracked(path: str, files: set[str]) -> bool:
    path = path.rstrip("/")
    return path in files or any(f.startswith(path + "/") for f in files)


def problems(meta: dict, rows: list[dict], files: set[str]) -> list[str]:
    out: list[str] = []
    allowed = meta["allowed_states"]
    seen: set[str] = set()
    for row in rows:
        rid = row.get("id", f"row at line {row['_line']}")
        where = f"{rid}:"
        for key in row:
            if key != "_line" and key not in FIELDS:
                out.append(f"{where} unknown field {key}")
        for key in ("id", "area", "feature", "rust", "openrattle"):
            if not row.get(key):
                out.append(f"{where} missing {key}")
        if rid in seen:
            out.append(f"{where} repeated id")
        seen.add(rid)
        if row.get("area") and row["area"] not in meta["areas"]:
            out.append(f"{where} area {row['area']} is not in meta.areas")
        state = row.get("openrattle")
        if state not in allowed:
            out.append(f"{where} state {state!r} is not an allowed state")
            continue
        if state == "No" and not (isinstance(row.get("issue"), int) and row["issue"] > 0):
            out.append(f"{where} a No row needs the issue that tracks it")
        if state == "Others" and not row.get("reason"):
            out.append(f"{where} Others needs a reason")
        if state in OWNER_STATES and not row.get("owner_decision"):
            out.append(f"{where} {state} needs the owner's ruling in owner_decision")
        done = state in ("Yes", "Owner added function", "Owner override")
        if done:
            origin = row.get("origin")
            if origin not in ("upstream", "fork"):
                out.append(f"{where} a finished row needs origin: upstream or fork")
            if not row.get("evidence"):
                out.append(f"{where} a finished row needs evidence paths")
            if origin == "fork":
                for key in ("test_file", "test_name", "achieved_at"):
                    if not row.get(key):
                        out.append(f"{where} a fork row needs {key}")
        if row.get("achieved_at") and not DATE.match(str(row["achieved_at"])):
            out.append(f"{where} achieved_at must be YYYY-MM-DD")
        for path in row.get("evidence") or []:
            if not is_tracked(path, files):
                out.append(f"{where} evidence {path} is not a tracked file or folder")
        test_file = row.get("test_file")
        if test_file:
            if test_file not in files:
                out.append(f"{where} test_file {test_file} is not tracked")
            elif str(row.get("test_name", "")) not in (ROOT / test_file).read_text():
                out.append(f"{where} {test_file} does not contain {row.get('test_name')!r}")
    counts = {s: 0 for s in allowed}
    for row in rows:
        if row.get("openrattle") in counts:
            counts[row["openrattle"]] += 1
    if meta.get("row_count") != len(rows):
        out.append(f"meta.row_count is {meta.get('row_count')}, the rows number {len(rows)} (run --fix)")
    if meta["counts"] != counts:
        out.append(f"meta.openrattle_state_counts differ from the rows: {counts} (run --fix)")
    return out


def deleted(rows: list[dict], base: str | None) -> list[str]:
    if base is None:
        probe = subprocess.run(
            ["git", "rev-parse", "--verify", "-q", "origin/main"], cwd=ROOT, capture_output=True
        )
        if probe.returncode:
            return []
        base = "origin/main"
    old = subprocess.run(
        ["git", "show", f"{base}:{NAME}"], cwd=ROOT, capture_output=True, text=True
    )
    if old.returncode:
        return []  # the file is new at BASE
    _, old_rows = parse(old.stdout)
    return missing(old_rows, rows, base)


def missing(old_rows: list[dict], rows: list[dict], base: str) -> list[str]:
    """Old ids that no row keeps, as its id or as the renamed_from of a renamed row."""
    now = {r.get("id") for r in rows} | {r.get("renamed_from") for r in rows if r.get("renamed_from")}
    return [f"{r.get('id')}: deleted since {base}; rows are append-only" for r in old_rows if r.get("id") not in now]


def fix(text: str, rows: list[dict], allowed: list[str]) -> str:
    counts = {s: 0 for s in allowed}
    for row in rows:
        if row.get("openrattle") in counts:
            counts[row["openrattle"]] += 1
    text = re.sub(r"(?m)^  row_count: \d+$", f"  row_count: {len(rows)}", text)
    # only the state counts are `    "State": N` lines at four spaces
    for state, n in counts.items():
        text = re.sub(
            rf'(?m)^    "{re.escape(state)}": \d+$', f'    "{state}": {n}', text, count=1
        )
    return text


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--fix", action="store_true")
    ap.add_argument("--base")
    args = ap.parse_args(argv)
    path = ROOT / NAME
    text = path.read_text()
    try:
        meta, rows = parse(text)
    except ValueError as e:
        print(e, file=sys.stderr)
        return 1
    if args.fix:
        path.write_text(fix(text, rows, meta["allowed_states"]))
        text = path.read_text()
        meta, rows = parse(text)
    found = problems(meta, rows, tracked()) + deleted(rows, args.base)
    for p in found:
        print(f"{NAME}: {p}", file=sys.stderr)
    if found:
        return 1
    print(f"{NAME}: {len(rows)} rows OK")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
