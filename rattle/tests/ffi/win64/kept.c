// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// C side of `kept.rt`: it calls the exports the way Windows code does, and tells what they changed.
#include <stdint.h>
#include <stdio.h>
#define MS __attribute__((ms_abi))

// In `win.c`.
uint64_t check_preserved(void *fn, uint64_t arg, double first);

MS double r_f8(double);
MS double r_f3(double);
MS double r_cmp(double);
MS uint64_t r_floaty(double, double, double, double);
MS uint64_t r_calls_sysv(uint64_t);
MS double r_vfloat(double, double, double, double, double, double);

// A System V function that destroys xmm6 to xmm14.
uint64_t sysv_clobber(uint64_t x) {
    __asm__ volatile("movq %0, %%xmm6\n movq %0, %%xmm7\n movq %0, %%xmm8\n movq %0, %%xmm9\n movq %0, %%xmm10\n"
                     "movq %0, %%xmm11\n movq %0, %%xmm12\n movq %0, %%xmm13\n movq %0, %%xmm14\n"
                     :: "r"(x) : "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14");
    return x + 1;
}

uint64_t kept_by(int which) {
    switch (which) {
        case 0: return check_preserved((void *)r_f8, 1, 1.0);
        case 1: return check_preserved((void *)r_f3, 1, 1.0);
        case 2: return check_preserved((void *)r_cmp, 1, 1.0);
        case 3: return check_preserved((void *)r_floaty, 1, 1.0);
        case 4: return check_preserved((void *)r_calls_sysv, 1, 1.0);
        default: return check_preserved((void *)r_vfloat, 1, 1.0);
    }
}

// The results are right too.
uint64_t call_kept_exports(void) {
    int bad = 0;
    if (r_f8(1.0) != 8 * 1.0 + 28) { printf("C: r_f8 is wrong\n"); bad++; }
    if (r_f3(2.5) != 5.0) { printf("C: r_f3 is wrong\n"); bad++; }
    if (r_cmp(2.0) != -2.0 || r_cmp(5.0) != 5.0) { printf("C: r_cmp is wrong\n"); bad++; }
    if (r_calls_sysv(41) != 43) { printf("C: r_calls_sysv is wrong\n"); bad++; }
    if (r_vfloat(1, 2, 3, 4, 5, 6) != 21.0) { printf("C: r_vfloat is wrong\n"); bad++; }
    return bad;
}
