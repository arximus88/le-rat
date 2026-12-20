// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0
//! `app new NAME`, `app serve [DIR] [--port N]`, `app bundle [DIR] [--out
//! OUT]`: creates, serves and bundles a web app (the library explains each).

use std::path::Path;

use app::args::{self, Command};

fn fail(message: String) -> ! {
    eprintln!("app: {message}");
    std::process::exit(1);
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let command = args::parse(&words).unwrap_or_else(|e| {
        eprintln!("app: {e}\n{}", args::USAGE);
        std::process::exit(2);
    });
    match command {
        Command::Help => println!("{}", args::USAGE),
        Command::New { name } => {
            let folder = app::run::create(Path::new("."), &name).unwrap_or_else(|e| fail(format!("{name}: {e}")));
            println!("created {}; next: app serve {name}", folder.display());
        }
        Command::Serve { dir, port } => {
            if let Err(e) = app::run::serve(Path::new(&dir), port) {
                fail(format!("{dir}: {e}"));
            }
        }
        Command::Bundle { dir, out } => {
            let bundled = app::run::bundle(Path::new(&dir), out.as_deref().map(Path::new)).unwrap_or_else(|e| fail(e));
            for page in &bundled.pages {
                println!("{page}");
            }
            for (name, hashed) in bundled.manifest.iter() {
                println!("assets/{name} assets/{hashed}");
            }
            println!("wrote {}", bundled.out.display());
        }
    }
}
