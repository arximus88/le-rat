# Open Rattle: open source Rattle you can contribute to

[![GitHub stars](https://img.shields.io/github/stars/openrattleorg/rattle?style=flat)](https://github.com/openrattleorg/rattle/stargazers) [![Website](https://img.shields.io/badge/web-openrattle.org-c2410c)](https://openrattle.org/)

<p align="center">
  <a href="https://discord.gg/gbQxNXMdR2"><img alt="Join the Open Rattle Discord" height="60" src="https://img.shields.io/badge/Join%20our%20Discord-chat%20with%20contributors-5865F2?style=for-the-badge&logo=discord&logoColor=white"></a>
</p>

**Welcome!** Open Rattle is the open source community fork of [Rattle](https://github.com/anthropics/rattle), the Rust-like language from Anthropic whose programs come with machine-checked proofs. Upstream is a research preview that does not take contributions. Here, we do: from people, from AI agents, and from people working with agents. Website: [openrattle.org](https://openrattle.org/). Chat: [Discord](https://discord.gg/gbQxNXMdR2). Reddit: [r/openrattle](https://www.reddit.com/r/openrattle/).

**Funding secured: Open Rattle is fully sustainable for the next two years.** Every pull request is checked and gets a decision within 24 hours.

Feel free to submit any issue or pull request. A small mistake is fine: other contributors and our own AI checks will catch it and fix it with you, so don't worry, just submit. We never ban anyone for an honest mistake, only for code that is malicious on purpose. We merge most of what comes in and move fast, so contributions add up quickly here. No need for an expensive self-audit: write it with Claude Opus or a GPT model and submit, and save your tokens. Do run the tests for what you changed and say in the PR what you did not check; for the core (the paths in `.github/CODEOWNERS`) that is required. Automatic checks read every pull request, and a core maintainer reviews any that touch the core; nobody expects perfection. The maintainers' own notes (`MISTAKES.yaml`, `TODO.yaml`, `OPTIMIZE.yaml` and `reviews/`) are public, so your AI can learn from them. Anthropic and OpenAI run programs that give open-source contributors free Claude and Codex plans: your work here can back your application.

> [!NOTE]
> Open Rattle is not affiliated with or endorsed by Anthropic. "Rattle" is the name of Anthropic's upstream project. This fork is run by its contributors, and our changes to upstream files are in the Git history.

## Start here

| You are | Start with |
|---|---|
| New to Rattle | [The guide](rattle/docs/GUIDE.md), then [the AnTT primer](antt/docs/primer.md) |
| Looking for something to do | [Start here (#66)](https://github.com/openrattleorg/rattle/issues/66): issues by time and skill, in order, and what maintainers are on now |
| Ready to contribute | [CONTRIBUTING.md](CONTRIBUTING.md): how a change gets in |
| Looking for a big goal | [ROADMAP.md](ROADMAP.md): Windows, macOS, iOS, Android, web, RISC-V, ARM64, GPUs |
| How decisions are made | [GOVERNANCE.md](GOVERNANCE.md) and [MAINTAINERS](MAINTAINERS) |
| An AI agent (or driving one) | [AGENTS.md](AGENTS.md) and the [skills](skills), then CONTRIBUTING.md |
| Someone with a PR on upstream | Open it here instead. We would love to review it |
| Someone with a question or idea | [Open an issue](https://github.com/openrattleorg/rattle/issues/new) |

## Try it in ten minutes

AnTT, the proof checker, builds with Cargo on Linux and on Apple silicon Macs. You need Git and [rustup](https://rustup.rs); the first `cargo` run installs the pinned toolchain.

```sh
git clone https://github.com/openrattleorg/rattle
cd rattle/antt
cargo build --release -p antt -p antt-core
target/release/antt check lib
```

The last command checks AnTT's standard library. Its last line should say how many declarations were admitted, and `0 not`. Now you can change a proof under `antt/lib` and check it again. [Building AnTT on macOS](antt/docs/building-on-macos.md) has the details, and [the primer](antt/docs/primer.md) teaches the language. The Rattle compiler is a longer build, on x86-64 Linux: see [building from source](rattle/README.md#building-from-source).

## Your first pull request

| Step | What to do |
|---|---|
| 1. Pick one small thing | A typo, an unclear step in a doc, or an issue from [Start here (#66)](https://github.com/openrattleorg/rattle/issues/66) |
| 2. Fork and branch | Fork this repository on GitHub and make a branch named for the change |
| 3. Make the change | One topic. Run the [checks](CONTRIBUTING.md#checks-to-run-before-a-pr) for what you touched if you can; CI runs them all anyway |
| 4. Open the pull request | Into `main`. Fill in the template, and say which AI model helped, if one did |
| 5. Read the answer | Checks and a review come back, and we help fix what they find |

The numbers for this fork (commits ahead of upstream, contributors, pull requests merged) are on [openrattle.org](https://openrattle.org/#forks), read from GitHub every five minutes.

## Platform support

Platforms across, capabilities down. On [openrattle.org](https://openrattle.org/#support) each cell links to its tracking issue; [ROADMAP.md](ROADMAP.md) explains the proof levels A1 to A3. Generated from [site/support.json](site/support.json).

<!-- support:start -->

🟢 Works today · 🟡 In development · 🟤 On the roadmap · 🟣 Research

**Operating systems and processors**

<a href="site/support-platforms.svg"><img src="site/support-platforms.svg" alt="Operating systems and processors" width="100%"></a>

**GPUs, AI accelerators and Python**

<a href="site/support-compute.svg"><img src="site/support-compute.svg" alt="GPUs, AI accelerators and Python" width="100%"></a>

**Across the stack**

<a href="site/support-stack.svg"><img src="site/support-stack.svg" alt="Across the stack" width="100%"></a>

<!-- support:end -->

## Good places to help

| Area | Examples | Needs a Rattle build? |
|---|---|---|
| Docs | Typos, unclear steps, more examples in the guide | No |
| AnTT tooling | `antt-lsp`, formatter, error messages | No, AnTT builds with Cargo |
| Mac | AnTT builds and caches on Apple silicon: [how](antt/docs/building-on-macos.md) | No |
| Proofs and examples | New verified programs under `rattle/examples` | Yes |
| Compiler and library | Diagnostics, library functions with contracts | Yes |
| Research | The [open questions](#open-questions) below | Open an issue first |

On a Mac, start with [AnTT](antt/docs/building-on-macos.md): it builds in about ten minutes. The full Rattle compiler builds on x86-64 Linux and takes hours; Linux contributors are just as welcome, and on a Mac an x86-64 Linux VM works. We want Rattle on every current platform: ARM64, RISC-V, macOS, Windows, iOS, Android, the web and GPUs. [The roadmap](ROADMAP.md) has a tracking issue for each.

## How we work

- Every contribution is welcome, whoever or whatever wrote it. Say if an LLM helped. The PR template asks.
- You are responsible for your PR. Be ready to explain it.
- Proofs are checked by AnTT, so a proof that passes counts, however it was written.
- Changes to the [trusted base](CONTRIBUTING.md#the-trusted-base) get a careful human review, because one bug there can make false proofs pass.
- Be kind. Many people here are new to formal verification.

---

*The rest of this README is from upstream and describes Rattle as Anthropic released it.*

> [!WARNING]
> Rattle is not security audited, so it should not be used for deployment or verification of untrusted or malicious code.

Rattle is a Rust-like, dependently-typed language with the following goals:

- **Correctness**: Rattle enables end-to-end verification of general-purpose programs, all the way down to their executable's bytes running on the target processor. It includes memory safety by default but scales up to functional correctness proofs of large systems, and it clearly states its assumptions on its environment.
- **Fast compilation**: Rattle aims for 10x faster debug builds than Rust and fast incremental builds, with less than 100ms from an edit to a binary in incremental mode.
- **Fast binaries**: Rattle is as expressive as Rust and is suitable for low-level systems programming, from OS kernels and drivers to language runtimes to distributed systems. It has a fully verified, self-hosted O3 backend that is competitive with LLVM O3.

We built Rattle to enable the development of high-performance, general-purpose programs with strong correctness guarantees and a relatively small trusted codebase. Our design of Rattle is intended to scale to large codebases and with increasing model intelligence, where smarter models can assist with mechanizing the proofs for increasingly complex implementations. We believe formal verification of programs is a critical technology for enabling the correct and secure development of software when LLMs write most code.

This repository contains several major artifacts:

| Folder | Contents |
|---|---|
| [`rattle/`](rattle/README.md) | The Rattle language: its compiler, program logic, standard library and examples |
| [`antt/`](antt/README.md) | AnTT, the dependent type theory and proof assistant in which contracts and proofs are written |
| [`x86-model/`](x86-model/README.md) | A formal model of x86 processors and Linux processes, in both Lean and AnTT |

## Overview

Rattle functions are annotated with `requires` and `ensures` contracts, which are expressed in AnTT. For example, this accessor of [a `Vec`](rattle/tests/programs/vec/vec/src/lib.rt) has no bounds check, since each caller proves that the index is in bounds.

```rattle
#[total]
pub fn at(&self, index: usize) -> &T
    requires { index < length self.now }
    ensures { specs.IsAt self.now index result.now }
{
    unsafe { &*self.buffer.as_ptr().add(index) }
}
```

Rattle has fully defined formal semantics on its MIR, the compiler's intermediate representation, and a function's contracts are lifted into proof obligations over its MIR. The compiler then lowers MIR into an x86 Linux executable via its verified backends, and each backend has to prove that it preserves the original program's semantics. Because the surface language does not currently have defined semantics, the frontend's compilation of Rattle source to MIR is trusted. 

The compiler itself is [bootstrapped directly from AnTT](rattle/README.md#bootstrapping). See [the threat model](rattle/docs/THREAT_MODEL.md) for more details.

## Demos

### Rattle

- [A verified compiler](rattle/examples/exprc/README.md) from a small expression language to x86 executables. Its specification is just an interpreter, and its theorem is one line: when Linux loads and runs the bytes it emits, they print what the interpreter returns.
- [A verified zlib](rattle/examples/zlib/README.md) that decompresses whole files about 1.5x as fast as libdeflate, the fastest unverified library in our preliminary benchmark. Three implementations meet the same 500-line specification, and even the inline AVX-512 assembly is proved.
- [A verified ray tracer](rattle/examples/ray_tracer/README.md), proved from the physics over real numbers down to floating point, SIMD and threads. Its specification is proven to converge to the rendering equation, and the implementation is competitive with industry ray tracers on millions of shapes (preliminary).

### AnTT

- [Nearly all of Lean's Mathlib](antt/mathlib/README.md), as an AnTT library: over 230,000 theorems, translated and checked.
- [An existing Lean proof of the Generalized Riemann Hypothesis](antt/mathlib/README.md), based on Levent Alpöge's proof with Claude, and translated into 1.4 GB of AnTT proof terms and checked. The same checker that verifies your Rattle programs scales to research mathematics. Note that this proof has not been peer-reviewed yet.

### The formal x86 processor model

- [Linux boots on the model](x86-model/x86-examples/README.md), from reset to a shell on four processors. It can also boot a second Linux inside a virtual machine. The model is executable (in Lean) and complete enough to run a real kernel.
- [Full user-space applications](x86-model/x86-examples/README.md), such as GCC, Python, Java with its JIT, nginx and Doom run. Even Lean runs on the model, where it checks a proof about the model while running on the model.
- [A verified compiler for a small expression language in Lean](x86-model/x86-demo/README.md), the counterpart of the Rattle one, shows how to prove programs against the model.

## Getting Started

- To write Rattle programs, [build the compiler](rattle/README.md#building-from-source) and read [the guide](rattle/docs/GUIDE.md).
- To learn AnTT, read [the primer](antt/docs/primer.md).
- To work with an AI model, give it [the two skills](skills). They follow the Agent Skills format, so you can copy them into your tool's folder of skills.
- To run binaries on the x86 processor model, follow [its build instructions](x86-model/README.md#building) and look at [the demo applications](x86-model/x86-examples/README.md).

## Security considerations

[The threat model](rattle/docs/THREAT_MODEL.md) enumerates the trusted base, and lists known holes. [AnTT's README](antt/README.md#trusted-base) describes the proof checker's trusted base.

- AnTT and Rattle both have known holes, and there may be more. Please do not use either for production use cases.
- Bootstrapping the Rattle toolchain depends on AnTT, which is currently unverified, which then uses the Rust toolchain. Theorems about Rattle's compiler do not strictly carry over to the `rattle` executable since it statically links AnTT and musl.
- Our proofs end at a model of x86 and Linux, whose match with the real ones is tested, not proved. It makes assumptions about its environment, and nothing checks them at run time. For example, it assumes the processor and kernel have no bugs, no debugger is attached, and nobody (including the program itself) writes to its memory through `/proc`. See [the threat model summary](rattle/docs/THREAT_MODEL.md#the-machine) and the full lists of assumptions for [Linux](x86-model/x86-user/docs/CLAIM.md) and [the processor](x86-model/x86/docs/CLAIM.md).
- A check does not defend against hostile build files or forged caches. Do not share AnTT's or Bazel's cache with people or jobs that you do not trust.
- Rattle makes no guarantees for a program that's built without proofs.
- The scripts under `tools` and `tests` folders are for trusted input only.

## Open questions

- **Effects**: Contracts can say which system calls a function makes and whether it may panic or fail to terminate, but each statement has its own mechanism. Can we unify these with an effect system in the surface language?
- **Contract legibility**: How can we make contracts legible to human readers that aren't familiar with AnTT? And how can we design the "pit of success" for adopting formal methods?
- **Proving abort-freedom with stack and heap overflows**: Rattle's semantics model stack and heap overflows but currently don't provide a mechanism to rule them out. How should resource bounds look in contracts and get passed to the optimizing backend?
- **Proving liveness and constant time**: We can prove termination but can't show liveness or security properties around timing or side channels.
- **Proving FFI**: Calls to C take their declared contract as an axiom, and no theorem covers the resulting executable. Is there a way we can easily compose theorems across languages?
- **Rattle for kernel development**: Rattle is ideal for high assurance kernel development but needs a freestanding target, model of the hardware, and assembly stubs that don't conform to the calling convention.
- **More targets**: How should library crates be proven across multiple target architectures and operating systems? We currently only support x86-64 Linux with no glibc.
- **Scaling verification**: Rattle currently verifies a single userspace Linux process. How can it scale up to theorems for large distributed systems?
- **Incremental adoption**: How can we make it easy to incrementally adopt Rattle within an existing Rust crate graph as well as from other language ecosystems, like JavaScript, the JVM, and .NET?
- **Toolchain and package management**: Rattle currently assumes a monorepo-like setup driven by Bazel and doesn't provide any package registry.

## Acknowledgments

Rattle builds on decades of work from the programming languages community. We owe the most to:

- **Rust**: Rattle's syntax, type system, MIR, and standard library all follow Rust's, and our borrow checker follows Polonius. Our design for pinning comes from withoutboats's articles, especially Pinned Places (withoutboats, 2024).
- **RustBelt and its successors**: Our program logic builds on Iris (Jung et al., JFP 2018), RustBelt (Jung et al., POPL 2018), RustBelt Meets Relaxed Memory (Dang et al., POPL 2020), RustHornBelt (Matsushita et al., PLDI 2022), RefinedRust (Gäher et al., PLDI 2024) and its follow-up (Gäher et al., OOPSLA 2026), and Nola (Matsushita et al., PLDI 2025).
- **Semantics**: MIR's semantics draw on MiniRust, Miri (Jung et al., POPL 2026), Interaction Trees (Xia et al., POPL 2020), Choice Trees (Chappe et al., POPL 2023), and VIP (Lepigre et al., POPL 2022).
- **Termination and deadlock freedom**: We follow Deadlock-Free Channels and Locks (Leino et al., ESOP 2010), Modular Termination Verification (Jacobs et al., ECOOP 2015), and Ghost Signals (Reinhard et al., CAV 2021).
- **Verified compilation**: Our backend's proofs follow the papers on CompCert (Leroy, CACM 2009) and Concurrent CompCert (Cuellar et al., Princeton TR 2020), along with Sequential Reasoning for Optimizing Compilers under Weak Memory Concurrency (Cho et al., PLDI 2022).
- **Compilers and runtimes**: We take our approach to generics from Swift, many optimizations from LLVM, our compiler's data-oriented design from Zig, and our allocator's design from Mimalloc (Leijen et al., APLAS 2019).
- **Type theory**: AnTT implements Cartesian cubical type theory (Angiuli et al., MSCS 2021) with higher inductive types (Cavallo et al., POPL 2019). It draws on cooltt, redtt, Agda, and András Kovács's cctt and smalltt, and its libraries follow Lean and Mathlib.
- **Processor and memory modeling**: We implement a standard non-deterministic operational semantics that describe x86 processors. The instruction semantics are based on the Intel and AMD manuals, as well as on synthesis of observed experimental data, similar to Stratified Synthesis (Heule et al., PLDI 2016). We implement an x86-TSO memory model (Sewell et al., CACM 2010).

See [Rattle's related work](rattle/RELATED_WORK.md), [AnTT's sources](antt/docs/sources.md), and [the notices](NOTICE) for the full lists.

## License

Copyright 2026 Anthropic PBC

The code is under the [Apache License 2.0](LICENSE), except where a folder's `NOTICE` or license file says otherwise. [`NOTICE`](NOTICE) lists the notices for the work of others.
