//! `ui`: tools for markup, reading standard input and writing standard output.
//!
//!     ui < page.html > page.rs     HTML as `markup!` source; what the markup
//!                                  cannot carry is listed on standard error
//!     ui fmt < page.rs > page.rs   every `markup!` in a Rust file laid out;
//!                                  invocations left as written are listed
//!     ui lint [FILE...]            hook calls that break the hook order, one
//!                                  `path:line:column:` line each (standard
//!                                  input without files); exit 1 if any

use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("lint") && args.len() > 1 {
        let mut found = false;
        for path in &args[1..] {
            match std::fs::read_to_string(path) {
                Ok(source) => {
                    let report = ui::lint::report(path, &source);
                    found |= !report.is_empty();
                    print!("{report}");
                }
                Err(error) => {
                    eprintln!("ui: cannot read {path}: {error}");
                    std::process::exit(2);
                }
            }
        }
        std::process::exit(i32::from(found));
    }
    let mut input = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("ui: cannot read standard input: {error}");
        std::process::exit(1);
    }
    match std::env::args().nth(1).as_deref() {
        None | Some("html") => {
            let translation = ui::html::to_markup(&input);
            print!("{}", translation.code);
            for flag in &translation.flags {
                eprintln!("ui: {flag:?}");
            }
        }
        Some("fmt") => {
            let formatted = ui::format::format(&input);
            print!("{}", formatted.text);
            for line in &formatted.skipped {
                eprintln!("ui: line {line}: markup! left as written");
            }
        }
        Some("lint") => {
            let report = ui::lint::report("<stdin>", &input);
            print!("{report}");
            std::process::exit(i32::from(!report.is_empty()));
        }
        Some(other) => {
            eprintln!("ui: unknown command {other:?}; use `html` (the default), `fmt` or `lint`");
            std::process::exit(2);
        }
    }
}
