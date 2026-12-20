//! HTML to `markup!`: translate a page, compile the markup with rustc,
//! render it, and get the page back.

use crate::html::{Flag, to_markup, to_markup_keeping_whitespace};

/// Pages already in the form the renderer writes, so rendering the
/// translated markup must give each back byte for byte.
const PAGES: [&str; 6] = [
    "<main class=\"app\" data-page=\"todo\"><h1>Todo &lt;list&gt;</h1><ul aria-label=\"Items\"><li class=\"done\"><input type=\"checkbox\" checked=\"\"><label for=\"milk\">Milk &amp; \"eggs\"</label></li></ul></main>",
    "<svg viewBox=\"0 0 10 10\" xmlns=\"http://www.w3.org/2000/svg\"><circle cx=\"5\" cy=\"5\" r=\"4\"></circle><g id=\"g\"><rect width=\"2\" height=\"2\"></rect></g></svg>",
    "<p title=\"it&#39;s &quot;q&quot;\">a<br>b<em>c</em> é ✓</p>",
    "<table><tbody><tr><td colspan=\"2\">x</td></tr></tbody></table>",
    "<div hidden=\"\" tabindex=\"-1\" role=\"dialog\" aria-modal=\"true\"><button type=\"submit\" disabled=\"\">Go</button></div>",
    "<ul><li key=\"k\" data-id=\"7\" onclick=\"go()\">x</li></ul>",
];

/// Compiles `exprs` (each a `markup!` call) into a program that prints
/// each rendered tree on its own line, runs it, and returns the lines.
fn render_compiled(exprs: &[String]) -> Vec<String> {
    let dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let rlib = dir.join("libui.rlib");
    assert!(rlib.exists(), "no {}: run through stack/test.sh", rlib.display());
    let work = std::env::temp_dir().join(format!("ui-html-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let mut program = String::from("#![recursion_limit = \"512\"]\nuse ui::markup;\nfn main() {\n");
    for expr in exprs {
        program.push_str(&format!("    let page = {expr};\n"));
        program.push_str("    println!(\"{}\", ui::render::render_to_string(&page.unwrap()));\n");
    }
    program.push_str("}\n");
    std::fs::write(work.join("pages.rs"), &program).unwrap();
    let built = std::process::Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "bin", "-o"])
        .arg(work.join("pages"))
        .arg("--extern")
        .arg(format!("ui={}", rlib.display()))
        .arg(work.join("pages.rs"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{program}\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = std::process::Command::new(work.join("pages")).output().unwrap();
    std::fs::remove_dir_all(&work).unwrap();
    assert!(ran.status.success());
    String::from_utf8(ran.stdout).unwrap().lines().map(str::to_string).collect()
}

#[test]
fn translated_html_compiles_and_renders_back_to_the_same_page() {
    let mut exprs = Vec::new();
    for page in PAGES {
        let translation = to_markup(page);
        assert_eq!(translation.flags, [], "{page}");
        exprs.push(translation.code.trim_end().to_string());
    }
    // Written loosely, it still comes back in the renderer's form.
    let loose = to_markup("<!DOCTYPE html>\n<DIV Class='a b' hidden>\n  <P>x &amp; y<!-- note --></P>\n</DIV>");
    assert_eq!(loose.flags, [Flag::Doctype, Flag::Comment]);
    exprs.push(loose.code.trim_end().to_string());

    let rendered = render_compiled(&exprs);
    let mut wanted: Vec<String> = PAGES.iter().map(|page| page.to_string()).collect();
    wanted.push("<div class=\"a b\" hidden=\"\"><p>x &amp; y</p></div>".to_string());
    let rendered = rendered.join("\n");
    assert_eq!(rendered, wanted.join("\n"));
}

#[test]
fn unsupported_parts_are_flagged_and_the_rest_is_kept() {
    let t = to_markup("<div>\n  <my-widget><b>x</b></my-widget>\n  <p @click=\"f\" id=a ID=b>&bogus; &copy;</p>\n</span></div>");
    assert_eq!(
        t.flags,
        [
            Flag::UnknownEntity("&bogus;".into()),
            Flag::StrayClose("span".into()),
            Flag::UnknownTag("my-widget".into()),
            Flag::BadAttribute("@click".into()),
            Flag::DuplicateAttribute("ID".into()),
        ]
    );
    assert_eq!(
        t.code,
        "markup!(div {\n    // <my-widget> is not a known tag; its children follow\n    b { \"x\" }\n    p { id: \"a\", \"&bogus; ©\" }\n})\n"
    );

    let t = to_markup("<ul><li>one<li>two</ul>stray");
    assert_eq!(
        t.flags,
        [Flag::Unclosed("li".into()), Flag::Unclosed("li".into()), Flag::TextOutsideElement("stray".into())]
    );

    let t = to_markup_keeping_whitespace("<p>\n  <b>x</b>\n</p>");
    assert_eq!(t.code, "markup!(p {\n    \"\\n  \"\n    b { \"x\" }\n    \"\\n\"\n})\n");
    let t = to_markup("<pre>\n  a\n</pre><textarea>a &lt; b</textarea><script>if (a < b && c) {}</script>");
    assert_eq!(
        t.code,
        "markup!(pre { \"\\n  a\\n\" })\nmarkup!(textarea { \"a < b\" })\nmarkup!(script { \"if (a < b && c) {}\" })\n"
    );
}
