"""Smoke-test the native link-time ABI with the isolated AnTT test DLL.

The ELF table fixture matches compiler/backend/abi/ffi/hosted/src/table.rt
(Copyright 2026 Anthropic PBC, SPDX-License-Identifier: Apache-2.0). It is
only input for the linker. All executed binaries are native Windows PE.
"""
from pathlib import Path
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sources import HERE, put, read
from symbols import LIBC, foreign_entries, link_table
from vc import assemble, invoke
from elftools.elf.elffile import ELFFile
from winlink import pefile, lower, Layout, Section, Coff
from iced_x86 import Decoder, Mnemonic

SYNTH = HERE / 'build/facade/synthetic'


def table_bytes(names):
    names = sorted(set(names))
    strings, table = bytearray(b'\0'), bytearray()
    sections, symbols, relocations = [bytes(64)], bytearray(24), bytearray()

    def string(s):
        at = len(strings)
        strings.extend(s.encode() + b'\0')
        return at

    def symbol(name, info, owner):
        k = len(symbols) // 24
        symbols.extend(struct.pack('<IBBHQQ', string(name), info, 0, owner, 0, 0))
        return k

    symbol('', 3, 1)
    symbol('main', 18, 1)
    # first_code(false), jump_into_program() and the unfilled target word
    table.extend(bytes.fromhex('48 8D 5E F8 48 8D 05 05 00 00 00 48 03 00 FF E0') + bytes(8))
    for name in names:
        table += b'\xf4' + name.encode() + b'\0'
        index = symbol(name, 16, 0)
        relocations.extend(struct.pack('<QQq', len(table) + 2, index << 32 | 9, -4))
        table += b'\xff\x25' + bytes(4)
    body = bytearray(64)

    def section(name, kind, flags, data, link=0, info=0, entry=0):
        idx = string(name)
        sections.append(struct.pack('<IIQQQQIIQQ', idx, kind, flags, 0, len(body), len(data),
                                    link, info, 1, entry))
        body.extend(data)

    section('.rattle.imports', 1, 6, table)
    section('.rela.rattle.imports', 4, 0, relocations, 3, 1, 24)
    section('.symtab', 2, 0, symbols, 5, 2, 24)
    section('.note.GNU-stack', 1, 0, b'')
    section('.strtab', 3, 0, strings)
    body.extend(bytes(-len(body) % 8))
    body[:64] = struct.pack('<16sHHIQQQIHHHHHH', b'\x7fELF\x02\x01\x01', 1, 62, 1,
                            0, 0, len(body), 0, 64, 56, 0, 64, len(sections), 5)
    return body + b''.join(sections)


class TestHosted(unittest.TestCase):
    def test_table(self):
        names = ['rattle_shim_hello_test_8029e1', *LIBC]
        with tempfile.TemporaryDirectory(dir=HERE / 'build') as t:
            obj, linked = Path(t) / 'sample.imports', Path(t) / 'sample.table'
            put(obj, table_bytes(names))
            self.assertEqual(link_table(obj, linked), sorted(names))
            with linked.open('rb') as stream:
                file = ELFFile(stream)
                mapped = foreign_entries(file, 0x100000)
                self.assertEqual(sorted(mapped), sorted(names))
                self.assertEqual(len(set(mapped.values())), len(names))

    @unittest.skipUnless((SYNTH / 'facade.json').exists(), 'build_facade.py dll needed')
    def test_native_imports(self):
        exports = read(SYNTH / 'exports.txt').splitlines()
        names = [next(s for s in exports if fragment in s)
                 for fragment in ('_3anew_5fpath_', '_3apush_5fname_', '_3aPath_3a_3adrop_')]
        self.assertEqual(len(exports), json.loads(read(SYNTH / 'facade.json'))['exports'])
        with tempfile.TemporaryDirectory(dir=HERE / 'build') as t:
            out = Path(t)
            # Make a SysV caller on a native Win64 stack. MSVC supplies the
            # import thunks, exactly as it does for a linked compiler.
            put(out / 'probe.asm', f"""option casemap:none
EXTERN {names[0]}:NEAR
EXTERN {names[1]}:NEAR
EXTERN {names[2]}:NEAR
PUBLIC main
.const
word_data BYTE 'Rattle'
.code
main PROC
    push rdi
    push rsi
    sub rsp, 56
    call {names[0]}
    test rax, rax
    jz bad
    mov [rsp+32], rax
    lea rdi, [rsp+32]
    lea rsi, word_data
    mov edx, 6
    call {names[1]}
    lea rdi, [rsp+32]
    call {names[2]}
    xor eax, eax
    jmp done
bad:
    mov eax, 1
done:
    add rsp, 56
    pop rsi
    pop rdi
    ret
main ENDP
END
""")
            put(out / 'crt.c', '#pragma comment(lib, "libcmt.lib")\n#pragma comment(lib, "oldnames.lib")\n')
            assemble(out / 'probe.asm', out / 'probe.obj')
            invoke(out, 'cl', '/MT', '/c', 'crt.c')
            invoke(out, 'link', '/subsystem:console', '/Brepro', '/out:probe.exe', 'probe.obj', 'crt.obj',
                   SYNTH / 'rattle_antt.dll.lib', 'kernel32.lib')
            shutil.copyfile(SYNTH / 'rattle_antt.dll', out / 'rattle_antt.dll')
            with pefile.PE(str(out / 'probe.exe')) as exe:
                imports = {i.dll.lower(): {s.name.decode('ascii') for s in i.imports if s.name}
                           for i in exe.DIRECTORY_ENTRY_IMPORT}
                self.assertEqual(imports[b'rattle_antt.dll'], set(names))
            subprocess.run([out / 'probe.exe'], cwd=out, timeout=10, check=True)


if __name__ == '__main__':
    unittest.main()

