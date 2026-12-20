# json

JSON for the Rattle back end: a `Value`, `decode` and `encode`, with no I/O. Tracking: [#69](https://github.com/openrattleorg/rattle/issues/69).

```rust
let value = json::decode(r#"{"name": "rattle", "stars": 5}"#)?;
assert_eq!(value.get("name").and_then(|v| v.as_str()), Some("rattle"));
let text = json::encode(&value); // {"name":"rattle","stars":5}
```

| Rule | Why |
|---|---|
| Accepts exactly RFC 8259: no trailing commas, leading zeros, lone surrogates or text after the value | What we accept, every other JSON reader accepts too |
| Nesting deeper than 128 is refused | A hostile body cannot overflow the stack |
| A key written twice is refused | Readers that keep the first and readers that keep the last can't be made to disagree |
| Object keys keep their written order | `encode(decode(t))` changes only whitespace |
| A number that is not finite is written as `null` | JSON has no `Infinity` or `NaN`; this matches `JSON.stringify` |

## Your own types

`json::record!` declares a struct or a plain enum and its JSON form in one place, so the two cannot drift apart. `to_string` and `from_str` then write and read it.

```rust
json::record! {
    #[derive(Debug, PartialEq)]
    pub struct Pin { pub label: String, pub at: (f64, f64), pub count: u32, note: Option<String>, pub kind: Kind }
}
json::record! {
    pub enum Kind { Cafe, Park }
}

let text = json::to_string(&pin); // {"label":"Elm","at":[1.5,-2],"count":3,"note":null,"kind":"Park"}
let back: Pin = json::from_str(&text)?;
```

| Rule | Why |
|---|---|
| A key the type does not have is refused | A typo in a field name fails loudly instead of being dropped |
| A missing key reads as `null`, so only an `Option` field may be left out | Optional fields stay optional, required ones stay required |
| An integer must be whole and fit its type, within ±2^53 | A number is never silently rounded or wrapped |
| An enum is its variant's name, spelled exactly | `"park"` is not `Park` |

For a type declared somewhere else, `json::wire_struct!(Ty { fields })` and `json::wire_enum!(Ty { variants })` add the same JSON form to it.

```sh
stack/test.sh json
```
