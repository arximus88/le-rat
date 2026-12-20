# ui-web

The browser renderer from [RFC 0058](../../rfcs/0058-front-end.md).
The [counter](examples/counter.rs) is an ordinary [ui-state app](../ui-state/README.md).
The same Rust code that builds the native tests runs in the browser through
rustc's `wasm32-unknown-unknown` target. Rattle's own verified Wasm target
is separate work.

## Run the counter

With Python 3, rustc and its `wasm32-unknown-unknown` standard library installed,
build into an empty directory and serve that directory on loopback.

```sh
out=$(mktemp -d)
python3 -B stack/ui-web/build.py "$out"
python3 -u -m http.server --bind 127.0.0.1 --directory "$out" 0
```

Open the URL printed by the server. Click the label or the button. Each click
changes one text node. The [page](examples/index.html) passes the Wasm instance's
exports to `mount(host, exports)`. Call its return value to remove the listeners,
drop the app and clear the host. Each mount owns its host's children and one
Wasm instance. A nested app temporarily owns the children of its host.
If an outer update needs those children, it stops the nested app and
restores the original nodes first. Removing a branch stops its apps too.

## Run the controlled form

```sh
out=$(mktemp -d)
python3 -B stack/ui-web/build.py "$out" profile
python3 -u -m http.server --bind 127.0.0.1 --directory "$out" 0
```

Open the printed URL and try saving with an empty name. Choose Team to
see a rule that also depends on the alerts checkbox. Saving displays the
submitted values locally. Reset restores the initial signal values.

[`Form`](../ui-state/README.md#controlled-forms) marks its controls with
`data-ui-field`. The host sends a checkbox's live checked state as
`"true"` or `"false"` in an input event. A radio sends its selected value.
An unchanged signal can refuse an edit even when there are no patches.
The host reconciles the live field with its rendered default, skips
matching values to keep the caret, and lets the IME finish composing
before replacing a draft. Ordinary inputs keep their existing behavior.

## Where the work happens

- The app exports `ui_start` and calls `ui_web::start::<MyApp>(initial_state)`.
  The [Rust side](src/lib.rs) sends the initial tree as JSON. Text is a string.
  An element is `[tag, attributes, children]`. Keys stay in the runtime.
- The [host](ui.js) delegates click, input, submit and keydown events
  (`DELIVERED`); `unsupported()` names the other standard events, which
  it does not send yet.
  The first two little-endian u32 words give the event kind (0 to 3 in
  that order) and the number of child indices. Each index is a u32.
  A click adds two signed 32-bit coordinates. Input and keydown append
  the value or key as UTF-8. Submit adds nothing. `Runtime::event_at`
  bubbles the event through the tree. The host honors stop and
  prevent-default flags before applying the returned patches. Input
  from a custom element during a patch could target the wrong row.
  The host ignores events fired synchronously by DOM changes in that
  frame. Send an event after the frame instead, e.g. via `queueMicrotask`.
- `ui_bytes(n)` provides a Rust-owned buffer for exactly n bytes until the
  next Wasm call. The host writes the event there and `ui_event()` returns
  the length of the JSON response. A malformed event gives a zero length.
  A runaway dispatch gives a null patch list. Both errors unmount the app.
- Each patch starts with an operation and a path of child indices, counting
  text nodes. Moves reuse the existing DOM node. Attribute changes remove
  stale attributes and write only changed values. On an input, an explicit
  change to the `value` attribute also updates the live value, subject to
  native validation. Use `value=""` to clear a draft. An unchanged or
  omitted value leaves edits alone. File selection stays with the browser.

The browser, Wasm host and DOM calls are trusted. The app controls the tag
names, attribute names and URL or script contexts. The host creates text nodes
directly. It does not sanitize arbitrary markup or attributes. These are tests,
not proofs.

## Tests

```sh
stack/test.sh ui-web
python3 -B stack/controls.py ui-web
python3 -B stack/ui-web/test.py
python3 -B stack/ui-web/test_lazy.py
```

The [native tests](src/tests.rs) check both frame shapes, dispatch and teardown.
The last command also needs Chrome or Chromium. Set `CHROME` to its executable
if needed. The [browser tests](tests.js) run the compiled counter, check its DOM
writes and exercise all six patch kinds, including focus across keyed moves. An SVG
chart built from a frame must match the same chart parsed from the server's
markup: each node in the SVG or HTML namespace, `xlink:href` in its own,
camelCase attributes in effect, and a bar's height updated in place. HTML
in an SVG `title` or `desc` is HTML, and `xml:lang` on an HTML node is a
plain name, as the parser has them.
The size check requires the sum of the separately gzipped HTML, JS and Wasm
files of the counter to stay below 50,000 bytes. The dial runs as `<rattle-dial>` from plain HTML: an attribute and an `<x-dial>` event reach it, its `value-change` leaves it, a move keeps it and a removal stops it. [The scripts example](examples/scripts.rs) gets a snippet's value, three messages, a reply and a thrown error back. No server or package install is needed for
the test.

## Custom elements and web components

Markup can use any custom element, with its own attributes, and listen to
its own events: `data-on-dial-change="turn"` on an `<x-dial>` delivers that
element's `dial-change` event as `Event::Custom { name, detail }`, with
`detail` as JSON (`null` if JSON cannot carry it). Every listener name other
than the delivered four arrives this way, on frame kind 4 (`CUSTOM`). The
host listens while the event captures, so an event that does not bubble
still reaches the app. Event names are lowercase letters, digits and `-`.

A handler sends events out with `ui_web::emit::emit(name, detail)`. They
leave after the event's patches, to `mount`'s `emit(name, detail)` option.

[`element.js`](element.js) exports an app as a custom element that plain
HTML can use. [The dial](examples/dial.rs) is one:

```js
import {define} from "./element.js";
const module = await WebAssembly.compileStreaming(fetch("./dial.wasm"));
define("rattle-dial", () => new WebAssembly.Instance(module).exports, {attributes: ["value"]});
```

```html
<rattle-dial value="3"></rattle-dial>
<script>document.querySelector("rattle-dial").addEventListener("value-change", e => console.log(e.detail.value));</script>
```

| The element | Why |
|---|---|
| Runs its own Wasm instance in an open shadow root | The page's styles and other apps cannot reach inside by accident |
| Sends an observed attribute as `ui-attribute` to the app's root element, detail `{name, value}` | The app decides what an attribute means; `value` is `null` once removed |
| Dispatches each emitted event from itself, bubbling and composed | A page or another app listens as it would to any element |
| Keeps its app when moved, stops it when removed | A move is a disconnect and a connect in one task |

## Run JavaScript and talk to it

A handler runs a snippet of JavaScript with
`ui_web::script::run(channel, code)`. After the event's patches and emitted
events, `ui.js` runs `code` as the body of an async function whose one
argument is `channel`. The snippet answers to the app's root element, which
listens with `data-on-<channel>`; each answer arrives as
`Event::Custom { name: channel, detail }`:

| The snippet | Arrives as `detail` |
|---|---|
| Calls `channel.send(value)`, any number of times | `{"message": value}` |
| Returns, or resolves to, `value` | `{"result": value}`, its last answer |
| Throws or rejects | `{"error": "the message"}` |

Until the snippet ends, a handler can answer it with
`ui_web::script::post(channel, value)`, which calls `channel.onmessage(value)`.
Posts wait until the snippet sets `onmessage`, as with a message port. A new
run on a channel takes it over, so later posts reach only the new snippet.
[The scripts example](examples/scripts.rs) returns `6 * 7`, and counts to
three, replies, then returns the reply.

A channel is named as an emitted event is, and cannot be `click`, `input`,
`submit` or `keydown`. Outside an event that `ui-web` delivered (a server
render, `ui-live`, a test of the runtime alone), nothing runs JavaScript, so
`run` and `post` return `ScriptError::NoPage` rather than queue a script
that never runs. A page whose Content Security Policy forbids
`unsafe-eval` cannot run snippets.

## Load parts of an app on first use

A route or a heavy component can be its own Wasm app, built apart from the
main one, so the first download holds none of its code. The view renders
`ui_web::lazy::chunk("settings.wasm")` where the part goes, and the page
imports [`lazy.js`](lazy.js) once:

```js
import {mount} from "./ui.js";
import "./lazy.js";
const shell = await WebAssembly.instantiateStreaming(fetch("shell.wasm"));
mount(document.querySelector("main"), shell.instance.exports);
```

| `<ui-lazy src>` | Why |
|---|---|
| Fetches and compiles its chunk the first time one shows | Nothing of the part loads until it is used |
| Reuses the compiled chunk with a fresh instance after that | Returning to a route costs no download; its state starts over |
| Forgets a failed fetch | The next element tries again |
| Is keyed by `src`, so another part replaces it | The old part's app stops rather than changing source in place |
| Takes only a relative path ending in `.wasm`, no `..` | A chunk comes from the app's own site |

It is an `element.js` element: `ui-ready` fires once the part shows, and its
events leave it as any app's do. In [the shell](examples/shell.rs) the
settings route is [its own app](examples/settings.rs);
`test_lazy.py` serves both over HTTP and checks in Chrome that the shell
holds none of the settings code, that the chunk is not fetched before the
route shows, and that it is fetched once across two visits.

## Start from server HTML

The [greeting](examples/greeting.rs) compiles twice. On the server,
`hydration::render::<Greeting>(&state)` produces a host containing the view
and one `data-ui-state` attribute. The regular HTML writer escapes the JSON.
Implement [`Hydrate`](src/hydration.rs) to choose what to save and how to
validate it on the client. Include only public data. The snapshot is visible
to the visitor and can be modified before startup.

The Wasm app exports `ui_hydrate`, which calls `hydration::resume::<Greeting>()`.
Serve the [optional hydration module](hydrate.js) beside the normal host.

```js
import {mount} from "./ui.js";
import {hydrate} from "./hydrate.js";

const {instance} = await WebAssembly.instantiateStreaming(fetch("./greeting.wasm"));
const stop = mount(document.querySelector("[data-ui-state]"), instance.exports, {hydrate});
```

Use an independent host for each server-rendered app. The browser restores
state from the snapshot before registering handlers. A missing or invalid
snapshot fails startup and leaves the server view visible. The browser's HTML
parser joins adjacent text nodes and omits empty ones, so the host restores
those boundaries for child-indexed patches.

A visitor can start typing while Wasm loads. After matching the tree,
the host passes changed text, search, telephone and textarea values to
the app's input handlers, including handlers on ancestors. Controlled
checkboxes, radio groups and selects also replay early edits. The host
follows a radio or select choice by its value if options move. If the
choice vanishes, the model's default wins. A controlled field with a
different input listener discards the old draft.

The host replays edits in document order, skipping fields removed by an
earlier handler.
If one handler suggests a default for a later field, a pending edit in that
field takes priority. If a patch changes a pending field's identity or
input handler, the host discards the old edit before rebinding the node.
The host sends no synthetic DOM events. Passwords and other input types are excluded.

An element with a different id is replaced. The same goes
for a field whose name, form owner attribute or input type changed. This
keeps a draft for one field from being replayed to a different field.
Give similar controls distinct ids or names. The host recovers edited
values. It does not reproduce the original keystrokes.

By default a mismatch logs a warning. Pass `{hydrate, report(path, reason) {}}`
to route or silence reports. Paths start at the app root. The host can correct
text or attributes in place, replace an incompatible subtree, and look one
sibling ahead to repair an extra or missing child. It cannot recover keys
from HTML or infer arbitrary reorders.

`python3 -B stack/ui-web/test.py` also runs the native greeting, hydrates
its actual HTML in Chrome and checks that the first click updates the same
text node. It covers pre-existing edits, selection, merged text, malformed
snapshots and local repairs.

## Stream independent regions

The [native page builder](src/stream.rs) produces pieces for
`http::response::Response::streaming(200, page.render(shell, idle))`.
Set `Content-Type` to `text/html; charset=utf-8`. The stack server flushes
each piece. Disable buffering in any proxy between it and the browser.
Some browsers hold a small shell until a later read. If a load is still
pending after 150 ms of silence, the server can send one eight-byte HTML
comment per page to prompt delivery. This does not delay a ready result or
reset the idle timeout. A buffering client may still wait for the full page.

1. Create the page with `ui_web::stream::Page::new()`. For each load, call
   `page.region(name, fallback)`. It returns a placeholder element and a
   one-use handle, or `None` for a repeated name. Put each placeholder in
   the shell where a div is allowed. Keep slots independent, outside other
   placeholders and mounted apps.
2. Give each load its handle. Call `handle.resolve::<MyApp>(&state)` when
   ready. The app implements `Hydrate` as above. Return the response without
   waiting for the loads. The first piece contains all placeholders, even
   if a result is already queued. Each completion adds one inert template.
3. Place `<script src="/boot.js"></script>` after the slots in the shell.
   Use a short classic script containing `import("/page.js")` to start the
   module while the response is open. Even an async module script can
   wait for the end of the document in some browsers. Serve
   [stream.js](stream.js), ui.js and hydrate.js together. For one app
   type, use the following page.js file.

```js
import {watchStream} from "./stream.js";

const module = WebAssembly.compileStreaming(fetch("/counter.wasm"));
const stop = watchStream(document.querySelector("[data-ui-stream]"), () => module);
```

The watcher reads existing fragments and new ones. It waits for the comment
after each template before displaying the server HTML. The loader receives
the region name and an abort signal. Return a compiled module or a promise
for it. Each region gets a fresh instance. Call `stop()` when leaving the page.

Dropping a handle leaves its fallback visible. The stream ends when all
handles are gone or no piece arrives for `idle` (a `Duration`). A late
`resolve` returns false once the iterator closes. The optional third
argument to `watchStream` accepts `onReady(name, host)` and
`onError(name, error)` callbacks. Other regions remain interactive if a
load or hydration fails.

Run `python3 -B stack/ui-web/test_stream.py` for the [loopback server](tests/stream.rs)
and [browser test](tests/check.js). The server releases the fast part only
after Chrome sees the shell and the slow part only after a working fast click.
