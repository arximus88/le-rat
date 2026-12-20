// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

//! The compiler's Rust half for Windows: antt, the facade and the shims, as a DLL that `rattle.exe` imports.
//! It is the counterpart of `../main.rs`, which makes the Linux image. `write-shims.sh` writes `antt.shims`.
//! The DLL has no `main` and no memory functions: the loader starts the C runtime, which brings its own `memcpy`.

mod allocator;

#[path = "antt.shims"]
mod shims;

#[global_allocator]
static ALLOCATOR: allocator::Allocator = allocator::Allocator;
