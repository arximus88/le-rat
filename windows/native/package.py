"""Package the self-built Windows x64 compiler, then test the archive after unpacking it.

Ordinary files take the place of links. The compiler, the AnTT library and the driver have to be the ones
of the fixed point that stages.py recorded, so a stale or hand-copied file isn't packaged.
"""
from __future__ import annotations
from hashlib import sha256
from pathlib import Path
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import zipfile

from sources import BUILD, HERE, LOG, ROOT, WIN, files, logic_hashes, logic_sources, put, read
from sources import source_hash

REPO = ROOT.parent
DIST = HERE.parent / 'dist'
PACKAGE = 'Rattle-windows-x64'
CRATES = ('core', 'os', 'access', 'global', 'alloc', 'heap', 'std')
NOTICE = re.compile(r'(UN)?LICEN[CS]E|NOTICE|COPYING|COPYRIGHT|AUTHORS', re.I)
TIME = (2026, 1, 1, 0, 0, 0)  # the same inputs give the same archive


def digest(data):
    return sha256(data).hexdigest()


def output(*command, cwd=REPO / 'antt'):
    return subprocess.check_output(command, cwd=cwd, encoding='utf-8').strip()


def notices(folder, prefix, skip=()):
    for path in files(folder, ''):
        name = path.relative_to(folder)
        if NOTICE.match(path.name) and path.suffix not in ('.rt', '.rs', '.antt') and name.parts[0] not in skip:
            yield f'{prefix}/{name.as_posix()}', path


def cargo_notices():
    registry = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo')) / 'registry/src'
    crates = set()
    for folder, package in ((HERE / 'build/facade/src', 'rattle-antt'), (HERE / 'driver', 'rattle-win')):
        tree = output('cargo', 'tree', '--offline', '--locked', '-e', 'normal', '-p', package, '--no-dedupe',
                      '--target', 'x86_64-pc-windows-msvc', '--prefix', 'none', cwd=folder)
        crates.update(re.findall(r'^([\w-]+) v([\w.+-]+)(?: \(proc-macro\))?$', tree, re.M))
    for name, version in sorted(crates):
        source, = registry.glob(f'*/{name}-{version}')
        found = list(notices(source, f'licenses/crates/{name}-{version}'))
        if not found:
            # The crate lacks the file, which the same project's Python package of this version has.
            found = [(f'licenses/crates/{name}-{version}/{path.name}', path)
                     for path in (HERE / 'build/deps').glob(f'{name.replace("-", "_")}-{version}.dist-info/LICENSE*')]
        if not found:
            raise ValueError(f'missing license for {name} {version}')
        yield from found


def compiler():
    """The three programs, after a check that they are those of the recorded fixed point."""
    record = json.loads(read(LOG / 'stage4-stage5.json'))
    made = {name: (BUILD / name).read_bytes() for name in ('rattle.exe', 'rattle_antt.dll', 'rattle-win.exe')}
    for name in ('rattle.exe', 'rattle_antt.dll'):
        if digest(made[name]) != record[name]:
            raise ValueError(f'{name} is not the one that stages 4 and 5 agreed on')
    generated = read(BUILD / 'compiler/cli/source-hash/src/lib.rt')
    if source_hash() not in generated:
        raise ValueError('compiler sources changed since the build')
    return made


def contents(revision):
    made = compiler()
    named = {f'examples/{p.name}': p for p in sorted((HERE / 'examples').glob('*.rt'))}
    for crate in CRATES:
        folder = ROOT / 'library' / crate
        for path in files(folder / 'src', '', follow=True):
            named[f'library/{crate}/{path.relative_to(folder).as_posix()}'] = path
    named.update({'LICENSE': REPO / 'LICENSE', 'NOTICE': REPO / 'NOTICE', 'FORK-CHANGES.md': REPO / 'FORK-CHANGES.md'})
    named.update(notices(ROOT, 'licenses/rattle', skip=('build',)))
    named.update({'licenses/antt/LICENSE': REPO / 'antt/LICENSE', 'licenses/antt/NOTICE.md': REPO / 'antt/NOTICE.md'})
    named.update(notices(REPO / 'antt/third_party', 'licenses/antt/third_party'))
    rust = Path(output('rustc', '--print', 'sysroot')) / 'share/doc/rust'
    for path in (rust / 'COPYRIGHT-library.html', *sorted((rust / 'licenses').glob('*.txt'))):
        named[f'licenses/rust/{path.name}'] = path
    named.update(cargo_notices())

    readme = f"""# Rattle для Windows x64

Нативний компілятор Rattle, зібраний самим собою з коміту {revision} Open Rattle.
Це неофіційна збірка. Проєкт офіційно підтримує лише Linux x86-64.

Розпакуй архів повністю й відкрий PowerShell у цій теці.

    .\\rattle-win.exe compile --unproved examples\\hello.rt -o hello.exe
    .\\hello.exe

Для компіляції та запуску не потрібні WSL, Visual Studio, Rust чи Python. `-O3` вмикає повну оптимізацію.

- `rattle-win.exe` збирає програму у звичайний `.exe`.
- `rattle.exe` — сам компілятор із тими самими кроками, що й на Linux. Його крок `link` пише проміжний
  файл ELF, який Windows не запускає, тому для програм бери `rattle-win.exe`.
- `rattle_antt.dll` — перевірка доказів AnTT, якою користується `rattle.exe`.
- `library` — стандартна бібліотека, `licenses` — ліцензії всього, що є в архіві.

## Межі

`rattle-win.exe` доказів не перевіряє, тому вимагає `--unproved`. Теореми Rattle описують програму на Linux:
її системні виклики й формат файла. На файл `.exe` і на прошарок Win32 вони не поширюються.
"""
    data = {name: path.read_bytes() for name, path in sorted(named.items())}
    data.update(made)
    data['README.md'] = readme.encode()
    data['SHA256SUMS'] = ''.join(f'{digest(it)}  {name}\n' for name, it in sorted(data.items())).encode()
    return data


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    pending = path.with_suffix('.zip.writing')
    with zipfile.ZipFile(pending, 'w') as archive:
        for name, it in sorted(data.items()):
            info = zipfile.ZipInfo(f'{PACKAGE}/{name}', TIME)
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, it, compresslevel=6)
    with zipfile.ZipFile(pending) as archive:
        if damaged := archive.testzip():
            raise ValueError(f'the archive is damaged at {damaged}')
    pending.replace(path)
    put(path.with_suffix('.zip.sha256'), f'{digest(path.read_bytes())}  {path.name}\n')


def test(path, logic):
    with tempfile.TemporaryDirectory(prefix='Rattle збірка ') as folder:
        with zipfile.ZipFile(path) as archive:
            archive.extractall(folder)
        root = Path(folder).resolve() / PACKAGE
        sums = [line.split('  ', 1) for line in read(root / 'SHA256SUMS').splitlines()]
        if bad := [name for expected, name in sums if digest((root / name).read_bytes()) != expected]:
            raise ValueError(f'unpacked files differ: {bad[:10]}')
        print(len(sums), 'unpacked files have the right sums', flush=True)
        env = {k: v for k, v in os.environ.items() if k != 'RATTLE_LOGIC_ARGS'}
        if logic:
            hashes = WIN / 'logic-hashes.txt'
            put(hashes, logic_hashes())
            words = ['--crate-name', 'logic', '--logic-hashes', hashes.as_posix(), '--threads', '4']
            for library, src in logic_sources():
                words += ['--logic', f'{library}={src.as_posix()}']
            put(WIN / 'logic.args', '\n'.join(words) + '\n')
            env['RATTLE_LOGIC_ARGS'] = str(WIN / 'logic.args')
        subprocess.run([sys.executable, '-X', 'utf8', '-B', '-u', HERE / 'tests/test_release.py', root],
                       env=env, check=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--test', action='store_true', help='unpack the archive and run its tests')
    parser.add_argument('--logic', action='store_true', help='also check all of the logic with the unpacked compiler')
    args = parser.parse_args()
    commit = output('git', 'rev-parse', 'HEAD')
    target = DIST / f'{PACKAGE}-{commit[:9]}.zip'
    write(target, contents(commit))
    print(target, target.stat().st_size, digest(target.read_bytes()), flush=True)
    if args.test or args.logic:
        test(target, args.logic)
