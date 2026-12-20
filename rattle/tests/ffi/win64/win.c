// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// The C side of the win64 test. Every function here follows Microsoft's x64 calling convention (`ms_abi`), which gcc
// implements on Linux, and so has its arguments in rcx, rdx, r8 and r9 and 32 bytes of shadow space.
#include <stdint.h>
#include <stdio.h>

#define MS __attribute__((ms_abi))

typedef struct { uint8_t a; } S1;
typedef struct { uint16_t a; } S2;
typedef struct { uint8_t a, b, c; } S3;
typedef struct { uint32_t a; } S4;
typedef struct { uint32_t a, b; } S8;
typedef struct { uint64_t a, b; } S16;
typedef struct { uint64_t a, b, c; } S24;
typedef struct { double x, y; } D16;
typedef struct { float x, y; } F8;

// ---- Rattle calls these. Digits make a wrong or swapped argument show in the result. ----

MS uint64_t ints0(void) { return 7; }
MS uint64_t ints1(uint64_t a) { return a; }
MS uint64_t ints2(uint64_t a, uint64_t b) { return a + 10 * b; }
MS uint64_t ints3(uint64_t a, uint64_t b, uint64_t c) { return a + 10 * b + 100 * c; }
MS uint64_t ints4(uint64_t a, uint64_t b, uint64_t c, uint64_t d) { return a + 10 * b + 100 * c + 1000 * d; }
MS uint64_t ints5(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e) {
    return a + 10 * b + 100 * c + 1000 * d + 10000 * e;
}
MS uint64_t ints6(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f) {
    return a + 10 * b + 100 * c + 1000 * d + 10000 * e + 100000 * f;
}
MS uint64_t ints7(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f, uint64_t g) {
    return a + 10 * b + 100 * c + 1000 * d + 10000 * e + 100000 * f + 1000000 * g;
}
MS uint64_t ints8(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f, uint64_t g, uint64_t h) {
    return a + 10 * b + 100 * c + 1000 * d + 10000 * e + 100000 * f + 1000000 * g + 10000000 * h;
}

// Narrow arguments: the caller may leave anything above them.
MS int64_t narrow(int8_t a, uint8_t b, int16_t c, uint16_t d, int32_t e, uint32_t f, _Bool g) {
    return a + 2 * b + 3 * c + 4 * d + 5 * (int64_t)e + 6 * (int64_t)f + 7 * g;
}

// By position: a is rcx, b is xmm1, c is r8, d is xmm3, and the rest are on the stack.
MS double mixed(uint32_t a, double b, uint8_t c, float d, int64_t e, double f, int16_t g, double h) {
    return a + b * 10 + c * 100 + d * 1000 + e * 10000 + f * 100000 + g * 1000000 + h * 10000000;
}
MS double mixed2(uint64_t a, uint64_t b, uint64_t c, uint64_t d, float e, double f, float g) {
    return a + 10 * b + 100 * c + 1000 * d + e * 10000 + f * 100000 + g * 1000000;
}
MS float floats4(float a, float b, float c, float d) { return a + 10 * b + 100 * c + 1000 * d; }
MS double doubles8(double a, double b, double c, double d, double e, double f, double g, double h) {
    return a + 10 * b + 100 * c + 1000 * d + 10000 * e + 100000 * f + 1000000 * g + 10000000 * h;
}

// Structs of 1, 2, 4 or 8 bytes are passed as integers. Others are passed by the address of a copy.
MS uint64_t take_s1(S1 s) { return s.a; }
MS uint64_t take_s2(S2 s) { return s.a; }
MS uint64_t take_s3(S3 s) { return s.a + 10 * s.b + 100 * s.c; }
MS uint64_t take_s4(S4 s) { return s.a; }
MS uint64_t take_s8(S8 s) { return s.a + 10 * (uint64_t)s.b; }
MS uint64_t take_s16(S16 s) { return s.a + 10 * s.b; }
MS uint64_t take_s24(S24 s) { return s.a + 10 * s.b + 100 * s.c; }
MS double take_d16(D16 s) { return s.x + 10 * s.y; }
MS double take_f8(F8 s) { return s.x + 10 * s.y; }
// They take a register or a stack slot each, and a copy that is written to by the callee stays its own.
MS uint64_t take_many(uint64_t a, S3 s3, uint64_t b, S16 s16, uint64_t c, S8 s8, S24 s24, uint64_t d) {
    s16.a += 1000;
    return a + 10 * b + 100 * c + 1000 * d + s3.a * 10000 + s3.c * 100000 + s16.b * 1000000 + s8.b * 10000000 + s24.c * 100000000
           + (s16.a - 1000) * 1000000000ull;
}
MS uint64_t take_wide(uint64_t a, uint64_t b, uint64_t c, S16 s16, S16 other) {
    return a + 10 * b + 100 * c + 1000 * s16.a + 10000 * s16.b + 100000 * other.a + 1000000 * other.b;
}

MS S1 make_s1(uint64_t a) { return (S1){a}; }
MS S2 make_s2(uint64_t a) { return (S2){a}; }
MS S3 make_s3(uint64_t a, uint64_t b, uint64_t c) { return (S3){a, b, c}; }
MS S4 make_s4(uint64_t a) { return (S4){a}; }
MS S8 make_s8(uint64_t a, uint64_t b) { return (S8){a, b}; }
MS S16 make_s16(uint64_t a, uint64_t b) { return (S16){a, b}; }
MS S24 make_s24(uint64_t a, uint64_t b, uint64_t c) { return (S24){a, b, c}; }
MS D16 make_d16(double x, double y) { return (D16){x, y}; }
MS F8 make_f8(float x, float y) { return (F8){x, y}; }
// A result in memory, and arguments after its address.
MS S16 make_s16_late(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e) { return (S16){a + b + c, d + 10 * e}; }
MS _Bool is_even(uint64_t a) { return a % 2 == 0; }
MS uint8_t byte_of(uint64_t a) { return a; }
MS uint64_t total(const uint32_t *start, uintptr_t length) {
    uint64_t sum = 0;
    for (uintptr_t i = 0; i < length; i++) sum += start[i];
    return sum;
}

// A function that is allowed to change every register that Microsoft's convention lets it change, and does.
// It keeps the rest by the compiler's own prologue, since it says that it changes them too.
MS uint64_t clobber_everything(uint64_t x) {
    __asm__ volatile(
        "movabs $0xdeadbeefdeadbeef, %%rax\n mov %%rax, %%rcx\n mov %%rax, %%rdx\n mov %%rax, %%r8\n mov %%rax, %%r9\n"
        "mov %%rax, %%r10\n mov %%rax, %%r11\n mov %%rax, %%rbx\n mov %%rax, %%r12\n mov %%rax, %%r13\n"
        "mov %%rax, %%r14\n mov %%rax, %%r15\n mov %%rax, %%rdi\n mov %%rax, %%rsi\n"
        "movq %%rax, %%xmm0\n movq %%rax, %%xmm1\n movq %%rax, %%xmm2\n movq %%rax, %%xmm3\n movq %%rax, %%xmm4\n"
        "movq %%rax, %%xmm5\n movq %%rax, %%xmm6\n movq %%rax, %%xmm7\n movq %%rax, %%xmm8\n movq %%rax, %%xmm9\n"
        "movq %%rax, %%xmm10\n movq %%rax, %%xmm11\n movq %%rax, %%xmm12\n movq %%rax, %%xmm13\n movq %%rax, %%xmm14\n"
        "movq %%rax, %%xmm15\n"
        :
        :
        : "rax", "rcx", "rdx", "r8", "r9", "r10", "r11", "rbx", "r12", "r13", "r14", "r15", "rdi", "rsi", "xmm0", "xmm1",
          "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14",
          "xmm15", "cc", "memory");
    return x + 1;
}

// ---- C calls these, which Rattle defines. ----

MS uint64_t r_ints0(void);
MS uint64_t r_ints1(uint64_t);
MS uint64_t r_ints2(uint64_t, uint64_t);
MS uint64_t r_ints3(uint64_t, uint64_t, uint64_t);
MS uint64_t r_ints4(uint64_t, uint64_t, uint64_t, uint64_t);
MS uint64_t r_ints5(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
MS uint64_t r_ints6(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
MS uint64_t r_ints7(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
MS uint64_t r_ints8(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
MS int64_t r_narrow(int8_t, uint8_t, int16_t, uint16_t, int32_t, uint32_t, _Bool);
MS double r_mixed(uint32_t, double, uint8_t, float, int64_t, double, int16_t, double);
MS double r_mixed2(uint64_t, uint64_t, uint64_t, uint64_t, float, double, float);
MS float r_floats4(float, float, float, float);
MS double r_doubles8(double, double, double, double, double, double, double, double);
MS uint64_t r_take_s1(S1);
MS uint64_t r_take_s2(S2);
MS uint64_t r_take_s3(S3);
MS uint64_t r_take_s4(S4);
MS uint64_t r_take_s8(S8);
MS uint64_t r_take_s16(S16);
MS uint64_t r_take_s24(S24);
MS double r_take_d16(D16);
MS double r_take_f8(F8);
MS uint64_t r_take_many(uint64_t, S3, uint64_t, S16, uint64_t, S8, S24, uint64_t);
MS uint64_t r_take_wide(uint64_t, uint64_t, uint64_t, S16, S16);
MS S1 r_make_s1(uint64_t);
MS S2 r_make_s2(uint64_t);
MS S3 r_make_s3(uint64_t, uint64_t, uint64_t);
MS S4 r_make_s4(uint64_t);
MS S8 r_make_s8(uint64_t, uint64_t);
MS S16 r_make_s16(uint64_t, uint64_t);
MS S24 r_make_s24(uint64_t, uint64_t, uint64_t);
MS D16 r_make_d16(double, double);
MS F8 r_make_f8(float, float);
MS S16 r_make_s16_late(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
MS _Bool r_is_even(uint64_t);
MS uint8_t r_byte_of(uint64_t);
MS uint64_t r_total(const uint32_t *, uintptr_t);
MS uint64_t r_probe(uint64_t);
MS uint64_t r_nested(uint64_t);

static int failures;
static void expect(const char *name, uint64_t found, uint64_t wanted) {
    if (found != wanted) {
        printf("C: %s: found %llu, wanted %llu\n", name, (unsigned long long)found, (unsigned long long)wanted);
        failures++;
    }
}
static void expect_f(const char *name, double found, double wanted) {
    if (found != wanted) {
        printf("C: %s: found %g, wanted %g\n", name, found, wanted);
        failures++;
    }
}

// Calls what Rattle defines, as a C program would, and returns how many answers were wrong.
uint64_t call_exports(void) {
    failures = 0;
    expect("r_ints0", r_ints0(), 7);
    expect("r_ints1", r_ints1(1), 1);
    expect("r_ints2", r_ints2(1, 2), 21);
    expect("r_ints3", r_ints3(1, 2, 3), 321);
    expect("r_ints4", r_ints4(1, 2, 3, 4), 4321);
    expect("r_ints5", r_ints5(1, 2, 3, 4, 5), 54321);
    expect("r_ints6", r_ints6(1, 2, 3, 4, 5, 6), 654321);
    expect("r_ints7", r_ints7(1, 2, 3, 4, 5, 6, 7), 7654321);
    expect("r_ints8", r_ints8(1, 2, 3, 4, 5, 6, 7, 8), 87654321);
    expect("r_narrow", r_narrow(-3, 200, -1000, 60000, -100000, 4000000000u, 1),
           -3 + 2 * 200 + 3 * -1000 + 4 * 60000 + 5 * -100000 + 6 * 4000000000ll + 7);
    expect_f("r_mixed", r_mixed(1, 2, 3, 4, 5, 6, 7, 8), 87654321.0);
    expect_f("r_mixed2", r_mixed2(1, 2, 3, 4, 5, 6, 7), 7654321.0);
    expect_f("r_floats4", r_floats4(1, 2, 3, 4), 4321.0);
    expect_f("r_doubles8", r_doubles8(1, 2, 3, 4, 5, 6, 7, 8), 87654321.0);
    expect("r_take_s1", r_take_s1((S1){201}), 201);
    expect("r_take_s2", r_take_s2((S2){60001}), 60001);
    expect("r_take_s3", r_take_s3((S3){1, 2, 3}), 321);
    expect("r_take_s4", r_take_s4((S4){4000000001u}), 4000000001u);
    expect("r_take_s8", r_take_s8((S8){5, 6}), 65);
    expect("r_take_s16", r_take_s16((S16){5, 6}), 65);
    expect("r_take_s24", r_take_s24((S24){1, 2, 3}), 321);
    expect_f("r_take_d16", r_take_d16((D16){1, 2}), 21);
    expect_f("r_take_f8", r_take_f8((F8){1, 2}), 21);
    expect("r_take_many", r_take_many(1, (S3){2, 3, 4}, 5, (S16){6, 7}, 8, (S8){9, 1}, (S24){2, 3, 4}, 5),
            take_many(1, (S3){2, 3, 4}, 5, (S16){6, 7}, 8, (S8){9, 1}, (S24){2, 3, 4}, 5));
    expect("r_take_wide", r_take_wide(1, 2, 3, (S16){4, 5}, (S16){6, 7}), 7654321);
    expect("r_make_s1", r_make_s1(201).a, 201);
    expect("r_make_s2", r_make_s2(60001).a, 60001);
    S3 s3 = r_make_s3(1, 2, 3);
    expect("r_make_s3", s3.a + 10 * s3.b + 100 * s3.c, 321);
    expect("r_make_s4", r_make_s4(4000000001u).a, 4000000001u);
    S8 s8 = r_make_s8(5, 6);
    expect("r_make_s8", s8.a + 10 * (uint64_t)s8.b, 65);
    S16 s16 = r_make_s16(5, 6);
    expect("r_make_s16", s16.a + 10 * s16.b, 65);
    S24 s24 = r_make_s24(1, 2, 3);
    expect("r_make_s24", s24.a + 10 * s24.b + 100 * s24.c, 321);
    D16 d16 = r_make_d16(1, 2);
    expect_f("r_make_d16", d16.x + 10 * d16.y, 21);
    F8 f8 = r_make_f8(1, 2);
    expect_f("r_make_f8", f8.x + 10 * f8.y, 21);
    S16 late = r_make_s16_late(1, 2, 3, 4, 5);
    expect("r_make_s16_late", late.a + 100 * late.b, 6 + 100 * 54);
    expect("r_is_even", r_is_even(4), 1);
    expect("r_is_even odd", r_is_even(5), 0);
    expect("r_byte_of", r_byte_of(0x1234), 0x34);
    uint32_t numbers[5] = {1, 2, 3, 4, 5};
    expect("r_total", r_total(numbers, 5), 15);
    // Through a pointer, as foreign code would hold it.
    MS uint64_t (*volatile through)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t) = r_ints5;
    expect("r_ints5 through a pointer", through(5, 4, 3, 2, 1), 12345);
    // Rattle calls back into C, which calls Rattle again.
    expect("r_nested", r_nested(3), 101 + 2 * 3);
    return failures;
}

// The callback of `r_nested`: C code that Rattle calls and that calls Rattle again.
MS uint64_t c_nested(uint64_t depth) { return depth == 0 ? 100 : 1 + r_nested(depth - 1); }

// ---- What survives a call. This calls `fn` the way Windows code does, with a pattern in each register that the
// convention has a callee keep, and tells which of them have changed on return. The bit for xmm0..7's upper halves is
// kept apart.
//   bit 0 rbx, 1 rbp, 2 to 5 r12 to r15, 6 rdi, 7 rsi, 8 to 17 xmm6 to xmm15 (low halves), 18 to 27 the same (high halves).
uint64_t check_preserved(void *fn, uint64_t arg, double first);
__asm__(
    ".text\n.globl check_preserved\n.type check_preserved, @function\ncheck_preserved:\n"
    "push %rbx\n push %rbp\n push %r12\n push %r13\n push %r14\n push %r15\n"
    "sub $40, %rsp\n"
    "mov %rdi, %rax\n mov %rsi, %rcx\n"
    "movabs $0x1111111111111111, %rbx\n movabs $0x2222222222222222, %rbp\n movabs $0x3333333333333333, %r12\n"
    "movabs $0x4444444444444444, %r13\n movabs $0x5555555555555555, %r14\n movabs $0x6666666666666666, %r15\n"
    "movabs $0x7777777777777777, %rdi\n movabs $0x8888888888888888, %rsi\n"
    #ifndef NO_XMM
    ".irp n,6,7,8,9,10,11,12,13,14,15\n"
    "movabs $0xa0a0a0a0a0a0a000+\\n, %r10\n movq %r10, %xmm\\n\n"
    "movabs $0xb0b0b0b0b0b0b000+\\n, %r10\n pinsrq $1, %r10, %xmm\\n\n"
    ".endr\n"
#endif
    "movapd %xmm0, %xmm1\n movapd %xmm0, %xmm2\n movapd %xmm0, %xmm3\n"
    "call *%rax\n"
    "xor %r9d, %r9d\n"
    ".macro CHECK reg, magic, bit\n movabs $\\magic, %r10\n cmp %r10, \\reg\n setne %r10b\n movzbl %r10b, %r10d\n"
    " shl $\\bit, %r10\n or %r10, %r9\n.endm\n"
    "CHECK %rbx, 0x1111111111111111, 0\n CHECK %rbp, 0x2222222222222222, 1\n CHECK %r12, 0x3333333333333333, 2\n"
    "CHECK %r13, 0x4444444444444444, 3\n CHECK %r14, 0x5555555555555555, 4\n CHECK %r15, 0x6666666666666666, 5\n"
    "CHECK %rdi, 0x7777777777777777, 6\n CHECK %rsi, 0x8888888888888888, 7\n"
    #ifndef NO_XMM
    ".irp n,6,7,8,9,10,11,12,13,14,15\n"
    "movq %xmm\\n, %r11\n CHECK %r11, 0xa0a0a0a0a0a0a000+\\n, \\n+2\n"
    "pextrq $1, %xmm\\n, %r11\n CHECK %r11, 0xb0b0b0b0b0b0b000+\\n, \\n+12\n"
    ".endr\n"
#endif
    "mov %r9, %rax\n"
    "add $40, %rsp\n pop %r15\n pop %r14\n pop %r13\n pop %r12\n pop %rbp\n pop %rbx\n ret\n");

// Each returns a mask of what the callee changed: 0 means it kept every register that the convention has it keep.
uint64_t preserved_by(int which) {
    switch (which) {
        case 0: return check_preserved((void *)r_probe, 5, 1.0);
        case 1: return check_preserved((void *)r_ints8, 1, 1.0);
        case 2: return check_preserved((void *)r_take_s4, 1, 1.0);
        case 3: return check_preserved((void *)r_nested, 1, 1.0);
        case 4: return check_preserved((void *)r_mixed, 1, 1.0);
        default: return check_preserved((void *)clobber_everything, 1, 1.0);
    }
}
