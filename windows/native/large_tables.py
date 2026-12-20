"""Evaluate the two full scans of Every using native AnTT with file-backed large tables.

Use a separate AnTT cache. No change to the definition of either scan is
needed. Compare the full list of cuts with the crate-at-a-time version.
"""
from __future__ import annotations
from hashlib import sha256
import argparse
import json
import os
from pathlib import Path
import re
import subprocess

from sources import HERE, ROOT, WIN, WORK, put, read, build_environment
from stage0 import STEP_LIMIT, log

FOLDER = WIN / 'full-scans'
LARGE = HERE / 'build/allocator/antt.exe'
STEPS = {
    'BuiltIn': ('List (List ℕ × ℕ)', 'built_in_traits Every'),
    'Ends': ('List ℕ', 'batch_ends 6000 Every'),
}


def digest(p):
    return sha256(p.read_bytes()).hexdigest()


def compare(a, b):
    def parse(path):
        data = read(path).strip()
        if not re.fullmatch(r'(?:[0-9]+ ∷ )+\[\]', data):
            raise ValueError(f'invalid batch ends in {path}')
        return list(map(int, data.removesuffix('[]').split(' ∷ ')[:-1]))
    left, right = parse(a), parse(b)
    if left != right:
        i = next((i for i, (x, y) in enumerate(zip(left, right)) if x != y), min(len(left), len(right)))
        raise RuntimeError(f'MIR cut {i}: full {left[i:i+4]}, split {right[i:i+4]}')
    log('all', len(left), 'MIR batch ends agree on', left[-1], 'items')


def install(name, output):
    out = WORK / name
    if out.exists() and out.read_bytes() != output.read_bytes():
        raise ValueError(f'AnTT results disagree for {out}')
    put(out, output.read_bytes())


def prepare():
    project = json.loads(read(WORK / 'antt-project.json'))
    project['name'] = 'FullScans'
    project['mounts']['Build'] = WORK.as_posix()
    put(FOLDER / 'antt-project.json', json.dumps(project, indent=2) + '\n')
    put(FOLDER / 'src/Lib.antt', ''.join('pub mod ' + n + '\n' for n in STEPS))
    for name, (kind, term) in STEPS.items():
        put(FOLDER / f'src/{name}.antt', read(ROOT / 'reference/stage0/imports') +
            f'from Build.Every use value as Every\nabbrev pub value : {kind}\nvalue = {term}\n')


def evaluate(name, apply, trace, jobs):
    source = FOLDER / f'src/{name}.antt'
    output = FOLDER / name
    stamp = FOLDER / (name + '.json')
    fingerprint = {
        'tool': digest(LARGE), 'inputs': read(WORK / 'inputs.sha256'),
        'stage0': digest(ROOT / 'reference/stage0/src/Lib.antt'),
        'every': digest(WORK / 'src/Every.antt'), 'expression': digest(source),
    }
    cached = output.is_file() and stamp.is_file() and json.loads(read(stamp)) == dict(
        fingerprint, output=digest(output))
    log(name, 'reusing full evaluation' if cached else 'evaluating with large tables on disk')
    if not cached:
        env = dict(build_environment(), ANTT_CACHE_DIR=str(FOLDER / 'cache'))
        if trace:
            env['ANTT_SPILL_TRACE'] = '1'
        log_file = FOLDER / (name + '.log')
        pending = FOLDER / (name + '.pending')
        with pending.open('wb') as out, log_file.open('wb') as err:
            result = subprocess.run([LARGE, 'nf', '--whole', '-j', str(jobs),
                                     '--step-limit', STEP_LIMIT, '--memory-limit', '256GiB',
                                     '--process-memory', '24GiB', f'src/{name}.antt', 'value'],
                                    cwd=FOLDER, env=env, stdout=out, stderr=err)
        if result.returncode or not pending.stat().st_size or not read(pending).strip().endswith('[]'):
            raise RuntimeError(f'{name} returned {result.returncode}, see {log_file}\n{read(log_file)[-1300:]}')
        pending.replace(output)
        put(stamp, json.dumps(dict(fingerprint, output=digest(output)), indent=2) + '\n')
    if name == 'Ends' and (WORK / 'Ranges6000').exists():
        compare(output, WORK / 'Ranges6000')
    if apply:
        install(name, output)
    log(name, digest(output), output.stat().st_size, 'bytes')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--apply', action='store_true')
    parser.add_argument('--trace', action='store_true')
    parser.add_argument('--jobs', type=int, default=1)
    parser.add_argument('--only', choices=list(STEPS))
    args = parser.parse_args()
    prepare()
    for key in ([args.only] if args.only else STEPS):
        evaluate(key, args.apply, args.trace, args.jobs)

