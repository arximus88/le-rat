"""Prove the bill example, and require that broken versions of it are refused, each for its own reason.

    python -X utf8 -B native/tests/test_bill.py COMPILER INTERFACES WORK
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import shutil
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from prove import Prover
from sources import ROOT, read

CODE, SPEC = 'src/lib.rt', 'specs/Lib.antt'
LOST = (CODE, '{ each + 1 } else { each }', '{ each + 0 } else { each }')
# Each has its changes, and the goal that has to fail.
CASES = {
    'correct': ([], None),
    'the code loses the remainder': ([LOST], 'amount known'),
    'one person too many pays more': ([(CODE, 'who < total % people', 'who <= total % people')], 'amount known'),
    # The code does what the specification says, but kopecks are lost, so only the promise catches it.
    'the code and the specification lose it': ([LOST, (SPEC, '(total % people)) 1 0', '(total % people)) 0 0')], 'paid (suc count)'),
    'nobody to pay': ([(CODE, '    requires { 0 < people }\n', '')], 'nonzero_div-each'),
}


def main():
    prover = Prover(*sys.argv[1:4])

    def check(item):
        title, (changes, _) = item
        crate = prover.work / 'bill' / title / 'split'
        shutil.rmtree(crate.parent, ignore_errors=True)
        shutil.copytree(ROOT / 'examples/bill/split', crate)
        for file, old, new in changes:
            source = read(crate / file)
            if source.count(old) != 1:
                return title, (False, f'{old!r} is not in {file} once')
            (crate / file).write_text(source.replace(old, new), encoding='utf-8', newline='\n')
        return title, prover.prove(title, crate, crate.parent / 'split.theorem')

    with ThreadPoolExecutor(2) as pool:
        results = dict(pool.map(check, CASES.items()))
    failed = []
    for title, (_, goal) in CASES.items():
        proved, text = results[title]
        print(f'== {title}: {"proved" if proved else "refused"}\n    ' + '\n    '.join(text.splitlines()[:14]), flush=True)
        if proved if goal else not proved:
            failed.append(title)
        elif goal and not (goal in text and 'proofs/Lib.antt' in text):
            failed.append(f'{title} (another reason)')
    if failed:
        sys.exit('FAILED: ' + '; '.join(failed))
    print(f'The bill example was proved, and {len(CASES) - 1} broken versions were refused.')


main()
