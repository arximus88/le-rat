// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// Written by gen_sizes.py. In this folder, `python3 gen_sizes.py` writes it again.

#include <stdint.h>
#include <stdio.h>
#define MS __attribute__((ms_abi))

typedef struct { uint8_t b[1]; } B1;
MS uint64_t take_b1(B1 s) { uint64_t sum = 0; for (int i = 0; i < 1; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B1 make_b1(uint64_t seed) { B1 s; for (int i = 0; i < 1; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b1(B1);
MS B1 r_make_b1(uint64_t);
typedef struct { uint8_t b[2]; } B2;
MS uint64_t take_b2(B2 s) { uint64_t sum = 0; for (int i = 0; i < 2; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B2 make_b2(uint64_t seed) { B2 s; for (int i = 0; i < 2; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b2(B2);
MS B2 r_make_b2(uint64_t);
typedef struct { uint8_t b[3]; } B3;
MS uint64_t take_b3(B3 s) { uint64_t sum = 0; for (int i = 0; i < 3; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B3 make_b3(uint64_t seed) { B3 s; for (int i = 0; i < 3; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b3(B3);
MS B3 r_make_b3(uint64_t);
typedef struct { uint8_t b[4]; } B4;
MS uint64_t take_b4(B4 s) { uint64_t sum = 0; for (int i = 0; i < 4; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B4 make_b4(uint64_t seed) { B4 s; for (int i = 0; i < 4; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b4(B4);
MS B4 r_make_b4(uint64_t);
typedef struct { uint8_t b[5]; } B5;
MS uint64_t take_b5(B5 s) { uint64_t sum = 0; for (int i = 0; i < 5; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B5 make_b5(uint64_t seed) { B5 s; for (int i = 0; i < 5; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b5(B5);
MS B5 r_make_b5(uint64_t);
typedef struct { uint8_t b[6]; } B6;
MS uint64_t take_b6(B6 s) { uint64_t sum = 0; for (int i = 0; i < 6; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B6 make_b6(uint64_t seed) { B6 s; for (int i = 0; i < 6; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b6(B6);
MS B6 r_make_b6(uint64_t);
typedef struct { uint8_t b[7]; } B7;
MS uint64_t take_b7(B7 s) { uint64_t sum = 0; for (int i = 0; i < 7; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B7 make_b7(uint64_t seed) { B7 s; for (int i = 0; i < 7; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b7(B7);
MS B7 r_make_b7(uint64_t);
typedef struct { uint8_t b[8]; } B8;
MS uint64_t take_b8(B8 s) { uint64_t sum = 0; for (int i = 0; i < 8; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B8 make_b8(uint64_t seed) { B8 s; for (int i = 0; i < 8; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b8(B8);
MS B8 r_make_b8(uint64_t);
typedef struct { uint8_t b[9]; } B9;
MS uint64_t take_b9(B9 s) { uint64_t sum = 0; for (int i = 0; i < 9; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B9 make_b9(uint64_t seed) { B9 s; for (int i = 0; i < 9; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b9(B9);
MS B9 r_make_b9(uint64_t);
typedef struct { uint8_t b[10]; } B10;
MS uint64_t take_b10(B10 s) { uint64_t sum = 0; for (int i = 0; i < 10; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B10 make_b10(uint64_t seed) { B10 s; for (int i = 0; i < 10; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b10(B10);
MS B10 r_make_b10(uint64_t);
typedef struct { uint8_t b[11]; } B11;
MS uint64_t take_b11(B11 s) { uint64_t sum = 0; for (int i = 0; i < 11; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B11 make_b11(uint64_t seed) { B11 s; for (int i = 0; i < 11; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b11(B11);
MS B11 r_make_b11(uint64_t);
typedef struct { uint8_t b[12]; } B12;
MS uint64_t take_b12(B12 s) { uint64_t sum = 0; for (int i = 0; i < 12; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B12 make_b12(uint64_t seed) { B12 s; for (int i = 0; i < 12; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b12(B12);
MS B12 r_make_b12(uint64_t);
typedef struct { uint8_t b[13]; } B13;
MS uint64_t take_b13(B13 s) { uint64_t sum = 0; for (int i = 0; i < 13; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B13 make_b13(uint64_t seed) { B13 s; for (int i = 0; i < 13; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b13(B13);
MS B13 r_make_b13(uint64_t);
typedef struct { uint8_t b[14]; } B14;
MS uint64_t take_b14(B14 s) { uint64_t sum = 0; for (int i = 0; i < 14; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B14 make_b14(uint64_t seed) { B14 s; for (int i = 0; i < 14; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b14(B14);
MS B14 r_make_b14(uint64_t);
typedef struct { uint8_t b[15]; } B15;
MS uint64_t take_b15(B15 s) { uint64_t sum = 0; for (int i = 0; i < 15; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B15 make_b15(uint64_t seed) { B15 s; for (int i = 0; i < 15; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b15(B15);
MS B15 r_make_b15(uint64_t);
typedef struct { uint8_t b[16]; } B16;
MS uint64_t take_b16(B16 s) { uint64_t sum = 0; for (int i = 0; i < 16; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B16 make_b16(uint64_t seed) { B16 s; for (int i = 0; i < 16; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b16(B16);
MS B16 r_make_b16(uint64_t);
typedef struct { uint8_t b[17]; } B17;
MS uint64_t take_b17(B17 s) { uint64_t sum = 0; for (int i = 0; i < 17; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B17 make_b17(uint64_t seed) { B17 s; for (int i = 0; i < 17; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b17(B17);
MS B17 r_make_b17(uint64_t);
typedef struct { uint8_t b[18]; } B18;
MS uint64_t take_b18(B18 s) { uint64_t sum = 0; for (int i = 0; i < 18; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B18 make_b18(uint64_t seed) { B18 s; for (int i = 0; i < 18; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b18(B18);
MS B18 r_make_b18(uint64_t);
typedef struct { uint8_t b[19]; } B19;
MS uint64_t take_b19(B19 s) { uint64_t sum = 0; for (int i = 0; i < 19; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B19 make_b19(uint64_t seed) { B19 s; for (int i = 0; i < 19; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b19(B19);
MS B19 r_make_b19(uint64_t);
typedef struct { uint8_t b[20]; } B20;
MS uint64_t take_b20(B20 s) { uint64_t sum = 0; for (int i = 0; i < 20; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B20 make_b20(uint64_t seed) { B20 s; for (int i = 0; i < 20; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b20(B20);
MS B20 r_make_b20(uint64_t);
typedef struct { uint8_t b[21]; } B21;
MS uint64_t take_b21(B21 s) { uint64_t sum = 0; for (int i = 0; i < 21; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B21 make_b21(uint64_t seed) { B21 s; for (int i = 0; i < 21; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b21(B21);
MS B21 r_make_b21(uint64_t);
typedef struct { uint8_t b[22]; } B22;
MS uint64_t take_b22(B22 s) { uint64_t sum = 0; for (int i = 0; i < 22; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B22 make_b22(uint64_t seed) { B22 s; for (int i = 0; i < 22; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b22(B22);
MS B22 r_make_b22(uint64_t);
typedef struct { uint8_t b[23]; } B23;
MS uint64_t take_b23(B23 s) { uint64_t sum = 0; for (int i = 0; i < 23; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B23 make_b23(uint64_t seed) { B23 s; for (int i = 0; i < 23; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b23(B23);
MS B23 r_make_b23(uint64_t);
typedef struct { uint8_t b[24]; } B24;
MS uint64_t take_b24(B24 s) { uint64_t sum = 0; for (int i = 0; i < 24; i++) sum += s.b[i] * (uint64_t)(i + 1); return sum; }
MS B24 make_b24(uint64_t seed) { B24 s; for (int i = 0; i < 24; i++) s.b[i] = seed + 3 * i; return s; }
MS uint64_t r_take_b24(B24);
MS B24 r_make_b24(uint64_t);

static int failures;

static void expect(const char *name, int size, uint64_t found, uint64_t wanted) {
    if (found != wanted) { printf("C: %s of %d bytes: found %llu, wanted %llu\n", name, size, (unsigned long long)found, (unsigned long long)wanted); failures++; }
}

// A copy that lies at the end of a page: a callee that reads past the value would fault.
#include <sys/mman.h>

uint64_t call_sizes(void) {
    failures = 0;
    uint8_t *page = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    mprotect(page + 4096, 4096, PROT_NONE);
    { B1 s; for (int i = 0; i < 1; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 1; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 1, r_take_b1(s), want);
      B1 t = r_make_b1(11); uint64_t got = 0; for (int i = 0; i < 1; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 1; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 1, got, want2); }
    { B2 s; for (int i = 0; i < 2; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 2; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 2, r_take_b2(s), want);
      B2 t = r_make_b2(11); uint64_t got = 0; for (int i = 0; i < 2; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 2; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 2, got, want2); }
    { B3 s; for (int i = 0; i < 3; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 3; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 3, r_take_b3(s), want);
      B3 t = r_make_b3(11); uint64_t got = 0; for (int i = 0; i < 3; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 3; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 3, got, want2); }
    { B4 s; for (int i = 0; i < 4; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 4; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 4, r_take_b4(s), want);
      B4 t = r_make_b4(11); uint64_t got = 0; for (int i = 0; i < 4; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 4; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 4, got, want2); }
    { B5 s; for (int i = 0; i < 5; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 5; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 5, r_take_b5(s), want);
      B5 t = r_make_b5(11); uint64_t got = 0; for (int i = 0; i < 5; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 5; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 5, got, want2); }
    { B6 s; for (int i = 0; i < 6; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 6; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 6, r_take_b6(s), want);
      B6 t = r_make_b6(11); uint64_t got = 0; for (int i = 0; i < 6; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 6; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 6, got, want2); }
    { B7 s; for (int i = 0; i < 7; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 7; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 7, r_take_b7(s), want);
      B7 t = r_make_b7(11); uint64_t got = 0; for (int i = 0; i < 7; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 7; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 7, got, want2); }
    { B8 s; for (int i = 0; i < 8; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 8; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 8, r_take_b8(s), want);
      B8 t = r_make_b8(11); uint64_t got = 0; for (int i = 0; i < 8; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 8; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 8, got, want2); }
    { B9 s; for (int i = 0; i < 9; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 9; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 9, r_take_b9(s), want);
      B9 t = r_make_b9(11); uint64_t got = 0; for (int i = 0; i < 9; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 9; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 9, got, want2); }
    { B10 s; for (int i = 0; i < 10; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 10; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 10, r_take_b10(s), want);
      B10 t = r_make_b10(11); uint64_t got = 0; for (int i = 0; i < 10; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 10; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 10, got, want2); }
    { B11 s; for (int i = 0; i < 11; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 11; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 11, r_take_b11(s), want);
      B11 t = r_make_b11(11); uint64_t got = 0; for (int i = 0; i < 11; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 11; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 11, got, want2); }
    { B12 s; for (int i = 0; i < 12; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 12; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 12, r_take_b12(s), want);
      B12 t = r_make_b12(11); uint64_t got = 0; for (int i = 0; i < 12; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 12; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 12, got, want2); }
    { B13 s; for (int i = 0; i < 13; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 13; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 13, r_take_b13(s), want);
      B13 t = r_make_b13(11); uint64_t got = 0; for (int i = 0; i < 13; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 13; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 13, got, want2); }
    { B14 s; for (int i = 0; i < 14; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 14; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 14, r_take_b14(s), want);
      B14 t = r_make_b14(11); uint64_t got = 0; for (int i = 0; i < 14; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 14; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 14, got, want2); }
    { B15 s; for (int i = 0; i < 15; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 15; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 15, r_take_b15(s), want);
      B15 t = r_make_b15(11); uint64_t got = 0; for (int i = 0; i < 15; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 15; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 15, got, want2); }
    { B16 s; for (int i = 0; i < 16; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 16; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 16, r_take_b16(s), want);
      B16 t = r_make_b16(11); uint64_t got = 0; for (int i = 0; i < 16; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 16; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 16, got, want2); }
    { B17 s; for (int i = 0; i < 17; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 17; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 17, r_take_b17(s), want);
      B17 t = r_make_b17(11); uint64_t got = 0; for (int i = 0; i < 17; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 17; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 17, got, want2); }
    { B18 s; for (int i = 0; i < 18; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 18; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 18, r_take_b18(s), want);
      B18 t = r_make_b18(11); uint64_t got = 0; for (int i = 0; i < 18; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 18; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 18, got, want2); }
    { B19 s; for (int i = 0; i < 19; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 19; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 19, r_take_b19(s), want);
      B19 t = r_make_b19(11); uint64_t got = 0; for (int i = 0; i < 19; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 19; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 19, got, want2); }
    { B20 s; for (int i = 0; i < 20; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 20; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 20, r_take_b20(s), want);
      B20 t = r_make_b20(11); uint64_t got = 0; for (int i = 0; i < 20; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 20; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 20, got, want2); }
    { B21 s; for (int i = 0; i < 21; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 21; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 21, r_take_b21(s), want);
      B21 t = r_make_b21(11); uint64_t got = 0; for (int i = 0; i < 21; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 21; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 21, got, want2); }
    { B22 s; for (int i = 0; i < 22; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 22; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 22, r_take_b22(s), want);
      B22 t = r_make_b22(11); uint64_t got = 0; for (int i = 0; i < 22; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 22; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 22, got, want2); }
    { B23 s; for (int i = 0; i < 23; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 23; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 23, r_take_b23(s), want);
      B23 t = r_make_b23(11); uint64_t got = 0; for (int i = 0; i < 23; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 23; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 23, got, want2); }
    { B24 s; for (int i = 0; i < 24; i++) s.b[i] = 7 + 5 * i; uint64_t want = 0; for (int i = 0; i < 24; i++) want += s.b[i] * (uint64_t)(i + 1);
      expect("r_take_b", 24, r_take_b24(s), want);
      B24 t = r_make_b24(11); uint64_t got = 0; for (int i = 0; i < 24; i++) got += t.b[i] * (uint64_t)(i + 1); uint64_t want2 = 0; for (int i = 0; i < 24; i++) want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1);
      expect("r_make_b", 24, got, want2); }
    uint8_t *end = page + 4096;
    { uint8_t *p = end - 3; uint64_t want = 0; for (int i = 0; i < 3; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 3, ((MS uint64_t (*)(void *))r_take_b3)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b3)(p, 11);
      expect("r_make_b returns its hidden argument", 3, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 3; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 3, got, want2); }
    { uint8_t *p = end - 5; uint64_t want = 0; for (int i = 0; i < 5; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 5, ((MS uint64_t (*)(void *))r_take_b5)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b5)(p, 11);
      expect("r_make_b returns its hidden argument", 5, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 5; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 5, got, want2); }
    { uint8_t *p = end - 6; uint64_t want = 0; for (int i = 0; i < 6; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 6, ((MS uint64_t (*)(void *))r_take_b6)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b6)(p, 11);
      expect("r_make_b returns its hidden argument", 6, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 6; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 6, got, want2); }
    { uint8_t *p = end - 7; uint64_t want = 0; for (int i = 0; i < 7; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 7, ((MS uint64_t (*)(void *))r_take_b7)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b7)(p, 11);
      expect("r_make_b returns its hidden argument", 7, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 7; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 7, got, want2); }
    { uint8_t *p = end - 9; uint64_t want = 0; for (int i = 0; i < 9; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 9, ((MS uint64_t (*)(void *))r_take_b9)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b9)(p, 11);
      expect("r_make_b returns its hidden argument", 9, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 9; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 9, got, want2); }
    { uint8_t *p = end - 10; uint64_t want = 0; for (int i = 0; i < 10; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 10, ((MS uint64_t (*)(void *))r_take_b10)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b10)(p, 11);
      expect("r_make_b returns its hidden argument", 10, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 10; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 10, got, want2); }
    { uint8_t *p = end - 11; uint64_t want = 0; for (int i = 0; i < 11; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 11, ((MS uint64_t (*)(void *))r_take_b11)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b11)(p, 11);
      expect("r_make_b returns its hidden argument", 11, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 11; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 11, got, want2); }
    { uint8_t *p = end - 12; uint64_t want = 0; for (int i = 0; i < 12; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 12, ((MS uint64_t (*)(void *))r_take_b12)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b12)(p, 11);
      expect("r_make_b returns its hidden argument", 12, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 12; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 12, got, want2); }
    { uint8_t *p = end - 13; uint64_t want = 0; for (int i = 0; i < 13; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 13, ((MS uint64_t (*)(void *))r_take_b13)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b13)(p, 11);
      expect("r_make_b returns its hidden argument", 13, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 13; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 13, got, want2); }
    { uint8_t *p = end - 14; uint64_t want = 0; for (int i = 0; i < 14; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 14, ((MS uint64_t (*)(void *))r_take_b14)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b14)(p, 11);
      expect("r_make_b returns its hidden argument", 14, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 14; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 14, got, want2); }
    { uint8_t *p = end - 15; uint64_t want = 0; for (int i = 0; i < 15; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 15, ((MS uint64_t (*)(void *))r_take_b15)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b15)(p, 11);
      expect("r_make_b returns its hidden argument", 15, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 15; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 15, got, want2); }
    { uint8_t *p = end - 16; uint64_t want = 0; for (int i = 0; i < 16; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 16, ((MS uint64_t (*)(void *))r_take_b16)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b16)(p, 11);
      expect("r_make_b returns its hidden argument", 16, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 16; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 16, got, want2); }
    { uint8_t *p = end - 17; uint64_t want = 0; for (int i = 0; i < 17; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 17, ((MS uint64_t (*)(void *))r_take_b17)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b17)(p, 11);
      expect("r_make_b returns its hidden argument", 17, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 17; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 17, got, want2); }
    { uint8_t *p = end - 18; uint64_t want = 0; for (int i = 0; i < 18; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 18, ((MS uint64_t (*)(void *))r_take_b18)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b18)(p, 11);
      expect("r_make_b returns its hidden argument", 18, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 18; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 18, got, want2); }
    { uint8_t *p = end - 19; uint64_t want = 0; for (int i = 0; i < 19; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 19, ((MS uint64_t (*)(void *))r_take_b19)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b19)(p, 11);
      expect("r_make_b returns its hidden argument", 19, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 19; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 19, got, want2); }
    { uint8_t *p = end - 20; uint64_t want = 0; for (int i = 0; i < 20; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 20, ((MS uint64_t (*)(void *))r_take_b20)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b20)(p, 11);
      expect("r_make_b returns its hidden argument", 20, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 20; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 20, got, want2); }
    { uint8_t *p = end - 21; uint64_t want = 0; for (int i = 0; i < 21; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 21, ((MS uint64_t (*)(void *))r_take_b21)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b21)(p, 11);
      expect("r_make_b returns its hidden argument", 21, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 21; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 21, got, want2); }
    { uint8_t *p = end - 22; uint64_t want = 0; for (int i = 0; i < 22; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 22, ((MS uint64_t (*)(void *))r_take_b22)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b22)(p, 11);
      expect("r_make_b returns its hidden argument", 22, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 22; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 22, got, want2); }
    { uint8_t *p = end - 23; uint64_t want = 0; for (int i = 0; i < 23; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 23, ((MS uint64_t (*)(void *))r_take_b23)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b23)(p, 11);
      expect("r_make_b returns its hidden argument", 23, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 23; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 23, got, want2); }
    { uint8_t *p = end - 24; uint64_t want = 0; for (int i = 0; i < 24; i++) { p[i] = 7 + 5 * i; want += p[i] * (uint64_t)(i + 1); }
      expect("r_take_b at the end of a page", 24, ((MS uint64_t (*)(void *))r_take_b24)(p), want);
      void *back = ((MS void *(*)(void *, uint64_t))r_make_b24)(p, 11);
      expect("r_make_b returns its hidden argument", 24, (uint64_t)back, (uint64_t)p);
      uint64_t got = 0, want2 = 0; for (int i = 0; i < 24; i++) { got += p[i] * (uint64_t)(i + 1); want2 += (uint8_t)(11 + 3 * i) * (uint64_t)(i + 1); }
      expect("r_make_b at the end of a page", 24, got, want2); }
    munmap(page, 8192);
    return failures;
}
