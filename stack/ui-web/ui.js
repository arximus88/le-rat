// A frame contains one tree on startup and an ordered list of patches later.
// Every path is relative to the app root. Text nodes count as children.
// `svg` starts the SVG namespace, and `foreignObject`, `desc` and `title`
// hold HTML again, as when the browser parses the same markup. `space` is
// the namespace of the parent's children: null for HTML.
const SVG = "http://www.w3.org/2000/svg";
const PREFIXES = {
    xlink: "http://www.w3.org/1999/xlink",
    xml: "http://www.w3.org/XML/1998/namespace",
    xmlns: "http://www.w3.org/2000/xmlns/",
};

// The parser's HTML integration points in SVG.
const HOLDS_HTML = ["foreignObject", "desc", "title"];

function childSpace(parent) {
    return parent?.namespaceURI === SVG && !HOLDS_HTML.includes(parent.localName) ? SVG : null;
}

// On an SVG node `xlink:href`, `xml:space` and `xmlns` live in their own
// namespaces. On an HTML node the parser keeps them as plain names.
function setAttr(node, name, value) {
    const prefix = name === "xmlns" ? name : name.split(":")[1] === undefined ? null : name.split(":")[0];
    const space = node.namespaceURI === SVG && prefix && Object.hasOwn(PREFIXES, prefix) ? PREFIXES[prefix] : null;
    if (space) node.setAttributeNS(space, name, value);
    else node.setAttribute(name, value);
}

function build(doc, tree, space = null) {
    if (typeof tree === "string") return doc.createTextNode(tree);
    const [tag, attrs, children] = tree;
    const ns = tag === "svg" ? SVG : space;
    const node = ns ? doc.createElementNS(ns, tag) : doc.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) setAttr(node, name, value);
    for (const child of children) node.appendChild(build(doc, child, childSpace(node)));
    return node;
}

function syncAttrs(node, attrs) {
    let changed = false;
    for (const name of node.getAttributeNames()) {
        if (!Object.hasOwn(attrs, name)) {
            node.removeAttribute(name);
            changed = true;
        }
    }
    for (const [name, value] of Object.entries(attrs)) {
        if (node.getAttribute(name) !== value) {
            setAttr(node, name, value);
            changed = true;
        }
    }
    return changed;
}

function move(parent, from, to) {
    const child = parent.childNodes[from];
    // The destination is measured after removing the source.
    const before = parent.childNodes[to + (from < to ? 1 : 0)] ?? null;
    if (parent.moveBefore) {
        parent.moveBefore(child, before);
    } else {
        // Older browsers blur the active element when reparenting it.
        // In a shadow tree the document only knows the outer host.
        const focused = parent.getRootNode().activeElement;
        const restore = child.contains(focused);
        parent.insertBefore(child, before);
        if (restore) focused.focus({preventScroll: true});
    }
}

// During replay a patch can reuse a node for a different field or
// change an ancestor's input handler. Drop the draft before rebinding.
function discardReboundEdits(node, attrs, pending) {
    const changed = name => node.getAttribute(name) !== (attrs[name] ?? null);
    const different = pending.has(node) && (["id", "name", "form"].some(changed) ||
        (node.localName === "input" && node.type !== (attrs.type || "text").toLowerCase()) ||
        (node.type === "radio" && changed("value")));
    if (!different && !changed("data-on-input")) return;
    for (const field of pending) {
        if (!node.contains(field)) continue;
        pending.delete(field);
        if (field.hasAttribute("data-ui-field")) {
            syncField(field);
            continue;
        }
        field.value = field === node && node.localName === "input" ? attrs.value ?? "" : field.defaultValue;
    }
}

// What an input event sends: a Form's checkbox its state, as "true" or
// "false", and any other field its value.
function inputValue(target) {
    return target.type === "checkbox" && target.hasAttribute("data-ui-field")
        ? String(target.checked) : target.value;
}

// A user edit separates live properties from the HTML defaults. Reconcile
// only controls owned by a Form. An echo must not touch the caret or IME.
function syncField(field, pending, composing) {
    if (!field?.hasAttribute("data-ui-field") || pending?.has(field) || composing?.has(field)) return;
    if (field.type === "radio" || field.type === "checkbox") {
        if (field.checked === field.defaultChecked) return;
        field.checked = field.defaultChecked;
        // A rejected radio edit also unchecked the previous selection.
        if (field.type === "radio" && !field.checked) {
            const scope = field.closest("fieldset") ?? field.getRootNode();
            const radios = scope.querySelectorAll('input[type="radio"][data-ui-field]');
            for (const other of radios) {
                if (other.form === field.form && other.name === field.name && other.defaultChecked &&
                    !pending?.has(other)) other.checked = true;
            }
        }
    } else if (field.localName === "select") {
        const option = Array.from(field.options).find(o => o.defaultSelected);
        if (option && !option.selected) option.selected = true;
    } else if (field.type !== "file" && field.value !== field.defaultValue) {
        const {selectionStart, selectionEnd, selectionDirection} = field;
        field.value = field.defaultValue;
        if (selectionStart != null) field.setSelectionRange(selectionStart, selectionEnd, selectionDirection);
    }
}

function apply(host, [op, path, a, b], pending, composing) {
    let node = host.firstChild;
    for (const index of path) {
        // The outer runtime owns the original children. Restore them if
        // this patch needs to descend into a nested app's host.
        active.get(node)?.();
        node = node.childNodes[index];
    }
    if (!node) throw new Error("missing node at " + JSON.stringify(path));
    if (op === "insert" || op === "remove" || op === "move") active.get(node)?.();
    switch (op) {
        case "replace":
            release(node);
            node.replaceWith(build(host.ownerDocument, a, childSpace(node.parentNode)));
            break;
        case "text":
            if (node.nodeType !== Node.TEXT_NODE) throw new Error("expected a text node");
            node.data = a;
            if (node.parentElement?.localName === "textarea") syncField(node.parentElement, pending, composing);
            break;
        case "attrs": {
            if (pending?.size) discardReboundEdits(node, a, pending);
            // After an edit, changing the value attribute only changes the
            // default. An explicit new value should also reach the live input.
            const updateValue = node.localName === "input" && Object.hasOwn(a, "value") &&
                node.getAttribute("value") !== a.value && !pending?.has(node);
            syncAttrs(node, a);
            // Check the final type. Avoid resetting the cursor on input echoes.
            if (node.localName === "option") syncField(node.parentElement, pending, composing);
            else if (node.hasAttribute("data-ui-field")) syncField(node, pending, composing);
            else if (updateValue && node.type !== "file" && node.value !== a.value) node.value = a.value;
            break;
        }
        case "insert":
            if (a > node.childNodes.length) throw new Error("bad insertion index");
            node.insertBefore(build(host.ownerDocument, b, childSpace(node)), node.childNodes[a] ?? null);
            break;
        case "remove":
            release(node.childNodes[a]);
            node.childNodes[a].remove();
            break;
        case "move":
            if (b >= node.childNodes.length) throw new Error("bad move index");
            move(node, a, b);
            break;
        default:
            throw new Error("unknown patch " + op);
    }
}

const active = new WeakMap();

// Removing a DOM node alone would leave nested Wasm instances running.
function release(node) {
    const stop = active.get(node);
    if (stop) stop();
    else for (const child of node.childNodes) release(child);
}

const events = ["click", "input", "submit", "keydown", "compositionstart", "compositionend"];
// The frame kind of any other event a listener names: a custom element's own.
const CUSTOM = 4;

// The names after `data-on-` in a tree, an attribute object or a patch,
// other than the events above, which the host always listens for.
function customNames(value, found) {
    if (typeof value === "string" || value === null || typeof value !== "object") return found;
    if (!Array.isArray(value)) {
        for (const name of Object.keys(value)) {
            const type = name.startsWith("data-on-") ? name.slice(8) : null;
            if (type && !events.includes(type)) found.add(type);
        }
        return found;
    }
    if (typeof value[0] === "string" && value.length === 3 && Array.isArray(value[2])) {
        customNames(value[1], found);
        for (const child of value[2]) customNames(child, found);
        return found;
    }
    for (const part of value) customNames(part, found);
    return found;
}

// Use one WebAssembly instance per host. Call the returned function to unmount.
// `emit(name, detail)` gets each event the app emits, after its patches.
// Scripts the app runs (`ui_web::script`) follow, as async function bodies:
// a page whose Content Security Policy forbids `unsafe-eval` cannot run them.
export function mount(host, app, {hydrate, report, emit} = {}) {
    if (active.has(host) || active.has(app)) throw new Error("already mounted");
    const encoder = new TextEncoder();
    const decoder = new TextDecoder("utf-8", {fatal: true});

    function bytes(length) {
        // Get the pointer first: allocating may grow memory and detach its old buffer.
        const address = app.ui_bytes(length);
        return new Uint8Array(app.memory.buffer, address, length);
    }

    function frame(length) {
        if (!length) throw new Error("ui-web: dispatch failed");
        return JSON.parse(decoder.decode(bytes(length)));
    }

    // An attribute callback can fire before later moves in the same
    // frame. Only dispatch against the completed tree.
    let applying = false;
    const composing = new WeakSet();
    function handle(event) {
        if (applying) return;
        const field = event.target;
        if (event.type === "compositionstart") {
            if (field.hasAttribute?.("data-ui-field")) composing.add(field);
            return;
        }
        if (event.type === "compositionend") {
            if (composing.delete(field) && field.value !== field.defaultValue) deliver("input", field, event);
            return;
        }
        deliver(event.type, field, event);
    }

    // A custom event need not bubble, but every event passes its target's
    // ancestors while capturing, so the host still sees it.
    const listening = new Set();
    function listen(names) {
        for (const type of names) {
            if (listening.has(type)) continue;
            listening.add(type);
            host.addEventListener(type, handle, true);
        }
    }

    function deliver(type, target, event, pending, draft) {
        const path = [];
        let handled = false;
        // event.target is retargeted at a shadow boundary. The component's
        // internal nodes have no indices in the app's tree.
        for (let node = target; node !== host; node = node.parentNode) {
            if (!node || active.has(node)) return; // Event inside another mounted app.
            if (node.nodeType !== Node.ELEMENT_NODE) return;
            handled ||= node.hasAttribute("data-on-" + type);
            const parent = node.parentNode;
            if (!parent) return;
            if (parent !== host) path.push(Array.prototype.indexOf.call(parent.childNodes, node));
        }
        if (!handled) return;
        let emitted = [], scripts = [];
        try {
            // Little-endian words: kind, child count, child indices, then
            // a pair of signed coordinates or the remaining UTF-8 bytes. A
            // custom event's name comes first, after its length.
            const typed = events.indexOf(type);
            const kind = typed >= 0 && typed < CUSTOM ? typed : CUSTOM;
            const text = kind === 1 ? draft ?? inputValue(target) : kind === 3 ? event.key :
                kind === CUSTOM ? detailJson(event) : "";
            const name = kind === CUSTOM ? encoder.encode(type) : null;
            const payload = name ? concat(name, encoder.encode(text)) : encoder.encode(text ?? "");
            const offset = 8 + 4 * path.length + (name ? 4 : 0);
            const input = bytes(offset + (kind === 0 ? 8 : payload.length));
            const words = new DataView(input.buffer, input.byteOffset, input.byteLength);
            words.setUint32(0, kind, true);
            words.setUint32(4, path.length, true);
            path.reverse().forEach((child, i) => words.setUint32(8 + 4 * i, child, true));
            if (name) words.setUint32(offset - 4, name.length, true);
            if (kind === 0) {
                words.setInt32(offset, event.clientX ?? 0, true);
                words.setInt32(offset + 4, event.clientY ?? 0, true);
            } else {
                input.set(payload, offset);
            }
            const [stop, prevent, patches, out = [], queued = []] = frame(app.ui_event());
            emitted = out;
            scripts = queued;
            if (stop) event?.stopPropagation();
            if (prevent) event?.preventDefault();
            if (patches === null) throw new Error("ui-web: runaway event");
            applying = true;
            try {
                for (const change of patches) {
                    if (!live) break;
                    apply(host, change, pending, composing);
                    if (change[0] !== "remove" && change[0] !== "move" && change[0] !== "text") {
                        listen(customNames(change.slice(2), new Set()));
                    }
                }
                // A refused edit can leave the model unchanged with no patches.
                if (live && kind === 1 && host.contains(target)) syncField(target, pending, composing);
            } finally {
                applying = false;
            }
        } catch (error) {
            // The runtime and the DOM may now disagree. Stop taking events.
            unmount();
            throw error;
        }
        // Outside the try: a page's listener that throws is the page's error.
        if (live) for (const [name, detail] of emitted) emit?.(name, detail);
        for (const [op, name, value] of scripts) {
            if (!live) break;
            if (op === "run") run(name, value);
            else channels.get(name)?.(value);
        }
    }

    // One snippet per channel name; each answer reaches the app as the
    // custom event `name` on its root element. As with a message port, a
    // post waits until the snippet sets `onmessage`.
    const channels = new Map();
    function run(name, code) {
        const answer = detail => {
            if (live) host.firstElementChild?.dispatchEvent(new CustomEvent(name, {detail}));
        };
        let receive = null;
        const waiting = [];
        const channel = {
            send: message => answer({message: message ?? null}),
            get onmessage() { return receive; },
            set onmessage(handler) {
                receive = handler;
                while (receive && waiting.length) receive(waiting.shift());
            },
        };
        const take = message => receive ? receive(message) : waiting.push(message);
        channels.set(name, take);
        // A later microtask, so the snippet never runs inside a dispatch.
        Promise.resolve()
            .then(() => new AsyncFunction("channel", code)(channel))
            .then(result => answer({result: result ?? null}),
                  error => answer({error: String(error?.message ?? error)}))
            .finally(() => {
                if (channels.get(name) === take) channels.delete(name);
            });
    }

    let live = false;
    const saved = host.ownerDocument.createDocumentFragment();
    function unmount() {
        if (!live) return;
        live = false;
        channels.clear();
        active.delete(host);
        active.delete(app);
        for (const type of events) host.removeEventListener(type, handle);
        for (const type of listening) host.removeEventListener(type, handle, true);
        listening.clear();
        release(host);
        app.ui_stop();
        host.replaceChildren(saved);
    }

    try {
        const first = hydrate ? null : frame(app.ui_start());
        const root = hydrate ? null : build(host.ownerDocument, first, childSpace(host));
        if (!hydrate) release(host);
        for (let parent = host.parentNode; parent; parent = parent.parentNode) {
            if (active.has(parent)) {
                if (hydrate) throw new Error("ui-web: hydration needs an independent host");
                while (host.firstChild) saved.appendChild(host.firstChild);
                break;
            }
        }
        const edits = hydrate?.(host, app, {frame, build, syncAttrs, report, release});
        live = true;
        active.set(app, unmount);
        active.set(host, unmount);
        if (root) host.replaceChildren(root);
        for (const type of events) host.addEventListener(type, handle);
        if (first) listen(customNames(first, new Set()));
        else for (const node of host.querySelectorAll("*")) {
            listen(customNames(Object.fromEntries(node.getAttributeNames().map(n => [n, ""])), new Set()));
        }
        // A handler can move or remove another edited field, or suggest a
        // default for it. Keep each draft until its own turn to dispatch.
        if (edits) {
            const pending = new Set(edits);
            // Changing an option or radio default can change a sibling's
            // live selection, so capture each edit before the first patch.
            const drafts = new Map(Array.from(pending, field => [field, inputValue(field)]));
            for (const field of pending) {
                pending.delete(field);
                if (host.contains(field)) deliver("input", field, undefined, pending, drafts.get(field));
            }
        }
    } catch (error) {
        if (live) unmount();
        else app.ui_stop();
        throw error;
    }
    return unmount;
}

// A detail that JSON cannot carry (a cycle, a function) arrives as null.
function detailJson(event) {
    try {
        return JSON.stringify(event?.detail ?? null) ?? "null";
    } catch {
        return "null";
    }
}

function concat(a, b) {
    const both = new Uint8Array(a.length + b.length);
    both.set(a);
    both.set(b, a.length);
    return both;
}

const AsyncFunction = (async () => {}).constructor;

// For a client that gets its frames from elsewhere, a socket say (`ui-live`).
export {apply, build, childSpace, inputValue, syncField};
