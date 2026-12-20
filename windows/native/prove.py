"""Prove small crates with the native compiler.

    python -X utf8 -B native/prove.py CRATE... [--std] [--compiler DIR] [--work DIR]

Each CRATE is a folder with src/lib.rt or src/main.rt, and perhaps specs and proofs beside it. It may use the crates
before it, and with --std the standard library. The library's own proofs are not checked here, only its contracts are
read. DIR has rattle.exe and the library's interfaces of one build. WORK keeps the checked logic and core's contracts for the next run.
Rattle's theorems describe the program on Linux. They say nothing about a PE file that rattle-win makes.
"""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from pathlib import Path
import argparse
import subprocess
import sys
import time

from sources import HERE, ROOT, build_environment, files, logic_hashes, logic_sources, put

MORE = {'text': 'antt/lib/native-text', 'RattleChecker': 'logic/checker',
        'RattleLinuxDescriptors': 'logic/linux/descriptors', 'RattleReordering': 'logic/reordering'}


def name(path):
    return path.relative_to(ROOT).as_posix() if path.is_relative_to(ROOT) else path.as_posix()


def antt(option, folder):
    found = sorted(files(folder, '.antt', follow=True))
    return [w for p in found for w in (option, f'{p.relative_to(folder).as_posix()}={name(p)}')]


class Prover:
    """Holds what every crate needs. Theorems need four more libraries of the logic than those whose
    hashes the compiler holds, as in //bazel:logic."""

    def __init__(self, compiler, interfaces, work):
        self.compiler, self.work = Path(compiler).resolve(), Path(work).resolve()
        self.work.mkdir(parents=True, exist_ok=True)
        folders = [*logic_sources(), *((library, ROOT / folder / 'src') for library, folder in MORE.items())]
        lines = logic_hashes()
        for library, src in folders[-len(MORE):]:
            paths = sorted(p.relative_to(src).as_posix() for p in files(src, '.antt', follow=True))
            data = b''.join((src / p).read_bytes() + b'\0' for p in paths)
            lines += ' '.join([library, sha256(len(data).to_bytes(8, 'little') + data).hexdigest(), *paths]) + '\n'
        put(self.work / 'hashes.txt', lines)
        self.logic = ['--logic-hashes', (self.work / 'hashes.txt').as_posix()]
        for library, src in folders:
            self.logic += ['--logic', f'{library}={src.relative_to(ROOT).as_posix()}']
        self.core = [w for kind in ('interface', 'codegen-interface')
                     for w in ('--' + kind, Path(interfaces).resolve() / f'core.{kind}')]
        checked = self.work / 'logic'
        if not (checked / 'libraries').is_file():
            self.need('logic', 'logic', '--crate-name', 'logic', '--threads', 4, '--output', checked)
        self.logic += ['--checked-logic', checked.as_posix()]
        self.contracts = self.work / 'core.contracts'
        if not self.contracts.is_file():
            folder = ROOT / 'library/core'
            impls = [p for p in sorted(files(folder / 'proofs', '.antt', follow=True))
                     if p == folder / 'proofs/Impls.antt' or p.is_relative_to(folder / 'proofs/Impls')]
            extra = [w for p in impls for w in ('--antt', f'../{p.relative_to(folder).as_posix()}={name(p)}')]
            self.need('contracts of core', 'contracts', '--crate-name', 'core', '--library-crates', 'core',
                      '--max-type-depth', 2, '--threads', 4, *antt('--antt', folder / 'specs'), *extra,
                      '--untracked', '--output', self.contracts, 'library/core/src/lib.rt')

    def step(self, title, verb, *args):
        start = time.monotonic()
        argv = [verb, *self.logic, *map(str, args)]
        size = len(subprocess.list2cmdline(argv))
        done = subprocess.run([self.compiler, *argv], cwd=ROOT, env=build_environment(), capture_output=True)
        text = (done.stdout + done.stderr).decode('utf-8', 'replace').strip()
        print(f'{title}: exit {done.returncode}, {time.monotonic() - start:.1f}s, {size} characters of arguments',
              flush=True)
        return done.returncode, text

    def need(self, title, *args):
        code, text = self.step(title, *args)
        if code:
            sys.exit(text[-3000:])

    def prove(self, title, folder, theorem, crate_name=None):
        """Whether the crate in `folder` was proved, and what the compiler said."""
        theorem.unlink(missing_ok=True)
        code, text = self.step(title, 'theorem', '--crate-name', crate_name or folder.name, '--library-crates', 'core',
                               '--threads', 4, *self.core, '--contracts', self.contracts,
                               *antt('--antt', folder / 'proofs'), *antt('--spec', folder / 'specs'),
                               '--untracked', '--output', theorem, root_of(folder))
        return code == 0 and theorem.is_file(), text


# The standard library in the order of its dependencies, with each crate's `needs_type_depth`. Those of one row
# don't depend on each other.
LIBRARY = [{'os': 1, 'global': None}, {'access': 0, 'alloc': 6}, {'heap': 4}, {'std': 9}]
BELOW = {'os': (), 'global': (), 'access': ('os',), 'alloc': ('global',), 'heap': ('access', 'os'),
         'std': ('access', 'alloc', 'global', 'heap', 'os')}


class Program:
    """Proves crates one after another, each against the contracts of those before it."""

    def __init__(self, prover, interfaces, with_std):
        self.prover, self.interfaces, self.library = prover, Path(interfaces).resolve(), ['core']
        self.above = []  # (the options that name its interfaces, its contracts)
        if with_std:
            for row in LIBRARY:
                with ThreadPoolExecutor(2) as pool:
                    list(pool.map(lambda it: self.contracts_of_library(*it), row.items()))
                self.library += row

    def shared(self, library):
        words = [w for lib in library for kind in ('interface', 'codegen-interface')
                 for w in ('--' + kind, self.interfaces / f'{lib}.{kind}')]
        return words + [w for lib in library for w in ('--contracts', self.prover.work / f'{lib}.contracts')]

    def contracts_of_library(self, lib, depth):
        output, folder = self.prover.work / f'{lib}.contracts', ROOT / 'library' / lib
        if output.is_file():
            return
        below = ['core', *BELOW[lib]]
        self.contracts(lib, folder, output, self.shared(below), [*below, lib],
                       ['--max-type-depth', depth] if depth is not None else [])

    def contracts(self, crate_name, folder, output, below, library, options=()):
        impls = [p for p in sorted(files(folder / 'proofs', '.antt', follow=True))
                 if p == folder / 'proofs/Impls.antt' or p.is_relative_to(folder / 'proofs/Impls')]
        extra = [w for p in impls for w in ('--antt', f'../{p.relative_to(folder).as_posix()}={name(p)}')]
        lemmas = [w if w == '--antt' else 'Lemmas/' + w for w in antt('--antt', folder / 'lemmas')]
        self.prover.need(f'contracts of {crate_name}', 'contracts', '--crate-name', crate_name, '--library-crates',
                         ','.join(library), '--threads', 4, *options, *below, *antt('--antt', folder / 'specs'),
                         *lemmas, *extra, '--untracked', '--output', output, root_of(folder))

    def prove(self, folder, is_last):
        crate_name, work = folder.name, self.prover.work
        below = self.shared(self.library) + [w for words in self.above for w in words]
        theorem = work / f'{crate_name}.theorem'
        theorem.unlink(missing_ok=True)
        code, text = self.prover.step(crate_name, 'theorem', '--crate-name', crate_name, '--threads', 4, *below,
                                      *antt('--antt', folder / 'proofs'), *antt('--spec', folder / 'specs'),
                                      '--untracked', '--output', theorem, root_of(folder))
        if code or not theorem.is_file():
            return False, text
        if not is_last:
            made = [work / f'{crate_name}.{kind}' for kind in ('rti', 'rtc')]
            self.prover.need(f'interface of {crate_name}', 'interface', '--crate-name', crate_name, *[
                w for lib in self.library for kind in ('interface', 'codegen-interface')
                for w in ('--' + kind, self.interfaces / f'{lib}.{kind}')],
                '--output', made[0], '--codegen-output', made[1], root_of(folder))
            contracts = work / f'{crate_name}.contracts'
            interfaces = ['--interface', made[0], '--codegen-interface', made[1]]
            self.contracts(crate_name, folder, contracts, below, self.library)
            self.above.append([*interfaces, '--contracts', contracts])
        return True, text


def root_of(folder):
    """With forward slashes, since the compiler finds a crate's other files by them."""
    return name(next(p for p in (folder / 'src/lib.rt', folder / 'src/main.rt') if p.is_file()))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('crates', nargs='+', type=Path)
    parser.add_argument('--std', action='store_true')
    parser.add_argument('--compiler', type=Path, default=ROOT / 'build/stage5')
    parser.add_argument('--work', type=Path, default=HERE / 'build/proof-check')
    given = parser.parse_args()
    prover = Prover(given.compiler / 'rattle.exe', given.compiler, given.work)
    program = Program(prover, given.compiler, given.std)
    folders = [it.resolve() for it in given.crates]
    for folder in folders:
        proved, text = program.prove(folder, folder == folders[-1])
        print(text + '\n' + f'{folder.name}: ' + ('PROVED' if proved else 'NOT PROVED'), flush=True)
        if not proved:
            sys.exit(1)
