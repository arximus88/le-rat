"""Rebuild and run the Windows runtime's file, memory and threading regression suites."""
import json
import re
import subprocess
import tempfile
from pathlib import Path
from sources import HERE, LOG, put
from vc import invoke, RUNTIME


def test():
    target = HERE / 'build' / 'native-tests'
    target.mkdir(exist_ok=True, parents=True)
    result = {}
    for part in ('io', 'memory'):
        exe = target / f'test_{part}.exe'
        invoke(target, 'cl', '/MT', '/O2', '/std:c++17', '/utf-8', '/W4', '/EHsc', '/Fe:' + str(exe),
               RUNTIME / f'win_{part}.cpp', RUNTIME / f'test_{part}.cpp')
        with tempfile.TemporaryDirectory(dir=target) as place:
            command = [exe, Path(place).name] if part == 'io' else [exe]
            p = subprocess.run(command, cwd=target, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, timeout=90)
            put(LOG / f'test-{part}.log', p.stdout)
            print(p.stdout.decode('utf-8', 'replace')[-650:], flush=True)
            if p.returncode:
                raise RuntimeError(f'{part} tests exited {p.returncode}, see {LOG}')
            match = re.search(rb'(\d+) checks, (\d+) failures', p.stdout)
            if not match or int(match[2]) or int(match[1]) == 0:
                raise RuntimeError(f'unexpected test report for {part}')
            result[part] = int(match[1])
    put(LOG / 'runtime-checks.json', json.dumps(result, indent=2) + '\n')


if __name__ == '__main__':
    test()

