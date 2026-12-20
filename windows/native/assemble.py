"""Windows equivalent of bootstrap/assemble.sh for the reference backend.
Copyright 2026 Anthropic PBC
SPDX-License-Identifier: Apache-2.0
"""
from __future__ import annotations
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
import re
import struct
import subprocess

from sources import ANTT, ROOT, STAGE1, WORK, read, put
from stage0 import Build, ENV, STEP_LIMIT, log, terms
from translate import check_missing

FRAG = re.compile(r'(?:needs|code|stub|missing|constant|data|zeros|local) [^";]*[^"; ]')
BATCH = 300
BATCH_BYTES = 300000
SECTIONS = ['constant', 'code', 'data', 'zeros', 'local']


def survey(builder, label, term, deps=(), room=0):
    path = builder.evaluate(label, 'List String', term, deps, room)
    lines = FRAG.findall(read(path))
    put(path.with_name(label + '.lines'), ''.join(s + '\n' for s in lines))
    return lines


def survey_batch(builder, task, room):
    label, items = task
    return survey(builder, label, 'survey Whole [ ' + ','.join(items) + ' ]', ['Whole'], room)


def suffix(n):
    if n >= 26 * 26:
        raise ValueError('too many survey batches')
    return chr(n // 26 + 97) + chr(n % 26 + 97)


@dataclass
class Item:
    kind: str
    key: int
    size: int
    alignment: int
    pointers: int
    symbol: str
    offset: int = 0

    @classmethod
    def parse(cls, line):
        kind, key, size, align, pointers, symbol = line.split(' ', 5)
        return cls(kind, int(key), int(size), int(align), int(pointers), symbol)

    @property
    def slot(self):
        return max(16, ((self.size + self.alignment + 14) // 16) * 16)


def discover(builder):
    work = builder.work
    seeds = survey(builder, 'SurveyRuntime', 'survey_runtime')
    seeds += survey(builder, 'SurveyMain', 'first_need Whole', ['Whole'])
    seeds += ['needs static_item ' + line for line in read(work / 'statics').splitlines()]
    done, items = set(), set()
    turn = 1000
    # The grouping is deterministic so the work can also resume with a different job count.
    while True:
        items.update(s for s in seeds if not s.startswith('needs '))
        needed = sorted({s[6:] for s in seeds if s.startswith('needs ')} - done)
        if not needed:
            break
        done.update(needed)
        log('survey', turn, len(needed), 'new items,', len(done), 'total')
        width = max(40, min(BATCH, (len(needed) + 3) // 4))
        tasks = [(f'Survey_{turn}_{suffix(i // width)}', tuple(needed[i:i+width]))
                 for i in range(0, len(needed), width)]
        builder.each('survey', tasks, lambda task, room: survey_batch(builder, task, room))
        seeds = []
        for label, _ in tasks:
            seeds.extend(read(work / (label + '.lines')).splitlines())
        turn += 1
    lines = sorted(sorted(items), key=lambda line: int(line.split(' ', 2)[1]))
    put(work / 'items', ''.join(line + '\n' for line in lines))
    result = [Item.parse(line) for line in lines]
    if not result or len({it.key for it in result}) != len(result):
        raise RuntimeError('no items or repeated item hashes')
    missing = [it.symbol for it in result if it.kind == 'missing']
    if missing:
        raise RuntimeError(f'missing MIR or layout for {missing[:20]}')
    stubs = [it.symbol for it in result if it.kind == 'stub']
    put(work / 'stubs', ''.join(it + '\n' for it in stubs))
    log('survey result', len(result), 'items and', len(stubs), 'stubbed functions')
    return result


def pages(size):
    return (size // 4096 + 1) * 4096


def entries(values, lo, hi):
    if lo == hi:
        return 'no_entries'
    mid = (lo + hi - 1) // 2
    it = values[mid]
    left = entries(values, lo, mid)
    right = entries(values, mid + 1, hi)
    return f'(entry {left} {it.key} (at ({it.symbol}) {it.offset}) {right})'


def batches(groups, lo, hi):
    if lo + 1 == hi:
        return groups[lo][2]
    mid = (lo + hi) // 2
    left = batches(groups, lo, mid)
    right = batches(groups, mid, hi)
    key, start, _ = groups[mid]
    return f'(split {left} {key} {start} {right})'


def layout(builder, items):
    sections = defaultdict(list)
    sizes = defaultdict(int)
    pointers = 0
    names = []
    for it in items:
        kind = 'code' if it.kind == 'stub' else it.kind
        if kind not in SECTIONS:
            raise ValueError('unknown item kind ' + kind)
        sections[kind].append(it)
        sizes[kind] += it.slot
        pointers += it.pointers * 24
    hints = []
    begin = 4096 + pages(pointers)
    for kind in SECTIONS:
        if kind == 'local':
            begin += 4096
        group = sections[kind]
        cursor = begin
        i = 0
        groups = []
        while i < len(group) or not groups:
            first, start, count = i, cursor, 0
            while i < len(group) and i - first < BATCH and cursor - start < BATCH_BYTES:
                it = group[i]
                it.offset = (cursor + it.alignment - 1) // it.alignment * it.alignment
                cursor += it.slot
                count += it.pointers * 24
                i += 1
            name = f'Entries{len(names) + 1}'
            names.append(name)
            tree = entries(group, first, i)
            put(builder.work / name, tree + '\n')
            builder.define(name, 'Entries', tree)
            batch = ('(batch (record { start = ' + str(start) + '; end = ' + str(cursor)
                     + '; pointers = ' + str(count) + '; entries = λ _. ' + name + ' }))')
            groups.append((group[first].key if first < len(group) else 0, start, batch))
        assert cursor == begin + sizes[kind]
        hints.append(batches(groups, 0, len(groups)))
        begin += pages(sizes[kind])
    fields = ('rodata', 'text', 'variables', 'bss', 'locals')
    size_text = '; '.join(f'{f} = {sizes[s]}' for f, s in zip(fields, SECTIONS))
    dir_text = '; '.join(f'{f} = {tree}' for f, tree in zip(fields, hints))
    term = 'record { sizes = record { pointers = ' + str(pointers) + '; ' + size_text + ' }; ' + dir_text + ' }'
    put(builder.work / 'Layout', term + '\n')
    builder.define('Layout', 'Hints', term, sorted(names))
    builder.define('Statics', 'List ℕ', terms(read(builder.work / 'statics').splitlines()))
    put(builder.work / 'layout.tsv', ''.join(f'{it.offset}\t{it.size}\t{it.kind}\t{it.symbol}\n'
                                            for it in items))
    log('layout', len(names), 'batches, bytes', dict(sizes))


def proof(builder, name, data):
    put(builder.src / (name + '.antt'), data)
    if name not in builder.modules:
        with builder.lib.open('ab') as lib:
            lib.write(f'pub mod {name}\n'.encode())
        builder.modules.add(name)
    out = builder.work / (name + '.check.log')
    with out.open('wb') as stream:
        rc = subprocess.run([ANTT, 'check', '--step-limit', STEP_LIMIT, '--memory-limit', '256GiB',
                             f'src/{name}.antt'], cwd=builder.work, env=ENV,
                            stdout=stream, stderr=subprocess.STDOUT).returncode
    if rc or b'0 rejected, 0 with holes' not in out.read_bytes():
        raise RuntimeError(f'{name} proof failed: {read(out)[-1200:]}')
    log(read(out).strip().splitlines()[-1][:190])


def piece(builder, index, room):
    path = builder.evaluate(f'Piece{index}', 'Option (List ℕ)', f'piece Whole Statics Layout {index}',
                            ['Whole', 'Statics', 'Layout'], room)
    result = path.read_bytes().removesuffix(b'\n')
    if result == b'some []':
        data = b''
    else:
        sep = ' ∷ '.encode()
        tail = sep + b'[])'
        if not (result.startswith(b'some (') and result.endswith(tail)):
            raise ValueError(f'piece {index} has no value: {result[:60]}')
        words = result[6:-len(tail)].split(sep)
        if not all(w.isdigit() for w in words):
            raise ValueError(f'invalid word in piece {index}')
        data = struct.pack(f'<{len(words)}Q', *map(int, words))
    put(builder.work / 'binary' / str(index), data)


def assemble(builder):
    bootstrap = ROOT / 'bootstrap'
    builder.imports = (bootstrap / 'imports').read_bytes()
    items = discover(builder)
    layout(builder, items)
    proof(builder, 'Target', 'from Build.Whole use value as Whole\nfrom RattleLanguage.Target use x86_64\n'
          'from std.Path use refl, ◌≡◌\npub value : Whole.declarations.target ≡ x86_64\nvalue = refl\n')
    proof(builder, 'Compiled', (bootstrap / 'Compiled.antt').read_bytes())
    total = int(read(builder.evaluate('Count', 'ℕ', 'piece_count Layout', ['Layout'])))
    if total < 1:
        raise ValueError('no executable pieces')
    builder.each('code', range(total), lambda index, room: piece(builder, index, room))
    check_missing(builder, builder.work == WORK)
    made = builder.work / 'program.elf'
    with made.with_suffix('.tmp').open('wb') as dst:
        for index in range(total):
            dst.write((builder.work / 'binary' / str(index)).read_bytes())
    made.with_suffix('.tmp').replace(made)
    log('wrote intermediate', made, made.stat().st_size, 'bytes')

