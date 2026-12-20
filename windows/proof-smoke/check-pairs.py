"""Check the matching TypeMismatch fixtures without enabling axioms."""

import hashlib
import json
import re
import subprocess
from collections import Counter
from datetime import datetime
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
ANTT = next(it for it in (ROOT / "repo", ROOT.parent) if (it / "rattle").is_dir()) / "antt"
CORE = ANTT / "target" / "release" / "antt-core.exe"
HEADER = re.compile(r"-- expect: reject \[TypeMismatch\] (\w+)")


def run_case(path, kernel, name):
    proc = subprocess.run(
        [CORE, "--kernel", kernel, path.as_posix()],
        cwd=ANTT,
        capture_output=True,
        encoding="utf-8",
        timeout=90,
    )
    message = (proc.stdout + proc.stderr).strip()
    if kernel == "both":
        ok = (
            proc.returncode == 0
            and "kernel: new" in message
            and "kernel: proved" in message
            and proc.stdout.rstrip().endswith("passed")
        )
    else:
        reason = rf": {re.escape(name)}: (?:\d+:\d+: )?TypeMismatch\b"
        ok = (
            proc.returncode == 1
            and f"kernel: {kernel}" in message
            and re.search(reason, message) is not None
        )
    return {
        "fixture": path.as_posix(),
        "kernel": kernel,
        "exit": proc.returncode,
        "as_expected": ok,
        "message": message,
    }


def main():
    start = datetime.now().astimezone()
    output = ROOT / "runs" / start.strftime("core-%Y%m%d-%H%M%S-%f")
    output.mkdir(parents=True, exist_ok=False)
    counts = Counter()
    skipped = unexpected = processes = 0
    with (output / "pairs.jsonl").open("x", encoding="utf-8", newline="\n") as log:
        for file in sorted((ANTT / "fixtures/reject").glob("*/*.core.antt")):
            bad = file.relative_to(ANTT)
            text = file.read_text(encoding="utf-8")
            match = HEADER.fullmatch(text.splitlines()[0])
            twin = bad.name.removesuffix(".core.antt") + "Twin.core.antt"
            good = Path("fixtures/accept") / bad.parent.name / twin
            if not match or not (ANTT / good).is_file():
                continue
            other = (ANTT / good).read_text(encoding="utf-8")
            if not other.startswith("-- expect: accept\n"):
                continue
            if re.search(r"(?m)^\s*axiom\b", text + "\n" + other):
                skipped += 1
                continue
            counts[bad.parent.name] += 1
            # The first refusal ends a run, so check the bad input separately.
            for path, kernel in [(good, "both"), (bad, "new"), (bad, "proved")]:
                case = run_case(path, kernel, match[1])
                processes += 1
                log.write(json.dumps(case, ensure_ascii=False) + "\n")
                if not case["as_expected"]:
                    unexpected += 1
                    print(path, kernel, case["message"])

    result = {
        "started": start.isoformat(),
        "commit": subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ANTT, text=True
        ).strip(),
        "binary": str(CORE),
        "sha256": hashlib.sha256(CORE.read_bytes()).hexdigest(),
        "kinds": counts,
        "pairs": sum(counts.values()),
        "skipped": {"explicit_axioms": skipped},
        "processes": processes,
        "unexpected": unexpected,
        "elapsed_s": round((datetime.now().astimezone() - start).total_seconds(), 2),
    }
    (output / "summary.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"{result['pairs']} pairs, {processes} runs, {unexpected} unexpected. {output}")
    return 0 if processes and not unexpected else 1


if __name__ == "__main__":
    raise SystemExit(main())
