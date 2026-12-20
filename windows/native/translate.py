"""Reference front-end translation. Derived from reference/stage0/stage0.sh.
Copyright 2026 Anthropic PBC
SPDX-License-Identifier: Apache-2.0
"""
from __future__ import annotations
from collections import Counter
import re

from stage0 import Build, LIMITS, log, terms
from sources import ROOT, WORK, put, read


def compile_batch(builder, task, room):
    start, end, owner = task
    scope = 'Seen_' + owner
    builder.step(f'Mir{start}', 'Translated', f'translate_batch {scope} {start} {end}', [scope], room)


def diagnostics(builder, labels):
    skipped, statics = [], []
    for name in sorted(labels):
        data = (builder.src / (name + '.antt')).read_bytes()
        for group in re.finditer(rb'skipped = [^[][^;]*', data):
            parts = re.split(rb'\(([0-9]+),', group[0])
            for ident, tail in zip(parts[1::2], parts[2::2]):
                if b'[],' not in tail:
                    raise ValueError(f'unrecognized skip in {name}: {tail[:160]}')
                numbers, reason = tail.split(b'[],', 1)
                path = bytes(map(int, re.findall(rb'\b[0-9]+\b', numbers))).decode('utf-8')
                why = reason.split(b'"')[1].decode() if b'"' in reason else 'out of fuel'
                skipped.append(f'skipped {int(ident)} {path}: {why}')
        statics.extend(re.findall(rb'of_static record {id = ([0-9]+)', data))
    put(builder.work / 'skipped', ''.join(line + '\n' for line in skipped))
    paths = [line.split(' ', 2)[-1] for line in skipped]
    relevant = [line for line in paths if line.endswith(': its header is refused')
                or not re.search(r'::_*[a-z][a-zA-Z0-9_]*: ', line)]
    put(builder.work / 'skipped.paths', ''.join(line + '\n' for line in relevant))
    log('MIR', len(skipped), 'skipped items,', len(relevant), 'require listing')
    order = sorted(((i * 7919) % 10007, value) for i, value in enumerate(statics, 1))
    put(builder.work / 'statics', b''.join(value + b'\n' for i, value in order))


def translate(builder: Build, source_bytes=6000):
    log('determining MIR batch sizes')
    if builder.work == WORK:
        from ranges import boundaries
        ends = boundaries(builder, source_bytes)
        if source_bytes == 6000 and (builder.work / 'Ends').is_file():
            from large_tables import compare
            compare(builder.work / 'Ends', ends)
    else:
        ends = builder.evaluate('Ends', 'List ℕ', f'batch_ends {source_bytes} Every', ['Every'])
    cuts = [0, *map(int, re.findall(rb'[0-9]+', ends.read_bytes()))]
    if len(cuts) == 1 or any(low >= high for low, high in zip(cuts, cuts[1:])):
        raise RuntimeError('invalid reference batch ends')
    below = {}
    starts = {}
    for name, _, deps in builder.roots:
        wanted = {builder.roots[0][0], name}
        for key in deps:
            wanted.update(below[key])
        every = '(λ _. no_item)'
        imports = []
        for prior, _, _ in builder.roots:
            if prior in wanted:
                every = f'(then_named {every} Crate_{prior})'
                imports.append('Crate_' + prior)
        below[name] = wanted
        builder.define('Seen_' + name, 'Items', f'items_of {every} Crate_{name}', imports)
        with (builder.work / ('Crate_' + name)).open('rb') as f:
            head = f.read(200)
        match = re.match(rb'^[^=]*= \[\]; count = ([0-9]+)', head)
        if not match:
            raise ValueError(f'unexpected definition header for {name}: {head}')
        starts[int(match[1])] = name
    batches, owner = [], None
    for low, high in zip(cuts, cuts[1:]):
        owner = starts.get(low, owner)
        if owner is None:
            raise ValueError(f'no crate owns {low}')
        batches.append((low, high, owner))
    log('MIR', len(batches), 'batches,', cuts[-1], 'items')
    builder.each('MIR', [task for task in batches if not (builder.src / f'Mir{task[0]}.antt').exists()],
                 lambda task, room: compile_batch(builder, task, room))
    labels = [f'Mir{low}' for low in cuts[:-1]]
    diagnostics(builder, labels)

    def search(lo, hi):
        mid = (lo + hi) // 2
        if lo == mid:
            return labels[lo]
        return f'(elim (id < {cuts[mid]}) [ true ↦ {search(lo, mid)} | false ↦ {search(mid, hi)} ])'

    builder.step('BuiltIn', 'List (List ℕ × ℕ)', 'built_in_traits Every', ['Every'])
    builder.step('Definers', 'List (ℕ × ℕ)', 'definers Every', ['Every'])
    main = int(read(builder.evaluate('Main', 'ℕ', 'main_id Every', ['Every'])))
    term = f'program_of {LIMITS} BuiltIn Definers {main} (λ id. {search(0, len(labels))})'
    builder.define('Whole', 'Source', term, ['BuiltIn', 'Definers', *labels])
    log('main id', main)


def check_missing(builder, check_lists=True):
    ids = re.findall(r'^function_item \(callee ([0-9]+) ', read(builder.work / 'stubs'), re.M)
    builder.imports = (ROOT / 'reference/stage0/imports').read_bytes()
    output = builder.evaluate('Uncompiled', 'List (List ℕ)', f'paths_of Every ({terms(ids)})', ['Every'])
    unresolved = set()
    for item in output.read_bytes().replace(b'\n', b'').split(b']'):
        numbers = [int(s.lstrip(b'(')) for s in item.split() if s.lstrip(b'(').isdigit()]
        if numbers:
            unresolved.add(bytes(numbers).decode())
    put(builder.work / 'uncompiled', ''.join(path + '\n' for path in sorted(unresolved)))
    log(len(unresolved), 'distinct paths of uncompiled functions')
    if not check_lists and unresolved:
        raise ValueError('uncompiled paths in test build')
    for expected, observed in (('skipped', 'skipped.paths'), ('uncompiled', 'uncompiled')):
        allowed = Counter(read(ROOT / 'bootstrap' / expected).splitlines()) if check_lists else Counter()
        excess = Counter(read(builder.work / observed).splitlines()) - allowed
        if excess:
            raise RuntimeError(f'unlisted {expected}: {excess.most_common(20)}')

