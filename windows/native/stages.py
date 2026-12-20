"""Build native Windows self-hosting compilers with Rattle's upstream steps.
Adapted from rattle/bootstrap.sh and bootstrap/steps.sh.
Copyright 2026 Anthropic PBC
SPDX-License-Identifier: Apache-2.0
"""
from __future__ import annotations
from concurrent.futures import ThreadPoolExecutor, as_completed
from hashlib import sha256
from pathlib import Path
import argparse
import json
import os
import subprocess
import sys
import time
from sources import HERE, BUILD, BOOT, FULL, LIBS, LOG, ROOT, STAGE1, WIN, WORK
from sources import crate, graph, read, put, short_name, source_hash, build_environment
from winlink import link
from symbols import link_table

PROFILE = ROOT / 'compiler/cli/rattle/profile.txt'
STAGE2 = BUILD / 'stage2'
FACADE = WIN / 'facade'
TABLE = WIN / 'rattle.table'
BOOTSTRAP = STAGE1 / 'bootstrap.exe'


def log(*words):
    print(time.strftime('%H:%M:%S'), *words, flush=True)


def checked_file(path):
    if path.is_symlink() or not path.is_file():
        raise RuntimeError(f'expected a plain file at {path}')
    return path


def hash_file(path):
    h = sha256()
    with checked_file(path).open('rb') as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def local(path):
    return path.relative_to(ROOT).as_posix()


def validated_source():
    value = source_hash()
    generated = read(crate('compiler/cli/source-hash:compiler_source').path)
    if f'b"{value}"' not in generated:
        raise RuntimeError('compiler source files changed since source generation')
    return value


def stage_one():
    expected = ('Target.check.log', 'Compiled.check.log')
    for log_name in expected:
        if b'0 rejected, 0 with holes' not in (WORK / log_name).read_bytes():
            raise RuntimeError('stage 1 needs the reference backend checks')
    program = checked_file(WORK / 'program.elf')
    validated_source()
    link(program, BOOTSTRAP, WORK / 'layout.tsv')
    log('stage 1', BOOTSTRAP, hash_file(BOOTSTRAP))


class Stage:
    def __init__(self, compiler, folder, jobs=4, resume=True):
        self.compiler = checked_file(compiler)
        self.out = folder
        self.out.mkdir(parents=True, exist_ok=True)
        if self.out.is_symlink() or self.out.is_junction():
            raise ValueError('expected a local build folder')
        self.work = LOG / folder.name
        self.jobs = max(1, jobs)
        self.resume = resume
        self.work.mkdir(parents=True, exist_ok=True)
        identity = [hash_file(compiler), validated_source(), hash_file(PROFILE), hash_file(HERE / 'stages.py')]
        dll = compiler.with_name('rattle_antt.dll')
        if dll.exists():
            identity.append(hash_file(dll))
        self.identity = '\n'.join(identity)
        self.env = build_environment()
        self.env['ANTT_CACHE_DIR'] = str(self.work / 'cache')
        self.times = {}

    def output(self, name, step):
        return self.out / (name + '.' + step)

    def step(self, name, verb, options):
        output = self.output(name, verb)
        label = output.name
        report = self.work / (label + '.log')
        stamp = self.work / (label + '.sha256')
        argv = [verb, '--library-crates', LIBS, '--crate-name', name, '--output',
                local(output), *options]
        key = sha256((self.identity + '\0'.join(argv)).encode()).hexdigest()
        if len(subprocess.list2cmdline(argv)) >= 32500:
            raise RuntimeError(f'{label} exceeds the Windows process argument limit')
        if output.is_symlink():
            raise RuntimeError(f'stale symlink at {output}')
        if self.resume and stamp.exists() and output.is_file() and read(stamp) == key + ' ' + hash_file(output):
            return output
        before = time.monotonic()
        with report.open('wb') as f:
            proc = subprocess.run([self.compiler, *argv], cwd=ROOT, stdout=f, stderr=subprocess.STDOUT,
                                  env=self.env)
        elapsed = time.monotonic() - before
        self.times[label] = round(elapsed, 3)
        if proc.returncode or output.is_symlink() or not output.is_file():
            message = report.read_bytes()[-3000:].decode('utf-8', 'replace')
            raise RuntimeError(f'{label} failed after {elapsed:.1f}s, exit {proc.returncode:#x}, {report}\n'
                               f'{subprocess.list2cmdline(argv)[:460]}\n{message}')
        put(stamp, key + ' ' + hash_file(output))
        return output

    def source_step(self, item, verb):
        options = []
        for dep in item.deps:
            name = short_name(dep)
            options.extend(['--interface', local(self.output(name, 'interface')),
                            '--codegen-interface', local(self.output(name, 'codegen-interface'))])
        if verb == 'object':
            options.append('--baseline')
        return self.step(item.name, verb, [*options, item.local])

    def compile(self, label, optimized=False, only=None):
        # Only interfaces are dependencies of a later source step. The
        # slower object/bodies work can proceed in parallel with those.
        items = [it for it in graph(label) if only is None or it.name in only]
        with ThreadPoolExecutor(2) as front, ThreadPoolExecutor(max(1, self.jobs - 2)) as back:
            pending = []
            try:
                for index, item in enumerate(items, 1):
                    while pending and (len(pending) >= self.jobs or pending[0].done()):
                        pending.pop(0).result()
                    log(self.out.name, f'{index}/{len(items)}', item.name)
                    pending.append(back.submit(self.source_step, item, 'bodies' if optimized else 'object'))
                    a = front.submit(self.source_step, item, 'interface')
                    b = front.submit(self.source_step, item, 'codegen-interface')
                    a.result()
                    b.result()
                for job in as_completed(pending):
                    job.result()
            finally:
                for job in pending:
                    job.cancel()
                self.record()

    def record(self):
        put(self.work / 'timings.json', json.dumps(self.times, indent=2, sort_keys=True) + '\n')

    def optimize(self, release):
        def one(item):
            inputs = [local(self.output(dep.name, 'bodies')) for dep in graph(item.label)[:-1]]
            flags = ['-O3', '--profile', local(PROFILE)] if release else []
            return self.step(item.name, 'object', [*flags, local(self.output(item.name, 'bodies')), *inputs])

        with ThreadPoolExecutor(self.jobs) as pool:
            jobs = [pool.submit(one, it) for it in graph(FULL)]
            try:
                for i, job in enumerate(as_completed(jobs), 1):
                    path = job.result()
                    log(self.out.name, f'optimize {i}/{len(jobs)}', path.name)
            finally:
                for job in jobs:
                    job.cancel()
                self.record()

    def objects(self, label):
        return sorted(local(checked_file(self.output(dep.name, 'object'))) for dep in graph(label))

    def executable(self, label, facade=None, table=None):
        name = short_name(label)
        args = ['--unproved']
        if table:
            args += ['--image', local(table)]
        linked = self.step(name, 'link', [*args, *self.objects(label)])
        target = self.out / f'{name}.exe'
        link(linked, target, facade=facade)
        self.record()
        return target

    def prepare_facade(self):
        shims = self.source_step(crate('compiler/antt'), 'shims')
        imports = self.step('rattle', 'imports', self.objects(FULL))
        entries = link_table(imports, TABLE)
        log('hosted table', len(entries), 'imports')
        FACADE.mkdir(parents=True, exist_ok=True)
        stamp = FACADE / 'built-from.sha256'
        signature = hash_file(shims)
        if not (self.resume and stamp.exists() and read(stamp) == signature and
                (FACADE / 'rattle_antt.dll.lib').is_file() and
                (FACADE / 'rattle_antt.dll').is_file() and
                json.loads(read(FACADE / 'facade.json'))['shims'] == 'compiler' and
                hash_file(FACADE / 'rattle_antt.dll') == json.loads(read(FACADE / 'facade.json'))['sha256']):
            subprocess.run([sys.executable, '-X', 'utf8', '-B', '-u', HERE / 'facade/build_facade.py',
                            'dll', '--shims', shims, '--output', FACADE], cwd=HERE, check=True)
            put(stamp, signature)
        log('compiler shim library', hash_file(FACADE / 'rattle_antt.dll'))


def compare(stage_a, stage_b, label):
    # The generated COFF workspace has intermediate maps and timestamps.
    # Compare the actual compiler outputs and their linked PE images.
    def inventory(stage):
        out = {}
        for path in stage.iterdir():
            if path.is_dir() and path.name == short_name(label) + '.coff':
                continue
            if path.is_dir() and not path.is_symlink():
                raise ValueError(f'unexpected directory: {path}')
            out[path.name] = hash_file(path)
        return out

    a, b = inventory(stage_a), inventory(stage_b)
    differing = sorted(path for path in set(a) | set(b) if a.get(path) != b.get(path))
    if differing:
        raise RuntimeError(f'{stage_a.name} != {stage_b.name}: {len(differing)} files differ: {differing[:20]}')
    if not a or short_name(label) + '.exe' not in a:
        raise RuntimeError('no compilers compared')
    put(LOG / f'{stage_a.name}-{stage_b.name}.json', json.dumps(a, indent=2, sort_keys=True) + '\n')
    log(stage_a.name, stage_b.name, 'identical', len(a), 'files')


def build(args):
    if args.first == 1:
        stage_one()
    if args.last < 2:
        return
    if args.first <= 2:
        stage = Stage(BOOTSTRAP, STAGE2, args.jobs, not args.rebuild)
        if args.mini:
            stage.compile(BOOT)
            stage.executable(BOOT)
            if args.mini_only:
                follow = Stage(STAGE2 / 'bootstrap.exe', BUILD / 'mini3', args.jobs, not args.rebuild)
                follow.compile(BOOT)
                follow.executable(BOOT)
                compare(STAGE2, follow.out, BOOT)
                return
        stage.compile(FULL)
        stage.prepare_facade()
        stage.executable(FULL, FACADE, TABLE)
    for n in range(max(3, args.first), args.last + 1):
        stage = Stage(BUILD / f'stage{n - 1}/rattle.exe', BUILD / f'stage{n}', args.jobs, not args.rebuild)
        stage.compile(FULL, optimized=True)
        stage.optimize(n >= 4)
        stage.executable(FULL, FACADE, TABLE)
    if args.last == 5:
        compare(BUILD / 'stage4', BUILD / 'stage5', FULL)
        log('native Rattle fixed point', hash_file(BUILD / 'stage5/rattle.exe'))


if __name__ == '__main__':
    p = argparse.ArgumentParser()
    p.add_argument('--first', type=int, choices=range(1, 6), default=1)
    p.add_argument('--last', type=int, choices=range(1, 6), default=5)
    p.add_argument('--jobs', type=int, default=4)
    p.add_argument('--rebuild', action='store_true')
    p.add_argument('--mini', action='store_true')
    p.add_argument('--mini-only', action='store_true')
    a = p.parse_args()
    if a.mini_only:
        a.mini = True
    if a.last < a.first:
        p.error('the final stage precedes the first')
    build(a)

