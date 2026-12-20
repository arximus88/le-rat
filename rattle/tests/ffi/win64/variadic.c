// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// Functions with a variable number of arguments, as Microsoft's convention has them: the callee reads
// each argument from the home area of its position, where a float is in the integer register of that position.
#include <stdint.h>
#define MS __attribute__((ms_abi))

MS double vsum(int n, ...) {
    __builtin_ms_va_list ap;
    __builtin_ms_va_start(ap, n);
    double s = 0;
    for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, double) * (i + 1);
    __builtin_ms_va_end(ap);
    return s;
}

MS uint64_t vsumi(int n, ...) {
    __builtin_ms_va_list ap;
    __builtin_ms_va_start(ap, n);
    uint64_t s = 0;
    for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, uint64_t) * (i + 1);
    __builtin_ms_va_end(ap);
    return s;
}

// The first argument is a float, in position 0, and the count is behind it.
MS double vsum_after_float(double first, int n, ...) {
    __builtin_ms_va_list ap;
    __builtin_ms_va_start(ap, n);
    double s = first;
    for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, double) * (i + 1);
    __builtin_ms_va_end(ap);
    return s;
}
