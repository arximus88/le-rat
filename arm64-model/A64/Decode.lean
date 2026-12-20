-- Copyright 2026 Liam Harris
-- SPDX-License-Identifier: Apache-2.0
module

public import A64.Insn

public section

namespace A64

/-! Decoding: bits to `Instr`.

The field layouts were derived from the A64 encoding space and reconciled
against the anchor words of issue #7; every anchor is asserted in
`test/A64Test/Anchors.lean`, and the forms in scope also match what
llvm-mc assembles. Fixed fields are checked, so words outside this cut's
scope decode to `none` rather than to a wrong instruction. -/

/-- Build a `Fin bound` from a `Nat`, or `none` when out of range. -/
def mkFin (n bound : Nat) : Option (Fin bound) :=
  if h : n < bound then some ⟨n, h⟩ else none

/-- Bits `hi` down to `lo` of a 32-bit word's value, as a `Nat`. -/
def field (x : Nat) (hi lo : Nat) : Nat :=
  (x >>> lo) &&& ((1 <<< (hi - lo + 1)) - 1)

/-- The bit width of an element of a logical immediate: the position of the
highest set bit of `N:NOT(imms)`, a 7-bit number. Written as a chain of
comparisons so that `decide` can evaluate it. -/
def elemLog (comb : Nat) : Nat :=
  if comb ≥ 64 then 6 else if comb ≥ 32 then 5 else if comb ≥ 16 then 4
  else if comb ≥ 8 then 3 else if comb ≥ 4 then 2 else if comb ≥ 2 then 1 else 0

/-- The 64-bit mask a logical immediate names, or `none` for a reserved
encoding. An element of `2^len` bits holds `imms + 1` low ones (counted
within the element), rotated right by `immr`, and is repeated to fill 64
bits. Reserved: `N:NOT(imms)` below 2, or the run filling the whole element.
-/
def bitMask (n : Fin 2) (immr imms : Fin 64) : Option (BitVec 64) :=
  let comb := n.val * 64 + (63 - imms.val)
  let len := elemLog comb
  let levels := 2 ^ len - 1
  if len < 1 || imms.val &&& levels == levels then none else
  let s := imms.val &&& levels
  let r := immr.val &&& levels
  let e := 2 ^ len
  let welem := 2 ^ (s + 1) - 1
  let rot := ((welem >>> r) ||| (welem <<< (e - r))) % 2 ^ e
  some (BitVec.ofNat 64 ((List.range (64 / e)).foldl (fun acc i => acc ||| (rot <<< (i * e))) 0))

/-- Decode one 32-bit instruction word. `none` means "not in this cut's
scope": a 32-bit variant, a shifted or extended register form beyond
LSL, an inverted logical form (BIC and kin), or an encoding this model
does not cover. -/
def decode (w : BitVec 32) : Option Instr :=
  let x := w.toNat
  let f := field x
  let top6 := f 31 26
  -- Unconditional branch, immediate: 000101 is B, 100101 is BL.
  if top6 == 0b000101 then some (.b (f 25 0))
  else if top6 == 0b100101 then some (.bl (f 25 0))
  -- Data processing, immediate: ADD/ADDS/SUB/SUBS, 64-bit, no shift.
  -- op [30] picks ADD or SUB and S [29] picks the flag-setting form.
  else if f 31 31 == 1 && f 28 24 == 0b10001 && f 23 22 == 0 then
    match mkFin (f 4 0) 32, mkFin (f 9 5) 32 with
    | some rd, some rn =>
      let imm := f 21 10
      some (match f 30 30 == 1, f 29 29 == 1 with
        | false, false => .addImm rd rn imm
        | false, true => .addsImm rd rn imm
        | true, false => .subImm rd rn imm
        | true, true => .subsImm rd rn imm)
    | _, _ => none
  -- Data processing, register: ADD/ADDS/SUB/SUBS, 64-bit, LSL only.
  -- Bit [21] = 0 tells the shifted form from the extended-register form.
  else if f 31 31 == 1 && f 28 24 == 0b01011 && f 23 22 == 0 && f 21 21 == 0 then
    match mkFin (f 4 0) 32, mkFin (f 9 5) 32, mkFin (f 20 16) 32 with
    | some rd, some rn, some rm =>
      let amt := f 15 10
      some (match f 30 30 == 1, f 29 29 == 1 with
        | false, false => .addReg rd rn rm amt
        | false, true => .addsReg rd rn rm amt
        | true, false => .subReg rd rn rm amt
        | true, true => .subsReg rd rn rm amt)
    | _, _, _ => none
  -- Data processing, extended register: ADD/ADDS/SUB/SUBS, 64-bit. opt
  -- [23:22] = 00 and bit [21] = 1; imm3 [12:10] above 4 is reserved.
  else if f 31 31 == 1 && f 28 24 == 0b01011 && f 23 22 == 0 && f 21 21 == 1
      && f 12 10 ≤ 4 then
    match mkFin (f 4 0) 32, mkFin (f 9 5) 32, mkFin (f 20 16) 32, mkFin (f 15 13) 8 with
    | some rd, some rn, some rm, some opt =>
      let amt := f 12 10
      some (match f 30 30 == 1, f 29 29 == 1 with
        | false, false => .addExt rd rn rm opt amt
        | false, true => .addsExt rd rn rm opt amt
        | true, false => .subExt rd rn rm opt amt
        | true, true => .subsExt rd rn rm opt amt)
    | _, _, _, _ => none
  -- Logical, shifted register: AND/ORR/EOR/ANDS, 64-bit, LSL only and
  -- N [21] = 0 (N = 1 is BIC/ORN/EON/BICS). opc [30:29] picks the form.
  else if f 31 31 == 1 && f 28 24 == 0b01010 && f 23 22 == 0 && f 21 21 == 0 then
    match mkFin (f 4 0) 32, mkFin (f 9 5) 32, mkFin (f 20 16) 32 with
    | some rd, some rn, some rm =>
      let amt := f 15 10
      some (match f 30 29 with
        | 0 => .andReg rd rn rm amt
        | 1 => .orrReg rd rn rm amt
        | 2 => .eorReg rd rn rm amt
        | _ => .andsReg rd rn rm amt)
    | _, _, _ => none
  -- Conditional branch: 01010100 in [31:24], o0 [4] = 0.
  else if f 31 24 == 0x54 && f 4 4 == 0 then
    match mkFin (f 3 0) 16 with
    | some cond => some (.bCond cond (f 23 5))
    | none => none
  -- Test and branch: 011011 in [30:25], op [24] picks TBNZ, and the bit
  -- number is b5 [31] then b40 [23:19].
  else if f 30 25 == 0b011011 then
    match mkFin (f 4 0) 32, mkFin (f 31 31 * 32 + f 23 19) 64 with
    | some rt, some bit =>
      some (if f 24 24 == 0 then .tbz rt bit (f 18 5) else .tbnz rt bit (f 18 5))
    | _, _ => none
  -- Compare and branch, 64-bit: 1011010 in [31:25], op [24] picks CBNZ.
  else if f 31 25 == 0b1011010 then
    match mkFin (f 4 0) 32 with
    | some rt => some (if f 24 24 == 0 then .cbz rt (f 23 5) else .cbnz rt (f 23 5))
    | none => none
  -- Logical, immediate: AND/ORR/EOR/ANDS, 64-bit. 100100 in [28:23], opc
  -- [30:29] picks the form; fields that name no mask do not decode.
  else if f 31 31 == 1 && f 28 23 == 0b100100 then
    match mkFin (f 4 0) 32, mkFin (f 9 5) 32, mkFin (f 22 22) 2, mkFin (f 21 16) 64,
        mkFin (f 15 10) 64 with
    | some rd, some rn, some n, some immr, some imms =>
      match bitMask n immr imms with
      | none => none
      | some _ => some (match f 30 29 with
        | 0 => .andImm rd rn n immr imms
        | 1 => .orrImm rd rn n immr imms
        | 2 => .eorImm rd rn n immr imms
        | _ => .andsImm rd rn n immr imms)
    | _, _, _, _, _ => none
  -- Load/store pair, 64-bit integer: opc = 10, 101, V = 0, then idx
  -- [24:23] (0 is the non-temporal LDNP/STNP, not in scope). The
  -- CONSTRAINED UNPREDICTABLE encodings do not decode: writeback with
  -- Rt or Rt2 equal to a general-purpose Rn, and LDP with Rt = Rt2.
  else if f 31 25 == 0b1010100 && f 24 23 != 0 then
    match mkFin (f 4 0) 32, mkFin (f 14 10) 32, mkFin (f 9 5) 32, mkFin (f 24 23) 4 with
    | some rt, some rt2, some rn, some idx =>
      let load := f 22 22 == 1
      let wback := idx.val != 2
      if wback && rn.val != 31 && (rt == rn || rt2 == rn) then none
      else if load && rt == rt2 then none
      else some (if load then .ldp rt rt2 rn idx (f 21 15) else .stp rt rt2 rn idx (f 21 15))
    | _, _, _, _ => none
  -- Wide immediate: MOVZ (opc = 10), MOVK (opc = 11), 64-bit.
  else if f 31 31 == 1 && f 28 23 == 0b100101 then
    match mkFin (f 4 0) 32, mkFin (f 22 21) 4 with
    | some rd, some hw =>
      if f 30 29 == 0b10 then some (.movZ rd (f 20 5) hw)
      else if f 30 29 == 0b11 then some (.movK rd (f 20 5) hw)
      else none
    | _, _ => none
  -- Load and store, 64-bit, unsigned immediate offset: size = 11,
  -- fixed 111001, opc 01 is LDR and 00 is STR.
  else if top6 == 0b111110 && f 29 24 == 0b111001 then
    match mkFin (f 4 0) 32, mkFin (f 9 5) 32 with
    | some rt, some rn =>
      if f 23 22 == 0b01 then some (.ldr rt rn (f 21 10))
      else if f 23 22 == 0b00 then some (.str rt rn (f 21 10))
      else none
    | _, _ => none
  -- Return: 1101011001011111 in bits 31..16, zero fields elsewhere.
  else if f 31 16 == 0xD65F && f 15 10 == 0 && f 4 0 == 0 then
    match mkFin (f 9 5) 32 with
    | some rn => some (.ret rn)
    | none => none
  else none

end A64

end -- public section
