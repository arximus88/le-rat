-- Copyright 2026 Liam Harris
-- SPDX-License-Identifier: Apache-2.0
module

public import A64.Decode
public import A64.Insn
public import A64.State

public section

namespace A64

/-! Execution: one instruction applied to the state.

Choices of this cut, all deliberate: an LDR from an unmapped address reads
as zero, and a STR always writes its map, because no faults are modelled
yet; `step` yields `none` when the fetch misses or the word does not
decode. Register 31 is XZR or SP by field (see `State`): SP is the base of
LDR, STR, LDP and STP, `rd` of AND, ORR and EOR immediate, `rd` and `rn` of ADD and
SUB immediate and extended register,
and `rn` of ADDS and SUBS immediate and extended register, whose
destination 31 is XZR. Misaligned SP is not
checked: real hardware faults on a load or store through an SP that is not
16-byte aligned, and this model has no faults yet. The flag-setting forms
write all of NZCV, and only `B.cond` reads it. -/

/-- Branch target: PC plus a sign-extended 26-bit imm26, in units of 4
bytes. -/
def branchTarget (pc : Word) (imm26 : Nat) : Word :=
  let off : Word :=
    if imm26 < (1 <<< 25) then BitVec.ofNat 64 imm26
    else -BitVec.ofNat 64 ((1 <<< 26) - imm26)
  pc + off * BitVec.ofNat 64 4

/-- Branch target for the 19-bit forms (`B.cond`, `CBZ`, `CBNZ`): PC plus
a sign-extended imm19, in units of 4 bytes. -/
def branchTarget19 (pc : Word) (imm19 : Nat) : Word :=
  let off : Word :=
    if imm19 < (1 <<< 18) then BitVec.ofNat 64 imm19
    else -BitVec.ofNat 64 ((1 <<< 19) - imm19)
  pc + off * BitVec.ofNat 64 4

/-- NZCV of `a + b + cin`, the flags of ADDS (`cin = 0`) and of SUBS, which
adds the complement of its second operand with `cin = 1`. C is the
unsigned carry out; V is set when both operands have one sign and the
result the other. -/
def addFlags (a b : Word) (cin : Nat) : Flags :=
  let r := a + b + BitVec.ofNat 64 cin
  { n := r.msb, z := r == 0, c := a.toNat + b.toNat + cin ≥ 2 ^ 64,
    v := a.msb == b.msb && r.msb != a.msb }

/-- Whether a condition code holds of NZCV. Bits [3:1] pick the test and
bit [0] inverts it, except for 1111 (NV), which holds like 1110 (AL). -/
def condHolds (f : Flags) (cond : Fin 16) : Bool :=
  let base := match cond.val >>> 1 with
    | 0 => f.z                        -- EQ / NE
    | 1 => f.c                        -- CS / CC
    | 2 => f.n                        -- MI / PL
    | 3 => f.v                        -- VS / VC
    | 4 => f.c && !f.z                -- HI / LS
    | 5 => f.n == f.v                 -- GE / LT
    | 6 => !f.z && f.n == f.v         -- GT / LE
    | _ => true                       -- AL / NV
  if cond.val % 2 == 1 && cond.val != 15 then !base else base

/-- Branch target for `TBZ` and `TBNZ`: PC plus a sign-extended imm14, in
units of 4 bytes. -/
def branchTarget14 (pc : Word) (imm14 : Nat) : Word :=
  let off : Word :=
    if imm14 < (1 <<< 13) then BitVec.ofNat 64 imm14
    else -BitVec.ofNat 64 ((1 <<< 14) - imm14)
  pc + off * BitVec.ofNat 64 4

/-- The byte offset of a pair form: a sign-extended imm7 times 8. -/
def pairOffset (imm7 : Nat) : Word :=
  (if imm7 < (1 <<< 6) then BitVec.ofNat 64 imm7 else -BitVec.ofNat 64 ((1 <<< 7) - imm7))
    * BitVec.ofNat 64 8

/-- The second operand of an extended-register form: `w` cut to a byte,
halfword, word or doubleword and zero- (`option` 0 to 3) or sign-extended
(4 to 7) back to 64 bits, then shifted left by `amt`. -/
def extendReg (w : Word) (option : Fin 8) (amt : Nat) : Word :=
  let e : Word := match option.val with
    | 0 => (w.setWidth 8).setWidth 64
    | 1 => (w.setWidth 16).setWidth 64
    | 2 => (w.setWidth 32).setWidth 64
    | 4 => (w.setWidth 8).signExtend 64
    | 5 => (w.setWidth 16).signExtend 64
    | 6 => (w.setWidth 32).signExtend 64
    | _ => w
  e <<< amt

/-- PC after a non-branch instruction: the next word. -/
def nextPc (s : State) : State := { s with pc := s.pc + BitVec.ofNat 64 4 }

/-- Run one instruction. Every instruction moves PC on, except the branch
forms, which set it to their target when taken. -/
def exec (s : State) (i : Instr) : State :=
  match i with
  | .b imm => { s with pc := branchTarget s.pc imm }
  | .bl imm => writeReg { s with pc := branchTarget s.pc imm } 30 (s.pc + 4)
  | .ret rn => { s with pc := readReg s rn }
  | .addImm rd rn imm => writeRegSP (nextPc s) rd (readRegSP s rn + BitVec.ofNat 64 imm)
  | .subImm rd rn imm => writeRegSP (nextPc s) rd (readRegSP s rn - BitVec.ofNat 64 imm)
  | .addReg rd rn rm amt =>
    writeReg (nextPc s) rd (readReg s rn + (readReg s rm <<< amt))
  | .subReg rd rn rm amt =>
    writeReg (nextPc s) rd (readReg s rn - (readReg s rm <<< amt))
  | .movZ rd imm hw =>
    writeReg (nextPc s) rd (BitVec.ofNat 64 (imm &&& 0xFFFF) <<< (hw.val * 16))
  | .movK rd imm hw =>
    let sh := hw.val * 16
    let ins := BitVec.ofNat 64 (imm &&& 0xFFFF) <<< sh
    let msk := (BitVec.ofNat 64 0xFFFF) <<< sh
    writeReg (nextPc s) rd ((readReg s rd &&& ~~~msk) ||| ins)
  | .ldr rt rn imm =>
    let addr := readRegSP s rn + BitVec.ofNat 64 (imm * 8)
    writeReg (nextPc s) rt (match s.mem addr.toNat with
      | some w => w
      | none => 0)
  | .addsImm rd rn imm =>
    let a := readRegSP s rn
    let b := BitVec.ofNat 64 imm
    writeReg { nextPc s with flags := addFlags a b 0 } rd (a + b)
  | .subsImm rd rn imm =>
    let a := readRegSP s rn
    let b := BitVec.ofNat 64 imm
    writeReg { nextPc s with flags := addFlags a (~~~b) 1 } rd (a - b)
  | .addsReg rd rn rm amt =>
    let a := readReg s rn
    let b := readReg s rm <<< amt
    writeReg { nextPc s with flags := addFlags a b 0 } rd (a + b)
  | .subsReg rd rn rm amt =>
    let a := readReg s rn
    let b := readReg s rm <<< amt
    writeReg { nextPc s with flags := addFlags a (~~~b) 1 } rd (a - b)
  | .andReg rd rn rm amt => writeReg (nextPc s) rd (readReg s rn &&& (readReg s rm <<< amt))
  | .orrReg rd rn rm amt => writeReg (nextPc s) rd (readReg s rn ||| (readReg s rm <<< amt))
  | .eorReg rd rn rm amt => writeReg (nextPc s) rd (readReg s rn ^^^ (readReg s rm <<< amt))
  | .andsReg rd rn rm amt =>
    let r := readReg s rn &&& (readReg s rm <<< amt)
    writeReg { nextPc s with flags := { n := r.msb, z := r == 0, c := false, v := false } } rd r
  | .bCond cond imm =>
    if condHolds s.flags cond then { s with pc := branchTarget19 s.pc imm } else nextPc s
  | .cbz rt imm =>
    if readReg s rt == 0 then { s with pc := branchTarget19 s.pc imm } else nextPc s
  | .cbnz rt imm =>
    if readReg s rt != 0 then { s with pc := branchTarget19 s.pc imm } else nextPc s
  | .addExt rd rn rm opt amt =>
    writeRegSP (nextPc s) rd (readRegSP s rn + extendReg (readReg s rm) opt amt)
  | .subExt rd rn rm opt amt =>
    writeRegSP (nextPc s) rd (readRegSP s rn - extendReg (readReg s rm) opt amt)
  | .addsExt rd rn rm opt amt =>
    let a := readRegSP s rn
    let b := extendReg (readReg s rm) opt amt
    writeReg { nextPc s with flags := addFlags a b 0 } rd (a + b)
  | .subsExt rd rn rm opt amt =>
    let a := readRegSP s rn
    let b := extendReg (readReg s rm) opt amt
    writeReg { nextPc s with flags := addFlags a (~~~b) 1 } rd (a - b)
  | .tbz rt bit imm =>
    if !(readReg s rt).getLsbD bit.val then { s with pc := branchTarget14 s.pc imm } else nextPc s
  | .tbnz rt bit imm =>
    if (readReg s rt).getLsbD bit.val then { s with pc := branchTarget14 s.pc imm } else nextPc s
  | .andImm rd rn n immr imms =>
    writeRegSP (nextPc s) rd (readReg s rn &&& (bitMask n immr imms).getD 0)
  | .orrImm rd rn n immr imms =>
    writeRegSP (nextPc s) rd (readReg s rn ||| (bitMask n immr imms).getD 0)
  | .eorImm rd rn n immr imms =>
    writeRegSP (nextPc s) rd (readReg s rn ^^^ (bitMask n immr imms).getD 0)
  | .andsImm rd rn n immr imms =>
    let r := readReg s rn &&& (bitMask n immr imms).getD 0
    writeReg { nextPc s with flags := { n := r.msb, z := r == 0, c := false, v := false } } rd r
  | .stp rt rt2 rn idx imm =>
    let base := readRegSP s rn
    let addr := if idx.val == 1 then base else base + pairOffset imm
    let s' := { nextPc s with mem := fun a =>
      if a == addr.toNat then some (readReg s rt)
      else if a == (addr + 8).toNat then some (readReg s rt2) else s.mem a }
    if idx.val == 2 then s' else writeRegSP s' rn (base + pairOffset imm)
  | .ldp rt rt2 rn idx imm =>
    let base := readRegSP s rn
    let addr := if idx.val == 1 then base else base + pairOffset imm
    let rd := fun (a : Word) => match s.mem a.toNat with | some w => w | none => 0
    let s' := writeReg (writeReg (nextPc s) rt (rd addr)) rt2 (rd (addr + 8))
    if idx.val == 2 then s' else writeRegSP s' rn (base + pairOffset imm)
  | .str rt rn imm =>
    let addr := readRegSP s rn + BitVec.ofNat 64 (imm * 8)
    { nextPc s with mem := fun a => if a == addr.toNat then some (readReg s rt) else s.mem a }

/-- Fetch, decode and run the instruction at the PC. `none` means the fetch
missed or the word does not decode in this cut. -/
def step (s : State) : Option State :=
  match s.code s.pc.toNat with
  | none => none
  | some w => match decode w with
    | none => none
    | some i => some (exec s i)

end A64

end -- public section
