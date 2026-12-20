# assets

A site's static files with the hash of their content in their names, so a browser may keep each one for good, and a new build never shows a stale one. Tracking: [#323](https://github.com/openrattleorg/rattle/issues/323). This is its build-time half: the compile-time check that a referenced file exists waits for build scripts ([#232](https://github.com/openrattleorg/rattle/issues/232)), and minifying and images come in later steps.

```sh
stack/test.sh assets                        # builds $STACK_OUT/assets too
$STACK_OUT/assets public site/assets        # public/css/app.css -> site/assets/css/app.3f2a9c1e5b7d0a42.css
$STACK_OUT/assets --import-map /assets site/assets/assets.json
```

Serve the folder, which never changes under a name, and link to the hashed names from the pages:

```rust
use assets::Manifest;
use files::Files;

let manifest = Manifest::read(Path::new("site/assets/assets.json"))?;
let router = Files::new("site/assets", "/assets")?.immutable(true).mount(Router::new());
let page = format!(
    r#"<script type="importmap">{}</script>
<link rel="stylesheet" href="{}">
<script type="module" src="{}"></script>"#,
    manifest.import_map("/assets").unwrap(),
    manifest.url("/assets", "css/app.css").unwrap(),
    manifest.url("/assets", "js/app.js").unwrap(),
);
```

| What it does | Why |
|---|---|
| Names each file by the first 64 bits of the SHA-256 of its bytes: `app.css` becomes `app.HASH.css`, `LICENSE` becomes `LICENSE.HASH` | The same bytes always get the same name, and different bytes, in practice, never do |
| Rewrites the `url(...)`, `@import` and `image-set(...)` references of each style sheet to the hashed names, relative to the sheet as before (`../img/bg.png?v=2` becomes `"../img/bg.HASH.png?v=2"`) | A sheet that names an old file would show it for a year |
| Hashes a sheet after the files it names, as it was written | A changed image renames the sheets that lead to it, and only those |
| Leaves JavaScript modules as they are, and gives an import map that sends `/assets/js/util.js` to `/assets/js/util.HASH.js` (and `.mjs`, `.css` and `.json` modules too) | A module keeps `import "./util.js"`: no JavaScript parser, and no hash that has to change with every module it imports |
| Writes each file beside its place and moves it there, and `assets.json` last | A host never serves half a file, or a manifest that names a file not there yet |
| Keeps the files of earlier builds in the output folder | A page that is still open keeps finding what it names. Clear the folder when you choose |

The references in a sheet are found by the tokenizer of CSS Syntax Level 3, so `url(` in a comment, in a string, in a longer name (`myurl(`), after `#` or a number is not one, an `@import` inside a block is not one, and escapes (`url(a\.png)`, `\68 .png`) are decoded first. Left as they are: an empty URL, a fragment (`url(#clip)`), a path from the root of the site (`/x.png`), a network path (`//host/x`), and anything with a scheme (`data:`, `https:`).

## What is refused

Nothing is written when any of these holds:

- A sheet names a file of the folder that is not there (`Missing`), or one above the folder (`Outside`), or has a `%` without two hex digits (`BadReference`). A broken link is found at build time, not by a visitor.
- Sheets that name each other in a circle, a sheet that names itself included (`Circle`): no order of hashing exists.
- A name that needs escaping in a URL (`BadPath`: anything but letters, digits and `-._~`), and a folder reached through a link (`LinkedFolder`), which could lead in a circle.
- An output folder that is the source folder, or inside it, or holds it (`Overlap`).

Names that start with a dot, and everything below them, are left out: `.git` and `.env` are not assets.

## Not here yet

Minifying CSS (on the same tokenizer) and JavaScript, resizing images and AVIF, and the compile-time check. Workers (`new Worker("./w.js")`) and `fetch` do not go through an import map: give them `manifest.url(...)`.

## Run the tests

```sh
stack/test.sh assets files
python3 stack/assets/test.py     # loads a built site in headless Chrome
stack/controls.py assets files
```
