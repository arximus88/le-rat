-- Copyright 2026 Liam Harris
-- SPDX-License-Identifier: Apache-2.0
module

public import A64.Insn

public section

namespace A64

/-! Encoding: `Instr` to bits.

Each base word carries its group's fixed bits, verified against the anchor
words of issue #7. Immediates and register numbers are masked into place,
so `encode` is total: out-of-range constructor values are masked rather
than rejected. It is meant for well-formed instructions, the ones `decode`
produces. -/

/-- A shifted-register form: base word, then Rm, the LSL amount, Rn and
Rd in their fields. -/
def regForm (base : Nat) (rd rn rm : Fin 32) (amt : Nat) : BitVec 32 :=
  BitVec.ofNat 32 (base ||| (rm.val <<< 16) ||| ((amt &&& 0x3F) <<< 10)
    ||| (rn.val <<< 5) ||| rd.val)

/-- An extended-register form: base word, then Rm, option, the shift
amount (0 to 4), Rn and Rd in their fields. -/
def extForm (base : Nat) (rd rn rm : Fin 32) (option : Fin 8) (amt : Nat) : BitVec 32 :=
  BitVec.ofNat 32 (base ||| (rm.val <<< 16) ||| (option.val <<< 13) ||| ((amt &&& 0x7) <<< 10)
    ||| (rn.val <<< 5) ||| rd.val)

/-- A logical-immediate form: base word, then N, immr, imms, Rn and Rd. -/
def logImmForm (base : Nat) (rd rn : Fin 32) (n : Fin 2) (immr imms : Fin 64) : BitVec 32 :=
  BitVec.ofNat 32 (base ||| (n.val <<< 22) ||| (immr.val <<< 16) ||| (imms.val <<< 10)
    ||| (rn.val <<< 5) ||| rd.val)

/-- A load/store pair form, 64-bit: base word, then idx, L, imm7, Rt2, Rn
and Rt. -/
def pairForm (load : Bool) (rt rt2 rn : Fin 32) (idx : Fin 4) (imm7 : Nat) : BitVec 32 :=
  BitVec.ofNat 32 (0xA8000000 ||| (idx.val <<< 23) ||| ((if load then 1 else 0) <<< 22)
    ||| ((imm7 &&& 0x7F) <<< 15) ||| (rt2.val <<< 10) ||| (rn.val <<< 5) ||| rt.val)

/-- Encode one instruction. -/
def encode (i : Instr) : BitVec 32 :=
  match i with
  | .addImm rd rn imm =>
    BitVec.ofNat 32 (0x91000000 ||| ((imm &&& 0xFFF) <<< 10) ||| (rn.val <<< 5) ||| rd.val)
  | .subImm rd rn imm =>
    BitVec.ofNat 32 (0xD1000000 ||| ((imm &&& 0xFFF) <<< 10) ||| (rn.val <<< 5) ||| rd.val)
  | .addReg rd rn rm amt =>
    BitVec.ofNat 32 (0x8B000000 ||| (rm.val <<< 16) ||| ((amt &&& 0x3F) <<< 10)
      ||| (rn.val <<< 5) ||| rd.val)
  | .subReg rd rn rm amt =>
    BitVec.ofNat 32 (0xCB000000 ||| (rm.val <<< 16) ||| ((amt &&& 0x3F) <<< 10)
      ||| (rn.val <<< 5) ||| rd.val)
  | .movZ rd imm hw =>
    BitVec.ofNat 32 (0xD2800000 ||| ((imm &&& 0xFFFF) <<< 5) ||| (hw.val <<< 21) ||| rd.val)
  | .movK rd imm hw =>
    BitVec.ofNat 32 (0xF2800000 ||| ((imm &&& 0xFFFF) <<< 5) ||| (hw.val <<< 21) ||| rd.val)
  | .ldr rt rn imm =>
    BitVec.ofNat 32 (0xF9400000 ||| ((imm &&& 0xFFF) <<< 10) ||| (rn.val <<< 5) ||| rt.val)
  | .str rt rn imm =>
    BitVec.ofNat 32 (0xF9000000 ||| ((imm &&& 0xFFF) <<< 10) ||| (rn.val <<< 5) ||| rt.val)
  | .b imm => BitVec.ofNat 32 (0x14000000 ||| (imm &&& 0x3FFFFFF))
  | .bl imm => BitVec.ofNat 32 (0x94000000 ||| (imm &&& 0x3FFFFFF))
  | .ret rn => BitVec.ofNat 32 (0xD65F0000 ||| (rn.val <<< 5))
  | .addsImm rd rn imm =>
    BitVec.ofNat 32 (0xB1000000 ||| ((imm &&& 0xFFF) <<< 10) ||| (rn.val <<< 5) ||| rd.val)
  | .subsImm rd rn imm =>
    BitVec.ofNat 32 (0xF1000000 ||| ((imm &&& 0xFFF) <<< 10) ||| (rn.val <<< 5) ||| rd.val)
  | .addsReg rd rn rm amt => regForm 0xAB000000 rd rn rm amt
  | .subsReg rd rn rm amt => regForm 0xEB000000 rd rn rm amt
  | .andReg rd rn rm amt => regForm 0x8A000000 rd rn rm amt
  | .orrReg rd rn rm amt => regForm 0xAA000000 rd rn rm amt
  | .eorReg rd rn rm amt => regForm 0xCA000000 rd rn rm amt
  | .andsReg rd rn rm amt => regForm 0xEA000000 rd rn rm amt
  | .bCond cond imm => BitVec.ofNat 32 (0x54000000 ||| ((imm &&& 0x7FFFF) <<< 5) ||| cond.val)
  | .cbz rt imm => BitVec.ofNat 32 (0xB4000000 ||| ((imm &&& 0x7FFFF) <<< 5) ||| rt.val)
  | .cbnz rt imm => BitVec.ofNat 32 (0xB5000000 ||| ((imm &&& 0x7FFFF) <<< 5) ||| rt.val)
  | .addExt rd rn rm opt amt => extForm 0x8B200000 rd rn rm opt amt
  | .subExt rd rn rm opt amt => extForm 0xCB200000 rd rn rm opt amt
  | .addsExt rd rn rm opt amt => extForm 0xAB200000 rd rn rm opt amt
  | .subsExt rd rn rm opt amt => extForm 0xEB200000 rd rn rm opt amt
  | .tbz rt bit imm => BitVec.ofNat 32 (0x36000000 ||| ((bit.val >>> 5) <<< 31)
      ||| ((bit.val &&& 0x1F) <<< 19) ||| ((imm &&& 0x3FFF) <<< 5) ||| rt.val)
  | .tbnz rt bit imm => BitVec.ofNat 32 (0x37000000 ||| ((bit.val >>> 5) <<< 31)
      ||| ((bit.val &&& 0x1F) <<< 19) ||| ((imm &&& 0x3FFF) <<< 5) ||| rt.val)
  | .andImm rd rn n immr imms => logImmForm 0x92000000 rd rn n immr imms
  | .orrImm rd rn n immr imms => logImmForm 0xB2000000 rd rn n immr imms
  | .eorImm rd rn n immr imms => logImmForm 0xD2000000 rd rn n immr imms
  | .andsImm rd rn n immr imms => logImmForm 0xF2000000 rd rn n immr imms
  | .stp rt rt2 rn idx imm => pairForm false rt rt2 rn idx imm
  | .ldp rt rt2 rn idx imm => pairForm true rt rt2 rn idx imm

end A64

end -- public section
