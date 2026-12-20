"""Build AnTT's command line for Windows with the file-backed allocator, test both, and install the result.

    python build.py              tests of the allocator, build, smoke test, install
    python build.py --test-only  tests of the allocator alone

All output goes to native/build/allocator. Nothing in repo/ is written: its tree is compared before and after.
"""
from __future__ import annotations
from pathlib import Path
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
REPO = next(it for it in (ROOT / 'repo', ROOT.parent) if (it / 'rattle').is_dir())
ANTT = REPO / 'antt'
OUT = HERE.parent / 'build/allocator'
SMOKE = ROOT / 'proof-smoke'
EXE = OUT / 'antt.exe'


def environment():
    """The caller's, without what would change the build, and with temporary files under OUT."""
    drop = ('RUSTFLAGS', 'RUSTDOCFLAGS', 'RUSTC', 'ANTT_', 'CARGO_ENCODED', 'CARGO_PROFILE', 'CARGO_BUILD',
            'CARGO_TARGET', 'CARGO_INCREMENTAL')
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(drop)}
    temp = OUT / 'tmp'
    temp.mkdir(parents=True, exist_ok=True)
    channel = tomllib.loads((ANTT / 'rust-toolchain.toml').read_text('utf-8'))['toolchain']['channel']
    env.update(TEMP=str(temp), TMP=str(temp), RUSTUP_TOOLCHAIN=f'{channel}-x86_64-pc-windows-msvc')
    return env


def run(*args, env, code=0, **more):
    print('>', *args, flush=True)
    begun = time.monotonic()
    done = subprocess.run([str(a) for a in args], cwd=HERE, env=env, **more)
    print(f'  exit {done.returncode} after {time.monotonic() - begun:.1f}s', flush=True)
    if done.returncode != code:
        raise SystemExit(f'FAIL: exit {done.returncode}, not {code}')


def tree():
    """The commit, and a hash of it, of every change to a tracked file under antt/ and of the names of new ones."""
    git = ['git', '--no-optional-locks', '-C', REPO]
    parts = [subprocess.run([*git, *it], capture_output=True, check=True).stdout for it in
             (['rev-parse', 'HEAD'], ['status', '--porcelain', '--', 'antt'], ['diff', 'HEAD', '--', 'antt'])]
    return {'commit': parts[0].decode().strip(), 'changed': bool(parts[1]),
            'hash': hashlib.sha256(b''.join(parts)).hexdigest()}


def same_as_upstream():
    """The profiles are AnTT's, and every crate of the lock is in AnTT's lock at that version and checksum."""
    def toml(path):
        return tomllib.loads(path.read_text('utf-8'))

    def crates(path):
        return {(it['name'], it['version'], it.get('source'), it.get('checksum')) for it in toml(path)['package']}
    ours, theirs = toml(HERE / 'Cargo.toml')['profile'], toml(ANTT / 'Cargo.toml')['profile']
    if ours != theirs:
        raise SystemExit(f'FAIL: the profiles differ: {ours} {theirs}')
    extra = crates(HERE / 'Cargo.lock') - crates(ANTT / 'Cargo.lock')
    if {it[0] for it in extra} != {'spill-alloc', 'antt-spill'}:
        raise SystemExit(f"FAIL: crates that are not in AnTT's lock: {extra}")
    print("profiles and locked crates are AnTT's", flush=True)


def lock(env):
    """Begin from AnTT's lock, so that cargo picks the same versions; it drops what is not used."""
    if not (HERE / 'Cargo.lock').exists():
        shutil.copyfile(ANTT / 'Cargo.lock', HERE / 'Cargo.lock')
        run('cargo', 'update', '--workspace', '--offline', env=env)
    same_as_upstream()


def cargo(env, what, target, *args):
    run('cargo', what, '--offline', '--locked', '-j', '2', '--target-dir', OUT / target, *args, env=env)


def test_allocator(env):
    target = 'target-tests'
    cargo(env, 'test', target, '-p', 'spill-alloc', '--lib', '--tests')
    cargo(env, 'test', target, '--release', '-p', 'spill-alloc', '--lib', '--tests')
    cargo(env, 'build', target, '--release', '-p', 'spill-alloc', '--example', 'stress')
    stress = OUT / target / 'release/examples/stress.exe'
    folder = stress.with_name('antt-spill')
    # 1 GiB may be committed; the table comes to 2 GiB, then gets room for 16 GiB, and is written past 2 GiB
    run(stress, 'grow', '2304', env=env)
    run(stress, 'scatter', '2048', env=env)
    # where there can be no file, the growth is refused as it is without the allocator, and the table is whole
    run(stress, 'grow', '2304', env=env | {'ANTT_SPILL_DISK_RESERVE_GIB': '999999999'}, code=7)
    run(stress, 'grow', '2304', env=env | {'ANTT_SPILL_DIR': str(OUT / 'no/such/folder')}, code=7)
    held = subprocess.Popen([stress, 'hold'], env=env, stdout=subprocess.PIPE, text=True)
    try:
        if not held.stdout.readline().startswith('held') or not list(folder.iterdir()):
            raise SystemExit('FAIL: no file while a block is held')
    finally:
        held.kill()
        held.wait()
    if left := list(folder.iterdir()):
        raise SystemExit(f'FAIL: files left behind: {left}')
    print('a killed process left no file', flush=True)


def ask_antt(exe, args, env):
    """Exit status, output and errors of one run without a cache, and the allocator's own lines apart."""
    done = subprocess.run([str(exe), args[0], '--no-cache', *args[1:]], env=env, cwd=ANTT,
                          capture_output=True, text=True, encoding='utf-8')
    # (the seconds that it took are not the same twice)
    err = re.sub(r'in [0-9.]+ s\b', 'in N s', done.stderr).splitlines()
    ours = [it for it in err if it.startswith('antt-spill: ')]
    return (done.returncode, done.stdout, [it for it in err if it not in ours]), ours


def smoke(exe, env):
    """What AnTT accepts, refuses, computes and stops at, in the words of the plain build if that is there."""
    # (from 1 MiB on, so that a small task uses files too)
    low = env | {'ANTT_SPILL_MIN_MIB': '1', 'ANTT_SPILL_TRACE': '1'}
    plain = ANTT / 'target/release/antt.exe'
    compute = ['nf', 'bench/nat-rec.core.antt', 'n64kR']
    for args, code, says, uses_files, same_words in (
            (['check', str(SMOKE / 'valid/src')], 0, '4 declaration(s) admitted, 0 rejected, 0 with holes', False, True),
            (['check', str(SMOKE / 'false/src')], 1, 'TypeMismatch: in `two_plus_two`:', False, True),
            (compute, 0, '', True, True),
            # (it says how much it held when it was looked at)
            ([*compute, '--process-memory', '120MiB'], 3, 'over its limit of 120 MiB', False, False)):
        for it in (env, low):
            got, traced = ask_antt(exe, args, it)
            files = sum(line.startswith('antt-spill: file') for line in traced)
            if got[0] != code or says not in got[1] + '\n'.join(got[2]) or it is low and uses_files and not files:
                raise SystemExit(f'FAIL: {args}: {got} {traced}')
            same = 'no plain build to compare with'
            if plain.is_file():
                want, _ = ask_antt(plain, args, env)
                if got[0] != want[0] or same_words and got != want:
                    raise SystemExit(f'FAIL: {args} differs from the plain build:\n{got}\n{want}')
                same = 'output as the plain build' if same_words else 'exit as the plain build'
            print(f'smoke {args}: exit {code}, {same}; {files} file(s) mapped', flush=True)
    if left := list(exe.with_name('antt-spill').glob('*')):
        raise SystemExit(f'FAIL: files left behind: {left}')


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument('--test-only', action='store_true')
    ask = ask.parse_args()
    if sys.platform != 'win32':
        raise SystemExit('Windows only')
    OUT.mkdir(parents=True, exist_ok=True)
    env, before = environment(), tree()
    lock(env)
    test_allocator(env)
    if ask.test_only:
        return
    cargo(env, 'build', 'target', '--release', '-p', 'antt-spill')
    built = OUT / 'target/release/antt.exe'
    smoke(built, env)
    if tree() != before:
        raise SystemExit('FAIL: repo/antt changed during the build, so it is not known what was built')
    new = EXE.with_suffix('.new')
    shutil.copyfile(built, new)
    os.replace(new, EXE)
    version = subprocess.run([str(EXE), '--version'], capture_output=True, text=True, check=True).stdout.strip()
    facts = {'exe': str(EXE), 'sha256': hashlib.sha256(EXE.read_bytes()).hexdigest(), 'version': version,
             'toolchain': env['RUSTUP_TOOLCHAIN'], 'repo': before}
    (OUT / 'build.json').write_text(json.dumps(facts, indent=2) + '\n', 'utf-8')
    print(json.dumps(facts, indent=2))
    print('PASS')


if __name__ == '__main__':
    main()
