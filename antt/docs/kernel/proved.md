# antt-proved

`kernels/proved` and the three crates below it are the second kernel behind the wire (`wire.md`). `antt-core` runs it, and a build by `tools/cfg/recheck.toml` asks it after each yes of `antt-judge`.
Charon and Aeneas translate its rules to Lean, where that translation is proved sound. The proof is not published, and is kept outside this tree. Paths of Lean files below are from the proof's folder `Antt`.

## What is proved

`Main.lean`, on Lean's three axioms. Suppose that the translated kernel says yes to a sequence of parts. Take a set of items that holds all that its items mention and the types of literals, none of it on trust.

- The set is well formed by the rules in `Rules/`.
- If it has no axiom and lacks no body, it has a model, and none of its unsealed definitions states as its type a data type with no level, parameter, index or constructor, such as ⊥. Of a seal, or an alias of such a type, this follows from the model, and is not stated.

`bytes_to_verdict` says the same, with the same limit, of the bytes of a session's frames and of which of them got a yes.

`antt-core` has the kernel check each body that it keeps, and then asks the kernel's own tables whether these premises hold (`census.rs`, which is not proved). The build that rechecks does not: it hands over on trust what it loads and the bodies that were promised.

## What is not

- **The rules of `theory.md`.** The proof's rules are looser in places: universes are cumulative, annotations are dropped, a sealed constant is its definition, and injectivity of most formers is a rule. They are stricter elsewhere, so the consistency of `theory.md` doesn't follow. It says nothing of sealing, nor of `antt-judge`.
- **A model under an axiom.** An item that rests on `lem` or `ac` is derivable from it by those rules, and no more is shown.
- **A live session,** or the build that rechecks: the theorem is of a whole recheck.
- **That a no is right,** or that the reads in an answer are whole. A panic, an overflow and a limit count as refusals; at the first two, `antt-core` checks the inputs again in order, and doesn't pass.
- **That the door runs as described.** `Session.lean` and `Exchanges.lean` describe by hand how `kernels/proved/src/lib.rs` drives the translated code.

## What a yes rests on

- `kernels/proved`, as the head of its `lib.rs` says; `knot.rs`; the store's `raw.rs`, `pool.rs` and `life.rs`, against `Refine/Store/Raw.lean`; `antt-proved-wide` and `num-bigint`, against `Refine/Std.lean`. Miri runs over the store and over small sessions (`kernels/proved/miri.sh`), but not over a heap that grows.
- That each function under `advice/` and in the store's `hint.rs` depends on its arguments alone, but that `hint.rs` may unwind for lack of room and picks addresses at random; that neither advice nor `shelf.rs` keeps a tree past a task; that no tree of a draft heap outlives its part; and that each lasting heap lives as long as its session.
- Charon, Aeneas and its models of std, both with patches of ours; the two scripts that drive them; Lean's kernel; rustc. Overflow checks must be on, which `Kernel::open` tests for the four crates and not for `num-bigint`.
- The statements themselves: `Main`, `Session`, `Exchanges`, `Wire/`, `Rules/`, `Syntax/`, `Model/`, and the definitions that these take from `Refine/` (`StoreSpec`, `Store/Inst`, `Door/Abs`, `Data/Wire`) and `Meta/`. Read a change to them as a change to the claim.

A script, which is not published, translates the crates, builds the proof from nothing, checks its axioms, has Lean's kernel check it again, and then records the sums of what it checked. A check of ours, which is not published, fails if the crates have changed since, or the proof where it is laid over this tree. The translation is made at each run and is not kept; the record has its sum and the proof's.

## How the Rust is written

Texts and values are one sort of tree (`tag.rs`), and each denotes a term (`Refine/Den.lean`). The only state is the memo, and each row of it claims the postcondition of the function that wrote it (`Refine/Spec.lean`). A closure that is entered often is partially evaluated into register code (`lower.rs`, `code.rs`).

- `m` is the first parameter. A refusal is `want(ok, KIND)` or `no!(KIND)`, and does not return.
- Use `while` loops, one to a function where it can be, and no closures, iterators, traits, `Option`, `?` or returned borrows. Keep functions short, since paths multiply in the proof.
- Calls to a later module, and recursion, go through `knot.rs`, which tests the stack. A small function may call itself after `advice::stack`.
- What cannot turn a no into a wrong yes is advice, in safe Rust that keeps the duties above: what to unfold, budgets, reads, seals.

Each thread loads and checks a part over its own copy of the table, and makes lasting nodes in a heap of its own; a pool (`pool.rs`) keeps equal trees one word. A judgment or a large body is loaded in the thread's draft heap, which shares the lasting nodes and is emptied for the next. Once such a body has passed, it is packed into bytes (`shelf.rs`), `admit::packs` tests that they unpack to the same tree, and the table gets a stub with its type. The body is unpacked, outside the session's lock, when a later part may need it.

## Where it differs from `antt-judge`

- It checks more: the annotations of `vproj` against `vin` and of `cap` against `box`, the parameters of path constructors, the types of an eliminator's methods, the laws of each native operation, and the three built-in definitions.
- It may name another kind for the same refusal. The kinds that fixtures pin are `antt-judge`'s.
- It counts steps in its own way, and meets a limit on some long computations that `antt-judge` ends. For example, a loop may compute a costly accumulator that it never reads, when it gets stuck on a seal or an axiom first. It skips that work while the sealed body is packed, so whether such a text meets a limit can turn on `-j`. Its cost grows steeply with width: the faces of a system, the atoms of a cofibration, the recursive fields of a constructor. It reads a string that is not ASCII from its start at each `char_at` and `slice`, and `find` can cost the product of the two lengths.
- Reading a part has a limit, from the steps that `wire.md` gives it, counted in this kernel's own way. A constructor's boundary is read as a tree, without its sharing, a long level or system counts at each use, and the dimensions of a constructor at each face. So a small file with much sharing can meet the limit where `antt-judge` passes.
- Its grammar, on which the proof does not rest, tests the class (term, dimension, cofibration, proof) of each variable. A shared term is tested by a list of its variables from 64 or more binders out, or, with very many, walked again under each list of classes. Making long lists and walking again count toward that limit and the limit of bytes. In a part on trust such variables are tested under one scope alone.
- It recurses on the native stack. Conversion goes down a long chain of last fields (a numeral, a list) in a loop, so such a chain as a rule ends at the limit of steps or of memory. Other depth meets the limit of the stack: 1 GiB holds some 0.8 million calls that each force the next, 1.5 million nested neutrals, or 1.8 million constructors nested in an earlier field.
- Its reads are wider: an item that only mentions a type with literals counts among those that took an answer from native code, so that count may differ with `-j`.
- It keeps every body, packed or as a tree. A task that meets a packed body starts again with it, under new limits, and the eighth time gets all on which it rests.
- Each heap, one for the session and three for each thread, reserves up to 128 GiB of address space. Under `ulimit -v` or `-d` a heap begins small and grows in place, and no room is the limit of memory; an allocation outside the heaps that fails still ends the process with no verdict. It runs on Linux, macOS and Windows; only Linux reads what `ulimit` leaves. On macOS the pages that a reset gives back are mapped afresh, since its `MADV_DONTNEED` may leave their bytes, and a cell must read as zero until it is written.
