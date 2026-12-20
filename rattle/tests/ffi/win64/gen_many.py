# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0

# Writes many.c and many.rt: a function of 262 parameters, in both directions, so that a position counter that is too narrow would put the later parameters in one place.
# Run `python3 gen_many.py` in this folder: it writes the files again, byte for byte, and `git diff` shows nothing.
import os
HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, 'src') if os.path.isdir(os.path.join(HERE, 'src')) else HERE


def header(script):
    return ['// Copyright 2026 Open Rattle contributors', '// SPDX-License-Identifier: Apache-2.0', '',
            '// Written by %s. In this folder, `python3 %s` writes it again.' % (script, script), '']


N = 262
names = ['a%d' % i for i in range(N)]
# Each parameter has a place in the weighted sum: a position that is wrong gives a different sum.
weights = {0: 1, 1: 10, 255: 100, 256: 1000, 257: 10000, 261: 100000}
want = sum(w * i for i, w in weights.items())
expr_c = ' + '.join('%d * a%d' % (w, i) for i, w in weights.items())
expr_r = expr_c
c = header('gen_many.py') + ['#include <stdint.h>', '#define MS __attribute__((ms_abi))', '']
c.append('MS uint64_t many(' + ', '.join('uint64_t a%d' % i for i in range(N)) + ') { return ' + expr_c + '; }')
c.append('MS uint64_t r_many(' + ', '.join('uint64_t a%d' % i for i in range(N)) + ');')
c.append('uint64_t call_r_many(void) { return r_many(' + ', '.join(str(i) for i in range(N)) + '); }')
r = header('gen_many.py') + ['// A function of 262 parameters, both ways.', '']
r.append('unsafe extern "win64" { safe fn many(' + ', '.join('a%d: u64' % i for i in range(N)) + ') -> u64; }')
r.append('unsafe extern "C" { safe fn call_r_many() -> u64; }')
r.append('#[unsafe(no_mangle)]')
r.append('pub extern "win64" fn r_many(' + ', '.join('a%d: u64' % i for i in range(N)) + ') -> u64 { ' + expr_r + ' }')
r.append('')
r.append('pub fn run(failures: &mut u32) {')
r.append('    let got = many(' + ', '.join(str(i) for i in range(N)) + ');')
r.append('    if got != %d {' % want)
r.append('        println!("Rattle: many: found {}, wanted %d", got);' % want)
r.append('        *failures += 1;')
r.append('    }')
r.append('    let back = call_r_many();')
r.append('    if back != %d {' % want)
r.append('        println!("Rattle: r_many: found {}, wanted %d", back);' % want)
r.append('        *failures += 1;')
r.append('    }')
r.append('}')
open(os.path.join(HERE, 'many.c'), 'w', newline='\n').write('\n'.join(c) + '\n')
open(os.path.join(SRC, 'many.rt'), 'w', newline='\n').write('\n'.join(r) + '\n')
