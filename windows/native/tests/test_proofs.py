"""Prove a small crate with the native compiler, and require that it refuses broken versions of it.

    python -X utf8 -B native/tests/test_proofs.py COMPILER INTERFACES WORK

INTERFACES has core.interface and core.codegen-interface of the same compiler sources. Theorems need
four more libraries of the logic than those whose hashes the compiler holds, as in //bazel:logic. The crate is upstream's tests/programs/separate/a. Its theorem is about Linux, like
every theorem of Rattle, so this tests the prover on Windows and proves nothing about a PE file.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import shutil
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from prove import Prover
from sources import ROOT, read

prover = Prover(*sys.argv[1:4])
work = prover.work


def prove(title, change):
    crate = work / title / 'a'
    shutil.rmtree(work / title, ignore_errors=True)
    shutil.copytree(ROOT / 'tests/programs/separate/a', crate)
    if change:
        file, old, new = change
        source = read(crate / file)
        if source.count(old) != 1:
            sys.exit(f'{title}: {old!r} is not in {file} once')
        (crate / file).write_text(source.replace(old, new), encoding='utf-8', newline='\n')
    theorem = work / title / 'a.theorem'
    proved, text = prover.prove(title, crate, theorem)
    return proved, theorem.exists(), text


CASES = {
    'correct': None,
    # It returns the smaller number, which its contract rules out.
    'wrong code': ('src/lib.rt', 'if x < y { y } else { x }', 'if x < y { x } else { y }'),
    # The contract and the code are right, but this proves the other side of an `or`.
    'wrong proof': ('proofs/Lib.antt', 'score-allowed = λ _. inl;', 'score-allowed = λ _. inr;'),
    # The specification says something else.
    'wrong spec': ('specs/Lib.antt', 'cond (ltb x y) y x', 'cond (ltb x y) x y'),
}
with ThreadPoolExecutor(2) as pool:
    results = dict(zip(CASES, pool.map(lambda it: prove(*it), CASES.items())))
for title, (proved, written, text) in results.items():
    print(f'== {title}: {"proved" if proved else "refused"}\n    ' + '\n    '.join(text.splitlines()[:16]), flush=True)
    # A refusal counts only if it is about the proofs, and not about a missing module or a bad option.
    about_proof = 'proofs/Lib.antt' in text and 'not found' not in text and 'has errors' not in text
    if (not proved) if title == 'correct' else (proved or written or not about_proof):
        sys.exit(f'FAILED: {title}')
print('The correct crate was proved, and the three broken ones were refused without a theorem.')
