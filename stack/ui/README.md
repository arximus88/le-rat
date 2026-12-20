# ui

The core of a UI library for Rattle, of our own design. The design is [RFC 0058](../../rfcs/0058-front-end.md), and the work is tracked in [#56](https://github.com/openrattleorg/rattle/issues/56).

| File | Owns |
|---|---|
| `src/element.rs` | The element tree: text and nodes, keys, and name checks |
| `src/render.rs` | Server-side rendering to HTML, with escaping |
| `src/diff.rs` | `diff` and `apply`: the patches that turn one tree into another |
| `src/svg.rs` | SVG: namespaces, SVG's camelCase names, `xlink:href` and the other prefixed names |
| `src/markup.rs` | `markup!`: write a tree like HTML, with names checked by the compiler |
| `src/html.rs` | HTML to `markup!` source, flagging what the markup cannot carry |
| `src/format.rs` | Formatter: lays out every `markup!` in a Rust file, leaving what it cannot read as written |
| `src/lint.rs` | Hook rules: reports `use_*` calls inside conditions, loops and closures, or after an early return |
| `src/main.rs` | The `ui` command: HTML to `markup!` (default), `ui fmt` (format a Rust file) and `ui lint FILE...` (hook rules) |
| `src/a11y.rs` | Accessible output: the accessibility tree (roles, names, states), keyboard focus order and a check for unnamed controls |
| `src/tests.rs` | The properties below, checked on thousands of generated trees |

## What it keeps

| Property | Checked by |
|---|---|
| `apply(a, diff(a, b)) == b` | `applying_the_diff_gives_the_new_tree` |
| Rotations, swaps and reversals move the minimum number of rows | `reorders_move_only_the_rows_they_need_to` |
| A keyed conditional can appear or disappear without touching its neighbors | `a_conditional_child_leaves_its_neighbors_alone` |
| Node builders reject repeated keys among siblings | `duplicate_sibling_keys_name_the_key` |
| A batch checks keys against both existing and incoming rows | `a_batch_checks_keys_against_existing_and_new_siblings` |
| A child with the same key and tag in both trees keeps its identity | `keyed_children_found_in_both_are_moved_not_rebuilt` |
| Rendered HTML parses back to the same tree, so no text can open a tag, and a CR, written as `&#13;`, does not come back as LF | `rendered_html_parses_back_to_the_same_tree` |
| U+0000, which no HTML carries, is written as U+FFFD in text and attributes alike | `nul_is_written_as_the_replacement_character` |
| An SVG chart renders with SVG's names, each node in its namespace, and an animated attribute is one patch | `an_svg_chart_renders_with_svg_names_and_namespaces` |
| Every control in a rendered form has a role and a name in the accessibility tree | `a11y::every_control_in_a_rendered_form_has_a_role_and_a_name` |
| The check flags unnamed images, buttons, links and fields; Tab follows `tabindex`, then document order | `a11y::the_check_flags_unnamed_controls_and_tab_follows_document_order` |
| `markup!` builds the same tree as the builder calls, with `if`, `for`, `match`, keys and escaped text | `markup::the_macro_builds_the_same_tree_as_the_builder_calls` |
| A misspelled tag or attribute, or a value of the wrong type, is a compile error at the markup | `markup::a_misspelled_name_is_a_compile_error_at_the_markup` |
| Errors inside nested markup come back like those of a tree built by hand | `markup::errors_in_the_markup_come_back_like_hand_built_ones` |
| Translated HTML compiles and renders back to the same page | `html::translated_html_compiles_and_renders_back_to_the_same_page` |
| Unknown tags, bad or repeated attributes, unknown entities, stray and unclosed tags are flagged; the rest is kept | `html::unsupported_parts_are_flagged_and_the_rest_is_kept` |
| A messy file formats to the frozen expected layout | `format::golden_files_format_to_their_expected_layout` |
| Formatting every example twice changes nothing more and keeps every token | `format::formatting_every_example_twice_changes_nothing_and_keeps_its_tokens` |
| Markup the formatter cannot read is left byte for byte as written | `format::markup_it_cannot_read_is_left_as_written` |
| Comments, strings and names beyond ASCII are read whole | `format::text_beyond_ascii_is_read_whole_in_comments_strings_and_names` |
| Each hook rule reports its example at the call, `markup!`'s `if` and `for` included | `lint::each_rule_reports_its_example_at_the_call` |
| Hooks at the top of a function, nested functions, operators and look-alike names are not reported | `lint::clean_code_is_not_reported` |
| A report has one `path:line:column:` line per finding, with its fix | `lint::a_report_has_one_editor_line_per_finding` |

These are tests today, not proofs. The files are in Rattle's Rust dialect (`.rs`), so the same source builds with Rattle and with rustc. Each property becomes a contract when its file is renamed to `.rt`, which needs a built Rattle compiler.

## Building a list

Use `child` for individual children and `with_children` for a list.
The latter checks all sibling keys in one pass with a temporary set.
Calling `child` for each keyed row scans the earlier rows each time.
Handle `BuildError::DuplicateKey` when matching builder errors.
Apply a diff once to the tree it was built for. The reference `apply`
checks paths and indices, but does not revalidate sibling keys.

```rust
use ui::element::{Element, Node};

let items = ["tea", "milk"].into_iter().map(|name| {
    let item = Node::new("li").unwrap().key(name).child(Element::text(name)).unwrap();
    Element::node(item)
});
let list = Node::new("ul").unwrap().with_children(items).unwrap();
assert_eq!(list.children().len(), 2);
```

Give optional nodes a key, such as `Node::new("aside")?.key("hint")`.
The diff matches the remaining unkeyed children by their position among
unkeyed siblings. Keys only need to be unique within a parent. See
[Keyed rows](../ui-state/README.md#keyed-rows) for stateful lists.

### How the diff chooses moves

For `[A, B, C, D]` becoming `[B, C, D, A]`, moving A once keeps B, C
and D in place. The same works in the other direction. The diff first
removes missing rows and finds a longest increasing subsequence of the
survivors’ new indices. Those rows stay in order. Each other survivor
moves once, then new rows are inserted. A Fenwick tree tracks how many
rows precede each move without scanning the list again.

For n siblings with fixed-size keys, planning takes O(n log n) time and
O(n) extra space. The cost of applying the edits depends on the renderer.
The reference `apply` shifts elements in a vector on each move.

## SVG

Write SVG as any other nodes: `Node::new("svg")`, `"linearGradient"`,
`.attr("viewBox", ...)`, `.attr("xlink:href", ...)`. HTML names are kept in
lower case, but SVG's own camelCase names are kept as SVG spells them,
whatever case they are written in, as the HTML parser does, because the
DOM's SVG names are case-sensitive. The only attribute names with a `:`
are SVG's prefixed ones (`xlink:href`, `xml:space`, `xmlns:xlink` and a
few more); anything else with a `:` is refused. `svg::namespaces` gives
the namespace of each node: `svg` starts the SVG namespace and its
`foreignObject`, `desc` and `title` hold HTML again, as the HTML parser
reads them. `svg::attr_namespace` puts a prefixed name in its namespace
only on an SVG node; on an HTML node the parser keeps `xml:lang` as a plain
name. Attributes animate as any other: a
changed `height` is one `SetAttrs` patch on its node. The browser renderer
builds each node in that namespace (see `stack/ui-web`).

## The document head

Any component can set the page's title and head entries by drawing a marker where it draws (#320):

```rust
vec![head::title("Post 7"), head::meta("description", "All about post 7"),
     head::stylesheet("/site.css"), head::script("/app.js"), body]
```

`head::render_document(lang, &page)` makes the whole document: `<!DOCTYPE html>`, `<html lang>`, a head with `<meta charset="utf-8">` and the markers' entries, then the page as the body without them. The last title wins, and so does the last meta of each `name` (or `property`, for `head::property`), so a page's own title, drawn inside its layout, wins over the layout's. Other entries are kept once each, in order. A marker lives in its component's tree, so a page without the component has nothing it added.

## Styles

`style` builds class and style values and a component's own scoped CSS (#254):

```rust
let class = style::classes(&[("tab", true), ("active", is_active)])?;   // "tab active"
let css = style::inline(&[("width", "40px"), ("--gap", "4px")])?;       // "width: 40px; --gap: 4px;"
let sheet = style::Sheet::new("card")?.rule("& > p, a:hover", &[("color", "red")])?;
Node::new("div")?.attr(style::SCOPE_ATTR, "card")?.child(sheet.attach())?
```

A class value computed from a signal is just a new attribute, so the diff changes that one attribute. A sheet's rules only reach inside elements carrying `data-scope="card"` (`&` is that element), and every instance attaches the same head entry, written once. Values and selectors that could end a declaration, a rule or the `<style>` element are refused; style text is written raw only when it holds no `<`.

### Fonts and favicon

`page_assets` links the favicon and preloads fonts from the head (#325):

```rust
let font = page_assets::Font::new("/fonts/inter.woff2")?;
page(vec![page_assets::favicon("/favicon.svg")?, font.preload(), head::style(&font.face("Inter", "400")?)])
```

The icon and font types come from the file extension, and other files are refused. A preload says `crossorigin` so the font is fetched once. The face says `font-display: swap`, so text shows at once in a fallback font. A family name that could break out of the rule is refused.

### Utility classes

`utility` makes the style sheet from the utility classes a page uses, with no Node install (#326):

```rust
let page = Element::node(Node::new("div")?.attr("class", "flex gap-2 p-4 md:px-8 hover:bg-blue")?);
let entry = utility::attach(&page);       // a <style> head entry with exactly those rules
```

Spacing (`p-4` is 1rem), display, flex alignment, text size and colour, borders and rounding are built in. `hover:`/`focus:` and `sm:`/`md:`/`lg:` prefixes work, and any other class is left to the page. In development, `utility::Live::update(&page)` returns a new sheet only when the page starts using a utility it hasn't seen before.

### CSS modules

`css_module!` gives each module its own class names, so two modules can both use `title` (#324):

```rust
ui::css_module! { pub mod styles { title { "color": "red" } sub_title { "font-size": "12px" } } }
Node::new("h1")?.attr("class", &styles::title())?.child(styles::attach()?)?
```

Each class becomes a function returning a name made from the module path and class, such as `styles-title-1a2b3c4d`, so a misspelt class is a compile error. `styles::sheet()` styles exactly those names, and values that could break out are refused as in `style`.

## Accessibility

`a11y` computes what a screen reader sees from the element tree alone, so
every renderer reports the same thing: the web renderer's DOM already
carries it, and a native renderer hands `tree` to its platform's
accessibility API ([#266](https://github.com/openrattleorg/rattle/issues/266)).

```rust
use ui::a11y::{check, focus_order, next_focus, tree};

let root = tree(&view);           // role, name, states and path per node
let warnings = check(&view);      // unnamed images, buttons, links, fields
let order = focus_order(&view);   // where Tab goes
let next = next_focus(&order, Some(&current), false);
```

Roles come from a `role` attribute or the tag (`button`, `input` by type,
`select`, `h1`…`h6`, `nav`, `table` and so on); elements with no meaning of
their own are left out and their children lifted. Names come from
`aria-labelledby`, then `aria-label`, then a `<label for>` or wrapping
`<label>`, `alt` or a button input's value, then the content for buttons,
links, headings and options, then `title`, then `placeholder`. States are
disabled, required, invalid, checked, expanded and selected.
`aria-hidden="true"`, `hidden` and `alt=""` images are left out.

Tab visits positive `tabindex` values first, lowest first, then every
element the keyboard reaches in document order; disabled, hidden and
`tabindex="-1"` elements are skipped, and Shift+Tab goes back, wrapping.
Moving focus itself is the renderer's (`ui_state::mounted`).

## Markup

`markup!` writes a tree the way HTML reads, and expands into the same
`Node` calls a tree built by hand makes, so there is nothing to parse at
run time. It returns `Result<Element, BuildError>`.

```rust
use ui::markup;

let list = markup!(ul { class: "todo",
    for item in &items {
        li { key: item.id, class: if item.done { "done" } else { "open" },
            input { r#type: "checkbox", checked: item.done }
            { item.text.as_str() }
        }
    }
    if items.is_empty() { li { "Nothing to do" } }
    match filter {
        Filter::All => { small { { items.len() } " items" } }
        Filter::Done => {}
    }
})?;
```

- Attributes come first, as `name: value,`. `true` writes a boolean
  attribute and `false` or `None` leaves it out. Names with a dash use `_`
  (`aria_label`); keywords are raw (`r#type`, `r#for`); anything else,
  such as `"data-id": 7`, is a string, checked when the tree is built.
- Children are text literals, `{ expression }` (text, numbers, elements,
  lists, options, and nested `markup!` results), tags, `if` / `if let`
  with an optional `else`, `for` and `match`.
- Every tag and attribute name is a constant in `ui::markup::tag` or
  `ui::markup::attr`, so a typo fails to compile at the misspelled word,
  with rustc's "a constant with a similar name exists" suggestion. A value
  that is not an attribute value or a child fails there too.
- Text is escaped when rendered, as all text is: no value becomes markup.

### From HTML

`ui::html::to_markup` turns existing HTML into `markup!` source, so a
design can be pasted in. The `ui` command does the same from standard input:

```sh
stack/test.sh ui            # builds $STACK_OUT/ui too
$STACK_OUT/ui < page.html > page.rs
```

Tags, attributes, text and nesting are kept exactly; indentation (text that
is only spaces and a line break) is dropped outside `pre` and `textarea`
(`to_markup_keeping_whitespace` keeps it). What the markup cannot carry is
kept as far as it can be and listed as a `Flag`: comments become Rust
comments, a custom element keeps its children in its place, an attribute
name such as `@click` is left out, and unknown entities, stray or unclosed
tags and text outside any element are reported.

### Formatting

`ui::format::format` lays out every `markup!(...)` in a Rust file the same
way, so markup reads alike whoever wrote it:

```sh
$STACK_OUT/ui fmt < page.rs > page.formatted.rs
```

Attributes stay on the tag's line while it fits in `format::WIDTH` (100)
columns, otherwise one per line; a single short child stays inline;
separator commas are made uniform and comments are kept where they were.
Only the inside of the macro changes: the Rust around it is untouched, and
every token stays in the same order, so formatting never changes what the
markup builds. Markup it cannot read is left exactly as written and its line
is reported, and formatting the result again changes nothing.

### Hook rules

A hook, a function whose name starts with `use_`, has to run the same
number of times in the same order on every render, or one hook reads
another's state. `ui lint` reports each call that cannot promise that:

| Rule | Reported when a `use_*` call is |
|---|---|
| `hook-in-condition` | inside `if`, `else`, `match` or `let ... else` |
| `hook-in-loop` | inside `for`, `while` or `loop` |
| `hook-in-closure` | inside a closure or an `async` block |
| `hook-after-early-return` | after a `return` taken inside a condition or loop of the same function |

```sh
$STACK_OUT/ui lint src/*.rs     # exit 1 when anything is reported
src/page.rs:5:13: warning[hook-after-early-return]: `use_count` is called after an early return, so renders that return skip it; fix: call `use_count` before the return on line 3
```

Each line is `path:line:column:`, the form editors and terminals link to, so
the same command works as an editor's or CI's problem matcher. Without files
it reads standard input. A hook is known by its name, so run it on UI code:
elsewhere `use_` may mean something else. A nested `fn` starts over, so a
component defined inside a loop is checked on its own.

## Props

`ui::props!` declares what a component takes. A plain field is required and becomes a parameter of `new`, so leaving it out is a compile error. `name?: Type` is optional (`None` until set), and `name: Type = expr` has a default. Optional and default props get a setter that takes anything `Into` the type. Props can be generic.

```rust
ui::props! {
    pub struct CardProps<T: ui::markup::IntoChildren + Clone> {
        pub title: String,
        pub body: T,
        pub subtitle?: String,
        pub level: u8 = 2,
        pub attrs: ui::props::Attrs = ui::props::Attrs::new(),
    }
}

fn card<T: ui::markup::IntoChildren + Clone>(props: &CardProps<T>) -> Result<Element, BuildError> {
    markup!(section { class: "card", ..props.attrs,
        h2 { { props.title.as_str() } }
        div { { props.body.clone() } }
    })
}

let props = CardProps::new("Fruit".into(), "pear").subtitle("ripe").attrs(Attrs::new().with("class", "wide"));
```

`..attrs` spreads a caller's extra attributes onto a tag, wherever it is written. The tag's own attributes win, `class` joins both (`class="card wide"`), and every spread name is checked like any other.

## Run the tests

```sh
stack/test.sh ui
```

## Renderers

Signals and the app runtime are in [`ui-state`](../ui-state/README.md).
[`ui-web`](../ui-web/README.md) applies the runtime's patches to the browser
DOM using rustc's Wasm target. Rattle's own Wasm backend is tracked in
[#20](https://github.com/openrattleorg/rattle/issues/20).
