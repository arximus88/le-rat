# Using AnTT in VS Code and Zed on macOS

AnTT's language server is part of the `antt` executable. It speaks LSP over
standard input and output: the editor starts `antt lsp`. You do not need
to build the full Rattle compiler.

## Build and open the example

Follow [Building AnTT on macOS](building-on-macos.md). If your checkout is
at `/Users/you/src/rattle`, the executable is
`/Users/you/src/rattle/antt/target/release/antt`. Use the real absolute
path from your checkout in the settings below, including the final
`antt`. Keep the example inside the checkout: its
`antt-project.json` locates the standard library by a relative path.

Open the folder `antt/docs/first-proof` in your editor. The settings
below are for this workspace only. Both setups use Plain Text to match
`.antt` files; in this workspace the adapter may also see other
plain-text buffers. Do not copy these settings into your global profile.

## VS Code

Install [Generic LSP Client (v2)](https://marketplace.visualstudio.com/items?itemName=zsol.vscode-glspc)
(extension ID `zsol.vscode-glspc`). Its server settings below match
version 0.2.1, which requires VS Code 1.88.1 or later. In the example
folder, create `.vscode/settings.json` (or merge with existing settings):

```json
{
  "files.associations": { "*.antt": "plaintext" },
  "glspc.server.command": "/Users/you/src/rattle/antt/target/release/antt",
  "glspc.server.commandArguments": ["lsp"],
  "glspc.server.languageId": ["plaintext"]
}
```

Run **Developer: Reload Window**, then open `src/Lib.antt`. If the
server does not start, open **View: Toggle Output** and select
**Generic LSP Client**. A spawn error usually points to the executable
path, not to the project file.

## Zed

Zed starts language servers through extensions. Use a small [local dev
extension](https://zed.dev/docs/extensions/developing-extensions) to
launch your existing binary; it does not install a second copy of AnTT
or a grammar. Create a folder such as `~/zed-antt` outside the Rattle
checkout. Add these three files there:

`extension.toml`:

```toml
id = "antt-local"
name = "AnTT (local)"
version = "0.0.1"
schema_version = 1
authors = ["Local AnTT user"]
description = "Starts an already built AnTT language server."
repository = "https://github.com/openrattleorg/rattle"

[language_servers.antt]
name = "AnTT"
languages = ["Plain Text"]
opt_in_languages = ["Plain Text"]

[language_servers.antt.language_ids]
"Plain Text" = "plain_text"
```

`Cargo.toml`:

```toml
[package]
name = "antt-local"
version = "0.0.1"
edition = "2021"

[lib]
crate-type = ["cdylib"]

[dependencies]
zed_extension_api = "0.7.0"
```

`src/lib.rs`:

```rust
use zed_extension_api as zed;

struct AnTT;

impl zed::Extension for AnTT {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        _: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<zed::Command> {
        let path = zed::settings::LspSettings::for_worktree("antt", worktree)?
            .binary
            .and_then(|binary| binary.path)
            .or_else(|| worktree.which("antt"))
            .ok_or_else(|| "Set lsp.antt.binary.path to the built antt executable".to_string())?;
        Ok(zed::Command {
            command: path,
            args: vec!["lsp".to_string()],
            env: vec![],
        })
    }
}

zed::register_extension!(AnTT);
```

Run `zed: install dev extension` from the command palette and select
the folder containing `extension.toml`. This compiles the extension;
the first build needs access to its Rust dependencies. In the example
project, put this in `.zed/settings.json`:

```json
{
  "file_types": { "Plain Text": ["antt"] },
  "languages": { "Plain Text": { "language_servers": ["antt"] } },
  "lsp": {
    "antt": {
      "binary": { "path": "/Users/you/src/rattle/antt/target/release/antt" }
    }
  }
}
```

Open `src/Lib.antt`. If the editor does not show results, run
`zed: open log`, check the dev extension built, and confirm the binary
path. See Zed's [language-server extension guide](https://zed.dev/docs/extensions/languages#language-servers)
for the manifest and command interfaces.

## Check hover and definition

In `src/Lib.antt`, find the call to `plus_zero n` inside the last line
(`ap suc (plus_zero n)`). Hover on the called name `plus_zero`: the
server shows its type, `(n : Nat) → plus n zero ≡ n`. Use the editor's
**Go to Definition** action on the same name to jump to the
`plus_zero : ...` signature above it. Use the call, not the name at the
start of the clause, to see the jump.
