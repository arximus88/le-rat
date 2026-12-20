-- Copyright 2026 Open Rattle contributors
-- SPDX-License-Identifier: Apache-2.0

import A64
import A64Test.Execute
import A64Test.Flags
import A64Test.SP

namespace A64Test

/-! Logical immediates. Anchor words were assembled with clang (`-arch
arm64`) on Apple silicon and read back with `otool -tV`; the comment gives
the assembly, whose immediate is the mask `bitMask` must give. Expected
values in the execution tests were worked out by hand. -/

open A64

-- and x0, x1, #0xff
theorem andFFAnchor : encode (.andImm 0 1 1 0 7) = 0x92401C20 := by decide
-- mov x0, #0x5555555555555555 (orr x0, xzr, #...)
theorem movPatternAnchor : encode (.orrImm 0 31 0 0 60) = 0xB200F3E0 := by decide
-- eor x0, x1, #0x8000000000000000
theorem eorTopAnchor : encode (.eorImm 0 1 1 1 0) = 0xD2410020 := by decide
-- ands x0, x1, #0x1
theorem andsOneAnchor : encode (.andsImm 0 1 1 0 0) = 0xF2400020 := by decide
-- tst x1, #0xf0
theorem tstF0Anchor : encode (.andsImm 31 1 1 60 3) = 0xF27C0C3F := by decide
-- and sp, x1, #0xfffffffffffffff0
theorem andSpAnchor : encode (.andImm 31 1 1 60 59) = 0x927CEC3F := by decide
-- orr x0, x1, #0xff00ff00ff00ff
theorem orrRepeatAnchor : encode (.orrImm 0 1 0 0 39) = 0xB2009C20 := by decide
-- and x0, x1, #0xfffffffffffffffe
theorem andAllButOneAnchor : encode (.andImm 0 1 1 63 62) = 0x927FF820 := by decide
-- orr x3, x2, #0x7fffffffffffffff
theorem orrMaxAnchor : encode (.orrImm 3 2 1 0 62) = 0xB240F843 := by decide
-- tst x1, #0xffffffff00000000
theorem tstHighAnchor : encode (.andsImm 31 1 1 32 31) = 0xF2607C3F := by decide
-- orr sp, x1, #0x3
theorem orrSpAnchor : encode (.orrImm 31 1 1 0 1) = 0xB240043F := by decide

theorem andFFDecodes : decode 0x92401C20 = some (.andImm 0 1 1 0 7) := by decide
theorem movPatternDecodes : decode 0xB200F3E0 = some (.orrImm 0 31 0 0 60) := by decide
theorem tstHighDecodes : decode 0xF2607C3F = some (.andsImm 31 1 1 32 31) := by decide
theorem orrSpDecodes : decode 0xB240043F = some (.orrImm 31 1 1 0 1) := by decide

-- The mask of each anchor, as otool printed it.
theorem maskFF : bitMask 1 0 7 = some 0xFF := by decide
theorem maskPattern : bitMask 0 0 60 = some 0x5555555555555555 := by decide
theorem maskTop : bitMask 1 1 0 = some 0x8000000000000000 := by decide
theorem maskF0 : bitMask 1 60 3 = some 0xF0 := by decide
theorem maskNeg16 : bitMask 1 60 59 = some 0xFFFFFFFFFFFFFFF0 := by decide
theorem maskRepeat : bitMask 0 0 39 = some 0x00FF00FF00FF00FF := by decide
theorem maskAllButOne : bitMask 1 63 62 = some 0xFFFFFFFFFFFFFFFE := by decide
theorem maskHigh : bitMask 1 32 31 = some 0xFFFFFFFF00000000 := by decide

-- Reserved: N:NOT(imms) below 2, and a run that fills its element.
theorem reservedNoElement : decode 0x9200FC20 = none := by decide -- N = 0, imms = 111111
theorem reservedAllOnes64 : decode 0x9240FC20 = none := by decide -- N = 1, imms = 111111
theorem reservedAllOnes2 : decode 0x9200F420 = none := by decide -- N = 0, imms = 111101
theorem and32IsNone : decode 0x12001C20 = none := by decide -- and w0, w1, #0xff

theorem andImmRoundTrip : decode (encode (.andImm 30 29 1 17 40)) = some (.andImm 30 29 1 17 40) :=
  by decide
theorem eorImmRoundTrip : decode (encode (.eorImm 1 31 0 3 12)) = some (.eorImm 1 31 0 3 12) :=
  by decide

/-- One step of `i` with X1 = 0x123456789ABCDEF0, SP = 0x1000, and C and V
set beforehand. -/
def li (i : Instr) : Option State :=
  runN 1 ({ spSt 0x1000 with flags := { c := true, v := true } }
    |> withReg 1 0x123456789ABCDEF0 |> withCode 0 (encode i))

theorem andFF : check (li (.andImm 0 1 1 0 7)) (fun s => readReg s 0 == 0xF0) = true := by decide
theorem movPattern :
    check (li (.orrImm 0 31 0 0 60)) (fun s => readReg s 0 == 0x5555555555555555) = true := by
  decide
theorem eorTop :
    check (li (.eorImm 0 1 1 1 0)) (fun s => readReg s 0 == 0x923456789ABCDEF0) = true := by decide
-- AND, ORR and EOR immediate leave NZCV alone.
theorem andKeepsFlagsImm :
    check (li (.andImm 0 1 1 0 7)) (fun s => flagsAre s false false true true) = true := by decide
-- TST X1, #0xF: the low nibble of X1 is 0, so Z = 1; C and V are cleared.
theorem tstZeroImm :
    check (li (.andsImm 31 1 1 0 3)) (fun s => flagsAre s false true false false) = true :=
  by decide
-- ANDS X0, X1, #0xFFFFFFFF00000000 keeps the top half; its sign bit is 0.
theorem andsHigh :
    check (li (.andsImm 0 1 1 32 31))
      (fun s => readReg s 0 == 0x1234567800000000 && flagsAre s false false false false) = true :=
  by decide
-- AND SP, X1, #-16 writes SP; Rd = 31 is SP here, and Rn = 31 is XZR.
theorem andSpImm :
    check (li (.andImm 31 1 1 60 59)) (fun s => s.sp == 0x123456789ABCDEF0) = true := by decide
theorem orrXzrSource :
    check (li (.orrImm 0 31 1 0 1)) (fun s => readReg s 0 == 3) = true := by decide

end A64Test
