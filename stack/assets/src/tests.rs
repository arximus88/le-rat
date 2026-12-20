// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A fresh empty folder under the system's temporary folder.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("assets-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A source folder with these files in it, and an empty output folder.
fn site(name: &str, files: &[(&str, &str)]) -> (PathBuf, PathBuf) {
    let root = folder(name);
    let source = root.join("src");
    for (path, text) in files {
        let path = source.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(&source).unwrap();
    (source, root.join("out"))
}

/// The text that `build` wrote for `name`.
fn written(output: &Path, manifest: &Manifest, name: &str) -> String {
    fs::read_to_string(output.join(manifest.get(name).unwrap())).unwrap()
}

/// What the references of `sheet` say, decoded.
fn named(sheet: &str) -> Vec<String> {
    css::references(sheet.as_bytes()).into_iter().map(|r| String::from_utf8(r.value).unwrap()).collect()
}

#[test]
fn the_hash_goes_before_the_last_extension() {
    assert_eq!(hashed_name("app.css", "0123"), "app.0123.css");
    assert_eq!(hashed_name("css/app.min.css", "0123"), "css/app.min.0123.css");
    assert_eq!(hashed_name("LICENSE", "0123"), "LICENSE.0123");
    assert_eq!(hashed_name("v1.2/LICENSE", "0123"), "v1.2/LICENSE.0123");
    assert_eq!(digest(b"").len(), HASH_DIGITS);
    // The first 64 bits of the SHA-256 of "abc" (FIPS 180-2, appendix B.1).
    assert_eq!(digest(b"abc"), "ba7816bf8f01cfea");
}

#[test]
fn every_form_of_reference_is_found_with_its_escapes_decoded() {
    let sheet = r#"
        @import "base.css";
        @import url(print.css) print;
        @IMPORT 'upper.css';
        a { background: url(  a.png  ) }
        b { background: URL("b.png") }
        c { background: url( 'c.png' ) }
        d { background: url(d\.png) }
        e { background: url("e\"q.png") }
        f { background-image: image-set("f1.png" 1x, url(f2.png) 2x, 'f3.png' type("image/png")) }
        g { background-image: -webkit-image-set("g.png" 1x) }
        h { background: url(\68 .png) }
    "#;
    assert_eq!(
        named(sheet),
        ["base.css", "print.css", "upper.css", "a.png", "b.png", "c.png", "d.png", "e\"q.png", "f1.png", "f2.png", "f3.png", "g.png", "h.png"]
    );
}

#[test]
fn what_only_looks_like_a_reference_is_left_alone() {
    let sheet = r#"
        /* url(comment.png) @import "comment.css"; */
        a::before { content: "url(string.png)" }
        a { font-family: "Not A File"; background: myurl(longer.png) }
        b { background: -url(dash.png); mask: #url(hash.png); x: 10url(dimension.png) }
        c { background: url(x.png extra) }
        d { background: url(a"b.png) }
        @media print { @import "nested.css"; }
        @import layer(base) "after-layer.css";
        e { background: url("one.png" "two.png") }
        f { background: format("woff2") }
    "#;
    assert_eq!(named(sheet), ["one.png"]);
}

#[test]
fn an_unterminated_comment_or_string_hides_what_follows() {
    assert!(named("a { b: 1 } /* url(a.png)").is_empty());
    assert_eq!(named("a { content: \"url(x.png)\n; b: url(y.png) }"), ["y.png"]);
    assert_eq!(named("a { b: url(z.png"), ["z.png"]);
}

#[test]
fn a_sheet_points_at_the_hashed_files_relative_to_itself() {
    let (source, output) = site(
        "rewrite",
        &[
            ("css/app.css", "@import \"theme.css\";\nbody { background: url(../img/bg.png?v=2#top); }\n/* url(../img/bg.png) */\n"),
            ("css/theme.css", "h1 { background: image-set(\"../img/bg.png\" 1x); mask: url(#clip); x: url(data:image/png;base64,AA==); y: url(/root.png); z: url(https://example.com/a.png) }"),
            ("img/bg.png", "PNG"),
        ],
    );
    let manifest = build(&source, &output).unwrap();
    let bg = manifest.get("img/bg.png").unwrap();
    assert_eq!(bg, format!("img/bg.{}.png", digest(b"PNG")));
    let theme = manifest.get("css/theme.css").unwrap().trim_start_matches("css/").to_owned();
    assert_eq!(
        written(&output, &manifest, "css/app.css"),
        format!("@import \"{theme}\";\nbody {{ background: url(\"../{bg}?v=2#top\"); }}\n/* url(../img/bg.png) */\n")
    );
    assert_eq!(
        written(&output, &manifest, "css/theme.css"),
        format!("h1 {{ background: image-set(\"../{bg}\" 1x); mask: url(#clip); x: url(data:image/png;base64,AA==); y: url(/root.png); z: url(https://example.com/a.png) }}")
    );
    // Each sheet is named by what was written, not what was read.
    let app = written(&output, &manifest, "css/app.css");
    assert_eq!(manifest.get("css/app.css").unwrap(), hashed_name("css/app.css", &digest(app.as_bytes())));
}

#[test]
fn a_changed_image_renames_the_sheets_that_lead_to_it_and_nothing_else() {
    let files = |image: &'static str| {
        [
            ("app.css", "@import \"theme.css\";"),
            ("theme.css", "a { background: url(bg.png) }"),
            ("other.css", "b { color: red }"),
            ("bg.png", image),
            ("app.js", "export {}"),
        ]
    };
    let (source, output) = site("propagate-1", &files("one"));
    let first = build(&source, &output).unwrap();
    let (source, output) = site("propagate-2", &files("one"));
    assert_eq!(build(&source, &output).unwrap(), first, "the same files give the same names");
    let (source, output) = site("propagate-3", &files("two"));
    let second = build(&source, &output).unwrap();
    for name in ["bg.png", "theme.css", "app.css"] {
        assert_ne!(first.get(name), second.get(name), "{name}");
    }
    for name in ["other.css", "app.js"] {
        assert_eq!(first.get(name), second.get(name), "{name}");
    }
}

#[test]
fn a_reference_to_a_file_that_is_not_there_or_above_the_folder_is_an_error() {
    let (source, output) = site("missing", &[("a.css", "a { background: url(gone.png) }")]);
    assert_eq!(
        build(&source, &output),
        Err(AssetError::Missing { sheet: "a.css".into(), reference: "gone.png".into() })
    );
    let (source, output) = site("outside", &[("css/a.css", "a { background: url(../../up.png) }")]);
    assert_eq!(
        build(&source, &output),
        Err(AssetError::Outside { sheet: "css/a.css".into(), reference: "../../up.png".into() })
    );
    let (source, output) = site("percent", &[("a.css", "a { background: url(b%2.png) }")]);
    assert_eq!(
        build(&source, &output),
        Err(AssetError::BadReference { sheet: "a.css".into(), reference: "b%2.png".into() })
    );
    // Nothing was written.
    assert!(!output.join(MANIFEST).exists());
}

#[test]
fn a_percent_escape_in_a_reference_is_decoded() {
    let (source, output) = site("decoded", &[("a.css", "a { background: url(b%2Dc.png) }"), ("b-c.png", "x")]);
    let manifest = build(&source, &output).unwrap();
    let image = manifest.get("b-c.png").unwrap();
    assert_eq!(written(&output, &manifest, "a.css"), format!("a {{ background: url(\"{image}\") }}"));
}

#[test]
fn sheets_that_import_each_other_in_a_circle_are_an_error() {
    let (source, output) = site(
        "circle",
        &[("a.css", "@import \"b.css\";"), ("b.css", "@import \"c.css\";"), ("c.css", "@import \"a.css\";")],
    );
    assert_eq!(
        build(&source, &output),
        Err(AssetError::Circle { sheets: vec!["a.css".into(), "b.css".into(), "c.css".into(), "a.css".into()] })
    );
    let (source, output) = site("self", &[("a.css", "a { cursor: url(a.css) }")]);
    assert_eq!(build(&source, &output), Err(AssetError::Circle { sheets: vec!["a.css".into(), "a.css".into()] }));
}

#[test]
fn a_name_needing_escape_or_overlapping_folders_are_refused() {
    let (source, output) = site("space", &[("my photo.png", "x")]);
    assert_eq!(build(&source, &output), Err(AssetError::BadPath { path: "my photo.png".into() }));
    let (source, _) = site("overlap", &[("a.png", "x")]);
    assert_eq!(build(&source, &source.join("out")), Err(AssetError::Overlap));
    assert_eq!(build(&source, source.parent().unwrap()), Err(AssetError::Overlap));
    assert_eq!(build(&source, &source), Err(AssetError::Overlap));
    assert!(plain_path("a/b-c_d~e.f"));
    for path in ["", "/a", "a//b", "a/./b", "a/../b", "a b", "a%20b", "a?b", "é"] {
        assert!(!plain_path(path), "{path:?}");
    }
}

#[test]
fn dotfiles_are_left_out_and_a_linked_folder_is_refused() {
    let (source, output) = site("dot", &[("a.png", "x"), (".env", "SECRET=1"), (".git/config", "x")]);
    let manifest = build(&source, &output).unwrap();
    assert_eq!(manifest.iter().map(|(name, _)| name).collect::<Vec<_>>(), ["a.png"]);
    let (source, output) = site("linked", &[("a/b.png", "x")]);
    std::os::unix::fs::symlink(source.join("a"), source.join("loop")).unwrap();
    assert_eq!(build(&source, &output), Err(AssetError::LinkedFolder { path: "loop".into() }));
}

#[test]
fn the_manifest_is_written_and_read_back() {
    let (source, output) = site("manifest", &[("app.js", "export {}"), ("a/b.png", "x")]);
    let manifest = build(&source, &output).unwrap();
    assert_eq!(manifest.len(), 2);
    assert_eq!(Manifest::read(&output.join(MANIFEST)).unwrap(), manifest);
    let js = manifest.get("app.js").unwrap();
    assert_eq!(
        fs::read_to_string(output.join(MANIFEST)).unwrap(),
        format!("{{\"a/b.png\":\"{}\",\"app.js\":\"{js}\"}}", manifest.get("a/b.png").unwrap())
    );
    // Earlier builds are kept.
    fs::write(source.join("app.js"), "export const x = 1").unwrap();
    let next = build(&source, &output).unwrap();
    assert!(output.join(js).exists() && output.join(next.get("app.js").unwrap()).exists());
    assert!(!fs::read_dir(&output).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".partial")));
    for bad in ["[]", "{\"a\":1}", "{\"../a\":\"a\"}", "{\"a\":\"/a\"}", "nope"] {
        assert!(matches!(Manifest::from_json(bad), Err(AssetError::BadManifest { .. })), "{bad}");
    }
}

#[test]
fn urls_and_the_import_map_name_the_hashed_files_under_the_prefix() {
    let manifest = Manifest::from_json(
        r#"{"app.js":"app.1.js","lib/util.mjs":"lib/util.2.mjs","a.css":"a.3.css","d.json":"d.4.json","bg.png":"bg.5.png"}"#,
    )
    .unwrap();
    assert_eq!(manifest.url("/assets", "app.js").as_deref(), Some("/assets/app.1.js"));
    assert_eq!(manifest.url("", "bg.png").as_deref(), Some("/bg.5.png"));
    assert_eq!(manifest.url("/assets", "gone.js"), None);
    for prefix in ["assets", "/assets/", "/a b", "/a\"b", "/</script>"] {
        assert_eq!(manifest.url(prefix, "app.js"), None, "{prefix}");
        assert_eq!(manifest.import_map(prefix), None, "{prefix}");
    }
    assert_eq!(
        manifest.import_map("/assets").unwrap(),
        r#"{"imports":{"/assets/a.css":"/assets/a.3.css","/assets/app.js":"/assets/app.1.js","/assets/d.json":"/assets/d.4.json","/assets/lib/util.mjs":"/assets/lib/util.2.mjs"}}"#
    );
}

#[test]
fn a_rewritten_reference_is_quoted_and_escaped() {
    assert_eq!(css::quoted("a.png?x=\"1\"\\"), r#""a.png?x=\"1\"\\""#);
    assert_eq!(css::quoted("a\nb"), "\"a\\a b\"");
    let (source, output) = site("quote", &[("a.css", "a { background: url(\"b.png?q=a\\\"b\") }"), ("b.png", "x")]);
    let manifest = build(&source, &output).unwrap();
    let image = manifest.get("b.png").unwrap();
    assert_eq!(written(&output, &manifest, "a.css"), format!("a {{ background: url(\"{image}?q=a\\\"b\") }}"));
    assert_eq!(named(&written(&output, &manifest, "a.css")), [format!("{image}?q=a\"b")]);
}
