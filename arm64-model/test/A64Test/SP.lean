-- Copyright 2026 Open Rattle contributors
-- SPDX-License-Identifier: Apache-2.0

import A64
import A64Test.Execute
import A64Test.Flags

namespace A64Test

/-! Register 31 as SP. Anchor words were assembled with clang
(`-arch arm64`) on Apple silicon and read back with `otool -tV`; the
comment gives the assembly. Expected values in the execution tests were
worked out by hand from `A64/Exec.lean`. -/

open A64

theorem subSpAnchor : encode (.subImm 31 31 16) = 0xD10043FF := by decide -- sub sp, sp, #16
theorem addSpAnchor : encode (.addImm 31 31 16) = 0x910043FF := by decide -- add sp, sp, #16
theorem movToSpAnchor : encode (.addImm 31 1 0) = 0x9100003F := by decide -- mov sp, x1
theorem movFromSpAnchor : encode (.addImm 1 31 0) = 0x910003E1 := by decide -- mov x1, sp
theorem addFromSpAnchor : encode (.addImm 0 31 32) = 0x910083E0 := by decide -- add x0, sp, #32
theorem cmpSpAnchor : encode (.subsImm 31 31 8) = 0xF10023FF := by decide -- cmp sp, #8
theorem cmnSpAnchor : encode (.addsImm 31 31 1) = 0xB10007FF := by decide -- cmn sp, #1
theorem subsFromSpAnchor : encode (.subsImm 0 31 4) = 0xF10013E0 := by decide -- subs x0, sp, #4
theorem ldrSpAnchor : encode (.ldr 0 31 1) = 0xF94007E0 := by decide -- ldr x0, [sp, #8]
theorem strSpAnchor : encode (.str 1 31 0) = 0xF90003E1 := by decide -- str x1, [sp]
theorem strXzrSpAnchor : encode (.str 31 31 2) = 0xF9000BFF := by decide -- str xzr, [sp, #16]
theorem ldrXzrAnchor : encode (.ldr 31 1 0) = 0xF940003F := by decide -- ldr xzr, [x1]

theorem subSpDecodesBack : decode 0xD10043FF = some (.subImm 31 31 16) := by decide
theorem movToSpDecodesBack : decode 0x9100003F = some (.addImm 31 1 0) := by decide
theorem cmpSpDecodesBack : decode 0xF10023FF = some (.subsImm 31 31 8) := by decide
theorem strXzrSpDecodesBack : decode 0xF9000BFF = some (.str 31 31 2) := by decide

/-- A start state with SP set. -/
def spSt (sp : Nat) : State := { initSt 0 with sp := BitVec.ofNat 64 sp }

-- A stack frame: SP = 0x1000, X1 = 0xABCD.
--   SUB SP, SP, #16      SP = 0xFF0
--   STR X1, [SP]         mem 0xFF0 = 0xABCD
--   STR XZR, [SP, #8]    mem 0xFF8 = 0 (XZR as Rt)
--   LDR X2, [SP]         X2 = 0xABCD
--   ADD SP, SP, #16      SP = 0x1000 again
def frame : State :=
  spSt 0x1000 |> withReg 1 0xABCD
  |> withCode 0 (encode (.subImm 31 31 16))
  |> withCode 4 (encode (.str 1 31 0))
  |> withCode 8 (encode (.str 31 31 1))
  |> withCode 12 (encode (.ldr 2 31 0))
  |> withCode 16 (encode (.addImm 31 31 16))

theorem stackFrame :
    check (runN 5 frame) (fun s => s.sp == 0x1000 && readReg s 2 == 0xABCD
      && s.mem 0xFF0 == some 0xABCD && s.mem 0xFF8 == some 0 && s.pc == 20) = true := by decide

-- MOV SP, X1 then MOV X3, SP: both go through SP, not XZR.
theorem movThroughSp :
    check (runN 2 (spSt 0 |> withReg 1 0x7777
        |> withCode 0 (encode (.addImm 31 1 0)) |> withCode 4 (encode (.addImm 3 31 0))))
      (fun s => s.sp == 0x7777 && readReg s 3 == 0x7777) = true := by decide

-- CMP SP, #8 with SP = 8: Z = 1, C = 1, and SP is unchanged (Rd = 31 is
-- XZR in the flag-setting form).
theorem cmpSp :
    check (runN 1 (spSt 8 |> withCode 0 (encode (.subsImm 31 31 8))))
      (fun s => flagsAre s false true true false && s.sp == 8) = true := by decide

-- SUBS X0, SP, #4 with SP = 10: X0 = 6, SP unchanged.
theorem subsFromSp :
    check (runN 1 (spSt 10 |> withCode 0 (encode (.subsImm 0 31 4))))
      (fun s => readReg s 0 == 6 && s.sp == 10 && flagsAre s false false true false) = true :=
  by decide

-- LDR XZR, [X1] loads into nothing: the destination 31 is XZR.
theorem ldrIntoXzr :
    check (runN 1 (spSt 0x50 |> withReg 1 0x20 |> withMem 0x20 0x99
        |> withCode 0 (encode (.ldr 31 1 0))))
      (fun s => readReg s 31 == 0 && s.sp == 0x50) = true := by decide

-- The shifted-register forms still read 31 as XZR: ADDS X0, X31, X31
-- with SP = 5 gives 0 and Z = 1.
theorem addsRegIgnoresSp :
    check (runN 1 (spSt 5 |> withCode 0 (encode (.addsReg 0 31 31 0))))
      (fun s => readReg s 0 == 0 && flagsAre s false true false false) = true := by decide

end A64Test
