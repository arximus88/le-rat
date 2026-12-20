-- Copyright 2026 Liam Harris
-- SPDX-License-Identifier: Apache-2.0

import A64

namespace A64Test

/-! Words outside this cut's scope must decode to `none`, so a wrong or
uncovered encoding can never decode to a wrong instruction. The words
below were assembled with llvm-mc or clang. -/

open A64

theorem add32IsNone : decode 0x11000420 = none := by decide -- add w0, w1, #1
theorem adds32IsNone : decode 0x31000420 = none := by decide -- adds w0, w1, #1
theorem andLsrIsNone : decode 0x8A420C20 = none := by decide -- and x0, x1, x2, lsr #3
theorem bicIsNone : decode 0x8A220020 = none := by decide -- bic x0, x1, x2
theorem subsAsrIsNone : decode 0xEB820420 = none := by decide -- subs x0, x1, x2, asr #1
theorem cbz32IsNone : decode 0x34000000 = none := by decide -- cbz w0, .
theorem lsrShiftIsNone : decode 0x8B420C20 = none := by decide -- add x0, x1, x2, lsr #3
theorem movz32IsNone : decode 0x52800020 = none := by decide -- movz w0, #1

-- `sub sp, sp, #8`: register 31 in both fields; `exec` reads it as SP
-- here (tests in SP.lean).
theorem subSpDecodes : decode 0xD10023FF = some (.subImm 31 31 8) := by decide

end A64Test
