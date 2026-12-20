"""Read Rattle's compiled symbol table and the optional AnTT import table."""
from __future__ import annotations
from pathlib import Path
import re
import struct
import sys
from sources import HERE, ROOT, put, read
sys.path.insert(0, str(HERE / 'build/deps'))
from elftools.elf.elffile import ELFFile
from iced_x86 import Decoder, Mnemonic, Register

RUNTIME = {
    '_start', '_overflow', '_map_pages', '_unmap_pages', '_spawn', '_wait',
    '_wake', '_panic', '_remap_pages', '_report', '_enter', '_adopt_thread',
    '_borrowed_size', '_end_thread', '_hosted_main', '_drop_locals',
}
CALLS = ROOT / 'compiler/backend/runtime/src/calls.rt'
LIBC = ('exit', 'mprotect', 'pthread_create', 'pthread_detach', 'pthread_getspecific',
        'pthread_key_create', 'pthread_self', 'pthread_setspecific')


def defined_symbols(elf):
    table = elf.get_section_by_name('.symtab')
    if table is None or table['sh_entsize'] != 24:
        raise ValueError('Rattle needs its complete ELF symbol table at link time')
    names = elf.get_section(table['sh_link']).data()
    for ident, info, _, section, address, size in struct.iter_unpack('<IBBHQQ', table.data()):
        if section == 0 or size == 0:
            continue
        stop = names.find(b'\0', ident)
        if stop < 0:
            raise ValueError('invalid ELF symbol name')
        yield names[ident:stop].decode('utf-8'), address, size, info & 15


def compiled_layout(source, entry, foreign=None):
    from winlink import Layout
    foreign = foreign or {}
    names = RUNTIME | {'_' + name for name in re.findall(r'^\s*\("([^"]+)",\s*\d+,', read(CALLS), re.M)}
    definitions = {}
    code, externals = [], {}
    with source.open('rb') as stream:
        elf = ELFFile(stream)
        tls = elf.get_section_by_name('.bss.thread')
        if tls is None:
            raise ValueError('expected the Rattle .bss.thread section')
        for name, addr, size, kind in defined_symbols(elf):
            if name in names and kind == 2:
                code.append((addr, size, name))
            elif name == '_input_bounds' and (size != 48 or kind != 1):
                raise ValueError('unexpected input bounds symbol')
            elif name in foreign and kind == 2:
                if name in externals:
                    raise ValueError('duplicate FFI symbol ' + name)
                externals[name] = (addr, size, foreign[name])
            elif name.startswith('rattle_shim_') or name in LIBC:
                raise ValueError('unexpected foreign definition: ' + name)
            elif name not in ('_input_bounds', '_settings'):
                continue
            if name in definitions:
                raise ValueError('two definitions of runtime symbol ' + name)
            definitions[name] = addr
        if definitions.get('_start') != entry:
            raise ValueError('compiled entry point does not match _start')
        if foreign and not externals:
            raise ValueError('hosted input lacks import stubs')
        start = tls['sh_addr']
        result = Layout(entry, definitions['_input_bounds'], definitions.get('_spawn'), code,
                        start, tls['sh_size'], externals)
    return result


def foreign_entries(image, address):
    """Validate the upstream hosted table and retain the original link distances.

    AnTT is only an import provider. An exported entry would additionally
    need the foreign-thread attachment code and cannot use this path.
    """
    section = image.get_section_by_name('.rattle.imports')
    if section is None:
        raise ValueError('missing hosted import table')
    data = section.data()
    header = Decoder(64, data, ip=0)
    argv, target = header.decode(), header.decode()
    if (argv.mnemonic != Mnemonic.LEA or argv.op0_register != Register.RBX
            or target.mnemonic != Mnemonic.LEA or target.op0_register != Register.RAX
            or not target.is_ip_rel_memory_operand):
        raise ValueError('hosted table has no main entry')
    p = target.ip_rel_memory_address + 8
    entries = {}
    while p < len(data):
        if data[p] != 0xf4:
            raise ValueError('only imports are supported in a hosted compiler')
        stop = data.index(b'\0', p + 1)
        name = data[p + 1:stop].decode('ascii')
        if (name not in LIBC and not re.fullmatch(r'rattle_shim_[a-zA-Z0-9_]+', name)) or name in entries:
            raise ValueError('unexpected or duplicate hosted import: ' + name)
        jump = stop + 1
        if data[jump:jump + 2] != b'\xff\x25' or jump + 6 > len(data):
            raise ValueError('malformed hosted import for ' + name)
        entries[name] = address - section['sh_addr'] - jump
        p = jump + 6
    if not set(LIBC) <= entries.keys() or not all(0 < n < 2**63 for n in entries.values()):
        raise ValueError('incomplete hosted import layout')
    return entries


def extract_program(joined, out):
    """The upstream hosted linker keeps the standalone program in full.
    Recover those bytes as link input, never executing the table or its ELF.
    """
    with joined.open('rb') as stream:
        image = ELFFile(stream)
        segments = list(image.iter_segments('PT_LOAD'))
        if len(segments) < 4 or [s['p_flags'] for s in segments[-3:]] != [4, 5, 6]:
            raise ValueError('not a joined Rattle compiler image')
        offset = segments[-3]['p_offset']
        external = foreign_entries(image, segments[-3]['p_vaddr'])
        stream.seek(offset)
        header = stream.read(64)
        if not header.startswith(b'\x7fELF\x02\x01'):
            raise ValueError('the embedded Rattle program header was not preserved')
        sym_sections = struct.unpack_from('<Q', header, 40)[0]
        size, count, last = struct.unpack_from('<HHH', header, 58)
        if size != 64 or last != count - 1 or count < 3:
            raise ValueError('invalid Rattle section table')
        stream.seek(offset + sym_sections + size * last + 24)
        start, length = struct.unpack('<QQ', stream.read(16))
        total = max(start + length, sym_sections + size * count)
        if offset + total > joined.stat().st_size:
            raise ValueError('truncated hosted Rattle program')
        stream.seek(offset)
        put(out, stream.read(total))
    return out, external


def import_names(path):
    with path.open('rb') as f:
        elf = ELFFile(f)
        tab = elf.get_section_by_name('.symtab')
        if tab is None or elf.get_section_by_name('.rattle.imports') is None:
            raise ValueError('not a Rattle import object')
        names = {s.name for s in tab.iter_symbols() if s.name and s['st_shndx'] == 'SHN_UNDEF'}
        if not set(LIBC) <= names:
            raise ValueError(f'missing C runtime declarations: {set(LIBC) - names}')
        return names


def link_table(imports, output):
    import subprocess
    workspace = ROOT.parent / 'antt'
    sysroot = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], cwd=workspace,
                                           text=True).strip())
    lld = sysroot / 'lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe'
    names = import_names(imports)
    subprocess.run([lld, '-flavor', 'gnu', '-shared', '--build-id=none', '-o',
                    output.resolve(), imports.resolve()], cwd=workspace, check=True)
    with output.open('rb') as stream:
        elf = ELFFile(stream)
        if elf['e_type'] != 'ET_DYN' or elf.get_section_by_name('.rattle.imports') is None:
            raise RuntimeError('lld did not preserve the Rattle import table')
        dynamic = elf.get_section_by_name('.dynsym')
        entries = {s.name for s in dynamic.iter_symbols() if s['st_shndx'] == 'SHN_UNDEF'}
        if not names <= entries:
            raise RuntimeError(f'lost table entries: {names - entries}')
    return sorted(names)

