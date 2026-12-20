# ui-state

Signals and the app runtime for the Rattle UI library: the `ui-state` layer of [RFC 0058](../../rfcs/0058-front-end.md), tracked in [#56](https://github.com/openrattleorg/rattle/issues/56). It builds on [`ui`](../ui/README.md).

| File | Owns |
|---|---|
| [`src/action.rs`](src/action.rs) | `Action` starts tasks on demand and signals pending, success or failure |
| [`src/forms.rs`](src/forms.rs) | Named controls backed by signals, field and form validation, and submit snapshots |
| [`src/context.rs`](src/context.rs) | `Context` shares values with descendants by type |
| [`src/props.rs`](src/props.rs) | `Prop` (a plain prop hooks can follow), `Callback` (one identity across renders) and `Pure` (a child that reruns only when its props change) |
| [`src/mounted.rs`](src/mounted.rs) | `ElementRef` and `Mounted` (read an element's rectangle, scroll it, focus it) and `Bridge` (the renderer answers those requests) |
| [`src/observe.rs`](src/observe.rs) | `Observers`: resize and visibility events on elements, from the renderer's layout reports, with no polling |
| [`src/coroutine.rs`](src/coroutine.rs) | `Coroutine` (a task that lives as long as its component), `Handle` (sends it messages) and `Writer` (its signal writes, applied between renders) |
| [`src/globals.rs`](src/globals.rs) | `Global` signals and memos declared once at module level; `Globals` is each app's own copy |
| `src/components.rs` | `Tree` and `Scope`: plain-function components with typed props and children as a prop; each instance keeps its state by key or place and reruns only when its props, its state or a signal it read changed |
| `src/signals.rs` | `Signals<T>`: values that remember who read them, so a write wakes only those readers |
| [`src/reactive.rs`](src/reactive.rs) | `Reactive<T>` tracks memo and effect inputs, settles derived values and runs effects after a view update |
| [`src/suspense.rs`](src/suspense.rs) | Show a placeholder while a region waits for its resources |
| [`src/resource.rs`](src/resource.rs) | `Resource` tracks inputs and polls the current async load |
| [`src/boundary.rs`](src/boundary.rs) | `Boundary<E>` keeps one subtree or its render failure until retry |
| [`src/keyed.rs`](src/keyed.rs) | `Keyed<S>` keeps each row's state across changes to list order |
| [`src/lifecycle.rs`](src/lifecycle.rs) | `Lifecycle` runs mount, ready and destroy hooks for a component tree |
| [`src/events.rs`](src/events.rs), [`src/events/data.rs`](src/events/data.rs) | Every standard event with typed data, listener lookup, cancellation, and `unsupported` for what a renderer can't deliver |
| [`src/router.rs`](src/router.rs) | Typed routes, links, redirects and in-memory history |
| [`src/links.rs`](src/links.rs) | Links that navigate inside the app, and the clicks left to the browser |
| [`src/layouts.rs`](src/layouts.rs) | Nested layouts with an outlet for the page, kept mounted between pages that share them |
| `src/files.rs` | `FileInfo` for a dropped or picked file, `FileSource` to read it in chunks that must add up to the size announced, `read_all`/`read_text` with a limit, `accepts` for `accept` lists, and `MemoryFiles` for tests |
| `src/transfer.rs` | `Transfer`: the data and files a drag carries and the effects it allows; `source` finds the `draggable` element and its `data-drag-*` data, `target` the nearest `data-drop-accept` zone that takes it |
| `src/runtime.rs` | `App` and `Runtime`: messages in, patches out, in the Elm style the RFC prefers for proofs |
| `src/tests.rs` and [`src/tests/`](src/tests/) | The properties below |

## What it keeps

| Property | Checked by |
|---|---|
| Two quick presses cancel or queue as declared | `a_second_press_cancels_before_starting_the_replacement`, `queued_presses_start_in_order_even_after_an_error` |
| An action wakes its button on pending, failure and success | `the_button_updates_only_when_its_action_changes` |
| Unmount releases a pending task and its queue | `unmount_drops_the_task_and_queued_inputs` |
| Each app instance gets its own copy of a global: a write in one never shows in another | `globals::two_app_instances_each_get_their_own_copy_of_a_global` |
| A store write wakes only that leaf's readers; adding, removing or moving an item wakes only the list's order readers, and an item keeps its handles when it moves | `stores::a_store_wakes_like_a_plain_model_over_generated_runs`, `stores::a_write_to_one_field_wakes_only_its_readers` |
| A removed item's handles read nothing, even after a new item takes its key | `stores::a_removed_item_never_comes_back_through_an_old_handle` |
| A child reads its nearest provider, and switching scopes moves the signal subscription | `descendants_read_the_nearest_provider_of_each_type`, `changing_context_moves_the_effect_subscription` |
| A write wakes every reader of that signal once, in the order they first read it, and no one else | `signals_wake_exactly_their_readers_in_order`, against a plain model over 400 generated runs |
| A handle to a dropped signal never reads the value that took its slot | `a_dropped_handle_never_reads_the_value_that_reused_its_slot` |
| Handles from another component cannot overwrite signals or remove effects | `a_foreign_handle_cannot_mutate_or_drop_the_same_slot`, `handles_from_another_component_cannot_alias_local_slots` |
| One change runs a memo once, even when paths of different lengths meet | `a_memo_runs_once_per_changed_input`, `a_diamond_with_unequal_paths_never_shows_a_partial_update` |
| A memo replaces old subscriptions on a branch change and only wakes readers for a new result | `a_memo_replaces_its_reads_when_the_branch_changes`, `equal_memo_values_do_not_wake_readers` |
| Cleanup runs once before each rerun and on removal | `effect_runs_after_apply_and_cleans_up_before_rerun_and_removal` |
| Effects cannot feed themselves, directly, through a memo or through another effect | `effect_cannot_write_its_own_input`, `effects_cannot_feed_each_other` |
| Two loads reveal one complete view and nested regions settle independently | `two_loads_reveal_one_complete_view`, `a_nested_boundary_can_wait_without_hiding_its_parent` |
| A suspended server region emits its HTML once | `suspended_regions_stream_independently_and_only_once` |
| A new request replaces the old one and unmount cancels a pending load | `only_the_latest_load_is_displayed_and_unmount_cancels_it` |
| A changed input hides a ready value or an error before a replacement runs | `a_changed_input_hides_the_result_before_and_after_the_flush` |
| A failed child shows a fallback while its sibling keeps updating | `failing_child_leaves_its_sibling_live` |
| A reorder keeps each row's state and duplicate keys leave the old list intact | `reordering_preserves_every_row_and_its_state`, `duplicate_keys_do_not_partly_update_a_list` |
| Hooks run once per component, children before parents | `nested_hooks_run_once_children_first` |
| Submitting a valid form collects five control types by name | `editing_then_submitting_collects_all_five_controls_by_name` |
| Field and cross-field errors prevent submission | `invalid_submit_shows_field_and_cross_field_errors_without_sending` |
| A click bubbles from the button until stopped, with one view update for all signal writes | `a_click_bubbles_from_the_button_unless_stopped` |
| An invalid target cannot trigger ancestor handlers | `invalid_targets_never_trigger_ancestor_handlers` |
| Routes round-trip through links and back/forward visits three pages | `routes_round_trip_and_history_visits_three_pages` |
| Query and fragment fields round-trip, and a bad page number identifies the field | `typed_query_and_fragment_round_trip_special_characters`, `bad_query_values_report_the_field` |
| A link click, back and a redirect each leave the history a browser would | `a_click_back_and_a_redirect_each_leave_the_history_a_browser_would` |
| Other sites, modifier and middle clicks, `target`, `download` and `rel="external"` are left to the browser | `the_browser_keeps_other_sites_new_tabs_and_downloads` |
| Going back lands where the page was left; a new page starts at the top or its fragment | `going_back_restores_the_scroll_and_a_new_page_starts_at_the_top_or_its_fragment` |
| Going between two pages under one layout keeps the layout mounted, and its nodes: every patch is inside the outlet | `going_between_two_pages_under_one_layout_keeps_the_layout_mounted` |
| A layout's name at another depth is another layout | `a_layout_of_the_same_name_at_another_depth_is_another_layout` |
| Pages and error pages sit in their layouts; a layout without exactly one outlet is a 500 | `pages_and_error_pages_sit_in_their_layouts_and_a_layout_needs_one_outlet` |
| A redirect loop changes nothing; a chain of `MAX_REDIRECTS` arrives | `a_redirect_loop_goes_nowhere_but_a_long_chain_arrives` |
| Bad links leave history intact and a new branch replaces forward entries | `a_shadowed_or_unrepresentable_link_does_not_change_history`, `a_new_branch_replaces_only_the_forward_entries` |
| The patches turn what was shown into the view of the new state | `patches_turn_what_was_shown_into_the_new_view` |
| Messages, follow-ups included, run first in, first out | `follow_up_messages_run_first_in_first_out` |
| A run that never settles stops at `MAX_MESSAGES` and shows nothing new | `a_run_that_never_settles_stops_and_shows_nothing_new` |

These are tests today, not proofs, as in `ui`.

## An app

An element asks for a message with an attribute such as `data-on-click="add"`. The renderer passes `"add"` to `Runtime::event`, then applies the patches it returns.

```rust
impl App for Counter {
    type State = u32;
    type Msg = ();
    fn update(n: &mut u32, _: (), _: &mut Outbox<()>) { *n += 1 }
    fn view(n: &u32) -> Element { /* a div with the count and a button */ }
    fn message(name: &str) -> Option<()> { (name == "add").then_some(()) }
}
```

## Typed events

For a typed event, the renderer calls `Runtime::event_at` once with the
target's path in the current view. The root is `[]`. Each index counts all
children, including text. The runtime finds the listeners on that path and
calls `App::on_event` from target to root. Its default implementation uses
`App::message` and `App::update` for existing apps.

```rust
use ui::element::{Element, Node};
use ui_state::events::{Control, Event};
use ui_state::runtime::{App, Outbox, Runtime};

struct Editor;
impl App for Editor {
    type State = String;
    type Msg = ();
    fn message(_: &str) -> Option<()> { None }
    fn update(_: &mut String, _: (), _: &mut Outbox<()>) {}
    fn view(text: &String) -> Element {
        let input = Node::new("input").unwrap().attr("data-on-input", "edit").unwrap();
        Element::node(input.attr("value", text).unwrap())
    }
    fn on_event(text: &mut String, name: &str, event: Event, _: &mut Control, _: &mut Outbox<()>) {
        if let ("edit", Event::Input { value }) = (name, event) {
            *text = value.to_owned();
        }
    }
}

let mut app = Runtime::<Editor>::new(String::new());
let result = app.event_at(&[], Event::Input { value: "hello" });
assert_eq!(app.state(), "hello");
assert_eq!(result.patches.unwrap().len(), 1);
```

An element listens with `data-on-<name>`, using the standard event name.
Every standard event has a variant with typed data
([#316](https://github.com/openrattleorg/rattle/issues/316)):

| Variant | Names | Data |
|---|---|---|
| `Click`, `Input`, `Submit`, `KeyDown` | `click`, `input`, `submit`, `keydown` | `x, y`; `value`; none; `key` |
| `Pointer(PointerKind, Pointer)` | `pointerdown` … `lostpointercapture` | id, type (mouse, pen, touch), position, buttons, pressure, size, modifiers |
| `Mouse(MouseKind, Mouse)` | `dblclick`, `auxclick`, `contextmenu`, `mousedown` … `mouseleave` | position, button, buttons, modifiers |
| `Touch(TouchKind, Touch)` | `touchstart`, `touchmove`, `touchend`, `touchcancel` | all touches and the changed ones (id, position, radius, force) |
| `Wheel(Wheel)` | `wheel` | deltas, unit (pixel, line, page), position |
| `Key(KeyKind, Key)` | `keydown`, `keyup` | key, code, repeat, composing, modifiers |
| `Focus(FocusKind)` | `focus`, `blur`, `focusin`, `focusout` | none |
| `Clipboard(ClipboardKind, Clipboard)` | `copy`, `cut`, `paste` | text |
| `Drag(DragKind, Drag)` | `dragstart` … `drop` | position, the `Transfer` (data by type, files, allowed effects), modifiers |
| `Media(MediaKind, Media)` | `play`, `pause`, `ended`, `timeupdate` and 18 more | current time, duration, volume, rate, muted, paused, ended |
| `Animation(AnimationKind, Animation)` | `animationstart`, `animationend`, `animationiteration`, `animationcancel` | name, elapsed, pseudo-element |
| `Transition(TransitionKind, Transition)` | `transitionrun` … `transitioncancel` | property, elapsed, pseudo-element |
| `Scroll(ScrollKind, ScrollPosition)` | `scroll`, `scrollend` | top, left |
| `Selection(SelectionKind, Selection)` | `selectstart`, `select`, `selectionchange` | start, end, text |
| `Form(FormKind, Form)` | `change`, `beforeinput`, `invalid`, `reset` | value, and the files a file input picked |

`KeyDown { key }` is the short form of `Key(KeyKind::Down, ..)`; both reach
`data-on-keydown`. `events::names()` lists all 83 names. A renderer
publishes the names it delivers, and `events::unsupported(delivered)`
lists the rest, so an app can tell what a platform can't send: the web
renderer's are `ui_web::DELIVERED` and `ui_web::unsupported()`.

Handlers can write signals and send follow-ups. Follow-ups run after
bubbling, before the single call to `view`. A handler can call
`control.stop_propagation()` to skip ancestors or `control.prevent_default()`
to cancel the native action. The renderer must honor both flags on
`result.control` even if `result.patches` reports `Runaway`.

## Controlled forms

Keep a [`Form`](src/forms.rs) in app state. Give each form a distinct id
without spaces or colons. Each control has a name, label and initial value.
A radio group shares one name and one signal. Selects and radios take
(value, label) pairs. An empty radio value means no selection, so radio
choices cannot use an empty value. Select choices may use one.

```rust
use ui_state::events::{Control, Event};
use ui_state::forms::{Errors, Form, Input, Value};

let mut form = Form::new("contact", [
    ("name", "Name", Input::Text("")),
    ("reply", "Request a reply", Input::Checkbox(false)),
]).unwrap().validate_with(
    |name, value| match (name, value) {
        ("name", Value::Text(s)) if s.trim().is_empty() => Some("Enter a name".into()),
        _ => None,
    },
    |_| Errors::new(),
);

let mut control = Control::default();
form.handle("contact:name", Event::Input { value: "Li" }, &mut control);
let values = form.handle("contact", Event::Submit, &mut control).unwrap();
assert_eq!(values["name"], Value::Text("Li".into()));
assert_eq!(values["reply"], Value::Checked(false));
assert!(control.default_prevented());
```

In `App::view`, append a submit button to `form.node()?`. In
`App::on_event`, pass the listener name, event and control to `handle`.
It prevents navigation for this form and returns a snapshot only on
a valid submit. The [profile example](../ui-web/examples/profile.rs)
uses all five controls and checks a rule across two fields.

`validate_with` is optional. The first function checks each field. The
second receives all values and returns errors keyed by field name.
Both run on a change and on submit. A field's own error takes priority.
An empty key gives a form-wide error. The view links field errors with
`aria-describedby` and renders each message as text.

`get` reads without subscribing. Use `read`, `take_woken` and `unsubscribe`
as with signals. A programmatic `set` rejects a wrong type or unknown
choice. Text inputs accept one line and text areas use LF line endings.

## Async actions

Call `start` from a button handler. Rendering or subscribing does not
start a task. Use `Policy::CancelPrevious` for a search where only the
last request matters, or `Policy::Queue` to run writes one at a time
in the order they arrived.

```rust
use std::task::{Context, Waker};
use ui_state::action::{Action, Policy, State};

let mut save = Action::new(Policy::Queue, |id: u32| async move {
    Ok::<_, ()>(id)
});
assert_eq!(save.read(7), &State::Idle);
save.start(1);
save.start(2);
assert_eq!(save.take_woken(), [7]);
assert_eq!(save.read(7), &State::Pending);
let mut task = Context::from_waker(Waker::noop());
assert_eq!(*save.poll(&mut task).unwrap(), State::Done(1));
assert_eq!(save.state(), &State::Pending);
assert_eq!(*save.poll(&mut task).unwrap(), State::Done(2));
assert_eq!(save.take_woken(), [7]);
```

The example drives two immediate results by hand. For I/O, poll after
starting and when the renderer's waker fires. A poll can return one
`Done` or `Failed` snapshot. A queue returns intermediate results this
way, then wakes the renderer to poll the next task. The button stays
pending until the queue drains. Read again after each signal wake and
unsubscribe a reader that leaves.

A queue retains each waiting input. Bound submissions in the handler
when needed. Cancellation drops the future, so an I/O adapter must
release its operation on drop. A write already sent may still take effect.

## Error boundaries

Keep one `Boundary` in app state for each subtree that can fail independently.
Return a `Failure` at the component that detects the error and propagate it
with `?`. A parent can call `view` on the nearest boundary to supply a fallback.

```rust
use ui::element::{BuildError, Element, Node};
use ui_state::boundary::{Boundary, Failure};

fn badge(tag: &str) -> Result<Element, Failure<BuildError>> {
    Node::new(tag).map(Element::node).map_err(|error| Failure {
        component: "Badge",
        error,
    })
}

let mut panel = Boundary::new(|| badge("bad tag"));
let fallback = panel.view(|failure| Element::text(failure.component));
assert_eq!(fallback, Element::text("Badge"));
panel.retry(|| badge("span"));
assert_eq!(panel.view(|_| Element::text("failed")), badge("span").unwrap());
```

In `App::update`, call `refresh` when the subtree's inputs change. A failed
child waits for `retry`, so ordinary updates to siblings never retry it. The
fallback can return a button with `data-on-click="retry"` and the app can
handle the event by calling `retry` with the latest inputs. The
[page test](src/tests/boundary.rs) applies the resulting patches.
Boundaries handle explicit render errors. Panics still propagate.

## Memos and effects

Keep a `Reactive<T>` with the component that owns the signals. A memo caches
a calculation. An effect runs after the renderer has applied the view. Both
subscribe to what they read on each run, so switching branches changes which
inputs can wake them.

```rust
use ui_state::reactive::Reactive;

let mut ui = Reactive::new();
let level = ui.signal(40);
let lit = ui.memo(move |cx| i32::from(*cx.read(level).unwrap() >= 50));
let lamp = ui.effect(move |cx| {
    let on = *cx.read(lit).unwrap() == 1;
    println!("lamp on = {on}");
    Some(Box::new(|| println!("disconnect lamp")))
});

ui.after_apply().unwrap(); // after mounting the first view
ui.set(level, 45).unwrap();
ui.after_apply().unwrap(); // still below 50, so the effect stays asleep
ui.set(level, 60).unwrap();
ui.after_apply().unwrap(); // clean up, then turn the lamp on
ui.remove_effect(lamp);    // disconnect once more
```

- Keep handles with their graph. A read from the wrong graph returns `None`,
  a write returns `Error::UnknownSignal` and removing a foreign effect returns
  `false`. Each store gets a unique ID at creation. Updates stay local.
- A memo may read sources and earlier memos. A forward reference returns
  `None`. The output is read-only. `set` settles affected memos in creation
  order, so `peek` sees the new result immediately.
- Call `after_apply` after the initial mount and after applying each set of
  patches. It runs pending effects in registration order. Changes before a
  run coalesce. Removing an effect cancels a pending run. Dropping the graph
  runs any remaining cleanups.
- An effect can queue writes with `cx.set`. Reads still see the values from
  the start of that callback. Its writes land together, last value per signal,
  and can wake other effects in this call.
- A write back to an input returns `Error::Cycle`. The check follows memo
  inputs and all current writers in this `after_apply` call, including
  writes of an unchanged value. If a callback fails, none of its signal
  writes land. Earlier writes stand. Unrun effects remain pending, and
  the failed effect can run again when an input changes.
- A call stops at `MAX_EFFECT_RUNS` with `Error::Runaway` if work remains.
  The limit bounds the number of callbacks, not the work inside each one.

## Async resources

A component keeps a `Resource` for a load that depends on signals or memos.
Read those inputs when building the future. The graph records those reads
and starts the replacement after the next view update.

```rust
use std::task::{Context, Waker};
use ui_state::reactive::Reactive;
use ui_state::resource::State;

let mut ui = Reactive::new();
let id = ui.signal(1);
let mut profile = ui.resource(move |cx| {
    let user = *cx.read(id).unwrap();
    async move { Ok::<_, ()>(format!("User {user}")) }
});
let mut task = Context::from_waker(Waker::noop());
ui.after_apply().unwrap();
ui.set(id, 2).unwrap();
assert!(profile.is_pending(&ui));
ui.after_apply().unwrap();
assert!(profile.poll(&ui, &mut task));
assert_eq!(*profile.state(&ui), State::Ready("User 2".to_owned()));
```

The example completes immediately. For I/O pass the renderer's task
context so the future can wake it. Poll after `after_apply` and on wake.
A `true` return means the view can read a new `Ready` or `Failed` snapshot.
A changed input hides the old result immediately. If effects can write a
load's inputs during `after_apply`, also compare `is_pending` before and
after that call. Redraw on a transition to pending even if no task has
finished.

Dropping the resource cancels its future and the next flush detaches
its effect. Dropping the graph cancels outstanding loads too. Cancellation
drops the future, so the I/O adapter must release its operation on drop.

## Shared context

Keep a `Context` alongside the component tree. Children inherit the current
scope. A provider creates a new scope for its subtree, leaving its siblings
alone. A missing value returns `Missing` with the type's name.

```rust
use ui_state::context::Context;
use ui_state::reactive::Reactive;
use ui_state::signals::Signal;

let mut ui = Reactive::new();
let count = ui.signal(2);
let page = Context::new().provide(count);
let panel = page.provide("Inbox");
let total = *panel.get::<Signal>().unwrap();
let doubled = ui.memo(move |cx| 2 * cx.read(total).unwrap());
ui.set(count, 3).unwrap();
assert_eq!(ui.peek(doubled), Some(&6));
```

Looking up a signal gives its handle. Read it through `cx.read` in the same
graph to subscribe. To provide two signals in one scope, give them distinct
types such as `struct Count(Signal)` and `struct Limit(Signal)`.

## Props, callbacks and pure children

What a parent hands a child, from one render to the next
([#310](https://github.com/openrattleorg/rattle/issues/310),
[#311](https://github.com/openrattleorg/rattle/issues/311)):

```rust
use ui_state::props::{Callback, Prop, Pure};

// A plain prop that hooks follow: kept across renders, given each value.
let prop = Prop::new(&mut graph, 1);
let tenfold = graph.memo(move |cx| cx.read(prop.signal()).copied().unwrap_or(0) * 10);
prop.receive(&mut graph, 2)?; // true: the memo reruns
prop.receive(&mut graph, 2)?; // false: equal (==), nothing reruns

// A callback the parent keeps, with a new body each render.
let count = state.count;
on_click.update(move |_| save(count));
let button = child.render(("Save".to_string(), on_click.clone()), |(label, _)| view(label));
```

`Prop::receive` writes the prop's signal only when the new value differs
(`!=`), so a memo or effect that reads it reruns only then.

A `Callback`'s clones are the same callback and compare equal; two made
apart never do. The parent keeps one and calls `update` each render, so
the child's props stay equal while a call runs the latest body, with the
values that render captured. A body may call or update its own callback.

`Pure` keeps a child's view and builds it again only when its props
differ from the last ones. With a stable callback among them, a parent
that reruns leaves the child alone; with a new callback each render, the
child reruns each time.

## Resize and visibility observers

An element reports when its size changes and when it enters or leaves the
viewport, for lazy loading and responsive layouts without polling
([#318](https://github.com/openrattleorg/rattle/issues/318)):

```rust
use ui_state::observe::Observers;

let _width = observers.on_resize(panel.id(), move |size| set_columns(size.width));
let _lazy = observers.on_visibility(image.id(), 0.5, move |seen| if seen.visible { load() });

// The renderer, after each layout and scroll:
observers.layout(id, rect);        // page coordinates
observers.viewport(visible_area);  // a scroll moves it
observers.flush();                 // delivers what changed
```

Each watch first hears where its element starts (its size; whether it
shows, once there is a viewport), then once per change. A move that keeps
the size is no resize, and a scroll that keeps an element on the same side
of its threshold is no visibility event. A threshold of 0 means any part
showing; an edge that only touches the viewport shows nothing. After
`remove` the element's next layout is heard afresh. Dropping the returned
`Subscription` ends the watch.

## Mounted elements

A component reads an element's size and position, scrolls it and focuses
it through a handle
([#317](https://github.com/openrattleorg/rattle/issues/317)):

```rust
use ui_state::mounted::{Align, ElementRef, Scroll};

let input = ElementRef::new(); // give a clone to the renderer with the element
// Once it mounts:
if let Some(handle) = input.get() {
    handle.focus().await?;
    handle.scroll(Scroll::IntoView(Align::Nearest)).await?;
    let rect = handle.rect().await?; // x, y, width, height in the viewport
}
```

Every call is async and works on any renderer: it becomes a `Request` on
the renderer's `Bridge`, which it takes with `take()` and answers from the
DOM, its native views or a test fake. The renderer calls `attach` when
the element is in place and `detach` when it is gone.

No call waits forever. After `detach`, a kept handle and any request still
queued for that element answer `Failure::Unmounted`; a request the renderer
drops, or a bridge that goes away, answers `Failure::Dropped`; and the
renderer can answer `Unsupported` (focus on a label) or `Host(reason)`.

## Coroutines

A long-running task that belongs to one component: a timer, a socket
listener, a sync loop
([#308](https://github.com/openrattleorg/rattle/issues/308)):

```rust
use ui_state::coroutine::Coroutine;

enum Message { Tick, Reset }

let count = graph.signal(0);
let mut task = Coroutine::start(move |mut inbox, writer| async move {
    let mut ticks = 0;
    loop {
        match inbox.next().await {
            Message::Tick => ticks += 1,
            Message::Reset => ticks = 0,
        }
        writer.set(count, ticks);
    }
});
let clock = task.handle(); // give clones to a timer or other components
clock.send(Message::Tick).ok();

// Each frame: run the task until it waits, then land its writes.
task.poll(&mut cx);
task.apply(&mut graph)?;
```

The renderer polls with its own task context, as for a resource; a message
wakes the waker it passed. Writes queue until `apply`, so they land between
renders, never inside one.

Removing the component drops its `Coroutine`, which cancels the task: the
future is dropped, `Handle::send` gives the message back, a `Writer` (even
one the task stored elsewhere) returns false, and writes not yet applied
are thrown away. A handle does not keep the task alive.

## Global signals

A global is declared once, as a `static`, and used from any component with
no context or props ([#307](https://github.com/openrattleorg/rattle/issues/307)):

```rust
use ui_state::globals::{Global, Globals};

static COUNT: Global<i64> = Global::signal(|| 0);
static DOUBLE: Global<i64> = Global::memo(|app| {
    let count = app.signal(&COUNT)?;
    Ok(app.reactive().memo(move |cx| cx.read(count).copied().unwrap_or(0) * 2))
});

let mut app = Globals::new();         // one per app instance, or per server request
app.set(&COUNT, 4).unwrap();
assert_eq!(app.get(&DOUBLE), Ok(&8));
assert_eq!(Globals::new().get(&COUNT), Ok(&0)); // another app has its own copy
```

The declaration holds no state: it says how to make the first value, or
how to make a memo from other globals. Each app's `Globals` makes its copy
on first use, so two apps, or two requests rendered on one server, never
share a value. A memo is read only (`Error::ReadOnly`), and a memo whose
making needs itself is `Cycle`. Use a `static`, not a `const`: a global is
known by its address.

## Keyed rows

Keep a `Keyed<S>` in the app state. In `update`, call `sync` with the
display order. The constructor runs only for new keys. Removing a key drops
its state. In `view`, give each row the same key so the renderer moves it.

```rust
use ui::element::{Element, Node};
use ui_state::keyed::Keyed;

let mut drafts = Keyed::default();
drafts.sync(["a", "b"], |_| String::new()).unwrap();
drafts.get_mut("a").unwrap().push_str("in progress");
drafts.sync(["b", "a"], |_| String::new()).unwrap();
let fields = drafts.rows().map(|(key, draft)| {
    let input = Node::new("input").unwrap().key(key).attr("value", draft).unwrap();
    Element::node(input)
});
let form = Node::new("form").unwrap().with_children(fields).unwrap();
assert_eq!(form.children().len(), 2);
assert_eq!(drafts.rows().last().unwrap().1, "in progress");
```

## Stores

A `Store<V>` holds one tree of state: structs of named fields, keyed lists
of items, and values at the leaves. Every leaf and every list has a signal
of its own, so a component that shows one todo's title is woken when that
title changes, and not when another todo is ticked or the list is reordered.
A `Path` names one node and keeps naming it when its item moves; once the
item is removed, the path reads nothing.

```rust
use ui_state::stores::{Store, Tree};

let todo = |title: &str| Tree::Fields(vec![
    ("title".into(), Tree::Leaf(title.to_string())),
    ("done".into(), Tree::Leaf("no".to_string())),
]);
let (mut store, todos) = Store::new(Tree::List(vec![("a".into(), todo("milk"))])).unwrap();
let a = store.item(todos, "a").unwrap();
let done = store.field(a, "done").unwrap();
store.items(todos, 1);            // reader 1 shows the list
store.get(done, 2);               // reader 2 shows a's checkbox
store.set(done, "yes".into()).unwrap();
assert_eq!(store.take_woken(), vec![2]);
store.push(todos, "b", todo("eggs")).unwrap();
assert_eq!(store.take_woken(), vec![1]);
```

`move_to` and `remove` wake the list's readers only; `remove` gives the item
back as a `Tree`, and `snapshot` copies any subtree, for rendering on the
server or saving. A key twice in one list is refused, and a refused change
changes nothing.

## Suspense

Read resource snapshots inside a view that returns `Poll<Element>`. The
first pending read returns from the view. Loads start in `after_apply`,
so the other resources can still make progress. The nearest `suspense`
call supplies a placeholder. Settled errors reach the component. Keep
resources in the owning component while it waits. Removing the owner
drops its resources and cancels its pending loads.

```rust
use std::task::{Poll, ready};
use ui::element::Element;
use ui_state::resource::State;
use ui_state::suspense::suspense;

fn product(name: &State<String, ()>, price: &State<u32, ()>) -> Poll<Element> {
    let name = ready!(name.settled());
    let price = ready!(price.settled());
    Poll::Ready(match (name, price) {
        (Ok(name), Ok(price)) => Element::text(&format!("{name} costs {price}")),
        _ => Element::text("Unavailable"),
    })
}
let item = product(&State::Ready("Tea".into()), &State::Pending);
let view = suspense(item, || Element::text("Loading"));
assert_eq!(view, Element::text("Loading"));
```

For server rendering, `Region::shell` returns the initial HTML. If it
also returns a region, call `region.resume(|| product(...))` on each
wake. Send the returned HTML as a piece of the response. Each ready region
emits a single template, even if a different region is still waiting.
The browser host is responsible for replacing the matching placeholder
and hydrating the fragment. Give each region a unique name within the page.

For a nested slot, use `Region::element` to get an ordinary child for
the parent view. Wrapping a serialized shell in `Element::text` would
escape the marker. Send the child's template once its parent is in the
page, or buffer it in the browser until that marker appears. The
placeholder is a `div`, so choose a parent that accepts flow content.

## Mount and destroy hooks

Keep a `Lifecycle` with the component across renders. Use the same key for
the same child, including when siblings move. Each phase visits children
before their parent.

```rust
use ui_state::lifecycle::Lifecycle;

let mut page = Lifecycle::new(|| {}, || {}, || {});
page.child("chart", || Lifecycle::new(
    || println!("mount chart"),
    || println!("chart element is ready"),
    || println!("destroy chart"),
));

page.mount();
// The renderer applies the view here.
page.after_apply();
page.remove_child("chart");
```

Call `mount` before each update and `after_apply` only after the view is
in place. Rerendering a live child leaves its hooks alone. Call
`remove_child` when a child leaves, or drop the root to remove the
entire tree. Removal cancels any pending ready hook. Only mounted
components get a destroy call.

## Typed routes

Implement `Route` on a page enum. In the [example](browser/pages.rs),
`["blog", id]` parses the second segment as a `u32` for `Page::Post`.
`Location::parse` accepts rooted paths. Routes ignore the query and fragment
unless they implement `with_params`. Unknown paths go to `Route::not_found`.
A route whose page cannot be shown (a deleted post, a page the visitor may
not see) overrides `render` to return a `PageError` with a status from 400
to 599, and `error_view` to draw its own error page. `Location::page` gives
the status and the page: 200, 404 for the not-found page, or the error's
status. [`ui-server`](../ui-server/README.md) answers requests with it.

Place `pages.rs` beside this example:

```rust
use std::num::NonZeroU32;
use ui_state::router::{History, Location, ParamError, Params, Route, href};
mod pages;
use pages::Page;

fn main() {
    let mut history = History::new("/");
    let link = href(&Page::Post(42)).unwrap();
    assert_eq!(link, "/blog/42");
    history.push(Page::Post(42)).unwrap();
    assert_eq!(history.current(), &Location::parse(&link));
    assert!(history.back());
    assert_eq!(history.current().view(), Page::Home.view());

    let search = Page::Search {
        q: Some("R&D +".into()),
        page: NonZeroU32::new(2),
        anchor: Some("a#b".into()),
    };
    let link = href(&search).unwrap();
    assert_eq!(link, "/search?q=R%26D%20%2B&page=2#a%23b");
    assert_eq!(Location::try_parse(&link), Ok(Location::Page(search)));
    assert_eq!(
        Location::<Page>::try_parse("/search?page=abc"),
        Err(ParamError::Query("page".into()))
    );
}
```

Give `segments` the original text. `href` escapes each segment and checks
that the resulting path selects the same variant and values. For example,
`Tag("new")` would select `NewTag`, so the link is refused. Empty segments
and the browser's special `.` and `..` segments are also refused.

In `with_params`, read `params.query("page")?` and `params.fragment()?`.
The field type selects the `FromStr` parser. A missing field gives `None`.
For a string, `?q=` and a trailing `#` give empty strings. Each query lookup
rejects malformed or empty names and duplicate values for the requested
name after decoding. Unrequested values are ignored. A raw `+` means a space
in the query and a literal plus in a path or fragment.

Return unescaped names and values from `Route::query` and `Route::fragment`
to build links. Use `Location::try_parse` to show a specific parameter
error. `Location::parse` and `History::new` use the not-found page for
that path on error.

For the web, use [`browserHistory`](browser/history.js) instead of keeping
a second history in memory. It calls your renderer with `location.pathname`
on startup, on `push(path)` with a path from `href`, and on each `popstate`.
Use `browserHistory(render, {parameters: true})` to include the query
and fragment in both the links it accepts and the URLs it renders.
`back()` and `forward()` request browser navigation. Call `dispose()` when
the app leaves.

### Links, navigation and redirects

`links::link(&route, text)` draws `<a href>` to a typed route. On a click,
a renderer calls `history.follow(&anchor, click)`: when it returns true the
app navigated, so the renderer prevents the browser's own page load. It
returns false, and the browser acts as usual, for another site (`https:`,
`//host`, `mailto:`), an in-page `#fragment`, a relative path, a click with
Ctrl, Cmd, Shift or Alt or a button other than the main one, and a link with
a `target` other than `_self`, `download` or `rel="external"`.

Code navigates with `history.navigate("/post/7")`, `push(route)`,
`replace(route)`, `back()` and `forward()`; `urls()` lists the entries and
the current one. A route redirects by returning another from
`Route::redirect`: navigation lands on where the chain ends, and only that
goes into history. More than `MAX_REDIRECTS` (8) hops is a loop, which is
`BadLink` and changes nothing. On the server, `ui-server` answers a
redirecting route with 302 to the same place.

### Scroll position

`history.remember_scroll(x, y)` keeps the current entry's offset; a
renderer calls it as the page scrolls, or at least before it leaves. After
showing an entry it asks `history.scroll()` where to go: `At { x, y }` for
an entry that was left (back, forward), else `Fragment(id)` for a page
whose route has a fragment, else `Top`. A new page, and one put in place of
another with `replace`, has no offset of its own.

### Nested layouts

Pages that share a frame, such as a header and a sidebar for everything
under `/docs`, name it in `Route::layouts`, outermost first:

```rust
fn layouts(&self) -> Vec<Layout> {
    match self {
        Page::Docs(_) => vec![site(), docs()],  // both hold one `outlet()`
        Page::Account => vec![site()],
        Page::Home => vec![],
    }
}
```

`Location::page` draws the page, or the route's error page, in place of
the innermost layout's `outlet()`, that one inside the next, and so on. A
layout without exactly one outlet is a 500 that names it. Going between
two docs pages leaves the layouts' nodes equal, so a diff only touches
what is in the outlet. For hooks, a renderer keeps one `Frames` and calls
`frames.show(&names, build, page)` with `location.layout_names()` on each
page: the layouts it shares with the shown page, counted from the outside,
keep their lifecycle; the rest go, innermost first, and new ones are built
with `build(name)`. A layout is the same only at the same depth: `docs`
inside `site` is not `docs` alone.

For direct visits and reloads, serve the app's HTML at page paths such
as `/blog/42`. Unknown page paths also need that HTML to show the app's
not-found view. Keep API and static asset requests separate. Relative
script and Wasm URLs depend on the page path or the document's `<base>`.

The [browser test](browser/test.html) feeds those paths to
the [WebAssembly example](browser/example.rs). Run it with Chrome or
Chromium (set `CHROME` to the executable if needed) and the
`wasm32-unknown-unknown` Rust target:

```sh
python3 -B stack/ui-state/browser/test.py
```

## Run the tests

```sh
stack/test.sh ui-state
```
