"""Run Rattle's reference compiler in native Windows AnTT processes.
Ported from reference/stage0/stage0.sh and bootstrap/modules.sh.
Copyright 2026 Anthropic PBC
SPDX-License-Identifier: Apache-2.0
"""
from __future__ import annotations
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time

from sources import ANTT, ROOT, BUILD, STAGE1, WORK, put, read, files, build_environment

if __name__ == '__main__':
    # translate/assemble import this module as well. Share the cache directory
    # and log clock with the entry point.
    sys.modules['stage0'] = sys.modules[__name__]

STEP_LIMIT = '400000000000'
CONS = '∷'.encode()
CLOCK = time.monotonic()
MAXIMUM = 30000
LIMITS = '(record { max_type_depth = DEFAULT_TYPE_DEPTH })'
EFFORT = '(record { search_depth = DEFAULT_SEARCH_DEPTH; max_macro_depth = DEFAULT_MACRO_DEPTH })'
ENV = dict(build_environment(), ANTT_CACHE_DIR=str(STAGE1 / 'antt-cache'))
GATE = threading.Lock()


def log(*parts):
    with GATE:
        print(time.strftime('%H:%M:%S'), f'[{time.monotonic() - CLOCK:.1f}s]', *parts, flush=True)


def terms(items):
    return ''.join(f'{x} ∷ ' for x in items) + '[]'


def texts(items):
    return terms('text "' + word + '"' for word in items)


def numbers(buf):
    return 'joined [ ' + ''.join('[ ' + ', '.join(map(str, buf[i:i + 64])) + ' ],'
                                  for i in range(0, len(buf), 64)) + ' ]'


# Runs of bytes printed by AnTT. Keep the final cons for any non-ascii tail.
# AnTT source can contain decimal constants outside of lists, so check both boundaries.
ASCII = rb'(?:10|3[2-9]|[4-9][0-9]|1[01][0-9]|12[0-6])'
RUN = re.compile(rb'(?:(?<=\()|(?<== )|(?<=' + CONS + rb' ))(?:' + ASCII + b' ' + CONS + b' )+')
ESCAPE = {10: b'\\n', 34: b'\\"', 92: b'\\\\'}
SPELL = {str(x).encode(): ESCAPE.get(x, bytes((x,))) for x in [10, *range(32, 127)]}


def string_term(match):
    return b'text "' + b''.join(SPELL[n] for n in match[0].split()[::2]) + b'" ++ '


def with_strings(data):
    return RUN.sub(string_term, data)


def require_theorem():
    path = Path(ENV['ANTT_CACHE_DIR']).parent / 'proof.log'
    log('backend theorem')
    with path.open('wb') as out:
        rc = subprocess.run([ANTT, 'check', '--step-limit', STEP_LIMIT, '--memory-limit', '256GiB',
                             '--process-memory', '12GiB', '-j', '4', 'bootstrap/proof/src/Theorem.antt'],
                            cwd=ROOT, env=ENV, stdout=out, stderr=subprocess.STDOUT).returncode
    if rc or b'0 rejected, 0 with holes' not in path.read_bytes():
        raise RuntimeError(read(path)[-2400:])
    log(read(path).strip().splitlines()[-1])


class Build:
    def __init__(self, work, manifest, jobs=4, room=4):
        self.work = work
        self.jobs, self.room = jobs, room
        self.roots = []
        self.batches = {}
        self.sizes = {}
        self.macros = set()
        self.src = work / 'src'
        self.src.mkdir(parents=True, exist_ok=True)
        ref = ROOT / 'reference'
        self.imports = (ref / 'stage0/imports').read_bytes()
        project = json.loads(read(ref / 'antt-project.json'))
        project['name'] = 'Build'
        # Use absolute native names, keeping symlinks for projects intact.
        mounts = {key: os.path.abspath(ref / val).replace('\\', '/') for key, val in project['mounts'].items()}
        mounts.update({'RattleReference': ref.as_posix(), 'RattleStage0': (ref / 'stage0').as_posix(),
                       'RattleMini': (ROOT / 'bootstrap/backend').as_posix(),
                       'RattleMiniProof': (ROOT / 'bootstrap/proof').as_posix()})
        for name in ('link', 'linux', 'object'):
            mounts['Rattle.' + name] = (BUILD / 'mounts' / name).as_posix()
        project['mounts'] = mounts
        put(work / 'antt-project.json', json.dumps(project, indent=2) + '\n')
        self.lib = self.src / 'Lib.antt'
        self.lib.touch(exist_ok=True)
        self.modules = set(text[8:] for text in read(self.lib).splitlines() if text.startswith('pub mod '))
        for line in read(manifest).splitlines():
            if not line:
                continue
            match = re.fullmatch(r'(\S+)\s+(.+?\.rt)(?:\s+(\S+(?:\s+\S+)*))?\s*', line)
            if not match:
                raise ValueError(f'invalid crate manifest line: {line!r}')
            name, path, deps = match.groups()
            self.roots.append((name, manifest.parent / path, (deps or '').split()))
        if not self.roots:
            raise RuntimeError('empty manifest')
        self.manifest = manifest

    def pieces(self):
        fingerprint = hashlib.sha256(self.manifest.read_bytes())
        pending = {}
        for name, root, deps in self.roots:
            total = 0
            batches = []
            batch = []
            size = 0
            for fno, path in enumerate(sorted(files(root.parent, '.rt'), key=lambda p: p.as_posix()), 1):
                modules = () if path == root else path.relative_to(root.parent).with_suffix('').parts
                raw = path.read_bytes()
                if b'\r' in raw:
                    raise ValueError(f'LF sources expected for {path}')
                fingerprint.update(path.as_posix().encode() + b'\0' + raw + b'\0')
                if b'macro_rules!' in raw:
                    self.macros.add(name)
                parts = [bytearray()]
                for line in raw.removesuffix(b'\n').split(b'\n') if raw else []:
                    while len(line) > 40000 and (at := line.find(b'; pub const ')) >= 0:
                        parts[-1].extend(line[:at + 1] + b'\n')
                        line = line[at + 2:]
                        parts.append(bytearray())
                    parts[-1].extend(line + b'\n')
                for pno, part in enumerate(parts, 1):
                    if size >= MAXIMUM:
                        batches.append(batch)
                        size = 0
                        batch = []
                    piece = f'pieces/{name}.{fno}.{pno}'
                    pending[self.work / piece] = bytes(part)
                    batch.append(' '.join((piece, *modules)))
                    size += len(part)
                    total += len(part)
            if batch:
                batches.append(batch)
            if not batches:
                raise ValueError(f'empty crate {name}')
            self.sizes[name] = total
            self.batches[name] = []
            for index, group in enumerate(batches, 100):
                label = f'Syntax{index}_{name}'
                pending[self.work / (label + '.list')] = '\n'.join(group) + '\n'
                self.batches[name].append(label)
        mark = self.work / 'inputs.sha256'
        if mark.exists() and read(mark) != fingerprint.hexdigest():
            raise ValueError(f'crate inputs changed, use a fresh work directory for {self.manifest}')
        for path, data in pending.items():
            put(path, data)
        put(mark, fingerprint.hexdigest())

    def define(self, name, kind, term, deps=()):
        data = term.encode() if isinstance(term, str) else term
        head = self.imports + ''.join(f'from Build.{d} use value as {d}\n' for d in deps).encode()
        put(self.src / (name + '.antt'), head + f'abbrev pub value : {kind}\nvalue = '.encode()
            + data.replace(b'\n', b'') + b'\n')
        with GATE:
            if name not in self.modules:
                with self.lib.open('ab') as lib:
                    lib.write(f'pub mod {name}\n'.encode())
                self.modules.add(name)

    def run(self, name, room, check=False):
        dest = self.work / name
        out = self.work / (name + '.out')
        info = self.work / (name + ('.check.log' if check else '.log'))
        args = [ANTT, 'check' if check else 'nf']
        if not check:
            args.extend(['--whole', '--memory-limit', '256GiB'])
        args.extend(['--step-limit', STEP_LIMIT])
        if room:
            args.extend(['--process-memory', f'{room}GiB'])
        args += [f'src/{name}.antt'] if check else [f'src/Step{name}.antt', 'value']
        with info.open('wb') as err, (open(os.devnull, 'wb') if check else out.open('wb')) as stream:
            rc = subprocess.run(args, cwd=self.work, env=ENV, stdout=err if check else stream,
                                stderr=err).returncode
        if rc:
            raise RuntimeError(f'{name} exited {rc}, {info}\n' + read(info)[-1400:])
        if not check:
            with out.open('rb') as f:
                head = f.read(1600)
            if not head or re.match(rb'^record {failures = [^[]', head):
                raise RuntimeError(f'{name} refused\n' + head.decode(errors='replace'))
            out.replace(dest)

    def evaluate(self, name, kind, term, deps=(), room=0):
        dest = self.work / name
        if not dest.is_file():
            self.define('Step' + name, kind, term, deps)
            self.run(name, room)
        return dest

    def step(self, name, kind, term, deps=(), room=0):
        dest = self.evaluate(name, kind, term, deps, room)
        if not (self.src / (name + '.antt')).exists():
            value = re.sub(rb' {s = [^{}]*}', b'', dest.read_bytes())
            if kind in ('Parsed', 'Part', 'Named'):
                value = with_strings(value)
            self.define(name, kind, value)
        return dest

    def parse(self, name, room):
        stamp = self.work / (name + '.checked')
        if stamp.exists():
            return
        sources = []
        for line in read(self.work / (name + '.list')).splitlines():
            file, *module = line.split()
            sources.append(f'({texts(module)}, {numbers((self.work / file).read_bytes())}),')
        self.step(name, 'Parsed', 'parse_pieces [ ' + ''.join(sources) + ' ]', room=room)
        self.run(name, room, check=True)
        put(stamp, 'ok\n')

    def each(self, title, jobs, function):
        jobs = list(jobs)
        workers, memory = self.jobs, self.room
        while jobs:
            log(title, len(jobs), 'jobs, parallelism', workers, 'limit', memory if workers > 1 else 'auto')
            retry = []
            with ThreadPoolExecutor(workers) as pool:
                running = {pool.submit(function, job, memory if workers > 1 else 0): job for job in jobs}
                for index, future in enumerate(as_completed(running), 1):
                    label = running[future]
                    try:
                        future.result()
                    except Exception as exc:
                        if workers == 1:
                            for item in running:
                                item.cancel()
                            raise
                        log('retry', str(label)[:80], str(exc)[:320])
                        retry.append(label)
                    if index in (1, 2, 5, 10) or index % 25 == 0 or index == len(jobs):
                        log(title, f'{index}/{len(jobs)}', str(label)[:80])
            workers = max(1, workers // 2)
            memory *= 2
            jobs = retry

    def syntax(self):
        self.pieces()
        jobs = sorted(label for group in self.batches.values() for label in group)
        self.each('syntax', [j for j in jobs if not (self.work / (j + '.checked')).exists()], self.parse)

    def names(self):
        items = f'(no_items {LIMITS} {EFFORT})'
        every = '(λ _. no_item)'
        crates = []
        for name, root, deps in self.roots:
            log('names', name, self.sizes[name], 'bytes')
            syntax = self.batches[name]
            parts = []
            crate = (items + ' (record { name = text "' + name + '"; dependencies = ' +
                     texts(deps) + '; files = [] }) (files_of (' + terms(syntax) + '))')
            if name in self.macros:
                while True:
                    part = f'Part{len(parts) + 1}_{name}'
                    result = self.step(part, 'Part', f'read_part 600 {crate} ({terms(parts)})',
                                       syntax + parts + crates)
                    parts.append(part)
                    with result.open('rb') as file:
                        if file.read(200).startswith(b'record {failures = []; unread = none'):
                            break
            part = 'Crate_' + name
            if self.sizes[name] < 400000:
                self.step(part, 'Named', f'name_crate {crate} ({terms(parts)})', syntax + parts + crates)
            else:
                intermediate = 'Imported_' + name
                self.step(intermediate, 'Named', f'import_crate {crate} ({terms(parts)})',
                          syntax + parts + crates)
                self.step(part, 'Named', f'finish_crate {items} {intermediate}', [intermediate] + crates)
            crates.append(part)
            every = f'(then_named {every} {part})'
            items = f'(items_of {every} {part})'
        self.define('Every', 'Items', items, crates)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--manifest', type=Path, default=STAGE1 / 'bootstrap.crates')
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--cache', type=Path, help='reuse a native AnTT cache across fixture builds')
    parser.add_argument('--full-scans', action='store_true',
                        help='use a separate native AnTT with file-backed tables for Every')
    parser.add_argument('--jobs', type=int, default=4)
    parser.add_argument('--room', type=int, default=4)
    parser.add_argument('--until', choices=['syntax', 'names', 'mir', 'link'], default='link')
    args = parser.parse_args()
    if args.jobs < 1 or args.room < 1:
        parser.error('--jobs and --room must be positive')
    if args.work.resolve() != WORK:
        if args.full_scans:
            parser.error('--full-scans is for the full compiler only')
        ENV['ANTT_CACHE_DIR'] = str(args.cache.resolve() if args.cache else args.work.resolve() / 'antt-cache')
        args.work.mkdir(parents=True, exist_ok=True)
        Path(ENV['ANTT_CACHE_DIR']).parent.mkdir(parents=True, exist_ok=True)
    elif args.cache:
        parser.error('the compiler build uses its dedicated stage1 cache')
    require_theorem()
    builder = Build(args.work.resolve(), args.manifest.resolve(), args.jobs, args.room)
    builder.syntax()
    if args.until != 'syntax':
        builder.names()
    if args.until in ('mir', 'link'):
        if args.full_scans:
            import large_tables
            large_tables.prepare()
            for name in large_tables.STEPS:
                large_tables.evaluate(name, apply=True, trace=False, jobs=1)
        from translate import translate
        translate(builder)
    if args.until == 'link':
        from assemble import assemble
        assemble(builder)
    log('completed', args.until)


if __name__ == '__main__':
    main()

