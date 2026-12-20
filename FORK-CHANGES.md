# What this fork changes in upstream's files

Open Rattle adds files freely, but every file it **edits, renames or deletes** from [anthropics/rattle](https://github.com/anthropics/rattle) is listed here with the reason. Each one can conflict when we merge upstream, and Apache 2.0 section 4(b) asks that changed files say so.

Rules:

- Prefer a new file to an edit of an upstream file: wrap, don't edit.
- An edit, rename or delete of an upstream file adds or updates its row here in the same PR. `.github/scripts/fork_changes.py` checks this list against the real diff from upstream.
- When upstream takes one of these changes, the row goes away.

| File | Change | Why |
|---|---|---|
| `AGENTS.md` | edited | Point agents at this fork's process and checks |
| `CLAUDE.md` | edited | This fork's merge rules: topic branch, PR, CI, merge commit |
| `NOTICE` | edited | Upstream's notice kept; a paragraph saying this is a community fork added |
| `README.md` | edited | Fork name, how to contribute, roadmap and governance links |
| `rattle/REPO.bazel` | edited | `tests/packages` is a module of its own (#69) |
| `rattle/docs/REFERENCE.md` | edited | How to use a package through Buzztail (#69); `--target x86_64-windows`, which `build` refuses, and the files `NAME.windows.rt` (#294); a Windows `rattle` reads a root given with `\` (#291) |
| `rattle/examples/zlib/benchmark/README.md` | edited | Document the warm-up for large files (#90) |
| `rattle/examples/zlib/benchmark/time-batch.js` | edited | Warm up even when every partner file is at least 12 MiB (#90) |
| `rattle/library/std/README.md` | edited | Say the resolver keeps a nameserver whose IPv6 address has a zone (#148, #105) |
| `rattle/library/std/src/net/dns/settings.rt` | edited | Read a nameserver's zone as its scope id instead of skipping the line (#148, #105) |
| `rattle/library/std/tests/system/dns/messages.rt` | edited | Test a nameserver with a zone (#148) |
| `rattle/library/std/tests/system/dns/messages.txt` | edited | Expected output for that test (#148) |
| `antt/.gitignore` | edited | Ignore the marker files the tool self-tests use |
| `antt/Cargo.lock` | edited | Dependency for reading the macOS build id; `antt-meter` uses `antt-process-sys` on macOS and Windows |
| `antt/crates/antt-cli/src/lib.rs` | edited | Include proof goals in project JSON reports on request (#127) |
| `antt/crates/antt-tactics/src/grind/shown.rs` | edited | Show inputs before derived subterms in short counterexamples (#91) |
| `antt/crates/antt/tests/grind.rs` | edited | Check that a deciding field survives the value limit in text and JSON (#91); Windows: write the project file's paths with `/` (#289) |
| `antt/crates/antt/tests/cli_flags.rs` | edited | Check that report accepts the goals flag (#127); Windows: a cache folder that is absolute there (#289) |
| `antt/crates/antt/tests/cli_report_project.rs` | edited | Check project goals against file reports and over the cache (#127) |
| `antt/docs/tooling.md` | edited | Document how to read a project's goals in one run (#127) |
| `antt/README.md` | edited | macOS cache support, the gate CI runs, Linux and ARM64 notes |
| `antt/crates/antt-cli/src/lib.rs` | edited | `antt check` writes the project YAML templates a repository lacks |
| `antt/crates/antt/build.rs` | edited | Windows: ask the linker for a hash of the program, the build id there (#16) |
| `antt/crates/antt-elab/src/tests/modules.rs` | edited | Exercise the stack limit with and without incremental compilation and check the reason for refusal; Windows: links through `try_link`, names that Windows cannot hold left out, the built-in file only where the program has a build id (#16) |
| `antt/crates/antt-elab/src/interface.rs` | edited | Windows: read at a place with `seek_read` (#16) |
| `antt/crates/antt-elab/src/session/below.rs` | edited | Windows: hold a folder of parts open by its file id (`antt-process-sys`), so that a folder that a step replaced is seen there as on Unix (#16) |
| `antt/crates/antt-values/src/raw.rs` | edited | Windows: the five memory calls over `VirtualAlloc`, behind the code that Unix runs; a test in steps of 64 KiB (#16) |
| `antt/docs/overview.md` | edited | Say this fork takes contributions and describe the macOS cache and process memory limit |
| `antt/crates/antt-core/tests/core/shown.rs` | edited | Skip the `/dev/full` case off Linux: macOS and Windows have none |
| `antt/crates/antt-core/tests/core/forged.rs` | edited | Windows: leave out file names that it does not have |
| `antt/crates/antt-core/tests/core/honest.rs` | edited | The same, and `mkfifo` |
| `antt/crates/antt-core/src/lib.rs` | edited | Windows: the proved kernel runs there too (#16) |
| `antt/crates/antt-core/tests/common/mod.rs` | edited | Windows: no `timeout` of coreutils |
| `antt/crates/antt-elab/Cargo.toml` | edited | Dependency for reading the macOS build id |
| `antt/crates/antt-elab/build.rs` | edited | Stamp the source state, so the cache can tell builds apart |
| `antt/crates/antt-elab/src/artifact.rs` | edited | Use the Mach-O `LC_UUID` as the build id on macOS (trusted base: the cache identity) |
| `antt/crates/antt-lsp/src/server.rs` | edited | No `..` in the URI of a definition (#43); read `file:/a` and `file://localhost/a` as local paths (#44) |
| `antt/crates/antt-lsp/src/server.rs` | edited | No `..` in the URI of a definition (#43); no answer for a position that the text does not have (#42) |
| `antt/crates/antt-lsp/src/position.rs` | edited | Bound repeated UTF-16 prefix scans on long lines with sparse checkpoints (#94) |
| `antt/crates/antt-lsp/src/server.rs` | edited | Reuse the line index across requests and unchanged saves (#94) |
| `antt/crates/antt-lsp/src/info.rs` | edited | Reuse the main text's line map for diagnostics in `antt info` and `antt tokens` |
| `antt/crates/antt-lsp/src/tests.rs` | edited | Check UTF-16 positions on long lines and index replacement after edits (#94). Check that each answer indexes the main text once |
| `antt/crates/antt-elab/Cargo.toml` | edited | Dependency for reading the build id on macOS and Windows |
| `antt/crates/antt-elab/build.rs` | edited | Stamp the source state, so the cache can tell builds apart; on Windows as on macOS |
| `antt/crates/antt-elab/src/artifact.rs` | edited | Use the Mach-O `LC_UUID` as the build id on macOS, and the hash of `/Brepro` on Windows (trusted base: the cache identity) |
| `antt/crates/antt-lsp/src/server.rs` | edited | No `..` in the URI of a definition (#43) |
| `antt/crates/antt-lsp/src/server.rs` | edited | URIs of paths with a drive letter (#289) |
| `antt/crates/antt-lsp/src/tests.rs` | edited | Tests for the changes to `server.rs` |
| `antt/crates/antt-lsp/src/tests.rs` | edited | Test for the URIs of paths with a drive letter (#289) |
| `antt/crates/antt-refiner/src/call.rs` | edited | Follows the rename of `con.rs` (#33) |
| `antt/kernels/judge/miri-checked` | edited | The record of the Miri run over the changed `raw.rs` (#16) |
| `antt/kernels/judge/src/conv.rs` | edited | Windows: a test of a heap larger than the kernel ever takes there is ignored (#16) |
| `antt/kernels/judge/src/raw.rs` | edited | Windows: the five memory calls over `VirtualAlloc`, behind the code that Unix runs (#16) |
| `antt/kernels/proved/miri-checked` | edited | The record of the newest run |
| `antt/kernels/proved/store/src/raw.rs` | edited | Windows: `mmap`, `munmap` and `madvise` over `VirtualAlloc` and `VirtualFree`, behind the calls that Unix makes, so `antt-core` links there, and the bytes that may still be committed, so a heap grows as it is used (#16) |
| `antt/kernels/proved/store/src/hint.rs` | edited | Windows: what may still be committed limits a heap (#16) |
| `antt/kernels/proved/store/src/life/tests.rs` | edited | The test under `ulimit` is for Unix |
| `antt/kernels/proved/tests/ulimit.rs` | edited | These tests are for Unix |
| `antt/kernels/proved/store/src/raw/tests.rs` | edited | Tests of a large heap after a reset, and of the steps on Windows |
| `antt/mathlib/GUIDE.md` | edited | Say that the module for `Con` is `Names.Con_` (#33) |
| `antt/mathlib/third_party/mathlib/src/Names/Con.antt` | renamed to `Names/Con_.antt` | `CON` is a reserved name on Windows, so the file could not be checked out there (#33) |
| `antt/tools/agda2antt/src/emit/mod.rs` | edited | Override file names escape the characters Windows refuses (`*` as `%2A`) (#33) |
| `antt/tools/agda2antt/src/main.rs` | edited | Look overrides up by the escaped file name (#33) |
| `antt/third_party/cubical/overrides/Cubical.Hits.Pushout.Properties/pushout_iso*.antt` | renamed to `pushout_iso%2A.antt` | `*` cannot stand in a file name on Windows (#33) |
| `antt/port/cubical/overrides/Cubical.Hits.Pushout.Properties/pushout_iso*.antt` | renamed to `pushout_iso%2A.antt` | The link to the file above, renamed with it (#33) |
| `antt/third_party/cubical/src/Cubical/Hits/Pushout/Properties.antt` | edited | The comment naming the override file gives its new name (#33) |
| `antt/crates/antt-refiner/src/con.rs` | renamed to `constructors.rs` | `CON` is a reserved name on Windows, so the file could not be checked out there (#33) |
| `antt/crates/antt-refiner/src/lib.rs` | edited | Follows the rename of `con.rs` (#33) |
| `antt/crates/antt-process-sys/src/lib.rs` | edited | macOS process limits, resident size and physical memory; Windows: `pid_alive` by `OpenProcess`, the unix-only calls gated; the running program's image on Windows; what a process and the machine hold of memory there; who an open file or folder is (`file_id`); how many names a file has (`link_count`), so that `antt fmt` keeps hard links on Windows (#16) |
| `antt/crates/antt-meter/src/lib.rs` | edited | Read with `seek_read` on Windows. Watch process memory and set a default limit on Windows and macOS |
| `antt/crates/antt-meter/Cargo.toml` | edited | Use `antt-process-sys` for memory readings on macOS and Windows |
| `antt/crates/antt-appendvec/miri-checked` | edited | New Miri record for the Windows `reserve.rs` (Miri run by @AlxcBTW, #83); new Miri record for the commit by use (#289) |
| `antt/crates/antt-appendvec/src/reserve.rs` | edited | Windows: reserve and commit with `VirtualAlloc`, the system calls behind a per-OS `sys` module; commit a table in chunks that grow from 256 KiB to 64 MiB, and an index tier exactly, so that commit charge follows use (#289) |
| `antt/docs/debug-only-checks.md` | edited | The `reserve.rs` row follows the release into the per-OS `sys` module |
| `antt/crates/antt/tests/cli_cache_on_trust.rs` | edited | Skip the `/dev/full` case off Linux |
| `antt/crates/antt/tests/cli_streams_that_cannot_be_written.rs` | edited | Skip the `/dev/full` and `ulimit -v` cases on macOS; Windows: leave out the case that needs a shell, and write an editor's URI (#289) |
| `antt/devloop.sh` | edited | `DEVLOOP_SERIAL=1`, so the landing gate fits a 16 GB free runner |
| `antt/docs/README.md` | edited | Index rows for the macOS build page, the first-proof tutorial and the Windows build id |
| `antt/devloop.sh` | edited | `DEVLOOP_SERIAL=1`, so the landing gate fits a 16 GB free runner; a Miri record as `miri.sh` writes it in this tree is taken |
| `antt/docs/README.md` | edited | Index rows for the macOS build page and the first-proof tutorial |
| `antt/tools/long-mismatches/long_mismatches.py` | edited | Self-test stand-ins signalled by a marker file, not an environment variable |
| `antt/tools/paste-back/paste_back.py` | edited | Same as above |
| `antt/tools/sketch-sweep/sweep.py` | edited | Its self-test passes on macOS |
| `antt/tools/par-tests/par_tests.py` | edited | Reject empty paths for `--ignored` and `--without` before running tests (#146) |
| `x86-model/x86-examples/nginx/run.sh` | edited | Stop the server only if the pid that the guest wrote is a process of this run (#97) |
| `x86-model/x86-examples/doom/run.sh` | edited | Keep the guest's frame names whole and out of `mv`'s options, and replace its links rather than follow them (#97) |
| `x86-model/x86-run/host.c` | edited | A forked runner drops the timers it copied, and `signal` is atomic, since `watch` reads it while the runner sets it (#136) |
| `x86-model/x86-run/timers.c` | edited | `forget_timers`, for a forked runner (#136) |
| `x86-model/x86-run/timers.h` | edited | Declare `forget_timers` (#136) |
| `antt/crates/antt-cli/src/lib.rs` | edited | `antt interface` replaces nothing at FILE or FILE.record but its own interface and record, or a link (#103) |
| `antt/crates/antt/tests/cli_interface.rs` | edited | A test for the change to `antt interface` (#103); Windows: leave out what needs links (#289) |
| `antt/docs/tooling.md` | edited | Say which files `antt interface` will not write over (#103) |
| `antt/docs/core-checker.md` | edited | The proved kernel runs on Windows too |
| `antt/crates/antt-cli/src/lib.rs` | edited | `antt help NAME` for no command is a usage error, as `antt NAME --help` is (#130) |
| `antt/crates/antt-cli/src/lib.rs` | edited | Help describes `--process-memory` on Windows and macOS |
| `antt/crates/antt/tests/cli_process_memory.rs` | edited | Run the process memory tests on macOS as well as Linux |
| `antt/crates/antt-cli/src/lib.rs` | edited | `antt info` takes a path with a drive letter (#289). `antt tokens` and `antt info` count columns from marks within long lines |
| `antt/docs/layout.md` | edited | Describe the memory limit on Windows and macOS; `antt-elab` links `antt-process-sys` on Windows (#16) |
| `antt/docs/packaging.md` | edited | What `antt-process-sys` asks on Windows and macOS, and of an open folder (#16) |
| `antt/crates/antt/tests/cli_flags.rs` | edited | A test for `antt help NAME` with no such command (#130) |
| `antt/README.md` | edited | The `Bag` example in the form `antt fmt` writes (#135) |
| `antt/docs/images/example-dark.svg` | edited | The `Bag` example in the form `antt fmt` writes (#135) |
| `antt/docs/images/example-light.svg` | edited | The `Bag` example in the form `antt fmt` writes (#135) |
| `antt/docs/primer/src/Snippets.antt` | edited | Drop three unused imports (#132) |
| `rattle/compiler/cli/rattle/src/inputs.rt` | edited | Hash only the value of `--env` that counts, the last (#122) |
| `rattle/logic/floats/antt-project.json` | edited | Enable the `char` and `string` extensions its mounted libraries use (#131) |
| `rattle/compiler/resolve/src/attributes.rt` | edited | `#[inline]` takes one lone word at most, and only once (#121) |
| `rattle/compiler/resolve/src/error.rt` | edited | Messages name `"win64"` among the accepted ABIs, and the message for a safe block names it (#294) |
| `rattle/compiler/resolve/src/headers.rt` | edited | Export `function_abi` for pointer types (#294) |
| `rattle/compiler/resolve/src/headers/extern_function.rt` | edited | Mark win64 imports and `extern "win64" fn` items in their signature (#294) |
| `rattle/compiler/resolve/src/headers/function.rt` | edited | Destructure `Foreign::Function` with `..` for its new field (#294) |
| `rattle/compiler/resolve/src/headers/lang.rt` | edited | `Win64Fn` is a struct lang item with one type parameter (#294) |
| `rattle/compiler/resolve/src/scope/implicit.rt` | edited | A `Win64Fn` holds a C-like pointer, which is not assumed unconditional (#294) |
| `rattle/compiler/resolve/src/scope/lifetime.rt` | edited | `extern "win64" fn(..)` in a type (#294) |
| `rattle/compiler/typeck/proofs/Answers/Message.antt` | edited | The hand proof of `pieces_of` has one more case, for the new `extern "win64" fn(` arm, and the names of later cases move by one (#294) |
| `rattle/compiler/typeck/src/checker/calls/function_values.rt` | edited | A win64 function used as a value is a `Win64Fn` that wraps the same `ExternFn` (#294) |
| `rattle/compiler/types/lang_items/src/expected.rt` | edited | How `Win64Fn` is declared (#294) |
| `rattle/compiler/types/proofs/Answers/Items.antt` | edited | One more lang item in the tag proof (#294) |
| `rattle/compiler/types/proofs/Answers/Lang.antt` | edited | One more lang item in the encoding proof (#294) |
| `rattle/compiler/types/specs/Closure/Mentions.antt` | edited | Parameters and sort of `Win64Fn` (#294) |
| `rattle/compiler/types/specs/Formats/LangLangItem.antt` | edited | `Win64Fn` in the list of lang items (#294) |
| `rattle/compiler/types/specs/Tags/LangLangItem.antt` | edited | Tag 172 for `Win64Fn` (#294) |
| `rattle/compiler/types/src/closed.rt` | edited | Sort and parameters of `Win64Fn` (#294) |
| `rattle/compiler/types/src/lang.rt` | edited | The lang item `Win64Fn`, 172, "win64_fn" (#294) |
| `rattle/library/core/src/ffi/function.rt` | edited | The struct `Win64Fn` (#294) |
| `rattle/third_party/rust/compiler/resolve/src/scope/ty.rt` | edited | Build `Win64Fn<fn(..)>` for `extern "win64" fn(..)` (#294) |
| `rattle/compiler/typeck/src/message.rt` | edited | `extern "win64" fn(..)` in the names of types (#294) |
| `rattle/compiler/types/proofs/Answers/Item/Signature.antt` | edited | The hand proofs of `Signature`'s decode and encode have one more step, for the new `is_win64` field (#294) |
| `rattle/compiler/types/specs/Formats/Items/ItemSignature.antt` | edited | Format of the new `is_win64` field (#294) |
| `rattle/compiler/types/src/item/members.rt` | edited | `Signature::is_win64` and `make_win64` (#294) |
| `rattle/compiler/types/src/item/signature.rt` | edited | New `is_win64` field, encoded after `is_extern_c` (#294) |
| `rattle/tests/errors/foreign/blocks.stderr` | edited | Expected message names `"win64"` (#294) |
| `rattle/tests/errors/foreign/definitions.stderr` | edited | Expected message names `"win64"` (#294) |
| `rattle/tests/errors/foreign/pointers.stderr` | edited | Expected text of the two layout messages (#294) |
| `rattle/tests/errors/foreign/transparent.stderr` | edited | Expected text of the layout message (#294) |
| `rattle/tests/errors/linked/blocks.stderr` | edited | Expected text of the message for a safe block (#294) |
| `rattle/tests/ffi/transparent/errors/hidden.stderr` | edited | Expected text of the layout message (#294) |
| `rattle/third_party/rust/compiler/typeck/src/checker/calls.rt` | edited | A win64 function used as a value is a `Win64Fn`, which wraps the same `ExternFn` (#294) |
| `rattle/third_party/rust/compiler/typeck/src/checker/structs.rt` | edited | Only the library may name the field of a `Win64Fn`, as for `PinRef`'s, since it holds an `ExternFn` that user code could call with the C convention (#294) |
| `rattle/compiler/backend/abi/ffi/README.md` | edited | Section on `"win64"`: what it does and what it does not (#294) |
| `rattle/compiler/cli/src/messages/compile.rt` | edited | The two layout messages say foreign code, not C, since `"win64"` is foreign code too (#294) |
| `rattle/compiler/resolve/tests/src/errors.rt` | edited | Tests for malformed and repeated `#[inline]` (#121) |
| `rattle/compiler/syntax/expand/src/erase/attribute.rt` | edited | Accept boolean values in inert attributes and require each literal to fill the entire value (#101) |
| `rattle/compiler/syntax/expand/src/fragment.rt` | edited | Share the literal check with inert attribute erasure (#101) |
| `rattle/compiler/syntax/expand/tests/src/lib.rt` | edited | Register regression tests for inert attribute values (#101) |
| `antt/mathlib/README.md` | edited | Require Python 3.11.6+, as 3.10's process pool can hang `check.py` (#106) |
| `rattle/bootstrap/recheck/caches.sh` | edited | List every cache a recheck needs, built compiler logic or not (#107) |
| `rattle/compiler/backend/codegen/quick/src/sweep/sets.rt` | edited | Drop a repeated `#[inline(always)]` so the compiler's own sources pass the repeated-attribute rule (#121) |
| `rattle/compiler/types/src/well_formed/view.rt` | edited | Drop a repeated `#[inline]` so the compiler's own sources pass the repeated-attribute rule (#121) |
| `rattle/compiler/interpreter/src/machine/memory.rt` | edited | Register lazy static allocations by address (#215) |
| `rattle/compiler/syntax/specs/Grammar/Types.antt` | edited | Hint bracket before a char literal; `for` before a quoted token is not a bound (#210) |
| `rattle/compiler/syntax/specs/Hints.antt` | edited | Hint bracket before a char literal; `for` before a quoted token is not a bound (#210) |
| `rattle/compiler/syntax/specs/Internal/Tests.antt` | edited | Hint bracket before a char literal; `for` before a quoted token is not a bound (#210); `As` imported for `at_impl_generics` (#425) |
| `rattle/compiler/syntax/src/parser/hints.rt` | edited | Hint bracket before a char literal; `for` before a quoted token is not a bound (#210) |
| `rattle/compiler/syntax/src/parser/types.rt` | edited | Hint bracket before a char literal; `for` before a quoted token is not a bound (#210) |
| `x86-model/x86-run/confine.c` | edited | A zero-length socket address names no peer (#208) |
| `antt/crates/antt-tactics/src/grind/equal.rs` | edited | Grind peels char and text literals (#211) |
| `antt/crates/antt-tactics/src/grind/witness.rs` | edited | Grind builds record witnesses field by field (#217) |
| `rattle/compiler/syntax/lemmas/Grammar/Items.antt` | edited | impl blocks that start with a qualified path (#219); the fitting proof of `impl_item` follows its generics branch (#425) |
| `rattle/compiler/syntax/lemmas/Grammar/Depth/Items.antt` | edited | The depth of `impl_item` follows its new generics branch (#425) |
| `rattle/compiler/syntax/proofs/Answers/Parser/Items.antt` | edited | The answers for `impl_item` follow its generics branch (#425) |
| `rattle/compiler/syntax/specs/Grammar/Items.antt` | edited | impl blocks that start with a qualified path (#219) |
| `rattle/compiler/syntax/specs/Internal/Productions/Items.antt` | edited | impl blocks that start with a qualified path (#219) |
| `rattle/compiler/syntax/src/parser/items.rt` | edited | impl blocks that start with a qualified path (#219) |
| `rattle/compiler/syntax/tests/src/items.rt` | edited | impl blocks that start with a qualified path (#219) |
| `antt/crates/antt-text/src/copy.rs` | edited | copier writes Path as Printer does in core text (#441) |
| `x86-model/x86-run/docs/DETAILS.md` | edited | x86-run bars TIOCSTI keystroke injection (#455) |
| `rattle/compiler/backend/refinement/linux/tests/src/lib.rt` | edited | SPDX header on the refinement test crates (#479) (#479) |
| `rattle/compiler/backend/refinement/x86/tests/src/lib.rt` | edited | SPDX header on the refinement test crates (#479) (#479) |
| `antt/docs/kernel/proved.md` | edited | The proved kernel runs on macOS |
| `antt/crates/antt-elab/src/tests/elab.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-elab/src/tests/matches_words_of_texts.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-elab/src/tests/matter_matches.golden.txt` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-elab/src/tests/matter_matches.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-elab/src/tests/matter_session.rs` | edited | Mutual blocks cut by call components (#488); Windows: put a file under its folders part by part (#16) |
| `antt/crates/antt-elab/src/tests/tickets.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-matches/src/rec/fixtures.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-matches/src/rec/tests.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-matches/src/rec/together.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-matches/src/why.rs` | edited | Mutual blocks cut by call components (#488) |
| `antt/docs/elaborator/matches/s11.md` | edited | Mutual blocks cut by call components (#488) |
| `antt/crates/antt-elab/src/tests/the_walk/a_child_and_an_item.rs` | edited | Tests pass on macOS's case-blind filesystem (#447) |
| `antt/crates/antt-elab/src/tests/the_walk/behind_a_row.rs` | edited | Tests pass on macOS's case-blind filesystem (#447) |
| `antt/crates/antt/tests/project_gate.rs` | edited | List the callers example as held by a test of its own; Windows: a project's folder is written with `/` before it is looked up in the lists (#16) |
| `antt/crates/antt-cli/src/lib.rs` | edited | On Windows the default cache folder is `%LOCALAPPDATA%\antt\cache` (was `$HOME/.cache/antt`, which a plain Windows shell does not set); `antt fmt` rewrites a hard-linked file in place there too, as on Unix (#16) |
| `antt/docs/packaging.md` | edited | Say where the default cache folder is on Windows |
| `antt/docs/what-accepted-says.md` | edited | Say where the default cache folder is on Windows |
| `antt/crates/antt-export/tests/command.rs` | edited | Windows: leave out the tests that need links, a socket or `ulimit` (#289) |
| `antt/crates/antt/tests/cli_axioms.rs` | edited | Windows: compare paths with `/`; leave out the test that needs links (#289) |
| `antt/crates/antt/tests/cli_fmt_operators.rs` | edited | Windows: leave out the row that needs a link (#289) |
| `antt/crates/antt/tests/cli_import_at_a_limit.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/cli_imports.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/cli_in_part.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/cli_info_fillings.rs` | edited | Windows: compare paths with `/`, in JSON too (#289) |
| `antt/crates/antt/tests/cli_like_a_constructor.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/cli_many_holes.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/cli_native_flag.rs` | edited | Windows: an editor's URI has a third slash before the drive letter (#289) |
| `antt/crates/antt/tests/cli_no_huge_pages.rs` | edited | Only on Linux: it reads `/proc` (#289) |
| `antt/crates/antt/tests/cli_opened_field_cache.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/cli_print_json.rs` | edited | Windows: compare paths with `/`; leave out a path and a command line longer than it takes (#289) |
| `antt/crates/antt/tests/cli_progress.rs` | edited | Windows: leave out the tests that need a pseudo-terminal (#289) |
| `antt/crates/antt/tests/cli_summary.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/cli_unused_use.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/common/consumer.rs` | edited | Windows: make the link to this tree there too (#289) |
| `antt/crates/antt/tests/common/mod.rs` | edited | Windows: helpers that write the paths in antt's output with `/`, and an editor's URI (#289) |
| `antt/crates/antt/tests/common/seen.rs` | edited | A cache's files are named with `/` on Windows too, so `records/` is told from the rest there |
| `antt/crates/antt/tests/descent_second_reading/main.rs` | edited | Trees and texts are named with `/` on Windows too, so the floors of `DESCEND_AT_LEAST` apply there |
| `antt/crates/antt/tests/formers.rs` | edited | Windows: write the project file's paths with `/` (#289) |
| `antt/crates/antt/tests/m_types.rs` | edited | Windows: write the project file's paths with `/` (#289) |
| `antt/crates/antt/tests/omega.rs` | edited | Windows: write the project file's paths with `/` (#289) |
| `antt/crates/antt/tests/report.rs` | edited | Windows: compare paths with `/` (#289) |
| `antt/crates/antt/tests/search_omega.rs` | edited | Windows: write the project file's paths with `/`; leave out the test that needs a shell (#289) |
| `antt/crates/antt/tests/cli_dir_cache.rs` | edited | The sweep test starts `antt --help` for a finished process: Windows has no `true` |
| `antt/crates/antt/tests/incremental_oracle.rs` | edited | A workspace's paths are written with `/` on Windows too, as `EDITS.jsonl` has them |
| `antt/crates/antt-appendvec/src/index.rs` | edited | antt-appendvec: precompute index tier bounds (THEMANnt) (#542); Windows: commit an index tier by tier, as its writer comes to each, and not whole when the session opens; `make_room` asks for that room ahead of an insert (#289) |
| `antt/crates/antt-appendvec/src/tests.rs` | edited | Tests of the growth over every tier boundary with readers, of `make_room`, and of the bytes committed (#289) |
| `antt/crates/antt-terms/src/syntax.rs` | edited | The interners ask their index for room before they push anything, so that a refused commit of its next tier raises the arena's commit refusal with the tables as they were; a test no longer leaks three sessions (#289) |
| `antt/docs/parallelism.md` | edited | The arena's storage text says that tables and indexes commit by growing steps (#289) |
| `rattle/compiler/backend/abi/ffi/adapters/proofs/Answers/Code.antt` | edited | `eqb-refl`, which `code-assemble-loop-step-preserved` uses, since a `Continue` binds the label that a `LoadContinuation` opened (#294) |
| `rattle/compiler/backend/abi/ffi/adapters/proofs/Invariants.antt` | edited | Export the invariants of `code-shim` (#294) |
| `rattle/compiler/backend/abi/ffi/adapters/proofs/Invariants/Code.antt` | edited | Invariants of `assemble` (the one label that can be open is the continuation) and of the two loops of `shim` (#294) |
| `rattle/compiler/backend/abi/ffi/adapters/specs/Allows.antt` | edited | Allow the derived `Clone` of the new `plan::Spill` (#294) |
| `rattle/compiler/backend/abi/ffi/adapters/src/code.rt` | edited | Adapter code for the Microsoft x64 convention, the shim that keeps `rdi`, `rsi` and `xmm6` to `xmm15` whole for a win64 export, and nothing written below `rsp` or skipping a page; `read_part` takes its start as a `u16` and `assemble` refuses a continuation without its pair, so that the crate's proofs hold (#294) |
| `rattle/compiler/backend/abi/ffi/adapters/src/lib.rt` | edited | A win64 export is a shim plus the ordinary adapter as its body (#294) |
| `rattle/compiler/backend/abi/ffi/adapters/src/plan.rt` | edited | Slot assignment for the Microsoft x64 convention (by position, shadow space, copies, in-memory results) (#294) |
| `rattle/compiler/backend/abi/ffi/foreign/src/crossing.rt` | edited | A crossing carries its ABI (`Abi::C` or `Abi::Win64`); the C encoding is unchanged byte for byte (#294) |
| `rattle/compiler/backend/abi/ffi/foreign/src/lib.rt` | edited | Export `Abi` (#294) |
| `rattle/compiler/backend/abi/ffi/foreign/src/c.rt` | edited | A `Win64Fn` is a pointer that is never null, like `ExternFn` (#294) |
| `rattle/compiler/elaborate/src/closures/pointed.rt` | edited | A call through a `Win64Fn` makes a pointed item that is marked win64 (#294) |
| `rattle/compiler/elaborate/src/emit/values.rt` | edited | A call through a `Win64Fn` is a pointed call, like one through an `ExternFn` (#294) |
| `rattle/compiler/lower/tests/statement/specs/Bounded.antt` | edited | `is_win64 = false` in the signature record (#294) |
| `rattle/compiler/lower/tests/statement/specs/Crate.antt` | edited | `is_win64 = false` in the signature record (#294) |
| `rattle/compiler/lower/tests/statement/specs/Library.antt` | edited | `is_win64 = false` in the signature record (#294) |
| `rattle/compiler/lower/tests/statement/specs/Seated.antt` | edited | `is_win64 = false` in the signature record (#294) |
| `rattle/compiler/proving/prover/src/theorem/foreign.rt` | edited | A verdict refuses a win64 function until its axioms cover the convention (#294) |
| `rattle/compiler/resolve/src/collect/foreign.rt` | edited | Accept `unsafe extern "win64"` blocks and record the ABI on each import (#294) |
| `rattle/compiler/antt-facade/BUILD.bazel` | edited | Run the facade's unit tests, which cover reading a stored interface by position (#291) |
| `rattle/compiler/antt-facade/src/interface.rs` | edited | Windows: read a stored interface by position with `seek_read`, and unit tests for it (#291) |
| `rattle/bootstrap/image/allocator.rs` | edited | Windows: reserve address space and commit each span, `DiscardVirtualMemory` for `madvise`; Unix unchanged (#291) |
| `rattle/bootstrap/steps.sh` | edited | `write_shims`, so that the image's Rust source can be written without a full stage 2 (#291) |
| `rattle/library/std/specs/Allows.antt` | edited | The system calls of the DNS settings' functions that may read an interface's index, which #148 left out, so that std's theorem holds again |
| `rattle/compiler/cli/rattle/src/build/crates.rt` | edited | A crate says whether it is built for Windows (#294) |
| `rattle/compiler/cli/rattle/src/build/jobs.rt` | edited | A build's session is told the target (#294) |
| `rattle/compiler/cli/src/arguments.rt` | edited | `--target`, and the steps that refuse `x86_64-windows` (#294), `build` too, since it writes only ELF files; a Windows program spells each source root with `/` (#291) |
| `rattle/compiler/cli/src/steps.rt` | edited | A step's session is told the target (#294) |
| `rattle/compiler/driver/src/modules.rt` | edited | For Windows, `NAME.windows.rt` takes the place of `NAME.rt` (#294) |
| `rattle/compiler/driver/src/session.rt` | edited | The session holds the target (#294) |
| `rattle/compiler/driver/tests/src/lib.rt` | edited | Run the tests of the twin rule (#294), of the Windows spelling of source roots (#291) and of `build` refusing the Windows target (#294) |
| `rattle/tests/unproved/BUILD.bazel` | edited | Run the test of `--target`, the test of the Windows part of `std` and the test of the Windows twins of `std::path` (#294) |
| `rattle/compiler/driver/src/modules/again.rt` | edited | A reload checks the files with the same rule (#294) |
| `antt/crates/antt/tests/mutual_confirmation_cost.rs` | edited | Mutual blocks cut by call components (#488): the side without sibling calls keeps its three functions joined in a ring, so both sides are still one whole block |
| `antt/crates/antt/tests/small_texts/walked_further.txt` | edited | Mutual blocks cut by call components (#488): a function beside one that no call joins is now judged alone, as its plain twin is |
| `antt/fixtures/surface/accept/clauses.antt` | edited | Mutual blocks cut by call components (#488): a line for the new accept fixture |
| `antt/fixtures/surface/accept/clauses/EachFunctionOfABlockRecursesOnOneOfItsArgumentsTwin.antt` | edited | Mutual blocks cut by call components (#488): the twin follows the reject fixtures, which now join their functions by a call |
| `antt/fixtures/surface/reject/clauses.antt` | edited | Mutual blocks cut by call components (#488): a line for the renamed reject fixture |
| `antt/fixtures/surface/reject/clauses/AFunctionOfABlockMatchesNothingAndNothingCallsIt.antt` | edited | Mutual blocks cut by call components (#488): `f` calls `g`, so a call keeps it in the block |
| `antt/fixtures/surface/reject/clauses/AFunctionOfABlockMatchesNothingBesideTwoThatAreBlameless.antt` | edited | Mutual blocks cut by call components (#488): `k` calls `f`, so a call keeps it in the block |
| `antt/fixtures/surface/reject/clauses/AFunctionOfABlockRecursesOnAnUnrelatedType.antt` | renamed to `ACallOfABlockToAFunctionOnAnotherTypeDoesNotGetSmaller.antt` | Mutual blocks cut by call components (#488): joined to the block by a call, `k` is refused at that call (NotStructural), so the file's old name no longer says what it pins; the accepted case moved to `AMutualBlockWhoseFunctionsNoCallJoinsIsCutApart.antt` |
| `antt/fixtures/surface/reject/clauses/SeveralFunctionsOfAMutualBlockOnOneTypeInTwoUniverses.antt` | edited | Mutual blocks cut by call components (#488): `Shape` calls `size`, so a call keeps it in the block |
| `antt/crates/antt/tests/descent_second_reading/strikes.rs` | edited | Mutual blocks cut by call components (#488): the renamed reject fixture `ACallOfABlockToAFunctionOnAnotherTypeDoesNotGetSmaller` is one more fixture pinned NotStructural whose calls descend as written (38) |
| `rattle/tests/ffi/callbacks/callers.c` | edited | A C function of the test was named `call_once`, which `stdlib.h` declares in C23 (glibc 2.43; C23 is the default of gcc 15), so the file did not compile there: renamed |
| `antt/crates/antt-elab/src/matter/tests.rs` | edited | Windows: file names found by the source scans are told with `/` (#16) |
| `antt/crates/antt-elab/src/project.rs` | edited | Windows: a test (in `mod tests`) makes its link through `try_link` (#16) |
| `antt/crates/antt-elab/src/project/file/tests.rs` | edited | Windows: links through `try_link`, refusal texts told with `/`, one test ignored there (#16) |
| `antt/crates/antt-elab/src/tests/below.rs` | edited | Windows: links through `try_link`, one test ignored there for want of a build id, a folder's date left out of `holds` (#16) |
| `antt/crates/antt-elab/src/tests/below/archive.rs` | edited | Windows: one test ignored, as a path through a file reads as not found there (#16) |
| `antt/crates/antt-elab/src/tests/build.rs` | edited | Windows: the caller's file name told with `/` (#16) |
| `antt/crates/antt-elab/src/tests/carried.rs` | edited | Windows: the built-in file is expected only where the program has a build id (#16) |
| `antt/crates/antt-elab/src/tests/entry.rs` | edited | Windows: the built-in module is listed only where the program has a build id (#16) |
| `antt/crates/antt-elab/src/tests/faults.rs` | edited | Windows: file names under `src` told with `/` (#16) |
| `antt/crates/antt-elab/src/tests/ide.rs` | edited | Windows: paths built and compared with the system's separators, a link made through `try_link` (#16) |
| `antt/crates/antt-elab/src/tests/lower.rs` | edited | Windows: file names under `src` told with `/` (#16) |
| `antt/crates/antt-elab/src/tests/message.rs` | edited | Windows: file names under `src` told with `/` (#16) |
| `antt/crates/antt-elab/src/tests/mod.rs` | edited | Helpers for Windows: `try_link`, `slashed`, `has_a_build_id` (#16) |
| `antt/crates/antt-elab/src/tests/names.rs` | edited | Windows: file names under `src` told with `/` (#16) |
| `antt/crates/antt-elab/src/tests/native_children.rs` | edited | Windows: one test ignored there for want of a build id (#16) |
| `antt/crates/antt-elab/src/tests/native_key.rs` | edited | Windows: the project file's path built from parts (#16) |
| `antt/crates/antt-elab/src/tests/progress.rs` | edited | Windows: the folder's name escaped as `Debug` writes it (#16) |
| `antt/crates/antt-elab/src/tests/the_walk/from_below.rs` | edited | Windows: paths compared by their parts (#16) |
| `antt/crates/antt-elab/src/tests/visibility.rs` | edited | Windows: a file's path built with the system's separator (#16) |
| `rattle/compiler/syntax/proofs/Answers/Parser/Primaries.antt` | edited |  (#611) |
| `rattle/compiler/syntax/src/parser/primaries.rt` | edited |  (#611) |
| `rattle/compiler/syntax/tests/src/expressions.rt` | edited |  (#611) |
| `rattle/third_party/rust/compiler/syntax/lemmas/Grammar/Depth/Expressions.antt` | edited |  (#611) |
| `rattle/third_party/rust/compiler/syntax/lemmas/Grammar/Expressions.antt` | edited |  (#611) |
| `rattle/third_party/rust/compiler/syntax/specs/Grammar/Expressions.antt` | edited |  (#611) |
| `rattle/third_party/rust/compiler/syntax/specs/Internal/Productions/Expressions.antt` | edited |  (#611) |
| `rattle/compiler/syntax/lemmas/Grammar/Calculus.antt` | edited |  (#612) |
| `rattle/compiler/syntax/lemmas/Grammar/Calculus/Single.antt` | edited |  (#612) |
| `rattle/compiler/syntax/lemmas/Grammar/Depth/Steps.antt` | edited |  (#612) |
| `rattle/compiler/syntax/lemmas/Hints.antt` | edited |  (#612) |
| `rattle/compiler/syntax/proofs/Answers/Parser/Hints.antt` | edited |  (#612) |
| `rattle/compiler/syntax/proofs/Invariants/Parser/Hints.antt` | edited |  (#612) |
| `rattle/compiler/syntax/specs/Grammar/Words.antt` | edited |  (#612) |
| `rattle/compiler/syntax/specs/Internal/Steps.antt` | edited |  (#612) |
| `rattle/compiler/syntax/src/parser/blocks.rt` | edited |  (#612) |
| `antt/tools/agda2antt/tests/the_project_file_first.rs` | edited | Windows: the stand-in for Agda is a batch file, and the permission call is Unix only (#16) |
| `antt/third_party/agda/tools/agda2antt/src/agda.rs` | edited | Windows: the three tests with a shell stand-in for Agda are ignored there (#16) |
| `rattle/compiler/backend/codegen/optimizing/passes/alloc/proofs/Answers/Liveness.antt` | edited | Answer `liveness-ranges_of-propagate-blocks-requires` by hand: `grind` no longer closes it since #217 |
| `rattle/compiler/backend/codegen/optimizing/passes/vector/proofs/Answers/Body/Memory/Joined.antt` | edited | Answer `body-memory-joined-lanes_at-{b,c,d}-requires` by hand: `grind` no longer closes them since #217 |
| `rattle/examples/zlib/benchmark/run.sh` | edited |  (#648) |
| `rattle/examples/zlib/benchmark/report.js` | edited |  (#649) |
| `rattle/compiler/cli/src/lib.rt` | edited | Declare the modules `host` and `paths`, which spell a source root for a Windows program (#291) |
| `rattle/compiler/cli/rattle/src/main.rt` | edited | Spell the source roots of the command line for a Windows program before parsing it (#291) |
| `rattle/compiler/driver/tests/BUILD.bazel` | edited | The driver's tests depend on `//compiler/cli`, to test the spelling of source roots (#291) |
| `antt/tools/recursion-audit/allowed.txt` | edited | Excuse `antt_matches::rec::together::one_part`, whose recursion through `together` is three levels at most: a part of a cut `mutual` block is not cut again |
| `rattle/NOTICE` | edited | Name what is ported from or follows Rust's standard library for Windows: the four twins of `std::path`, the command-line parser, and the splitting and joining of path lists in `std::env` (#294) |
| `rattle/library/std/generate-linux.sh` | edited | After it writes `src/os/linux.rt`, run the seam generator, so that the Windows twins `os/linux.windows.rt` and `intrinsics.windows.rt` are written in the same step (#294) |
