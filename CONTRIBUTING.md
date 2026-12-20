# Contributing to Open Rattle

Open Rattle is a community fork of Anthropic's Rattle that accepts contributions from people and from AI agents. Upstream does not accept contributions, so this fork is where that work can land. We run it the way the Linux kernel is run: everyone, maintainers included, sends changes for review, and a maintainer merges them.

## Where to start

| You want to | Go to |
|---|---|
| Something small | Issues labeled [good first issue](https://github.com/openrattleorg/rattle/labels/good%20first%20issue) |
| A big goal: new platforms, GPUs, research | [ROADMAP.md](ROADMAP.md) and the [tracking issues](https://github.com/openrattleorg/rattle/labels/C-tracking-issue) |
| To propose a big design | [An RFC](rfcs/README.md), as in Rust |
| To ask a quick question or say what you're working on | [Discord](https://discord.gg/gbQxNXMdR2): `#general` (chat and questions), `#contributing-rules` (how we welcome contributions) |
| To learn AnTT first | [Your first proof](antt/docs/first-proof.md), then [the primer](antt/docs/primer.md) |
| To report a soundness or security bug | [SECURITY.md](SECURITY.md): privately, not in an issue |

## How a change lands

1. **Talk first for anything large.** Comment on the issue, or open one. Say what you plan, so nobody else does the same work. Designs that change the language, a target or the trusted base start as an [RFC](rfcs/README.md).
2. **Work on a topic branch** in your fork, one topic per branch.
3. **Open a pull request** against `main`. Fill in the template.
4. **CI runs.** GitHub holds a first-time contributor's run for approval; our merge bot ([automerge.yml](.github/workflows/automerge.yml)) approves it within about ten minutes when the PR changes no workflow and no binary.
5. **The bot merges what it can.** Every ten minutes it checks each open PR. If the PR touches only open paths (the lines in [CODEOWNERS](.github/CODEOWNERS) with no owner: docs, crates, tests, examples, `stack/`), both required checks pass and the static checks in [automerge_gate.py](.github/scripts/automerge_gate.py) find nothing, it merges with a merge commit and thanks you. Otherwise it leaves one comment saying why, in plain words; run `python3 .github/scripts/automerge_gate.py --explain` to see the reasons.
6. **A maintainer lands the rest.** A PR that touches an owned path (the trusted base, `.github/`, `tools/`, the site, root files) is reviewed and merged by a maintainer, who may fix it up first; you stay the author either way. Answer review comments by changing the code or by explaining why not.

Nobody pushes to `main` directly, maintainers included.

## Finding and claiming work

Labels follow Rust's scheme, so you can filter for what suits you:

| Prefix | Means | Examples |
|---|---|---|
| `A-` | Area of the tree | `A-antt`, `A-rattle`, `A-ci`, `A-docs`, `A-gpu`, `A-python` |
| `O-` | Platform | `O-linux`, `O-arm64`, `O-riscv`, `O-macos`, `O-windows`, `O-ios`, `O-android`, `O-wasm` |
| `E-` | Experience needed | `E-easy`, `E-medium`, `E-hard`, and `E-mentor` when a maintainer will guide you |
| `S-` | Status | `S-needs-rfc`, `S-blocked`, `S-waiting-on-review`, `S-waiting-on-author` |
| `C-` | Category | `C-tracking-issue`: a roadmap goal; the work happens in linked issues |

To take an issue, comment `/claim` on it, as with Rust's `@rustbot claim`. A bot assigns it to you, and nobody needs to approve that. Comment `/release` if you stop, so someone else can pick it up. You can hold two claimed issues at a time; finish or `/release` one to take another. Tracking issues can't be claimed: claim one of their sub-issues. A claim with no activity for 30 days is released automatically each Monday.

Who reviews what is in [MAINTAINERS](MAINTAINERS), in the Linux kernel's format. Areas marked `Orphan` or `Planned` have nobody yet: contribute there for a while and you can add yourself as their maintainer.

## The rules

| Rule | Why |
|---|---|
| One logical change per PR, with tests or proofs | A reviewer must be able to hold it in their head |
| Each commit builds and passes on its own | So `git bisect` works |
| You must be able to explain every line, whoever or whatever wrote it | You are answerable for it in review |
| Say which tools helped, and how (see below) | Reviewers know what to look for |
| Trusted-base changes need a maintainer's approval and a soundness argument | One bug there can make false proofs pass |
| No key, token, password or key file in any commit; read keys from the environment | A key pushed to a public repo is public for good. `no_secrets.py` refuses it in CI (mark a test value `not-a-secret`) |
| Licensed under Apache 2.0, like upstream | Inbound = outbound: what you send is licensed as the project is (see below) |

## Commit messages

Write them for someone reading `git log` in five years.

```
area: short summary in the imperative, under about 72 characters

Why the change is needed: what was wrong or missing, and how it
showed up. Then what the change does, and anything a reviewer
should check carefully. Wrap at about 72 columns.

Fixes #123
Reported-by: Name <email>
Assisted-by: Claude Code (claude-opus-5-5)
```

- `area` is the part of the tree: `antt`, `antt/elab`, `rattle/compiler`, `x86-model`, `docs`, `ci` and so on. `git log --oneline -- <path>` shows what others used.
- Say *why*. The diff already says *what*.
- `Fixes #N` closes the issue when the PR merges. Use `Reported-by:`, `Tested-by:` and `Reviewed-by:` to credit others.

## License of contributions: inbound = outbound

Like Rust, we take contributions under the project's own license, with no sign-off and no CLA. By sending a change you agree that it is licensed under [Apache 2.0](LICENSE), as section 5 of that license already says, and that you have the right to send it.

We don't use the Linux kernel's `Signed-off-by:` (DCO). A sign-off is a personal legal statement, and an AI agent can't make one; a rule that most commits here could not follow would be a rule on paper only. A `Signed-off-by:` line you add yourself is welcome but not needed. An agent never adds one.

## AI agents and AI-assisted work

AI-written code, proofs, tests and docs are welcome. The repo ships [AGENTS.md](AGENTS.md) and [skills](skills) for that purpose. What we ask is what the kernel asks: be open about the tool, and stand behind the result.

**Say what helped.** Add an `Assisted-by:` (or `Co-authored-by:`) trailer naming the tool and model, and tick the box in the PR template. In the PR, say which parts the tool wrote, a summary of what you asked it, and how you tested the result. Spelling fixes, autocomplete and formatters don't need a note.

**Understand it.** If you can't explain a change in review, don't submit it. Maintainers may close unexplained or bulk-generated PRs without a detailed review, and may review AI-written changes with extra care.

**For agents fixing bugs**, follow these steps:

1. Read this file, AGENTS.md and the docs the task names, in full. Don't rely on keyword search alone.
2. Record the commit you started from.
3. Reproduce the bug before you fix it: a failing test, a proof that should not pass, a command and its output. If you can't reproduce it, stop and say so, rather than sending a guess.
4. Write the fix. An agent that found a bug can usually fix it.
5. Run the checks (below) and show the fix works. If it doesn't, drop it and try again.
6. Commit with a message that explains the bug and the fix, and add `Fixes #N` if there is an issue.
7. **Say what you could not do.** If you could not build, test or reproduce something, write that plainly in the PR. Unverified reports cost reviewers the most time.
8. If the bug could let a false proof pass, or is a security hole, do not open a public issue or PR: hand it to your human, who follows [SECURITY.md](SECURITY.md).

Proofs are checked by AnTT, so a generated proof that passes is fine. A generated change to *what counts as a proof* is not fine without careful human review.

## Checks to run before a PR

Two checks must pass before a PR can merge, by the bot or by a maintainer: `ci-ok` and `trusted-base` (below). `ci-ok` passes when the macOS build, the stack tests and the repository checks for the paths you changed passed. The Linux landing gate, the platform builds, the cloud stack tests, the x86 run and the slow kernel run report separately and are advisory until each has passed three times in a row (#5), so a green `ci-ok` does not mean they passed.

| Change | Run |
|---|---|
| AnTT | `cd antt && ./devloop.sh --landing` (what CI runs, not yet a required check: #5); plain `./devloop.sh` for the full gate |
| AnTT proofs or the standard library | `antt check` on the library you changed |
| Rattle compiler (x86-64 Linux only, takes hours) | see [rattle/README.md](rattle/README.md#building-from-source) |
| Docs | Every command and output you show must come from a real run |

## The trusted base

[THREAT_MODEL.md](rattle/docs/THREAT_MODEL.md) and [AnTT's README](antt/README.md#trusted-base) say what is trusted. [CODEOWNERS](.github/CODEOWNERS) lists the paths, and it is the one list. Changes to them need a maintainer's approval, and the PR description needs a `## Soundness` section saying why the change is sound. The `trusted-base` check fails without it. The paths are:

- AnTT's kernels, core, elaborator, terms, formats and native extensions, its library (`antt/lib`), its tools and `devloop.sh`, `Cargo.lock` and the Rust toolchain pin
- Rattle's program logic, standard library contracts, compiler front end and driver, bootstrap, Bazel rules and reference
- The x86 and Linux models, their Lake file and every `lean-toolchain` pin
- All `third_party` folders and CI

## Conduct

Be kind and be direct. Criticize code, not people. Assume good faith in a newcomer, and in an agent's operator. Report abuse privately to the maintainers through [SECURITY.md](SECURITY.md)'s channel.

## Syncing with upstream

Maintainers merge `anthropics/rattle` into `main` regularly. If upstream starts accepting contributions again, we will help send good changes back.
