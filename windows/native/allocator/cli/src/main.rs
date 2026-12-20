//! `antt` as repo/antt/crates/antt/src/main.rs has it, but for the allocator.
#![forbid(unsafe_code)]

#[global_allocator]
static GLOBAL: spill_alloc::SpillAlloc = spill_alloc::SpillAlloc;

fn main() -> std::process::ExitCode {
    antt_cli::run(None)
}
