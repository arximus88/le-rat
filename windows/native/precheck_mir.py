"""Validate independent MIR modules in bounded groups before importing Whole.

This optional native AnTT pass populates the same cache as the bootstrap.
It runs from a separate project so that a translator can continue to append
new modules to Build.Lib without another writer touching that file.
"""
import argparse
import json
import subprocess

from sources import ANTT, WORK, WIN, read, put
from stage0 import STEP_LIMIT, ENV, log


def check(size, jobs, room, limit):
    prep = WIN / 'precheck'
    files = sorted((WORK / 'src').glob('Mir*.antt'), key=lambda p: int(p.stem[3:]))
    if limit:
        files = files[:limit]
    manifest = json.loads(read(WORK / 'antt-project.json'))
    manifest['name'] = 'Precheck'
    manifest['mounts']['Build'] = WORK.as_posix()
    put(prep / 'antt-project.json', json.dumps(manifest, indent=2) + '\n')
    for i in range(0, len(files), size):
        names = [f.stem for f in files[i:i+size]]
        source = ''.join(f'from Build.{n} use value as {n}\n' for n in names)
        put(prep / 'src/Lib.antt', source)
        label = f'{i}-{names[-1]}'
        info = prep / (label + '.log')
        result = subprocess.run([ANTT, 'check', '--step-limit', STEP_LIMIT, '--memory-limit', '256GiB',
                                 '--process-memory', f'{room}GiB', '-j', str(jobs), 'src/Lib.antt'],
                                cwd=prep, env=ENV, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        put(info, result.stdout)
        if result.returncode or b'0 rejected, 0 with holes' not in result.stdout:
            raise RuntimeError(f'{info}: {result.returncode} {result.stdout[-960:]}')
        summary = result.stdout.splitlines()[-1].split(b';', 1)[0]
        log('checked', i + len(names), 'of', len(files), summary.decode(errors='replace'))


if __name__ == '__main__':
    p = argparse.ArgumentParser()
    p.add_argument('--size', type=int, default=40)
    p.add_argument('--jobs', type=int, default=2)
    p.add_argument('--room', type=int, default=2)
    p.add_argument('--limit', type=int)
    a = p.parse_args()
    check(a.size, a.jobs, a.room, a.limit)

