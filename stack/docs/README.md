# docs

The `docs` command writes API pages from a crate's doc comments (issue
#246), as rustdoc does for Rust. It reads the text only, so it works on a
crate that does not compile yet.

```
docs stack/http              # writes doc/index.html and one page per module
docs stack/http site/api     # or to a folder you name
```

- It starts at `src/lib.rs` (or `src/main.rs`) and follows each `pub mod
  NAME;` to `NAME.rs` or `NAME/mod.rs`. A private module gets no page.
- A file's `//!` lines are its module's text. Each public item at the top
  of a file (fn, struct, enum, trait, const, static, type, mod), and each
  `pub fn` of an inherent `impl`, is listed with its `///` lines and its
  declaration.
- Doc text keeps paragraphs, `- ` lists, fenced code and `code` spans.
  Everything else is shown as text: a doc comment can't put markup or a
  script on the page.
- A `pub mod` with no file stops the run before any page is written.

Not read yet: `#[path]`, `/** */` comments, `pub use`, and fields and
variants on their own.

Build and test: `stack/test.sh docs`. Negative controls: `stack/controls.py docs`.
