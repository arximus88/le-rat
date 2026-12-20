"""Integration tests of the unpacked Windows x64 Rattle distribution.

    python -B -X utf8 native/tests/test_release.py ABS_DIR [unittest options]

Only the standard library is used. Programs run in temporary folders outside the distribution, with a PATH
that has only Windows' own folders, so nothing comes from the development tools.

None of this proves a PE file. `rattle-win` checks no proofs. `test_antt_dll_is_called` only shows that
`rattle.exe` calls into `rattle_antt.dll`. A check of the logic is optional and off by default, since it needs
all of the logic's libraries, which the distribution doesn't have (the upstream `logic/` folder, AnTT's `lib`
and `port`, and the call table made from the x86 model). Its result is about the original Linux semantics only.
To run it, set RATTLE_LOGIC_ARGS to a UTF-8 file with one argument of `rattle logic` per line: `--crate-name`,
`--logic-hashes` and each `--logic`, with absolute paths written with `/`, and without `--output`.
"""
from __future__ import annotations

from hashlib import sha256
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

DIST: Path
CRATES = ('core', 'os', 'access', 'global', 'alloc', 'heap', 'std')
HELLO = b'Hello from Rattle on Windows!\n'
BAD_SOURCE = '#![dialect(Rust)]\n\nfn main() {\n    let number: u32 = "text";\n}\n'
OLD = b'an older file that must stay\n'


def clean_environment():
    env = {k: v for k, v in os.environ.items() if k.upper() != 'PATH'}
    windows = os.environ['SystemRoot']
    env['PATH'] = os.pathsep.join([os.path.join(windows, 'System32'), windows])
    return env


def run(program, *args, cwd, timeout=900):
    return subprocess.run([str(program), *map(str, args)], cwd=cwd, env=clean_environment(),
                          stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout)


def report(done):
    return (f'{done.args}\nexit {done.returncode}\nstdout:\n{done.stdout.decode("utf-8", "replace")}'
            f'\nstderr:\n{done.stderr.decode("utf-8", "replace")}')


def read_pe(path):
    """Checks that the file is a PE32+ x64 console program, and returns the names of the DLLs it imports."""
    data = path.read_bytes()

    def number(kind, at):
        return struct.unpack_from('<' + kind, data, at)[0]

    pe = number('I', 0x3c)
    assert data[:2] == b'MZ' and data[pe:pe + 4] == b'PE\0\0', f'{path} is not a PE file'
    machine, sections = number('H', pe + 4), number('H', pe + 6)
    optional, flags, header = number('H', pe + 20), number('H', pe + 22), pe + 24
    assert machine == 0x8664, f'{path}: machine {machine:#x} is not x64'
    assert number('H', header) == 0x20b, f'{path} is not PE32+'
    assert flags & 0x0002 and not flags & 0x2000, f'{path} is not an executable'
    assert number('H', header + 68) == 3, f'{path} is not a console program'

    def offset(rva):
        for k in range(sections):
            at = header + optional + 40 * k
            virtual, start, raw, where = struct.unpack_from('<IIII', data, at + 8)
            if start <= rva < start + max(virtual, raw):
                return where + rva - start
        raise AssertionError(f'{path}: no section has RVA {rva:#x}')

    names = []
    table = number('I', header + 120)
    if table:
        at = offset(table)
        while number('I', at + 12):
            name = offset(number('I', at + 12))
            names.append(data[name:data.index(b'\0', name)].decode('ascii').lower())
            at += 20
    return names


def snapshot():
    return {p.relative_to(DIST).as_posix(): (p.stat().st_size, p.stat().st_mtime_ns)
            for p in DIST.rglob('*') if p.is_file()}


class TestRelease(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if 'DIST' not in globals():
            raise unittest.SkipTest('run test_release.py ABS_DIR after packaging')
        cls.before = snapshot()

    @classmethod
    def tearDownClass(cls):
        after = snapshot()
        changed = sorted(k for k in cls.before.keys() | after.keys() if cls.before.get(k) != after.get(k))
        if changed:
            raise AssertionError(f'the tests changed files of the distribution: {changed[:10]}')

    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='rattle тест з пробілами ')
        self.addCleanup(temporary.cleanup)
        self.work = Path(temporary.name).resolve()
        self.assertFalse(self.work.is_relative_to(DIST), 'the temporary folder is inside the distribution')

    def succeeded(self, done):
        self.assertEqual(done.returncode, 0, report(done))

    def failed(self, done, text=None):
        self.assertNotEqual(done.returncode, 0, report(done))
        if text:
            self.assertIn(text, done.stderr.decode('utf-8', 'replace'), report(done))

    def holds_only(self, *names):
        """No temporary folder, partial output or other file is left."""
        self.assertEqual(sorted(os.listdir(self.work)), sorted(names))

    def compile(self, source, output, *options):
        return run(DIST / 'rattle-win.exe', 'compile', '--unproved', source, '-o', output,
                   '--threads', '2', *options, cwd=self.work)

    def test_layout(self):
        for name in ('rattle.exe', 'rattle_antt.dll', 'rattle-win.exe',
                     'examples/hello.rt', 'examples/count_words.rt',
                     *(f'library/{crate}/src/lib.rt' for crate in CRATES)):
            self.assertTrue((DIST / name).is_file(), f'{name} is missing')
        self.assertIn('rattle_antt.dll', read_pe(DIST / 'rattle.exe'))
        read_pe(DIST / 'rattle-win.exe')

    def test_help(self):
        done = run(DIST / 'rattle.exe', '--help', cwd=self.work, timeout=60)
        self.succeeded(done)
        self.assertTrue(done.stdout.startswith(b'usage: rattle STEP'), report(done))
        done = run(DIST / 'rattle-win.exe', '--help', cwd=self.work, timeout=60)
        self.succeeded(done)
        self.assertIn(b'--unproved', done.stdout, report(done))
        self.holds_only()

    def test_hello_builds_runs_and_repeats(self):
        shutil.copyfile(DIST / 'examples/hello.rt', self.work / 'example.rt')
        self.succeeded(self.compile('example.rt', 'demo.exe'))
        self.holds_only('example.rt', 'demo.exe')
        imports = read_pe(self.work / 'demo.exe')
        self.assertNotIn('rattle_antt.dll', imports)

        done = run(self.work / 'demo.exe', cwd=self.work, timeout=30)
        self.succeeded(done)
        self.assertEqual((done.stdout, done.stderr), (HELLO, b''))

        first = (self.work / 'demo.exe').read_bytes()
        self.succeeded(self.compile('example.rt', 'demo2.exe'))
        self.assertEqual((self.work / 'demo2.exe').read_bytes(), first, 'a second build differs')

        (self.work / 'demo.exe').write_bytes(OLD)
        self.succeeded(self.compile('example.rt', 'demo.exe', '--force'))
        self.assertEqual((self.work / 'demo.exe').read_bytes(), first, 'a forced build differs')
        self.holds_only('example.rt', 'demo.exe', 'demo2.exe')

    def test_count_words_reads_a_file_on_threads(self):
        shutil.copyfile(DIST / 'examples/count_words.rt', self.work / 'count_words.rt')
        self.succeeded(self.compile('count_words.rt', 'count words.exe'))
        read_pe(self.work / 'count words.exe')

        text = "один два\nтри  чотири п'ять\n\nшість\n".encode()
        (self.work / 'вхідні дані.txt').write_bytes(text)
        program = self.work / 'count words.exe'
        done = run(program, 'вхідні дані.txt', cwd=self.work, timeout=30)
        self.succeeded(done)
        self.assertEqual(done.stdout, f'lines: 4\nwords: 6\nbytes: {len(text)}\n'.encode(), report(done))
        self.assertEqual(done.stderr, b'', report(done))

        done = run(program, cwd=self.work, timeout=30)
        self.assertEqual(done.returncode, 2, report(done))
        self.assertEqual((done.stdout, done.stderr), (b'', b'usage: count_words FILE\n'), report(done))

        done = run(program, 'немає.txt', cwd=self.work, timeout=30)
        self.assertEqual(done.returncode, 1, report(done))
        self.assertIn('count_words: cannot read немає.txt: ', done.stderr.decode('utf-8', 'replace'))
        self.holds_only('count_words.rt', 'count words.exe', 'вхідні дані.txt')

    def test_refusals_write_nothing(self):
        shutil.copyfile(DIST / 'examples/hello.rt', self.work / 'example.rt')
        done = run(DIST / 'rattle-win.exe', 'compile', 'example.rt', '-o', 'demo.exe', cwd=self.work,
                   timeout=60)
        self.failed(done, '--unproved')
        self.failed(self.compile('missing.rt', 'demo.exe'), 'missing.rt')
        self.holds_only('example.rt')

        (self.work / 'demo.exe').write_bytes(OLD)
        self.failed(self.compile('example.rt', 'demo.exe'), '--force')
        self.assertEqual((self.work / 'demo.exe').read_bytes(), OLD)
        self.holds_only('example.rt', 'demo.exe')

    def test_compile_error_keeps_the_old_file(self):
        (self.work / 'bad.rt').write_text(BAD_SOURCE, encoding='utf-8', newline='\n')
        self.failed(self.compile('bad.rt', 'bad.exe'), 'was not written')
        self.holds_only('bad.rt')

        (self.work / 'bad.exe').write_bytes(OLD)
        self.failed(self.compile('bad.rt', 'bad.exe', '--force'), 'was not written')
        self.assertEqual((self.work / 'bad.exe').read_bytes(), OLD)
        self.holds_only('bad.rt', 'bad.exe')

    def test_antt_dll_is_called(self):
        """`rattle logic` asks AnTT, in the DLL, whether a library has the declared hash, and then compares
        the list with the one built into the compiler. A one-file library can't pass the second test, so this
        checks no logic and no proof, but the two answers differ only by what the DLL said."""
        source = b'-- probe\n'
        (self.work / 'probe').mkdir()
        (self.work / 'probe/Probe.antt').write_bytes(source)
        # As bazel/hash_library.sh: the length, then each file followed by a zero byte.
        data = source + b'\0'
        right = sha256(len(data).to_bytes(8, 'little') + data).hexdigest()

        for digest, answer in ((right, 'this compiler was built with another logic; `Probe` differs'),
                               ('0' * 64, 'declares another logic; `Probe` differs')):
            (self.work / 'hashes.txt').write_bytes(f'Probe {digest} Probe.antt\n'.encode())
            done = run(DIST / 'rattle.exe', 'logic', '--crate-name', 'probe', '--output', 'checked',
                       '--logic-hashes', 'hashes.txt', '--logic', 'Probe=probe', cwd=self.work, timeout=120)
            self.assertEqual(done.returncode, 1, report(done))
            self.assertIn(answer, done.stderr.decode('utf-8', 'replace'), report(done))
            self.holds_only('probe', 'hashes.txt')

    @unittest.skipUnless(os.environ.get('RATTLE_LOGIC_ARGS'),
                         'optional: RATTLE_LOGIC_ARGS names the arguments of a full logic check')
    def test_full_logic_check(self):
        arguments = Path(os.environ['RATTLE_LOGIC_ARGS']).read_text(encoding='utf-8-sig').splitlines()
        done = run(DIST / 'rattle.exe', 'logic', *filter(None, arguments),
                   '--output', (self.work / 'checked').as_posix(), cwd=self.work, timeout=7200)
        self.succeeded(done)
        self.assertTrue((self.work / 'checked/libraries').is_file())


if __name__ == '__main__':
    if len(sys.argv) < 2 or not Path(sys.argv[1]).is_absolute() or not Path(sys.argv[1]).is_dir():
        sys.exit('usage: python -B -X utf8 test_release.py ABS_DIR_OF_THE_UNPACKED_DISTRIBUTION')
    DIST = Path(sys.argv.pop(1)).resolve()
    unittest.main(verbosity=2)
