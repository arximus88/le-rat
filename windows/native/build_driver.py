"""Prepare the fixed Win32 CRT and build the native Rattle application linker."""
from __future__ import annotations
from pathlib import Path
from argparse import ArgumentParser
import os
import re
import subprocess
import sys
from sources import ROOT, HERE, put, read
from vc import assemble, compile_runtime, invoke

DRIVER = HERE / 'driver'
OUT = HERE / 'build/driver'
HOST = OUT / 'runtime.bin'


def prepare():
    OUT.mkdir(exist_ok=True, parents=True)
    objects = compile_runtime()
    assemble(DRIVER / 'runtime_layout.asm', OUT / 'layout.obj')
    invoke(OUT, 'link', '/machine:x64', '/subsystem:console', '/incremental:no', '/Brepro',
           '/opt:noref,noicf', '/nxcompat', '/dynamicbase', '/highentropyva', '/stack:1048576,65536',
           '/filealign:4096', '/alternatename:rattle_base=__ImageBase', '/out:runtime.bin',
           '/map:runtime.map', 'layout.obj', *objects, 'kernel32.lib', 'bcrypt.lib', 'synchronization.lib')
    if HOST.read_bytes().count(b'RATTLE-WIN64-V02') != 1:
        raise RuntimeError('missing or ambiguous runtime metadata')
    calls = read(ROOT / 'compiler/backend/runtime/src/calls.rt')
    entries = re.findall(r'^\s*\("([^"]+)",\s*\d+,', calls, re.M)
    if not entries:
        raise RuntimeError('no runtime functions found')
    put(OUT / 'services.txt', ''.join('_' + name + '\n' for name in entries))


def cargo(verb, *args):
    env = dict(os.environ, CARGO_TARGET_DIR=str(OUT / 'target'))
    # Keep the command-line tool as portable as the PE files it writes.
    # Use the static CRT, like runtime.bin and the compiler's AnTT facade.
    env['CARGO_ENCODED_RUSTFLAGS'] = '\x1f'.join((
        '-Ctarget-feature=+crt-static', '-Clink-arg=/Brepro',
        '--remap-path-prefix=' + str(HERE) + '=native',
    ))
    subprocess.run(['cargo', verb, '--locked', '--manifest-path', DRIVER / 'Cargo.toml',
                    '--target', 'x86_64-pc-windows-msvc', '--release', '-j', '2', *args],
                   cwd=ROOT.parent / 'antt', env=env, check=True)


if __name__ == '__main__':
    parser = ArgumentParser()
    parser.add_argument('--host-only', action='store_true')
    parser.add_argument('--test', action='store_true')
    args = parser.parse_args()
    prepare()
    if not args.host_only:
        if args.test:
            cargo('test')
        cargo('build')
        print(OUT / 'target/x86_64-pc-windows-msvc/release/rattle-win.exe')

