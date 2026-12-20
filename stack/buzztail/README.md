# buzztail (command side)

The command half of [Rattle's package design](../../rfcs/0000-packages.md)
(RFC `0000-packages.md`). AlxcBTW's `rattle/bazel/buzztail.bzl` is the fetch
half: Bazel reads a package's manifest as data, checks the archive's sha256,
and proves the crates from their source. This is the other half — the tools an
author and a user run outside Bazel:

```console
$ buzztail pack [FOLDER]    # make NAME-VERSION.zip; print its sha256
$ buzztail add URL          # download, check sha256, write the dependency entry
$ buzztail proof-status     # render the verdict table: what proved what
```

A package is a `.zip` of source files with a manifest, `buzztail.json`, at the
root of its one top folder. Nothing in it runs when it is fetched.

## Why this crate exists first

`buzztail add` takes a URL because there is no index yet (that is issue #405's
job). The fetch half already ships in `buzztail.bzl`; the command half has no
home, and without it a package author has no way to produce the archive Bazel
expects. Landing it under `stack/` keeps the two halves of one design together.

## Design notes

- **Package names are crate names.** `buzztail.bzl` accepts lowercase letters
  and digits starting with a letter; dashes (the `rattle-*` repo convention)
  are refused, so a package is named by its crate, not by its repo. `pack`
  says so when it refuses.
- **`pack` synthesises a manifest** from `rattle.toml` + `BUILD.bazel` when no
  `buzztail.json` is present, so an existing repo can be packed today without
  first adopting the new format.
- **Build wiring is excluded from packages.** `buzztail.bzl` regenerates the
  build file from the manifest, so a package carries none: `pack` skips
  `BUILD.bazel`, `.bzl` files, and workspace metadata (plus `.git`).
- **`add` writes what Bazel re-checks.** The dependency entry holds the
  archive's sha256; Bazel checks the hash at build time, so nothing in the
  manifest has to be believed.
- **32 MiB cap** mirrors `buzztail.bzl`'s `MOST_BYTES`: a package is source
  code, not a binary distribution.

## Tests

`tests/test_buzztail.py` covers the paths that can fail quietly: packing a
manifest-authored and a synthesised package, the 32 MiB refusal, the name
rules, malformed archives, a missing manifest, a checksum mismatch, and
`proof-status` rendering. Run them with:

```console
$ python3 -m unittest discover -s tests -v
```

## Status

v0.1.0. The `add` side is deliberately URL-only until an index exists; the
receipt format (issue #4, `rattle-pm`) and the index (issue #405) are the next
two steps, and this crate is the surface both land on.