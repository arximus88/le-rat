"""Use the normal VS developer environment without changing the system PATH."""
from functools import cache
from pathlib import Path
import os
import subprocess
from sources import HERE

RUNTIME = HERE / 'runtime'


@cache
def environment():
    env = dict(os.environ)
    installer = Path(env['PROGRAMFILES(X86)']) / 'Microsoft Visual Studio/Installer'
    where = installer / 'vswhere.exe'
    if not where.exists():
        raise RuntimeError('install MSVC x64 and a Windows SDK using Visual Studio Installer')
    root = subprocess.check_output([where, '-latest', '-products', '*', '-requires',
                                    'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
                                    '-property', 'installationPath', '-utf8']).decode('utf-8-sig').strip()
    vcvars = Path(root) / 'VC/Auxiliary/Build/vcvars64.bat'
    if not vcvars.exists():
        raise RuntimeError('vcvars64.bat not found, MSVC x64 is required')
    env['PATH'] = str(installer) + ';' + env['PATH']
    env['VC_RATTLE_ENV'] = str(vcvars)
    env.pop('VSCMD_ARG_TGT_ARCH', None)
    script = 'cmd.exe /d /u /s /c "call "%VC_RATTLE_ENV%" >nul && set"'
    block = subprocess.check_output(script, env=env).decode('utf-16-le')
    out = {line.split('=', 1)[0].upper(): line.split('=', 1)[1] for line in block.splitlines()
           if '=' in line and not line.startswith('=')}
    if out.get('VSCMD_ARG_TGT_ARCH') != 'x64':
        raise RuntimeError('MSVC x64 environment not found')
    # Do not silently inherit compile/link overrides.
    for k in ('CL', '_CL_', 'LINK', '_LINK_'):
        out.pop(k, None)
    return out


def invoke(cwd, tool, *args):
    env = environment()
    compiler = Path(env['VCTOOLSINSTALLDIR']) / 'bin/Hostx64/x64' / (tool + '.exe')
    subprocess.run([compiler, '/nologo', *args], env=env, cwd=cwd, check=True)


def assemble(path, out):
    invoke(out.parent, 'ml64', '/c', '/Fo' + str(out), path)


def compile_runtime(tiny=False, force=False):
    out = HERE / 'build' / ('runtime-tiny' if tiny else 'runtime')
    out.mkdir(parents=True, exist_ok=True)
    files = ['main.cpp', 'win_io.cpp', 'abi.asm']
    if not tiny:
        files.append('win_memory.cpp')
    objects = []
    for name in files:
        path = RUNTIME / name
        target = out / (path.stem + '.obj')
        objects.append(target)
        if force or not target.is_file() or target.stat().st_mtime_ns < path.stat().st_mtime_ns:
            if name.endswith('.asm'):
                assemble(path, target)
            else:
                invoke(out, 'cl', '/c', '/utf-8', '/std:c++17', '/EHsc', '/MT', '/W4', '/O2', '/Gy-',
                       '/Brepro', *(['/DWIN_TINY'] if tiny else []), '/Fo' + str(target), path)
    return objects


if __name__ == '__main__':
    import sys
    compile_runtime('--tiny' in sys.argv, True)

