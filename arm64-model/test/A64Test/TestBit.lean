-- Copyright 2026 Open Rattle contributors
-- SPDX-License-Identifier: Apache-2.0

import A64
import A64Test.Execute
import A64Test.Flags

namespace A64Test

/-! `TBZ` and `TBNZ`. Anchor words were assembled with clang (`-arch arm64`)
on Apple silicon and read back with `otool -tV`; the comment gives the
assembly. Expected values in the execution tests were worked out by hand
from `A64/Exec.lean`. -/

open A64

theorem tbzAnchor : encode (.tbz 0 0 0) = 0x36000000 := by decide -- tbz w0, #0, .
theorem tbnzAnchor : encode (.tbnz 0 0 0) = 0x37000000 := by decide -- tbnz w0, #0, .
theorem tbzBit63Anchor : encode (.tbz 5 63 2) = 0xB6F80045 := by decide -- tbz x5, #63, .+8
theorem tbnzBit31Anchor : encode (.tbnz 3 31 0x3FFF) = 0x37FFFFE3 := by decide -- tbnz w3, #31, .-4
theorem tbzXzrAnchor : encode (.tbz 31 32 0) = 0xB600001F := by decide -- tbz xzr, #32, .
theorem tbzFarAnchor : encode (.tbz 1 5 0x1FFF) = 0x362BFFE1 := by decide -- tbz w1, #5, .+32764
-- tbnz x2, #40, .-32768
theorem tbnzFarBackAnchor : encode (.tbnz 2 40 0x2000) = 0xB7440002 := by decide

theorem tbzDecodes : decode 0x36000000 = some (.tbz 0 0 0) := by decide
theorem tbzBit63Decodes : decode 0xB6F80045 = some (.tbz 5 63 2) := by decide
theorem tbnzBit31Decodes : decode 0x37FFFFE3 = some (.tbnz 3 31 0x3FFF) := by decide
theorem tbnzFarBackDecodes : decode 0xB7440002 = some (.tbnz 2 40 0x2000) := by decide

theorem tbzRoundTrip : decode (encode (.tbz 31 47 0x2ABC)) = some (.tbz 31 47 0x2ABC) := by decide
theorem tbnzRoundTrip : decode (encode (.tbnz 30 1 1)) = some (.tbnz 30 1 1) := by decide

/-- One step of `i` at PC 0x100 with X1 set. -/
def tb (x1 : Word) (i : Instr) : Option State :=
  runN 1 ((initSt 0x100) |> withReg 1 x1 |> withCode 0x100 (encode i))

-- Bit 3 of 0b1000 is set: TBNZ taken to 0x108, TBZ falls through to 0x104.
theorem tbnzTaken : check (tb 0b1000 (.tbnz 1 3 2)) (fun s => s.pc == 0x108) = true := by decide
theorem tbzNotTaken : check (tb 0b1000 (.tbz 1 3 2)) (fun s => s.pc == 0x104) = true := by decide
-- Bit 63 tests the sign: X1 = 2^63 has it, 2^63 - 1 does not.
theorem tbnzSignTaken :
    check (tb 0x8000000000000000 (.tbnz 1 63 4)) (fun s => s.pc == 0x110) = true := by decide
theorem tbzSignTaken :
    check (tb 0x7FFFFFFFFFFFFFFF (.tbz 1 63 4)) (fun s => s.pc == 0x110) = true := by decide
-- Bit 32 is above W: TBZ on bit 32 of 0xFFFFFFFF is taken.
theorem tbzBit32 : check (tb 0xFFFFFFFF (.tbz 1 32 4)) (fun s => s.pc == 0x110) = true := by decide
-- Backward: imm14 = 2^14 - 1 is -1, so 0x100 - 4.
theorem tbnzBackward :
    check (tb 1 (.tbnz 1 0 0x3FFF)) (fun s => s.pc == 0xFC) = true := by decide
-- XZR has no bits set: TBZ XZR is always taken, TBNZ XZR never.
theorem tbzXzrTaken : check (tb 1 (.tbz 31 0 4)) (fun s => s.pc == 0x110) = true := by decide
theorem tbnzXzrNotTaken : check (tb 1 (.tbnz 31 0 4)) (fun s => s.pc == 0x104) = true := by decide
-- TBZ reads no flags and writes none.
theorem tbzKeepsFlags :
    check (runN 1 ({ initSt 0 with flags := { n := true, v := true } }
        |> withCode 0 (encode (.tbz 1 0 2))))
      (fun s => flagsAre s true false false true && s.pc == 8) = true := by decide

end A64Test
