"""Compute reference MIR batch boundaries a crate at a time on memory-limited hosts.

The only inputs to RattleStage0.weight are fields of the item itself. The
first item of each crate has id == crate, so cuts resets its running total
there, independently of every earlier crate. Use the original weight and
cuts definitions verbatim, and verify the concatenation at each boundary.
"""
from __future__ import annotations
from pathlib import Path
import re
from sources import ROOT, STAGE1, WORK, put, read
from stage0 import Build, log, terms


def helper(builder):
    source = read(ROOT / 'reference/stage0/src/Lib.antt')
    part = source[:source.index('-- A process evaluates only')]
    part += 'from RattleStage0 use Named, items_of, then_named\n\n'
    part += source[source.index('abbrev weight :'):source.index('-- Where each batch of items ends.')]
    part += '''abbrev pub in_crate : (limit : ℕ) → Named → List Id
in_crate limit named =
    let items = items_of (then_named (λ _. no_item) named) named in
    named.count ∷ items.count ∷ cuts limit 0 (since named.count items)
'''
    name = 'BatchBoundaries'
    put(builder.src / (name + '.antt'), part)
    if name not in builder.modules:
        with builder.lib.open('ab') as lib:
            lib.write(b'pub mod BatchBoundaries\n')
        builder.modules.add(name)


def boundaries(builder: Build, limit=6000):
    helper(builder)
    saved = builder.imports
    builder.imports = saved + b'from Build.BatchBoundaries use in_crate\n'
    groups = [name for name, _, _ in builder.roots]

    def calculate(name, room):
        owner = 'Crate_' + name
        return builder.evaluate(f'Bound{limit}_{name}', 'List ℕ', f'in_crate {limit} {owner}', [owner], room)

    try:
        # core and std have by far the most items. Run them alone.
        for name in groups:
            if name in ('core', 'std'):
                log('batch ranges', name)
                calculate(name, 0)
        builder.each('batch ranges', [name for name in groups if name not in ('core', 'std')], calculate)
        merged = []
        previous = 0
        for name in groups:
            values = [int(x) for x in re.findall(rb'\d+', calculate(name, 0).read_bytes())]
            low, high, *starts = values
            if previous != low or high <= low or low > 0 and starts[:1] != [low]:
                raise ValueError(f'inconsistent {name} range {low}..{high}, expected start {previous}')
            if any(x < low or x >= high for x in starts):
                raise ValueError(f'batch outside {name}')
            merged.extend(starts)
            previous = high
        merged.append(previous)
        if not merged or merged[0] <= 0 or merged != sorted(set(merged)):
            raise ValueError('non-increasing item ranges')
        out = builder.work / f'Ranges{limit}'
        put(out, terms(map(str, merged)) + '\n')
        log(len(merged), 'MIR batches for', merged[-1], 'items')
        return out
    finally:
        builder.imports = saved


if __name__ == '__main__':
    builder = Build(WORK, STAGE1 / 'bootstrap.crates', 3, 4)
    boundaries(builder)

