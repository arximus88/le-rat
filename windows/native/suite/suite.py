"""Run Rattle's own program, interpreter, error and unit tests with the native Windows compiler.

    python -X utf8 -B native/suite/suite.py [--only TEXT] [--jobs N] [--compiler-tests]

targets.py reads what upstream's BUILD files declare. The steps here are those of bazel/rules.bzl and
tests/defs.bzl for unproved crates, except that rattle-win links each program into a PE file. No proof is
checked. A test that can't apply to a native program is reported as skipped with the reason, never as passed.
"""
from __future__ import annotations
import argparse
from collections import Counter, defaultdict
import ctypes
from ctypes import wintypes
from hashlib import sha256
import heapq
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

from targets import ROOT, Rule, read_all, resolve
from sources import BUILD, HERE, build_environment, files

OUT = HERE / 'build/suite'
CRATES = OUT / 'crates'
CORE, STD = '//library/core:core', '//library/std:std'

# What ends a Linux program with SIGILL or SIGTRAP ends one on Windows with an unhandled exception.
# A shell reports those signals as 132 and 133, which are the numbers that upstream's tests expect.
# Windows loads no image of 2 GiB, and these have more code or more statics.
TOO_LARGE = {'//tests/arrays/large:large', '//tests/config:large_code', '//tests/config:large_code_optimized',
             '//tests/config:large_data', '//tests/config:large_data_optimized'}
# These read a file by its path from the root, where Bazel starts each test.
FROM_ROOT = {'//library/std/tests/system/ls:ls'}
# What a program sees on Windows in these is right, but isn't what Linux shows. They are reported apart.
DIFFERENT = {
    '//tests/files:files': 'Windows keeps no Unix file mode',
    '//tests/library/paths:attributes': "NTFS keeps a file's times in steps of 100 ns",
    '//tests/library/paths:tree': "a file's name on Windows can't be invalid Unicode",
    '//tests/programs/linux/others:others': 'makes rare Linux calls, such as tee and splice',
    '//tests/programs/linux/unclaimed:unclaimed': 'makes rare Linux calls, such as poll',
    '//library/std/tests/system/dns:messages': 'asks for the network interface `lo`',
}
EXCEPTIONS = {0xC000001D: 132, 0x80000003: 133}


class Skip(Exception):
    """The test needs something that a native program for Windows can't have."""


class Different(Exception):
    """The test ran, and gave what Windows gives instead."""


def confine(process, together):
    """Every process started from here ends with this one, and can commit only so much memory, alone and together."""
    class Basic(ctypes.Structure):
        _fields_ = [('a', ctypes.c_int64), ('b', ctypes.c_int64), ('flags', wintypes.DWORD),
                    ('c', ctypes.c_size_t), ('d', ctypes.c_size_t), ('e', wintypes.DWORD),
                    ('f', ctypes.c_size_t), ('priority', wintypes.DWORD), ('g', wintypes.DWORD)]

    class Extended(ctypes.Structure):
        _fields_ = [('basic', Basic), ('io', ctypes.c_uint64 * 6), ('process', ctypes.c_size_t),
                    ('job', ctypes.c_size_t), ('peak_process', ctypes.c_size_t), ('peak_job', ctypes.c_size_t)]

    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.CreateJobObjectW.restype = wintypes.HANDLE
    kernel.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
    kernel.GetCurrentProcess.restype = wintypes.HANDLE
    kernel.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    job = kernel.CreateJobObjectW(None, None)
    limits = Extended()
    limits.basic.flags = 0x2000 | 0x200 | 0x100 | 0x20  # kill on close, memory of all and of each, priority class
    limits.basic.priority = 0x4000  # below normal
    limits.process, limits.job = process << 30, together << 30
    if not kernel.SetInformationJobObject(job, 9, ctypes.byref(limits), ctypes.sizeof(limits)) or \
            not kernel.AssignProcessToJobObject(job, kernel.GetCurrentProcess()):
        raise ctypes.WinError(ctypes.get_last_error())
    kernel.SetErrorMode(0x1 | 0x2 | 0x8000)  # no dialog when a program ends with an exception


def execute(argv, cwd, env, stdin=None, timeout=600):
    """Gives the status, stdout and stderr, or the status None after a timeout.

    Both outputs are files, as in upstream's tests, some of which write at offsets.
    """
    with (open(stdin or os.devnull, 'rb') as source, tempfile.TemporaryFile(dir=OUT) as out,
          tempfile.TemporaryFile(dir=OUT) as err):
        process = subprocess.Popen([str(a) for a in argv], cwd=cwd, env=env, stdin=source, stdout=out, stderr=err)
        try:
            status = process.wait(timeout)
        except subprocess.TimeoutExpired:
            subprocess.run(['taskkill', '/F', '/T', '/PID', str(process.pid)], capture_output=True)
            process.wait()
            status = None
        out.seek(0)
        err.seek(0)
        return status, out.read(), err.read()


class Graph:
    """Runs each task after those that it needs, and says what blocked one.

    FIRST tasks hold up many others, and LAST ones take long and hold up few.
    """
    FIRST, LIGHT, LAST = range(3)

    def __init__(self):
        self.tasks, self.results = {}, {}

    def add(self, key, action, needs=(), rank=LIGHT):
        if key not in self.tasks:
            self.tasks[key] = (action, list(dict.fromkeys(needs)), rank, len(self.tasks))
        return key

    def run(self, jobs, report):
        waiting = {k: len(t[1]) for k, t in self.tasks.items()}
        after = defaultdict(list)
        for key, (_, needs, _, _) in self.tasks.items():
            for need in needs:
                after[need].append(key)
        ready, change = [], threading.Condition()
        state = {'left': len(self.tasks)}

        def enqueue(key):
            heapq.heappush(ready, (*self.tasks[key][2:], key))
            change.notify()

        def finish(key, result):
            self.results[key] = result
            state['left'] -= 1
            for later in after[key]:
                waiting[later] -= 1
                if not waiting[later]:
                    enqueue(later)
            report(key, result, state['left'])
            if not state['left']:
                change.notify_all()

        def perform(key):
            bad = next((n for n in self.tasks[key][1] if self.results[n][0] != 'passed'), None)
            if bad:
                kind, text = self.results[bad][:2]
                return ('skipped', text, 0) if kind == 'skipped' else \
                    ('blocked', text if kind == 'blocked' else ' '.join(bad), 0)
            start = time.monotonic()
            try:
                result = ('passed', self.tasks[key][0]() or '')
            except Skip as reason:
                result = ('skipped', str(reason))
            except Different as reason:
                result = ('differs', str(reason))
            except AssertionError as error:
                result = ('failed', str(error))
            except Exception as error:
                result = ('broken', f'{type(error).__name__}: {error}')
            return *result, round(time.monotonic() - start, 2)

        def work():
            while True:
                with change:
                    while not ready and state['left']:
                        change.wait()
                    if not state['left']:
                        return
                    key = heapq.heappop(ready)[-1]
                result = perform(key)
                with change:
                    finish(key, result)

        with change:
            for key, count in waiting.items():
                if not count:
                    enqueue(key)
        workers = [threading.Thread(target=work, daemon=True) for _ in range(jobs)]
        for worker in workers:
            worker.start()
        for worker in workers:
            worker.join()


class Suite:
    def __init__(self, rules, compiler):
        self.rattle, self.driver = compiler / 'rattle.exe', compiler / 'rattle-win.exe'
        self.graph, self.crates, self.lists = Graph(), {}, {}
        self.env = build_environment()
        self.env['ANTT_CACHE_DIR'] = str(OUT / 'cache')
        tools = [sha256(p.read_bytes()).hexdigest() for p in (self.rattle, self.rattle.with_name('rattle_antt.dll'), self.driver)]
        self.compiler, self.tools = ''.join(tools[:2]), ''.join(tools)
        self.by_label = {r.label: r for r in rules}

    # Crates

    def declare(self, rule, args=None, tests=False):
        """A crate with its folder of outputs. A label ends in .tests for a crate that keeps its tests."""
        args = rule.args if args is None else args
        label = rule.label + ('.tests' if tests else '')
        if label in self.crates:
            return self.crates[label]
        deps = [CORE] if args.get('uses_core', True) else []
        deps += [resolve(d, rule.package) for d in args.get('deps', []) + (args.get('test_deps', []) if tests else [])]
        stem = 'src/lib' if rule.kind == 'rattle_library' else 'src/main'
        if 'root' in args:
            folder, name = resolve(args['root'], rule.package)[2:].split(':')
            root = ROOT / folder / name
        else:
            places = [rule.folder / f'{stem}.rs', rule.folder / f'{stem}.rt', BUILD / rule.package / f'{stem}.rt']
            root = next((p for p in places if p.is_file()), places[1])
        name = rule.name.split('.')[0]
        self.crates[label] = {
            'label': label, 'name': name, 'root': root, 'deps': list(dict.fromkeys(deps)), 'args': args,
            'folder': CRATES / rule.package / re.sub(r'\W', '_', rule.name + ('.tests' if tests else '')),
            'library': rule.package == f'library/{name}' and not tests, 'tests': tests}
        return self.crates[label]

    def crate(self, label):
        if label not in self.crates:
            rule = self.by_label.get(label.removesuffix('.tests'))
            if rule is None or rule.kind not in ('rattle_library', 'program_test', 'rattle_binary'):
                raise Skip('depends on ' + (f'{label}, which is not declared' if rule is None else f'a {rule.kind}'))
            self.declare(rule, tests=label.endswith('.tests'))
        return self.crates[label]

    def below(self, label, seen=None):
        """Every crate that this one needs, each after its own dependencies, and then itself."""
        seen = {} if seen is None else seen
        if label not in seen:
            for dep in self.crate(label)['deps']:
                self.below(dep, seen)
            seen[label] = self.crates[label]
        return list(seen.values())

    def require(self, label):
        for crate in self.below(label):
            if crate['args'].get('cc_deps') is not None or crate['args'].get('rust_deps') is not None:
                raise Skip('links foreign C or Rust code for Linux')
            if not crate['root'].is_file():
                raise Skip('its source is made by a genrule')

    @staticmethod
    def words(crate):
        args, name = crate['args'], crate['name']
        words = ['--crate-name', name] + (['--library-crates', name] if crate['library'] else [])
        for feature in args.get('crate_features', []):
            words += ['--feature', f'{name}/{feature}']
        if not args.get('debug_assertions', True):
            words += ['--no-debug-assertions', name]
        if args.get('crate_edition'):
            words += ['--edition', f'{name}/{args["crate_edition"]}']
        for variable, value in args.get('crate_env', {}).items():
            words += ['--env', f'{name}/{variable}={value}']
        return words + (['--tests'] if crate['tests'] else [])

    def once(self, outputs, inputs, argv, tool, cwd, base):
        """Runs a command, unless these outputs are there from the same one on the same contents."""
        key = sha256((tool + '\0'.join(map(str, argv))).encode())
        for path in inputs:
            key.update(b'\0' + path.read_bytes())
        key = key.hexdigest()
        mark = outputs[0].with_name(outputs[0].name + '.key')
        if mark.is_file() and mark.read_text() == key and all(p.is_file() for p in outputs):
            return
        outputs[0].parent.mkdir(parents=True, exist_ok=True)
        mark.unlink(missing_ok=True)

        def written(word):
            if not isinstance(word, Path):
                return str(word)
            # Short names, since a large program has many objects and Windows limits a command's length.
            return word.relative_to(base).as_posix() if word.is_relative_to(base) else word.as_posix()
        status, out, err = execute([argv[0], *map(written, argv[1:])], cwd, self.env)
        assert status == 0, f'`{written(argv[1])}` ended with {show(status)}: {tail(err or out)}'
        mark.write_text(key)

    @staticmethod
    def path(crate, extension):
        return crate['folder'] / f'{crate["name"]}.{extension}'

    def sources(self, crate):
        if 'sources' not in crate:
            crate['sources'] = sorted(files(crate['root'].parent, '', follow=True))
        return crate['sources']

    def step(self, crate, verb, extension, inputs, options, needs, others=(), rank=Graph.LIGHT):
        outputs = [self.path(crate, extension), *others]
        argv = [self.rattle, verb, *self.words(crate), '--threads', 1, '--output', outputs[0], *options]
        # Messages name a source by its path from the root, as in Bazel.
        return self.graph.add((crate['label'], extension),
                              lambda: self.once(outputs, inputs, argv, self.compiler, ROOT, ROOT), needs, rank)

    def source_step(self, crate, verb, extension, layouts=True, options=(), other=None):
        deps = [self.crate(d) for d in crate['deps']]
        words, inputs = [*options], [*self.sources(crate)]
        for option, kind in (('--interface', 'rti'), ('--codegen-interface', 'rtc')):
            for dep in deps if kind == 'rti' or layouts else []:
                words += [option, self.path(dep, kind)]
                inputs.append(words[-1])
        others = []
        if other:
            others = [self.path(crate, other[1])]
            words += [other[0], others[0]]
        return self.step(crate, verb, extension, inputs, [*words, crate['root']],
                         [self.interface(d) for d in deps], others)

    def interface(self, crate):
        return self.source_step(crate, 'interface', 'rti', other=('--codegen-output', 'rtc'))

    def bodies(self, crate):
        return self.source_step(crate, 'bodies', 'rtb', other=('--export-output', 'rtg'))

    def object(self, crate, level):
        """The object for a program at this level. The library's code is always at O3."""
        if level == 'baseline' and not crate['library']:
            return self.source_step(crate, 'object', 'rto', options=['--baseline']), self.path(crate, 'rto')
        options, extension, reads = ['-O3'], 'o3.rts', 'rtb'
        if not crate['library']:
            fuel = crate['args'].get('fuel', -1)
            options, extension, reads = [] if fuel == -1 else ['--fuel', fuel], 'rts', 'rtg'
        below = self.below(crate['label'])[:-1]
        inputs = [self.path(crate, 'rtb'), *(self.path(c, reads) for c in below)]
        need = self.step(crate, 'object', extension, inputs, [*inputs, *options],
                         [self.bodies(c) for c in [*below, crate]], rank=Graph.FIRST if crate['library'] else Graph.LIGHT)
        return need, self.path(crate, extension)

    def program(self, crate, level):
        """Links an executable. O3 is one build step, as in _build_whole."""
        args, output = crate['args'], crate['folder'] / f'{crate["name"]}-{level}.exe'
        sizes = [w for key in ('stack_size', 'table_space') if args.get(key) for w in ('--' + key.replace('_', '-'), args[key])]
        crates = self.below(crate['label'])
        if level in ('o3', 'o3_crates'):
            needs = [step(c) for c in crates for step in (self.bodies, self.interface)]
            inputs = [self.path(c, kind) for c in crates for kind in ('rtb', 'rti')]
            verb = 'build'
            options = ['-O3', *(['--whole-program'] if level == 'o3' else []),
                       *([] if args.get('fallback') else ['--no-fallback'])]
            words = [f'{c["name"]}={self.path(c, "rti").relative_to(CRATES).as_posix()}' for c in crates]
        else:
            made = [self.object(c, level) for c in crates]
            needs, inputs = [n for n, _ in made], [p for _, p in made]
            verb, options, words = 'link', [], inputs
        argv = [self.driver, verb, '--unproved', '--crate-name', crate['name'], '--output', output, '--force',
                '--compiler', self.rattle, '--threads', 1, *options, *sizes, *words]
        need = self.graph.add((crate['label'], level + '.exe'),
                              lambda: self.once([output], inputs, argv, self.tools, CRATES, CRATES), needs, Graph.LAST if verb == 'build' else Graph.LIGHT)
        return need, output

    @staticmethod
    def level(args):
        return ('o3' if args.get('whole_program') else 'o3_crates') if args.get('o3') else \
            'baseline' if args.get('baseline') else 'dev'

    # Tests

    def test(self, name, kind, action, needs):
        self.lists[name] = kind
        self.graph.add(('test', name), action, needs)

    def keep(self, names):
        """Drops the other tests, and the steps that only they need."""
        self.lists = {name: kind for name, kind in self.lists.items() if name in names}
        wanted, pending = set(), [('test', name) for name in self.lists]
        while pending:
            key = pending.pop()
            if key not in wanted:
                wanted.add(key)
                pending += self.graph.tasks[key][1]
        self.graph.tasks = {key: task for key, task in self.graph.tasks.items() if key in wanted}

    def refuse(self, name, kind, reason):
        def action():
            raise Skip(str(reason))
        self.test(name, kind, action, [])

    @staticmethod
    def environment(scratch, variables=()):
        windows = os.environ['SystemRoot']
        return {'SystemRoot': windows, 'PATH': f'{windows}\\System32', 'TEST_TMPDIR': scratch.as_posix(),
                'TMP': str(scratch.parent), 'TEMP': str(scratch.parent), **dict(variables)}

    @staticmethod
    def scratch(name):
        """Folders of its own for a test, short enough for names that the test makes."""
        folder = OUT / 'run' / sha256(name.encode()).hexdigest()[:12]
        shutil.rmtree(folder, ignore_errors=True)
        for it in ('tmp', 'cwd'):
            (folder / it).mkdir(parents=True)
        return folder / 'tmp', folder / 'cwd'

    @staticmethod
    def file(label, package):
        folder, name = resolve(label, package)[2:].split(':')
        path = ROOT / folder / name
        if not path.is_file():
            raise Skip('a file of it is made by a genrule')
        return path

    def program_test(self, rule):
        args = rule.args
        levels = {rule.name: self.level(args)}
        if not args.get('o3') and not args.get('baseline'):
            levels[rule.name + '.baseline'] = 'baseline'
            if args.get('optimize_too'):
                levels |= {rule.name + '.o3': 'o3', rule.name + '.o3_crates': 'o3_crates'}
        names = {level: f'//{rule.package}:{name}_test' for name, level in levels.items()}
        interpreter = f'//{rule.package}:{rule.name}_interpreter_test'
        interprets = args.get('interpret', True) and not args.get('input')
        status = args.get('status', 0)
        try:
            crate = self.declare(rule)
            self.require(rule.label)
            expected = self.file(args['output'], rule.package) if args.get('output') else None
            source = self.file(args['input'], rule.package) if args.get('input') else None
        except Skip as reason:
            for name in names.values():
                self.refuse(name, 'program', reason)
            if interprets:
                self.refuse(interpreter, 'interpreter', reason)
            return

        reason = ('takes over 2 GiB, which Windows does not load' if rule.label in TOO_LARGE else
                  'needs a network of its own' if args.get('loopback') else
                  'needs a processor with AVX-512 VBMI2' if args.get('processor') else
                  'sends a Unix signal' if args.get('signal') else
                  # Windows has no such limits, which is like an unlimited stack.
                  'sets a limit with ulimit' if args.get('ulimits', ['-s unlimited']) != ['-s unlimited'] else None)
        for level, name in names.items():
            if reason:
                self.refuse(name, 'program', reason)
                continue
            need, executable = self.program(crate, level)

            def action(name=name, executable=executable):
                scratch, cwd = self.scratch(name)
                code, out, err = execute([executable, *(args.get('arguments') or [scratch.as_posix()])],
                                         ROOT if rule.label in FROM_ROOT else cwd,
                                         self.environment(scratch, args.get('variables', {})), source, 60)
                try:
                    compare(EXCEPTIONS.get(code, code), status, out, expected, err)
                except AssertionError as error:
                    if rule.label in DIFFERENT:
                        raise Different(DIFFERENT[rule.label]) from error
                    raise
            self.test(name, 'program', action, [need])

        if interprets:
            crates = self.below(rule.label)

            def interpret():
                scratch, _ = self.scratch(interpreter)
                argv = [self.rattle, 'interpret', '--crate-name', rule.name, '--output', (scratch / 'outcome').as_posix(),
                        *(self.path(c, 'rtm').as_posix() for c in crates)]
                code, out, err = execute(argv, scratch, self.env)
                assert code == 0, f'the interpreter ended with {show(code)}: {tail(err)}'
                first = (scratch / 'outcome').read_text(encoding='utf-8', errors='replace').split('\n')[0]
                right = first.startswith('aborted') if status in (132, 133) else first == f'returned {status}'
                assert right, f'the outcome is `{first}`, and not {status}: {tail(err)}'
                compare(status, status, out, expected, err)
            self.test(interpreter, 'interpreter', interpret,
                      [self.source_step(c, 'mir', 'rtm', bool(c['args'].get('const_eval'))) for c in crates])

    def errors_test(self, rule):
        args, deps = rule.args, [resolve(d, rule.package) for d in rule.args.get('deps', [])]
        const_eval = args.get('const_eval', True)
        try:
            for dep in deps:
                self.require(dep)
            source, wanted = self.file(args['src'], rule.package), self.file(args['expected'], rule.package)
        except Skip as reason:
            return self.refuse(rule.label, 'errors', reason)

        def action():
            scratch, _ = self.scratch(rule.label)
            words = ['object', '--baseline'] if const_eval else ['interface']
            words += ['--crate-name', 'app', '--output', (scratch / 'output').as_posix()]
            words += [] if deps else ['--library-crates', 'app']
            for option, kind in (('--interface', 'rti'), ('--codegen-interface', 'rtc')):
                for dep in deps if kind == 'rti' or const_eval else []:
                    words += [option, self.path(self.crate(dep), kind).as_posix()]
            code, _, err = execute([self.rattle, *words, source.name], source.parent, self.env)
            assert code == 1, f'the compiler ended with {show(code)}, and not with 1: {tail(err)}'
            assert err == wanted.read_bytes(), 'other messages: ' + difference(wanted.read_bytes(), err)
        self.test(rule.label, 'errors', action, [self.interface(self.crate(d)) for d in deps])

    def printing_test(self, rule):
        name, args = f'//{rule.package}:{rule.name}_test', rule.args
        try:
            if args.get('in_source'):
                raise Skip('runs Linux executables that it writes')
            crate = self.declare(rule)
            self.require(rule.label)
        except Skip as reason:
            return self.refuse(name, 'compiler', reason)
        need, executable = self.program(crate, self.level(args))

        def action():
            scratch, cwd = self.scratch(name)
            code, out, err = execute([executable, *args.get('arguments', [])], cwd, self.environment(scratch), None, 900)
            compare(EXCEPTIONS.get(code, code), 0, out, rule.folder / 'stdout', err)
        self.test(name, 'compiler', action, [need])

    def rattle_test(self, rule):
        """As bazel/run_tests.sh does, this runs each #[test] in a process of its own."""
        name, args = rule.label, rule.args
        label = resolve(args['crate'], rule.package) + '.tests'
        try:
            if args.get('processor'):
                raise Skip('needs a processor with AVX-512 VBMI2')
            if args.get('cc_deps') is not None or args.get('rust_deps') is not None:
                raise Skip('links foreign C or Rust code for Linux')
            self.require(label)
        except Skip as reason:
            return self.refuse(name, 'unit', reason)
        tested = self.crate(label)
        needs, programs = [self.source_step(tested, 'test-list', 'test-list')], []
        for suffix, root in (('_harness', 'plain.rt'), ('_io_harness', 'with_io.rt')):
            harness = self.declare(Rule('rattle_binary', rule.package, rule.name.replace('.', '_') + suffix),
                                   {k: v for k, v in args.items() if k not in ('crate', 'args')} |
                                   {'deps': [label, STD], 'root': '//bazel/harness:' + root})
            need, executable = self.program(harness, self.level(args))
            needs.append(need)
            programs.append(executable)

        def action():
            lines = self.path(tested, 'test-list').read_text(encoding='utf-8').splitlines()
            assert lines, 'there are no tests'
            failures, passed, ignored = [], 0, 0
            for line in lines:
                ident, title, expects, text = (line.split(' ', 3) + ['', ''])[:4]
                if expects == 'ignored':
                    ignored += 1
                    continue
                scratch, cwd = self.scratch(name)
                for executable in programs:
                    code, _, err = execute([executable, ident], cwd, self.environment(scratch), None,
                                           int((args.get('args') or [60])[0]))
                    if code != 52:
                        break
                code = EXCEPTIONS.get(code, code)
                message = err.decode('utf-8', 'replace').rpartition('panicked')[2]
                if expects == 'panics':
                    right = code == 132 and bytes.fromhex(text).decode('utf-8', 'replace') in message
                else:
                    right = code == 50
                passed += right
                if not right:
                    failures.append(f'{title}: {show(code)} {tail(err, 300)}')
            assert not failures, f'{len(failures)} of {passed + len(failures)} failed: ' + ' | '.join(failures[:8])
            return f'{passed} tests' + (f', {ignored} ignored' if ignored else '')
        self.test(name, 'unit', action, needs)


def show(code):
    return 'a timeout' if code is None else f'status {code}' if code < 1 << 16 else f'status {code:#x}'


def tail(data, size=700):
    return data[-size:].decode('utf-8', 'replace').strip()


def difference(wanted, got):
    at = next((i for i, (a, b) in enumerate(zip(wanted, got)) if a != b), min(len(wanted), len(got)))
    start = wanted.rfind(b'\n', 0, at) + 1
    return (f'from byte {at} of {len(wanted)}, where {len(got)} were printed\n  wanted: {wanted[start:at + 160]!r}'
            f'\n  got:    {got[start:at + 160]!r}')


def compare(code, status, out, expected, err):
    wanted = expected.read_bytes() if expected else b''
    if code != status:
        raise AssertionError(f'ended with {show(code)}, and not with {status}: {tail(err)}'
                             + ('' if out == wanted else '\nand ' + difference(wanted, out)))
    assert out == wanted, 'other output: ' + difference(wanted, out) + '\n  stderr: ' + tail(err, 300)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--only', default='', help='tests whose label matches this expression')
    parser.add_argument('--jobs', type=int, default=8)
    parser.add_argument('--memory', type=int, default=10, help='GiB that all processes can commit together')
    parser.add_argument('--compiler-tests', action='store_true', help="also run the tests of the compiler's own crates")
    parser.add_argument('--compiler', type=Path, default=BUILD, help='folder of rattle.exe, its DLL and rattle-win.exe')
    parser.add_argument('--failed', type=Path, help="only what didn't pass in this report, as with --jobs 1 to rule out a lack of memory")
    parser.add_argument('--report', type=Path, default=OUT / 'report.json')
    args = parser.parse_args()
    CRATES.mkdir(parents=True, exist_ok=True)
    confine(min(10, args.memory), args.memory)

    rules, problems = read_all()
    if problems:
        sys.exit(f'unread BUILD files: {problems}')
    suite, others = Suite(rules, args.compiler.resolve()), Counter()
    again = None
    if args.failed:
        before = json.loads(args.failed.read_text(encoding='utf-8'))
        again = {name for name, it in before.items() if it['result'] not in ('passed', 'skipped', 'differs')}
    for rule in rules:
        if rule.package.startswith('compiler') and not args.compiler_tests:
            continue
        if rule.kind in ('program_test', 'errors_test', 'rattle_test', 'printing_test'):
            if re.search(args.only, f'{rule.label}_test'):
                getattr(suite, rule.kind)(rule)
        elif rule.kind.endswith('_test'):
            others[rule.kind] += 1
    if again is not None:
        suite.keep(again)
    total, counts = len(suite.lists), Counter()

    def report(key, result, left):
        kind, text = result[:2]
        if key[0] != 'test':
            if kind in ('failed', 'broken'):
                print(f'STEP {" ".join(key)}: {text[:900]}', flush=True)
            return
        counts[kind] += 1
        if kind in ('failed', 'broken'):
            print(f'{kind.upper()} {key[1]}: {text[:900]}', flush=True)
        if counts.total() % 200 == 0 or counts.total() == total:
            print(time.strftime('%H:%M:%S'), f'{counts.total()}/{total} tests', dict(counts), left, 'steps left', flush=True)

    print(total, 'tests and', len(suite.graph.tasks) - total, 'build steps; not covered:', dict(others), flush=True)
    suite.graph.run(args.jobs, report)
    table = {}
    for name, kind in suite.lists.items():
        result, detail, seconds = suite.graph.results['test', name]
        table[name] = {'kind': kind, 'result': result, 'detail': detail, 'seconds': seconds}
    args.report.write_text(json.dumps(table, indent=1, ensure_ascii=False), encoding='utf-8')
    for kind in dict.fromkeys(suite.lists.values()):
        print(f'{kind:12}', dict(Counter(it['result'] for it in table.values() if it['kind'] == kind)))
    print('skipped:', Counter(it['detail'] for it in table.values() if it['result'] == 'skipped').most_common())
    print('differs:', Counter(it['detail'] for it in table.values() if it['result'] == 'differs').most_common())
    print('blocked:', Counter(it['detail'] for it in table.values() if it['result'] == 'blocked').most_common())
    sys.exit(any(it['result'] not in ('passed', 'skipped', 'differs') for it in table.values()))


if __name__ == '__main__':
    main()
