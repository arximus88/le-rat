# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0

# Writes sizes.c and sizes.rt: a by-value struct of each size from 1 to 24 bytes, taken and returned, in both directions.
# Run `python3 gen_sizes.py` in this folder: it writes the files again, byte for byte, and `git diff` shows nothing.
import os
HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, 'src') if os.path.isdir(os.path.join(HERE, 'src')) else HERE


def header(script):
    return ['// Copyright 2026 Open Rattle contributors', '// SPDX-License-Identifier: Apache-2.0', '',
            '// Written by %s. In this folder, `python3 %s` writes it again.' % (script, script), '']


N = range(1, 25)
c = header('gen_sizes.py') + ['#include <stdint.h>', '#include <stdio.h>', '#define MS __attribute__((ms_abi))', '']
for n in N:
    c.append(f'typedef struct {{ uint8_t b[{n}]; }} B{n};')
    c.append(f'MS uint64_t take_b{n}(B{n} s) {{ uint64_t sum = 0; for (int i = 0; i < {n}; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }}')
    c.append(f'MS B{n} make_b{n}(uint64_t seed) {{ B{n} s; for (int i = 0; i < {n}; i++) s.b[i] = seed + 3 * i; return s; }}')
    c.append(f'MS uint64_t r_take_b{n}(B{n});')
    c.append(f'MS B{n} r_make_b{n}(uint64_t);')
c += ['', 'static int failures;', '',
      'static void expect(const char *name, int size, uint64_t found, uint64_t wanted) {',
      '    if (found != wanted) { printf("C: %s of %d bytes: found %llu, wanted %llu\\n", name, size, (unsigned long long)found, (unsigned long long)wanted); failures++; }',
      '}', '',
      '// A copy that lies at the end of a page: a callee that reads past the value would fault.',
      '#include <sys/mman.h>', '',
      'uint64_t call_sizes(void) {',
      '    failures = 0;',
      '    uint8_t *page = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);',
      '    mprotect(page + 4096, 4096, PROT_NONE);']
for n in N:
    c.append(f'    {{ B{n} s; for (int i = 0; i < {n}; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < {n}; i++) want += s.b[i] * (uint64_t)(i + 1);')
    c.append(f'      expect("r_take_b", {n}, r_take_b{n}(s), want);')
    c.append(f'      B{n} t = r_make_b{n}(11); uint64_t got = 0; for (int i = 0; i < {n}; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < {n}; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);')
    c.append(f'      expect("r_make_b", {n}, got, want2); }}')
c.append('    uint8_t *end = page + 4096;')
for n in N:
    if n in (1, 2, 4, 8):
        continue
    c.append(f'    {{ uint8_t *p = end - {n}; uint64_t want = 0; for (int i = 0; i < {n}; i++) {{ p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }}')
    c.append(f'      expect("r_take_b at the end of a page", {n}, ((MS uint64_t (*)(void *))r_take_b{n})(p), want);')
    c.append(f'      void *back = ((MS void *(*)(void *, uint64_t))r_make_b{n})(p, 11);')
    c.append(f'      expect("r_make_b returns its hidden argument", {n}, (uint64_t)back, (uint64_t)p);')
    c.append(f'      uint64_t got = 0, want2 = 0; for (int i = 0; i < {n}; i++) {{ got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }}')
    c.append(f'      expect("r_make_b at the end of a page", {n}, got, want2); }}')
c += ['    munmap(page, 8192);', '    return failures;', '}']
open(os.path.join(HERE, 'sizes.c'), 'w', newline='\n').write('\n'.join(c) + '\n')

r = header('gen_sizes.py') + ['// Structs of each size from 1 to 24 bytes, by value, in both directions.', '',
     'pub fn run(failures: &mut u32) {']
for n in N:
    r.append(f'    {{')
    r.append(f'        let mut s = B{n} {{ b: [0; {n}] }};')
    r.append(f'        let mut want = 0u64;')
    r.append(f'        let mut i = 0;')
    r.append(f'        while i < {n} {{ s.b[i] = (7 + 5 * i) as u8; want += s.b[i] as u64 * (i as u64 + 1); i += 1; }}')
    r.append(f'        if take_b{n}(s) != want {{ println!("Rattle: take_b of {n} bytes: wrong"); *failures += 1; }}')
    r.append(f'        let t = make_b{n}(11);')
    r.append(f'        let (mut got, mut want2, mut j) = (0u64, 0u64, 0);')
    r.append(f'        while j < {n} {{ got += t.b[j] as u64 * (j as u64 + 1); want2 += ((11 + 3 * j) as u8) as u64 * (j as u64 + 1); j += 1; }}')
    r.append(f'        if got != want2 {{ println!("Rattle: make_b of {n} bytes: wrong"); *failures += 1; }}')
    r.append(f'    }}')
r.append('}')
r.append('')
for n in N:
    r.append('#[repr(C)]\n#[derive(Clone, Copy)]\npub struct B%d { pub b: [u8; %d] }' % (n, n))
r.append('')
r.append('unsafe extern "win64" {')
for n in N:
    r.append(f'    safe fn take_b{n}(s: B{n}) -> u64;')
    r.append(f'    safe fn make_b{n}(seed: u64) -> B{n};')
r.append('}')
r.append('')
for n in N:
    r.append(f'#[unsafe(no_mangle)]\npub extern "win64" fn r_take_b{n}(s: B{n}) -> u64 {{ let mut sum = 0u64; let mut i = 0; while i < {n} {{ sum += s.b[i] as u64 * (i as u64 + 1); i += 1; }} sum }}')
    r.append(f'#[unsafe(no_mangle)]\npub extern "win64" fn r_make_b{n}(seed: u64) -> B{n} {{ let mut s = B{n} {{ b: [0; {n}] }}; let mut i = 0; while i < {n} {{ s.b[i] = (seed + 3 * i as u64) as u8; i += 1; }} s }}')
open(os.path.join(SRC, 'sizes.rt'), 'w', newline='\n').write('\n'.join(r) + '\n')
