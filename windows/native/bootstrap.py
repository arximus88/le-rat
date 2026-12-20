"""Build the native Windows x64 Rattle compiler from the companion upstream checkout."""
from __future__ import annotations

import argparse
from contextlib import contextmanager
from importlib import metadata
import json
import os
from pathlib import Path
import platform
import shutil
import struct
import subprocess
import sys
import time

from sources import ANTT, BUILD, HERE, LOG, ROOT, WIN, WORK, build_environment, put, read

REPO = ROOT.parent
DEPS = HERE / 'build/deps'
DRIVER = HERE / 'build/driver/target/x86_64-pc-windows-msvc/release/rattle-win.exe'
TARGETS = ('prepare', 'test', 'stage1', 'stage2', 'stage3', 'stage4', 'stage5', 'package')


def say(*parts):
    print(time.strftime('%H:%M:%S'), *parts, flush=True)


def run(argv, cwd=HERE):
    say('>', subprocess.list2cmdline([str(s) for s in argv]))
    result = subprocess.run(argv, cwd=cwd, env=build_environment())
    if result.returncode:
        raise SystemExit(f'{argv[0]} returned {result.returncode:#x}')


def python(file, *args):
    run([sys.executable, '-X', 'utf8', '-B', '-u', HERE / file, *args])


def capture(*argv, cwd=REPO):
    return subprocess.check_output(argv, cwd=cwd, encoding='utf-8', env=build_environment()).strip()


def preflight():
    if sys.platform != 'win32' or struct.calcsize('P') != 8 or platform.machine().upper() not in ('AMD64', 'X86_64'):
        sys.exit('This bootstrap runs on native Windows x64 using 64-bit Python.')
    if sys.version_info < (3, 12):
        sys.exit('Python 3.12 or newer required')
    from vc import environment
    vc = environment()
    revision = capture('git', 'rev-parse', 'HEAD')
    for p in (REPO / 'antt/crates/antt-bytes/src/hash.rs', ROOT / 'antt/lib', ROOT / 'antt/port'):
        if not p.is_symlink() or not p.exists():
            sys.exit(f'{p} should be a working symlink. Check out the sources with core.symlinks=true.')
    rust = capture('rustc', '-vV', cwd=REPO / 'antt')
    if 'host: x86_64-pc-windows-msvc' not in rust.splitlines():
        sys.exit('The nightly toolchain selected by repo/antt must target x86_64-pc-windows-msvc.')
    info = {'revision': revision, 'python': platform.python_version(), 'rust': rust.splitlines()[0],
            'msvc': vc['VCTOOLSVERSION'], 'sdk': vc['WINDOWSSDKVERSION'].rstrip('\\'),
            'free_GiB': shutil.disk_usage(WIN).free // (1 << 30)}
    say(json.dumps(info, sort_keys=True))
    if capture('git', 'status', '--porcelain', '--untracked-files=no'):
        say('Warning: local upstream changes detected; use a fresh workspace for different compiler inputs.')
    return info


def tools():
    installed = {d.name.lower(): d.version for d in metadata.distributions(path=[str(DEPS)])}
    requirements = HERE / 'requirements.txt'
    for line in read(requirements).splitlines():
        if not line or line.startswith('#'):
            continue
        name, version = line.split('==')
        if installed.get(name.lower()) != version:
            run([sys.executable, '-m', 'pip', 'install', '--disable-pip-version-check',
                 '--only-binary=:all:', '--upgrade', '--target', DEPS, '-r', requirements])
            break
    sys.path.insert(0, str(DEPS))
    import iced_x86, pefile, elftools  # noqa: F401


def prepare(jobs, full):
    run(['cargo', 'build', '--locked', '--release', '-p', 'antt', '-p', 'antt-core',
         '-j', str(jobs), '--target-dir', 'target'], REPO / 'antt')
    say(capture(ANTT, '--version'))
    if full:
        python('allocator/build.py')
    python('mounts.py')
    python('mounts.py', '--check')
    python('sources.py')


def test(jobs):
    python('test_runtime.py')
    python('test_fixtures.py', '--jobs', str(min(jobs, 2)))
    python('build_driver.py', '--test')
    python('tests/test_mounts.py')
    python('tests/test_hosted.py')


@contextmanager
def exclusive():
    import msvcrt
    with (WIN / 'native.lock').open('a+b') as file:
        file.seek(0)
        try:
            msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError:
            sys.exit('A native bootstrap is already running in this workspace.')
        try:
            yield
        finally:
            file.seek(0)
            msvcrt.locking(file.fileno(), msvcrt.LK_UNLCK, 1)


def build(options):
    report = preflight()
    if options.preflight:
        return
    with exclusive():
        tools()
        put(LOG / 'host.json', json.dumps(report, indent=2) + '\n')
        target = options.to
        if options.first == 0:
            prepare(options.jobs, options.full_scans)
            if target == 'prepare':
                return
            test(options.jobs)
            if target == 'test':
                return
            flags = ['--full-scans'] if options.full_scans else []
            python('stage0.py', '--jobs', str(options.jobs), '--room', str(options.room), *flags)
        last = 5 if target == 'package' else int(target[-1])
        flags = ['--mini'] if options.mini else []
        python('stages.py', '--first', str(max(1, options.first)), '--last', str(last),
               '--jobs', str(options.jobs), *flags)
        if last == 5:
            # The top-level build outputs follow the names used by bootstrap.sh.
            for name in ('rattle.exe', 'rattle_antt.dll'):
                put(BUILD / name, (BUILD / 'stage5' / name).read_bytes())
            if not DRIVER.is_file() or options.first > 0:
                python('build_driver.py')
            put(BUILD / 'rattle-win.exe', DRIVER.read_bytes())
        if target == 'package':
            python('package.py', '--test', *(['--logic'] if options.logic else []))


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--jobs', type=int, default=3, help='concurrent build jobs (default 3)')
    p.add_argument('--room', type=int, default=4, help='GiB per parallel AnTT process')
    p.add_argument('--first', type=int, choices=range(6), default=0,
                   help='0 builds from source; 1 links existing reference output; 2..5 resume later')
    p.add_argument('--to', choices=TARGETS, default='package')
    p.add_argument('--preflight', action='store_true', help='only inspect tools and the source checkout')
    p.add_argument('--full-scans', action=argparse.BooleanOptionalAction, default=False,
                   help='also cross-check the full reference scans with file-backed tables; the scan of the '
                        'batch ends currently stops at a 2 GiB table of the kernel')
    p.add_argument('--mini', action='store_true', help='also self-compile the small bootstrap before stage 2')
    p.add_argument('--logic', action='store_true', help='also check all original logic libraries after extraction')
    args = p.parse_args()
    if min(args.jobs, args.room) < 1:
        p.error('--jobs and --room must be positive')
    if args.first > 0 and (args.to in ('prepare', 'test') or args.to != 'package' and args.first > int(args.to[-1])):
        p.error('the first stage must precede or equal the last stage')
    build(args)

