-- Copyright 2026 Open Rattle contributors
-- SPDX-License-Identifier: Apache-2.0

import A64
import A64Test.Execute
import A64Test.Flags
import A64Test.SP

namespace A64Test

/-! The extended-register forms of ADD, SUB, ADDS and SUBS. Anchor words
were assembled with clang (`-arch arm64`) on Apple silicon and read back
with `otool -tV`; the comment gives the assembly. Expected values in the
execution tests were worked out by hand from `A64/Exec.lean`. -/

open A64

theorem uxtbAnchor : encode (.addExt 0 1 2 0 0) = 0x8B220020 := by decide -- add x0, x1, w2, uxtb
theorem uxthAnchor : encode (.addExt 0 1 2 1 1) = 0x8B222420 := by decide -- add x0, x1, w2, uxth #1
theorem uxtwAnchor : encode (.addExt 0 1 2 2 2) = 0x8B224820 := by decide -- add x0, x1, w2, uxtw #2
theorem uxtxAnchor : encode (.addExt 0 1 2 3 3) = 0x8B226C20 := by decide -- add x0, x1, x2, uxtx #3
theorem sxtbAnchor : encode (.addExt 0 1 2 4 4) = 0x8B229020 := by decide -- add x0, x1, w2, sxtb #4
theorem sxthAnchor : encode (.addExt 0 1 2 5 0) = 0x8B22A020 := by decide -- add x0, x1, w2, sxth
theorem sxtwAnchor : encode (.addExt 0 1 2 6 3) = 0x8B22CC20 := by decide -- add x0, x1, w2, sxtw #3
theorem sxtxAnchor : encode (.addExt 0 1 2 7 0) = 0x8B22E020 := by decide -- add x0, x1, x2, sxtx
theorem subExtAnchor : encode (.subExt 0 1 2 6 0) = 0xCB22C020 := by decide -- sub x0, x1, w2, sxtw
-- adds x0, x1, w2, uxtw
theorem addsExtAnchor : encode (.addsExt 0 1 2 2 0) = 0xAB224020 := by decide
-- subs x0, x1, w2, sxtb #2
theorem subsExtAnchor : encode (.subsExt 0 1 2 4 2) = 0xEB228820 := by decide
theorem cmpExtAnchor : encode (.subsExt 31 1 2 6 0) = 0xEB22C03F := by decide -- cmp x1, w2, sxtw
theorem cmnExtAnchor : encode (.addsExt 31 1 2 0 0) = 0xAB22003F := by decide -- cmn x1, w2, uxtb
theorem addSpRegAnchor : encode (.addExt 31 31 1 3 0) = 0x8B2163FF := by decide -- add sp, sp, x1
-- add x0, sp, x1, lsl #2
theorem addFromSpLslAnchor : encode (.addExt 0 31 1 3 2) = 0x8B216BE0 := by decide
theorem subSpRegAnchor : encode (.subExt 31 31 1 3 0) = 0xCB2163FF := by decide -- sub sp, sp, x1
theorem cmpSpRegAnchor : encode (.subsExt 31 31 1 3 0) = 0xEB2163FF := by decide -- cmp sp, x1
-- add x0, x1, wzr, uxtw
theorem wzrExtAnchor : encode (.addExt 0 1 31 2 0) = 0x8B3F4020 := by decide

theorem uxtbDecodes : decode 0x8B220020 = some (.addExt 0 1 2 0 0) := by decide
theorem sxtwDecodes : decode 0x8B22CC20 = some (.addExt 0 1 2 6 3) := by decide
theorem subsExtDecodes : decode 0xEB228820 = some (.subsExt 0 1 2 4 2) := by decide
theorem addSpRegDecodes : decode 0x8B2163FF = some (.addExt 31 31 1 3 0) := by decide
theorem cmpSpRegDecodes : decode 0xEB2163FF = some (.subsExt 31 31 1 3 0) := by decide

theorem addExtRoundTrip : decode (encode (.addExt 31 30 29 7 4)) = some (.addExt 31 30 29 7 4) :=
  by decide
theorem subsExtRoundTrip : decode (encode (.subsExt 0 31 31 0 0)) = some (.subsExt 0 31 31 0 0) :=
  by decide

-- Out of scope or reserved: a 32-bit form, imm3 = 5, and opt = 01.
theorem addExt32IsNone : decode 0x0B220020 = none := by decide -- add w0, w1, w2, uxtb
theorem imm3FiveIsNone : decode 0x8B221420 = none := by decide
theorem optOneIsNone : decode 0x8B620020 = none := by decide

/-- One step of `i` with X1 and X2 set. -/
def ext (x1 x2 : Word) (i : Instr) : Option State :=
  runN 1 ((initSt 0) |> withReg 1 x1 |> withReg 2 x2 |> withCode 0 (encode i))

-- SXTW of W2 = 0xFFFFFFFF is -1, so 10 + -1 = 9; UXTW of it is 2^32 - 1.
theorem sxtwNegative :
    check (ext 10 0xFFFFFFFF (.addExt 0 1 2 6 0)) (fun s => readReg s 0 == 9) = true := by decide
theorem uxtwPositive :
    check (ext 10 0xFFFFFFFF (.addExt 0 1 2 2 0)) (fun s => readReg s 0 == 0x100000009) = true :=
  by decide
-- The high bits of X2 are ignored: UXTB of 0xFFFF1234 is 0x34.
theorem uxtbLowByte :
    check (ext 0 0xFFFF1234 (.addExt 0 1 2 0 0)) (fun s => readReg s 0 == 0x34) = true := by decide
-- SXTB #4 of 0x80 is -128 * 16 = -2048: 4096 - 2048 = 2048.
theorem sxtbShifted :
    check (ext 4096 0x80 (.addExt 0 1 2 4 4)) (fun s => readReg s 0 == 2048) = true := by decide
-- SXTH of 0x8000 is -32768: 0 - (-32768) = 32768 for SUB.
theorem subSxth :
    check (ext 0 0x8000 (.subExt 0 1 2 5 0)) (fun s => readReg s 0 == 32768) = true := by decide
-- CMP X1, W2, SXTW with X1 = -1 and W2 = 0xFFFFFFFF (-1): equal, Z = 1, C = 1.
theorem cmpSxtwEqual :
    check (ext 0xFFFFFFFFFFFFFFFF 0xFFFFFFFF (.subsExt 31 1 2 6 0))
      (fun s => flagsAre s false true true false) = true := by decide
-- ADD SP, SP, X1 and SUB SP, SP, X1 move SP; Rm = 31 is XZR, not SP.
theorem addSpReg :
    check (runN 2 (spSt 0x1000 |> withReg 1 0x30
        |> withCode 0 (encode (.addExt 31 31 1 3 0)) |> withCode 4 (encode (.addExt 0 1 31 2 0))))
      (fun s => s.sp == 0x1030 && readReg s 0 == 0x30) = true := by decide
-- ADD X0, SP, X1, LSL #2 reads SP as Rn.
theorem addFromSpLsl :
    check (runN 1 (spSt 0x100 |> withReg 1 3 |> withCode 0 (encode (.addExt 0 31 1 3 2))))
      (fun s => readReg s 0 == 0x10C) = true := by decide
-- ADDS with Rd = 31 writes XZR, so SP is unchanged.
theorem addsExtKeepsSp :
    check (runN 1 (spSt 0x40 |> withReg 1 1 |> withCode 0 (encode (.addsExt 31 31 1 3 0))))
      (fun s => s.sp == 0x40) = true := by decide

end A64Test
