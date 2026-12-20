-- Copyright 2026 Liam Harris
-- SPDX-License-Identifier: Apache-2.0
module

public section

namespace A64

/-! The instruction forms of this cut: 64-bit A64, user mode. Register
fields are X0..X31. Immediates are held as `Nat` in their encoded range:
constructors are built by `decode`, or by tests with in-range values;
`encode` masks whatever it places. -/

/-- One A64 instruction. -/
inductive Instr
  /-- `ADD Xd|SP, Xn|SP, #imm12` (no shift): 31 is SP in both fields. `MOV`
  to or from SP is this form with `imm12 = 0`. -/
  | addImm (rd rn : Fin 32) (imm12 : Nat)
  /-- `SUB Xd|SP, Xn|SP, #imm12` (no shift): 31 is SP in both fields. -/
  | subImm (rd rn : Fin 32) (imm12 : Nat)
  /-- `ADD Xrd, Xrn, Xrm, LSL #amt`. -/
  | addReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `SUB Xrd, Xrn, Xrm, LSL #amt`. -/
  | subReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `MOVZ Xrd, #imm16, LSL #(hw * 16)`. -/
  | movZ (rd : Fin 32) (imm16 : Nat) (hw : Fin 4)
  /-- `MOVK Xrd, #imm16, LSL #(hw * 16)`. -/
  | movK (rd : Fin 32) (imm16 : Nat) (hw : Fin 4)
  /-- `LDR Xt, [Xn|SP, #imm12 * 8]`: 31 is XZR as `rt` and SP as `rn`. -/
  | ldr (rt rn : Fin 32) (imm12 : Nat)
  /-- `STR Xt, [Xn|SP, #imm12 * 8]`: 31 is XZR as `rt` and SP as `rn`. -/
  | str (rt rn : Fin 32) (imm12 : Nat)
  /-- `B`, PC-relative, target `PC + imm26 * 4` with imm26 signed. -/
  | b (imm26 : Nat)
  /-- `BL`, PC-relative, target `PC + imm26 * 4` with imm26 signed;
  the return address `PC + 4` goes to X30. -/
  | bl (imm26 : Nat)
  /-- `RET Xrn`: branch to the address in `Xrn`. -/
  | ret (rn : Fin 32)
  /-- `ADDS Xd, Xn|SP, #imm12` (no shift); sets NZCV. 31 is SP as `rn` and
  XZR as `rd`. `CMN Xn, #imm` is
  this form with `rd = 31`. -/
  | addsImm (rd rn : Fin 32) (imm12 : Nat)
  /-- `SUBS Xd, Xn|SP, #imm12` (no shift); sets NZCV. 31 is SP as `rn` and
  XZR as `rd`. `CMP Xn, #imm` is
  this form with `rd = 31`. -/
  | subsImm (rd rn : Fin 32) (imm12 : Nat)
  /-- `ADDS Xrd, Xrn, Xrm, LSL #amt`; sets NZCV. -/
  | addsReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `SUBS Xrd, Xrn, Xrm, LSL #amt`; sets NZCV. `CMP Xn, Xm` is this
  form with `rd = 31`. -/
  | subsReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `AND Xrd, Xrn, Xrm, LSL #amt`. -/
  | andReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `ORR Xrd, Xrn, Xrm, LSL #amt`. `MOV Xd, Xm` is this form with
  `rn = 31` and `amt = 0`. -/
  | orrReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `EOR Xrd, Xrn, Xrm, LSL #amt`. -/
  | eorReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `ANDS Xrd, Xrn, Xrm, LSL #amt`; sets N and Z from the result and
  clears C and V. `TST Xn, Xm` is this form with `rd = 31`. -/
  | andsReg (rd rn rm : Fin 32) (amt : Nat)
  /-- `B.cond`, target `PC + imm19 * 4` with imm19 signed, taken when
  `cond` holds of NZCV (`condHolds`). -/
  | bCond (cond : Fin 16) (imm19 : Nat)
  /-- `CBZ Xt`, target `PC + imm19 * 4` with imm19 signed, taken when
  `Xt` is zero. -/
  | cbz (rt : Fin 32) (imm19 : Nat)
  /-- `CBNZ Xt`: as `CBZ`, taken when `Xt` is not zero. -/
  | cbnz (rt : Fin 32) (imm19 : Nat)
  /-- `ADD Xd|SP, Xn|SP, Rm, <extend> #amt`, extended register: `Rm` is
  extended by `option` (`extendReg`) and shifted left by `amt` (0 to 4).
  31 is SP as `rd` and `rn`, XZR as `rm`. -/
  | addExt (rd rn rm : Fin 32) (option : Fin 8) (amt : Nat)
  /-- `SUB Xd|SP, Xn|SP, Rm, <extend> #amt`, as `addExt`. -/
  | subExt (rd rn rm : Fin 32) (option : Fin 8) (amt : Nat)
  /-- `ADDS Xd, Xn|SP, Rm, <extend> #amt`; sets NZCV. 31 is XZR as `rd`.
  `CMN` is this form with `rd = 31`. -/
  | addsExt (rd rn rm : Fin 32) (option : Fin 8) (amt : Nat)
  /-- `SUBS Xd, Xn|SP, Rm, <extend> #amt`; sets NZCV. 31 is XZR as `rd`.
  `CMP` is this form with `rd = 31`. -/
  | subsExt (rd rn rm : Fin 32) (option : Fin 8) (amt : Nat)
  /-- `TBZ Rt, #bit`, target `PC + imm14 * 4` with imm14 signed, taken when
  bit `bit` of `Xt` is zero. Assemblers write `Wt` when `bit < 32`; it is
  the same register. 31 is XZR. -/
  | tbz (rt : Fin 32) (bit : Fin 64) (imm14 : Nat)
  /-- `TBNZ Rt, #bit`: as `TBZ`, taken when the bit is one. -/
  | tbnz (rt : Fin 32) (bit : Fin 64) (imm14 : Nat)
  /-- `AND Xd|SP, Xn, #mask`, logical immediate: the mask is `bitMask n immr
  imms` (`Decode.lean`), and words whose fields name no mask do not decode.
  31 is SP as `rd` and XZR as `rn`. -/
  | andImm (rd rn : Fin 32) (n : Fin 2) (immr imms : Fin 64)
  /-- `ORR Xd|SP, Xn, #mask`, as `andImm`. `MOV Xd, #mask` is this form with
  `rn = 31`. -/
  | orrImm (rd rn : Fin 32) (n : Fin 2) (immr imms : Fin 64)
  /-- `EOR Xd|SP, Xn, #mask`, as `andImm`. -/
  | eorImm (rd rn : Fin 32) (n : Fin 2) (immr imms : Fin 64)
  /-- `ANDS Xd, Xn, #mask`: as `andImm`, but 31 is XZR as `rd`; sets N and Z
  from the result and clears C and V. `TST Xn, #mask` is this form with
  `rd = 31`. -/
  | andsImm (rd rn : Fin 32) (n : Fin 2) (immr imms : Fin 64)
  /-- `STP Xt, Xt2, [Xn|SP, #imm7 * 8]` and its indexed forms, by `idx`:
  1 is post-index (`[Xn], #off`), 2 signed offset, 3 pre-index
  (`[Xn, #off]!`). imm7 is signed. 31 is XZR as `rt` and `rt2`, SP as
  `rn`. -/
  | stp (rt rt2 rn : Fin 32) (idx : Fin 4) (imm7 : Nat)
  /-- `LDP Xt, Xt2, [Xn|SP, #imm7 * 8]` and its indexed forms, as `stp`. -/
  | ldp (rt rt2 rn : Fin 32) (idx : Fin 4) (imm7 : Nat)
  deriving DecidableEq

end A64

end -- public section
