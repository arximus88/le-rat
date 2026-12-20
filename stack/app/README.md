# app

The `app` command creates, serves and bundles a web app (issue #264). It
uses `files` to serve, `server` for the socket and `assets` for the hashed
names. Standard library only.

```
app new shop                # writes shop/: index.html, assets/, README.md
app serve shop              # http://127.0.0.1:8000/ while you change it
app serve shop --port 9000
app bundle shop             # writes shop/dist/ to put on a host
app bundle shop --out site
```

An app's folder has its pages at the top (`index.html` and any other
`.html`) and everything they load under `assets/`.

- `new` refuses a name that is not lowercase letters, digits and inner
  hyphens starting with a letter, and a folder that is already there.
- `serve` listens on 127.0.0.1 only. A path that ends in `/` gets that
  folder's `index.html`; everything else is `files`, which never leaves the
  folder and hides dot files.
- `serve` reloads hot (issue #263). Each page gets a small script that
  listens on `/__app/changes`; the server looks at the folder four times a
  second. A changed style sheet is swapped in place, a changed page patches
  only the text and attributes that changed (so what your scripts did stays),
  and any other change, or a file that comes or goes, reloads the page. Dot
  files and `dist/` are not watched.
- `bundle` writes `assets/` under hashed names, then each page with its
  `src` and `href` to `assets/...` pointed at the hashed files, and an import
  map before its first script so a module's own imports find them too. A
  page that names a missing asset stops the bundle before any page is
  written. The bundle expects the site at the root of its host, as the
  import map names `/assets/`.

Build and test: `stack/test.sh app`. Negative controls: `stack/controls.py app`.
