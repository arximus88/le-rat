//! The hook rules: one example per rule that must be reported, at the
//! call, and clean code that must stay silent.

use crate::lint::{check, report, Rule};

fn rules(source: &str) -> Vec<(Rule, String, usize, usize)> {
    check(source).into_iter().map(|f| (f.rule, f.hook, f.line, f.column)).collect()
}

#[test]
fn each_rule_reports_its_example_at_the_call() {
    let cases: [(&str, Rule, &str, usize, usize); 11] = [
        ("fn view(open: bool) {\n    if open {\n        let n = use_count();\n    }\n}\n", Rule::InCondition, "use_count", 3, 17),
        ("fn view(open: bool) {\n    if open {} else { use_theme(); }\n}\n", Rule::InCondition, "use_theme", 2, 23),
        ("fn view(tab: u8) {\n    match tab {\n        0 => use_inbox(),\n        _ => {}\n    }\n}\n", Rule::InCondition, "use_inbox", 3, 14),
        ("fn view(x: Option<u8>) {\n    let Some(y) = x else { use_fallback(); return };\n}\n", Rule::InCondition, "use_fallback", 2, 28),
        ("fn view(f: &[u8]) {\n    if f.iter().any(|x| { *x > 1 }) { use_extra(); }\n}\n", Rule::InCondition, "use_extra", 2, 39),
        ("fn view() {\n    if let Some(f) = pick::<dyn for<'a> Fn(&'a u8)>() { use_pick(); }\n}\n", Rule::InCondition, "use_pick", 2, 57),
        ("fn view(rows: &[Row]) {\n    for row in rows {\n        use_row(row.id);\n    }\n}\n", Rule::InLoop, "use_row", 3, 9),
        ("fn view() {\n    loop { use_tick(); break; }\n}\n", Rule::InLoop, "use_tick", 2, 12),
        ("fn view() {\n    let on_click = move |_| use_signal(0);\n}\n", Rule::InClosure, "use_signal", 2, 29),
        ("fn view() {\n    spawn(async move { use_socket().await });\n}\n", Rule::InClosure, "use_socket", 2, 24),
        ("fn view(ready: bool) {\n    if !ready {\n        return;\n    }\n    let n = use_count();\n}\n", Rule::AfterEarlyReturn, "use_count", 5, 13),
    ];
    for (source, rule, hook, line, column) in cases {
        assert_eq!(rules(source), [(rule, hook.to_string(), line, column)], "{source}");
    }
    // `markup!`'s own `if` and `for` are a condition and a loop.
    let markup = "fn page(items: &[u8]) {\n    markup!(ul { if items.is_empty() { p { { use_empty() } } } for i in items { li { { use_item(*i) } } } })\n}\n";
    let found: Vec<Rule> = check(markup).into_iter().map(|f| f.rule).collect();
    assert_eq!(found, [Rule::InCondition, Rule::InLoop]);
}

#[test]
fn clean_code_is_not_reported() {
    let clean = [
        // Hooks at the top of a component, before and around ordinary control flow.
        "fn view(rows: &[Row]) -> Element {\n    let theme = use_theme();\n    let count = use_count::<u32>(0);\n    for row in rows { draw(row, theme) }\n    if count > 1 { return empty(); }\n    markup!(div { class: theme, { count } })\n}\n",
        // A hook defined, a hook calling hooks, and a `use` import.
        "use crate::use_theme;\npub fn use_title(text: &str) -> Title {\n    let head = use_head();\n    head.title(text)\n}\n",
        // A function inside a loop is its own component: its top level is clean.
        "fn list(rows: &[Row]) {\n    for row in rows {\n        fn row_view(id: u8) { let r = use_row(id); }\n    }\n}\n",
        // An early return inside a closure does not leave the component.
        "fn view(rows: &[Row]) {\n    let ok = rows.iter().all(|r| { if r.bad { return false; } true });\n    let n = use_count();\n}\n",
        // `impl X for Y`, `for<'a>`, `||` and `|` as operators are not loops or closures.
        "impl View for Page {\n    fn view(&self) where F: for<'a> Fn(&'a u8) {\n        let open = self.a || self.b;\n        let bits = self.c | 4;\n        let theme = use_theme();\n    }\n}\n",
        // A `return` in one function does not reach the next, whatever its parameters.
        "fn first(x: bool) {\n    if x { return; }\n}\nfn second(f: impl Fn(u8), g: &dyn for<'a> Fn(&'a u8)) {\n    let t = use_theme();\n}\n",
        // Names that only start alike, and comments, are not hooks.
        "fn view() {\n    // if x { use_theme() }\n    if ready { user_name(); reuse_cache(); }\n    let s = \"for x in y { use_row() }\";\n}\n",
        // The value of a hook used inside a closure, the hook called outside it.
        "fn view() {\n    let count = use_count();\n    let on_click = move |_| count.set(1);\n    let doubled = use_memo(move || count.get() * 2);\n}\n",
    ];
    for source in clean {
        assert_eq!(rules(source), [], "{source}");
    }
}

#[test]
fn a_report_has_one_editor_line_per_finding() {
    let source = "fn view(ready: bool) {\n    if !ready {\n        return;\n    }\n    let n = use_count();\n}\n";
    assert_eq!(
        report("src/page.rs", source),
        "src/page.rs:5:13: warning[hook-after-early-return]: `use_count` is called after an early return, \
         so renders that return skip it; fix: call `use_count` before the return on line 3\n"
    );
    assert_eq!(report("src/page.rs", "fn view() { let t = use_theme(); }\n"), "");
}
