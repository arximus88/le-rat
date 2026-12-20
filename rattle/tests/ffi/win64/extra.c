// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// Structs that hold floats, the alignment of the stack at a call, and the hidden result address.
#include <stdint.h>
#include <stdio.h>

#define MS __attribute__((ms_abi))

typedef struct { double x; } D1;
typedef struct { float x; } F1;
typedef struct { float x, y; } F2;
typedef struct { float x, y, z; } F3;
typedef struct { uint8_t a, b, c; } T3;
typedef struct { uint64_t a, b, c; } T24;

// Microsoft's convention passes a struct of 1, 2, 4 or 8 bytes in an integer register, whatever it holds,
// and returns it in rax. A struct of 12 bytes goes by address.
MS double take_d1(D1 s) { return s.x; }
MS double take_f1(F1 s) { return s.x; }
MS double take_f2(F2 s) { return s.x + 10.0 * s.y; }
MS double take_f3(F3 s) { return s.x + 10.0 * s.y + 100.0 * s.z; }
MS double take_f2p(double a, F2 s, F1 t, D1 u) { return a + 10.0 * s.x + 100.0 * s.y + 1000.0 * t.x + 10000.0 * u.x; }
MS D1 make_d1(double x) { D1 s = {x}; return s; }
MS F1 make_f1(float x) { F1 s = {x}; return s; }
MS F2 make_f2(float x, float y) { F2 s = {x, y}; return s; }
MS F3 make_f3(float x, float y, float z) { F3 s = {x, y, z}; return s; }

MS double r_take_d1(D1);

MS double r_take_f1(F1);
MS double r_take_f2(F2);
MS double r_take_f3(F3);
MS double r_take_f2p(double, F2, F1, D1);
MS D1 r_make_d1(double);
MS F1 r_make_f1(float);
MS F2 r_make_f2(float, float);
MS F3 r_make_f3(float, float, float);
MS T3 r_make_s3(uint64_t, uint64_t, uint64_t);
MS T24 r_make_s24(uint64_t, uint64_t, uint64_t);
MS uint64_t r_align(void);
MS int64_t r_narrow(int8_t, uint8_t, int16_t, uint16_t, int32_t, uint32_t, _Bool);

static int failures;

static void expect(const char *name, double found, double wanted) {
    if (found != wanted) {
        printf("C: %s: found %g, wanted %g\n", name, found, wanted);
        failures++;
    }
}

// The rule is that a function that makes a result of this kind gives back, in rax, the address that it
// was given in rcx.
typedef MS void *(*Hidden)(void *, uint64_t, uint64_t, uint64_t);
typedef MS void *(*HiddenFloats)(void *, float, float, float);

uint64_t call_extra(void) {
    failures = 0;
    expect("r_take_d1", r_take_d1((D1){2.5}), 2.5);
    expect("r_take_f1", r_take_f1((F1){2.5f}), 2.5);
    expect("r_take_f2", r_take_f2((F2){1.5f, 2.5f}), 26.5);
    expect("r_take_f3", r_take_f3((F3){1.0f, 2.0f, 3.0f}), 321.0);
    expect("r_take_f2p", r_take_f2p(1.0, (F2){2.0f, 3.0f}, (F1){4.0f}, (D1){5.0}), 54321.0);
    D1 d = r_make_d1(2.5);
    expect("r_make_d1", d.x, 2.5);
    F1 f = r_make_f1(2.5f);
    expect("r_make_f1", f.x, 2.5);
    F2 g = r_make_f2(1.5f, 2.5f);
    expect("r_make_f2", g.x + 10.0 * g.y, 26.5);
    F3 h = r_make_f3(1.0f, 2.0f, 3.0f);
    expect("r_make_f3", h.x + 10.0 * h.y + 100.0 * h.z, 321.0);

    uint64_t buf[4] = {0};
    void *back = ((Hidden)r_make_s24)(buf, 1, 2, 3);
    expect("r_make_s24 gives back its hidden argument", back == buf, 1);
    expect("r_make_s24", buf[0] + 10 * buf[1] + 100 * buf[2], 321);
    back = ((Hidden)r_make_s3)(buf, 1, 2, 3);
    expect("r_make_s3 gives back its hidden argument", back == buf, 1);
    back = ((HiddenFloats)r_make_f3)(buf, 1, 2, 3);
    expect("r_make_f3 gives back its hidden argument", back == buf, 1);


    // Bits above a narrow argument are not defined: the callee must not read them.
    typedef MS int64_t (*Wide)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
    // Each argument has bits above its own width set, and none of its own width changed.
    uint64_t j8 = 0x123456789abcde00ull, j16 = 0x123456789abc0000ull, j32 = 0x1234567800000000ull;
    int64_t clean = r_narrow(-3, 200, -1000, 60000, -100000, 4000000000u, 1);
    int64_t dirty = ((Wide)r_narrow)(j8 | (uint8_t)-3, j8 | 200, j16 | (uint16_t)-1000, j16 | 60000,
                                     j32 | (uint32_t)-100000, j32 | 4000000000u, j8 | 1);
    expect("r_narrow with garbage above its arguments", dirty, clean);

    expect("stack alignment in an export", (double)r_align(), 0);
    return failures;
}

// Reads rsp as the function sees it: the stack is a multiple of 16 before the call, and the call
// pushed 8. Also checks the first four arguments, the fifth to the ninth on the stack above the 32 bytes
// of shadow space, and returns a bit for each that is wrong.
__asm__(
    ".text\n.globl align9\nalign9:\n"
    "lea 8(%rsp), %rax\n and $15, %rax\n"
    "cmp $1, %rcx\n je 1f\n or $16, %rax\n1:\n"
    "cmp $2, %rdx\n je 2f\n or $32, %rax\n2:\n"
    "cmp $3, %r8\n je 3f\n or $64, %rax\n3:\n"
    "cmp $4, %r9\n je 4f\n or $128, %rax\n4:\n"
    "cmpq $5, 40(%rsp)\n je 5f\n or $256, %rax\n5:\n"
    "cmpq $6, 48(%rsp)\n je 6f\n or $512, %rax\n6:\n"
    "cmpq $7, 56(%rsp)\n je 7f\n or $1024, %rax\n7:\n"
    "cmpq $8, 64(%rsp)\n je 8f\n or $2048, %rax\n8:\n"
    "cmpq $9, 72(%rsp)\n je 9f\n or $4096, %rax\n9:\n"
    "ret\n");

// Return a number with bits above the narrow type that are not defined, as the convention allows.
// The low part is 133 (0x85) for 8 bits, 34000 (0x84d0) for 16, 3000000000 (0xb2d05e00) for 32.
__asm__(
    ".text\n"
    ".globl junk_u8\njunk_u8:\n movabs $0xdeadbeef12345685, %rax\n ret\n"
    ".globl junk_i8\njunk_i8:\n movabs $0xdeadbeef12345685, %rax\n ret\n"
    ".globl junk_u16\njunk_u16:\n movabs $0xdeadbeef123484d0, %rax\n ret\n"
    ".globl junk_i16\njunk_i16:\n movabs $0xdeadbeef123484d0, %rax\n ret\n"
    ".globl junk_u32\njunk_u32:\n movabs $0xdeadbeefb2d05e00, %rax\n ret\n"
    ".globl junk_i32\njunk_i32:\n movabs $0xdeadbeefb2d05e00, %rax\n ret\n"
    ".globl junk_bool\njunk_bool:\n movabs $0xdeadbeef12345601, %rax\n ret\n"
    ".globl copy_align\ncopy_align:\n mov %rcx, %rax\n and $15, %rax\n ret\n"
    ".globl copy_align2\ncopy_align2:\n mov %rdx, %rax\n and $15, %rax\n ret\n");
