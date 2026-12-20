//! A native command line and static Windows linker for unproved Rattle programs.
#![forbid(unsafe_code)]

mod cli;
mod program;
mod windows;

use std::path::Path;

fn link_windows(input: &Path, output: &Path) -> Result<(), String> {
    let data = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let program = program::read(&data)?;
    let image = windows::emit(&program)?;
    windows::write_result(&image, output)
}

fn main() {
    match cli::run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("rattle-win: {e}");
            std::process::exit(1);
        }
    }
}
