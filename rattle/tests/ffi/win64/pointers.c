// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// Pointers to functions that follow Microsoft's x64 convention: C calls the ones that Rattle gives, and gives
// some for Rattle to call.
#include <stdint.h>
#include <stdio.h>

#define MS __attribute__((ms_abi))

typedef struct { uint64_t a, b, c; } P24;
typedef struct { uint8_t a, b, c; } P3;
typedef struct { uint64_t a, b; } P16;

// Rattle's side.
MS uint64_t p_six(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
MS double p_floats(double, uint64_t, float, uint64_t, double, uint64_t, float);
MS P24 p_make24(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
MS P3 p_make3(uint64_t);
MS uint64_t p_take16(P16, uint64_t, P24, uint64_t);

typedef MS uint64_t (*SixFn)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
typedef MS double (*FloatsFn)(double, uint64_t, float, uint64_t, double, uint64_t, float);
typedef MS P24 (*Make24Fn)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
typedef MS P3 (*Make3Fn)(uint64_t);
typedef MS uint64_t (*Take16Fn)(P16, uint64_t, P24, uint64_t);
typedef MS uint64_t (*OneFn)(uint64_t);

// Rattle gives a function to these, which call it.
MS uint64_t call_six(SixFn f, uint64_t x) { return f(x, x + 1, x + 2, x + 3, x + 4, x + 5); }
MS double call_floats(FloatsFn f) { return f(1.5, 2, 3.5f, 4, 5.5, 6, 7.5f); }
MS uint64_t call_make24(Make24Fn f) {
    P24 r = f(1, 2, 3, 4, 5);
    return r.a + 10 * r.b + 100 * r.c;
}
MS uint64_t call_make3(Make3Fn f) {
    P3 r = f(7);
    return r.a + 10 * r.b + 100 * r.c;
}
MS uint64_t call_take16(Take16Fn f) { return f((P16){1, 2}, 3, (P24){4, 5, 6}, 7); }
MS uint64_t call_table(OneFn *table, uint64_t count, uint64_t x) {
    uint64_t sum = 0;
    for (uint64_t i = 0; i < count; i++) sum += table[i](x + i);
    return sum;
}

typedef struct {
    OneFn first;
    SixFn second;
} Ops;
MS uint64_t call_ops(const Ops *ops) { return ops->first(1) + ops->second(1, 2, 3, 4, 5, 6); }

// C's functions, which Rattle gets as values and calls.
MS static uint64_t c_six(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f) {
    return a + 10 * b + 100 * c + 1000 * d + 10000 * e + 100000 * f;
}
MS static uint64_t c_one(uint64_t a) { return a * 2; }
MS static uint64_t c_two(uint64_t a) { return a * 3; }
MS static uint64_t c_three(uint64_t a) { return a * 5; }
MS static double c_floats(double a, uint64_t b, float c, uint64_t d, double e, uint64_t f, float g) {
    return a + b * 10 + c * 100 + d * 1000 + e * 10000 + f * 100000 + g * 1000000;
}
MS static P24 c_make24(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e) {
    return (P24){a + b, c + d, e};
}
MS static P3 c_make3(uint64_t a) { return (P3){a, a + 1, a + 2}; }
MS static uint64_t c_take16(P16 a, uint64_t b, P24 c, uint64_t d) {
    return a.a + 10 * a.b + 100 * b + 1000 * c.a + 10000 * c.b + 100000 * c.c + 1000000 * d;
}

MS SixFn get_six(void) { return c_six; }
MS FloatsFn get_floats(void) { return c_floats; }
MS Make24Fn get_make24(void) { return c_make24; }
MS Make3Fn get_make3(void) { return c_make3; }
MS Take16Fn get_take16(void) { return c_take16; }

static OneFn table[3] = {c_one, c_two, c_three};
MS const OneFn *get_table(void) { return table; }

static Ops ops = {c_one, c_six};
MS const Ops *get_ops(void) { return &ops; }

// Calls a function of Rattle's from C, with Rattle's own pointer to C's function between.
MS uint64_t call_one(OneFn f, uint64_t x) { return f(x); }

static int failures;

static void expect(const char *name, double found, double wanted) {
    if (found != wanted) {
        printf("C: %s: found %g, wanted %g\n", name, found, wanted);
        failures++;
    }
}

MS SixFn p_get_six(void);
MS OneFn p_get_one(void);

uint64_t call_pointers(void) {
    failures = 0;
    expect("call_six", call_six(p_six, 1), 1 + 20 + 300 + 4000 + 50000 + 600000);
    expect("call_floats", call_floats(p_floats), 1.5 + 20 + 350 + 4000 + 55000 + 600000 + 7500000);
    expect("call_make24", call_make24(p_make24), 3 + 10 * 7 + 100 * 5);
    expect("call_make3", call_make3(p_make3), 7 + 80 + 900);
    expect("call_take16", call_take16(p_take16), 1 + 20 + 300 + 4000 + 50000 + 600000 + 7000000);
    expect("get_one from Rattle", p_get_one()(4), 5);
    expect("get_six from Rattle", p_get_six()(1, 2, 3, 4, 5, 6), 654321);
    return failures;
}
