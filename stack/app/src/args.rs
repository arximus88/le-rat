// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

//! The command line, as a `Command`. Pure: no disk, no socket.

/// The port `serve` listens on when none is given.
pub const DEFAULT_PORT: u16 = 8000;

/// The folder `bundle` writes into, inside the app's folder, when no `--out` is given.
pub const DEFAULT_OUT: &str = "dist";

pub const USAGE: &str = "usage: app new NAME\n       app serve [DIR] [--port N]\n       app bundle [DIR] [--out OUT]\n       app help";

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    New { name: String },
    Serve { dir: String, port: u16 },
    Bundle { dir: String, out: Option<String> },
    Help,
}

/// `args` without the program's own name.
pub fn parse(args: &[&str]) -> Result<Command, String> {
    let Some((&command, rest)) = args.split_first() else { return Ok(Command::Help) };
    match command {
        "help" | "--help" | "-h" => match rest {
            [] => Ok(Command::Help),
            [extra, ..] => Err(format!("unexpected {extra:?}")),
        },
        "new" => match rest {
            [name] if !name.starts_with('-') => Ok(Command::New { name: name.to_string() }),
            [] => Err("new needs the app's name".into()),
            [option] => Err(format!("unknown option {option:?}")),
            [_, extra, ..] => Err(format!("unexpected {extra:?}")),
        },
        "serve" => {
            let (dir, value) = folder_and_option(rest, "--port")?;
            let port = match value {
                None => DEFAULT_PORT,
                Some(text) => match text.parse::<u16>() {
                    Ok(port) if port > 0 => port,
                    _ => return Err(format!("--port takes 1 to 65535, not {text:?}")),
                },
            };
            Ok(Command::Serve { dir, port })
        }
        "bundle" => {
            let (dir, out) = folder_and_option(rest, "--out")?;
            Ok(Command::Bundle { dir, out })
        }
        other => Err(format!("unknown command {other:?}")),
    }
}

/// An optional folder (`.` when missing) and at most one `option VALUE`, in either order.
fn folder_and_option(words: &[&str], option: &str) -> Result<(String, Option<String>), String> {
    let mut dir = None;
    let mut value = None;
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        if word == option {
            let Some(&given) = words.next() else { return Err(format!("{option} needs a value")) };
            if value.replace(given.to_string()).is_some() {
                return Err(format!("{option} given twice"));
            }
        } else if word.starts_with('-') {
            return Err(format!("unknown option {word:?}"));
        } else if dir.replace(word.to_string()).is_some() {
            return Err(format!("unexpected {word:?}"));
        }
    }
    Ok((dir.unwrap_or_else(|| ".".into()), value))
}
