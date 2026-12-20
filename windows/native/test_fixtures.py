"""Compile minimal .rt fixtures with the upstream reference compiler and run native Windows executables."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from sources import HERE, put
from winlink import link
sys.path.insert(0, str(HERE / 'tests'))
from fixture_symbols import create as fixture_symbols

OUT = HERE / 'build/fixtures'
CASES = {
    'tiny': (42, b''),
    'hello': (30, b'Hello from Rattle on Windows!\n'),
    'threads': (14, b'Rattle worker\n'),
    'arguments': (92, b''),
}


def run(exe, case, repeat=1):
    """Only execute the linked PE. Keep external programs off PATH for this test."""
    exe = Path(exe).resolve(strict=True)
    with exe.open('rb') as f:
        if f.read(2) != b'MZ':
            raise ValueError(f'expected a Windows executable, got {exe}')
    status, data = CASES[case]
    env = {k: v for k, v in os.environ.items() if k.upper() not in ('RATTLE_WINDOWS_TRACE', 'PATH')}
    env['PATH'] = str(Path(os.environ['SystemRoot']) / 'System32')
    count = 0
    with tempfile.TemporaryDirectory(prefix='Київ та β ') as d:
        def check(code, stdout, *args):
            nonlocal count
            result = subprocess.run([exe, *args], cwd=d, env=env, timeout=15, capture_output=True)
            if (result.returncode, result.stdout, result.stderr) != (code, stdout, b''):
                raise RuntimeError(f'{case} {args} gave {result.returncode:#x}, {result.stdout!r}, '
                                   f'{result.stderr!r}, expected {code}, {stdout!r}')
            count += 1
        for _ in range(repeat):
            check(status, data)
        if case == 'arguments':
            path = Path(d) / 'Київ β.txt'
            if len(path.name.encode('utf-8')) != 15:
                raise RuntimeError('fixture requires a 16-byte NUL-terminated name')
            check(90, b'', path.name)
            for raw in ('Привіт, Київ! β\r\n'.encode(), b'', bytes(range(80))):
                path.write_bytes(raw)
                check(min(64, len(raw)), raw[:64], path.name)
    return count


def build(case, jobs, cache, repeat):
    source, target = HERE / 'fixtures' / case / 'crates', OUT / case
    subprocess.run([sys.executable, '-B', '-X', 'utf8', '-u', HERE / 'stage0.py',
                    '--manifest', source, '--work', target, '--cache', cache,
                    '--jobs', str(jobs)], check=True, cwd=HERE)
    if (target / 'skipped').read_bytes() or (target / 'uncompiled').read_bytes():
        raise ValueError(f'{case}: all fixture functions are required')
    fixture_symbols(target)
    exe = target / (case + '.exe')
    link(target / 'program.elf', exe, target / 'layout.tsv')
    result = {'sha256': sha256(exe.read_bytes()).hexdigest(),
              'runs': run(exe, case, repeat if case == 'threads' else 1)}
    print(case, result, flush=True)
    return result


if __name__ == '__main__':
    p = argparse.ArgumentParser()
    p.add_argument('--jobs', type=int, default=2)
    p.add_argument('--cache', type=Path, default=OUT / 'antt-cache')
    p.add_argument('--repeat', type=int, default=25)
    p.add_argument('--case', choices=list(CASES))
    opts = p.parse_args()
    if opts.jobs < 1 or opts.repeat < 1:
        p.error('jobs and repeat must be positive')
    results = {name: build(name, opts.jobs, opts.cache.resolve(), opts.repeat)
               for name in ([opts.case] if opts.case else CASES)}
    if not opts.case:
        put(OUT / 'results.json', json.dumps(results, indent=2) + '\n')

