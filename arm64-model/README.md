# An A64 (AArch64) integer model, started

The first cut of the AArch64 model for the Open Rattle roadmap: stage S2 of
epic #1, [issue #7](https://github.com/openrattleorg/rattle/issues/7). It is a
standalone Lean 4 package in the style of `x86-model/x86/lean`, with no
dependencies beyond Lean core.

## Scope

64-bit A64, user mode. Decode, encode and execute for:

- `ADD`/`SUB`, immediate and register variants (the register variant takes
  an LSL shift amount only)
- `MOVZ`/`MOVK`
- `LDR`/`STR`, immediate unsigned offset (scaled by 8)
- `LDP`/`STP`, 64-bit, signed offset, pre-index and post-index (imm7
  scaled by 8), so `stp x29, x30, [sp, #-16]!` and `ldp x29, x30, [sp],
  #16`; the CONSTRAINED UNPREDICTABLE encodings (writeback onto `Rt` or
  `Rt2`, `LDP` into one register twice) do not decode
- `B`, `BL`, `RET`
- `ADDS`/`SUBS`, immediate and register (LSL only), which set NZCV;
  `CMP` and `CMN` are these with `Rd = 31`
- `AND`/`ORR`/`EOR`/`ANDS`, shifted register (LSL only); `MOV Xd, Xm`
  is `ORR Xd, XZR, Xm` and `TST` is `ANDS` with `Rd = 31`
- `B.cond` (all sixteen condition codes), `CBZ`/`CBNZ`, `TBZ`/`TBNZ`
- `AND`/`ORR`/`EOR`/`ANDS`, immediate: any 64-bit bitmask immediate
  (`and x0, x1, #0xff`, `mov x0, #0x5555555555555555`, `tst x1, #0xf0`);
  encodings that name no mask do not decode
- `ADD`/`SUB`/`ADDS`/`SUBS`, extended register: `Rm` zero- or
  sign-extended from a byte, halfword, word or doubleword, then shifted
  left by 0 to 4 (so `add x0, x1, w2, sxtw #3` and `add sp, sp, x1`)

State: NZCV, 31 general-purpose registers, SP, PC, and two partial maps:
`code`, keyed by 4-aligned instruction addresses, and `mem`, keyed by byte
addresses. `step` yields `none` on a fetch miss or an undecodable word; no
faults are modelled. An LDR from an unmapped address reads as zero.

Register 31 means what real A64 says for each field. It is SP as the base
of `LDR`/`STR`/`LDP`/`STP`, as `Rd` or `Rn` of `ADD`/`SUB` immediate or extended
register (so `MOV` to and from SP), as `Rn` of `ADDS`/`SUBS` immediate or
extended register (so `CMP SP, #n`), and as `Rd` of `AND`/`ORR`/`EOR`
immediate (so `and sp, x1, #0xfffffffffffffff0`). Everywhere else it is XZR: reads
yield zero and writes are discarded. An SP that is not 16-byte aligned is
not checked; hardware faults on a load or store through one.

Deliberately out of scope for this cut: 32-bit variants, shifted-register
forms beyond LSL, the inverted logical forms (`BIC`, `ORN`, `EON`, `BICS`),
other loads and stores (`LDNP`/`STNP`, 32-bit and byte forms, register
offsets, `LDUR`/`STUR`, pre- and post-index `LDR`/`STR`), the system and
SIMD instruction spaces, and faults, including the SP alignment fault.

## Encodings

The field layouts were derived from the A64 encoding space and reconciled
against the anchor words of issue #7; every anchor is asserted in
`test/A64Test/Anchors.lean`. The forms in scope also match instructions
assembled with llvm-mc (LLVM, Apache 2.0 WITH LLVM-exception), used only as
an oracle. No specification text is copied.

## Building and testing

With elan and the pinned toolchain:

    lake build

The tests are Lean theorems — the anchors, encode/decode round-trips for
every form, and execution sequences with hand-computed results — checked
when `A64Test` builds, in the style of x86-model's example library.

## Co-simulation

Not done yet: nothing here has been run against real ARM64 hardware or
Sail-arm. That is the next step for issue #7 (real ARM64 hardware, or the
free ubuntu-24.04-arm CI runners once a maintainer adds a workflow).
