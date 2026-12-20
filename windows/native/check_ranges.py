"""Cross-check the lower-memory batch splitter against the original AnTT function."""
from pathlib import Path
import os
import re

from sources import HERE, STAGE1, WORK, read, put
from stage0 import Build, ENV, log
from ranges import boundaries


def check(amount=6):
    place = HERE / 'build' / f'check-ranges-{amount}'
    ENV['ANTT_CACHE_DIR'] = str(place / 'cache')
    manifest = place / 'sample.crates'
    lines = read(STAGE1 / 'bootstrap.crates').splitlines()
    if not 1 <= amount <= len(lines):
        raise ValueError('invalid number of sample crates')
    put(manifest, '\n'.join(lines[:amount]) + '\n')
    builder = Build(place, manifest, 2, 3)
    deps = []
    every = '(λ _. no_item)'
    for name, _, _ in builder.roots:
        label = 'Crate_' + name
        put(builder.src / (label + '.antt'), (WORK / 'src' / (label + '.antt')).read_bytes())
        if label not in builder.modules:
            with builder.lib.open('ab') as f:
                f.write(f'pub mod {label}\n'.encode())
            builder.modules.add(label)
        deps.append(label)
        every = f'(then_named {every} {label})'
    builder.define('Every', 'Items', f'(items_of {every} {deps[-1]})', deps)
    log('reference split', amount, 'crates')
    original = builder.evaluate('Original', 'List ℕ', 'batch_ends 6000 Every', ['Every'])
    computed = boundaries(builder)
    first = re.findall(rb'\d+', original.read_bytes())
    second = re.findall(rb'\d+', computed.read_bytes())
    if not first or first != second:
        raise RuntimeError(f'original ranges disagree with the per-crate result: {len(first)} != {len(second)}')
    log('all', len(first), 'boundaries match for', int(first[-1]), 'items')


if __name__ == '__main__':
    import sys
    check(int(sys.argv[1]) if len(sys.argv) > 1 else 6)

