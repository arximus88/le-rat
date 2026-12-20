"""Give a copy of a stage0 test object the symbol names used by self-hosted Rattle.

This exercises the two readers on small fixtures without requiring stage 2.
Only section metadata changes. The entire reference code and data stay intact.
"""
from __future__ import annotations
from pathlib import Path
import re
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sources import read, put
from symbols import CALLS, compiled_layout
from winlink import ELFFile, reference_layout


def root_id(name):
    # compiler/base/src/item.rt, ItemId::root
    value = 0xcbf29ce484222325
    for byte in name.encode() + b'\xff':
        value = ((value ^ byte) * 0x100000001b3) & 0xffffffffffffffff
    return str(value)


def create(folder):
    src = folder / 'program.elf'
    target = folder / 'symbols.link'
    layout = folder / 'layout.tsv'
    program = bytearray(src.read_bytes())
    with src.open('rb') as stream:
        elf = ELFFile(stream)
        entry = elf['e_entry']
        _, code, rw = list(elf.iter_segments('PT_LOAD'))
        text_start, text_size = code['p_vaddr'], code['p_memsz']
        data_start, data_size = rw['p_vaddr'], rw['p_memsz']
    original = reference_layout(layout, entry)
    if original.local_size != 0:
        raise ValueError('only small fixtures with no TLS use this test')
    strings, symbols = bytearray(1), bytearray(24)
    sections = [bytes(64)]
    def intern(s):
        n = len(strings)
        strings.extend(s.encode() + b'\0')
        return n
    def section(name, kind, flags, addr, offset, size, link=0, info=0, align=1, stride=0):
        sections.append(struct.pack('<IIQQQQIIQQ', intern(name), kind, flags, addr, offset,
                                    size, link, info, align, stride))
    def symbol(name, start, size, code):
        symbols.extend(struct.pack('<IBBHQQ', intern(name), 18 if code else 17, 0,
                                   1 if code else 2, start, size))
    names = ['report', *re.findall(r'^\s*\("([^"]+)",\s*\d+,', read(CALLS), re.M)]
    calls = {root_id(name): '_' + name for name in names}
    for line in read(layout).splitlines():
        start, size, kind, item = line.split('\t', 3)
        if not int(size):
            continue
        if item == 'static_item 2001':
            name = '_input_bounds'
        elif item.startswith('routine_item (R.SystemCall '):
            name = calls[item.split(' ')[-1][:-1]]
        elif item.startswith('routine_item R.'):
            name = re.sub('([A-Z])', r'_\1', item.split('.')[-1]).lower()
        elif kind == 'code':
            name = 'fixture_' + start
        else:
            continue
        symbol(name, int(start), int(size), kind == 'code')
    section('.text', 1, 6, text_start, text_start, text_size)
    section('.bss', 8, 3, data_start, len(program), data_size)
    section('.bss.thread', 8, 3, data_start + data_size, len(program), 0)
    section('.symtab', 2, 0, 0, len(program), len(symbols), 5, 1, 8, 24)
    program.extend(symbols)
    section('.strtab', 3, 0, 0, len(program), len(strings) + len(b'.strtab\0'))
    program.extend(strings)
    program.extend(bytes(-len(program) % 8))
    struct.pack_into('<Q', program, 40, len(program))
    struct.pack_into('<HHH', program, 58, 64, len(sections), 5)
    put(target, program + b''.join(sections))
    actual = compiled_layout(target, entry)
    def signature(layout):
        return (layout.boot, layout.bounds, layout.spawn,
                sorted((at, size) for at, size, _ in layout.functions))
    if signature(actual) != signature(original):
        raise RuntimeError('compiled and reference symbol readers disagree')
    return target


if __name__ == '__main__':
    for arg in sys.argv[1:]:
        print(create(Path(arg)))

