// Optional companion to ui_web::stream::Page. Each region gets its own
// instance, even when load returns the same compiled module for all of them.
import {mount} from "./ui.js";
import {hydrate} from "./hydrate.js";

const watching = new WeakSet();

// Decode exactly the three escapes produced by Region, once. A malformed
// marker must not prevent us from processing the rest of the response.
function regionName(key) {
    return key.replace(/%(25|0D|00)/g, (_, hex) => String.fromCharCode(parseInt(hex, 16)));
}

function indexSlots(root) {
    const slots = new Map();
    for (const slot of root.querySelectorAll("[data-suspense]")) {
        // Exclude other streams and placeholders inside a pending fallback.
        if (slot.parentElement.closest("[data-ui-stream], [data-suspense]") !== root) continue;
        const key = slot.getAttribute("data-suspense");
        slots.set(key, slots.has(key) ? null : slot);
    }
    return slots;
}

export function watchStream(root, load, {onReady, onError = console.error, report} = {}) {
    if (watching.has(root)) throw new Error("ui-web: already watching this stream");
    let slots;
    const life = new AbortController();
    const stops = [];
    let ended = false;

    async function reveal(template) {
        const key = template.getAttribute("data-resume");
        const slot = slots.get(key);
        slots.delete(key);
        const name = regionName(key);
        try {
            if (/%(?!25|0D|00)/.test(key)) throw new Error("ui-web: invalid region name");
            if (!slot || !root.contains(slot)) throw new Error("ui-web: unknown or duplicate slot");
            const host = template.content.firstChild;
            if (host?.localName !== "div" || !host.hasAttribute("data-ui-state") || host.nextSibling) {
                throw new Error("ui-web: invalid region");
            }
            slot.replaceWith(host);
            const module = await load(name, life.signal);
            if (life.signal.aborted || !root.contains(host)) return;
            const app = new WebAssembly.Instance(module).exports;
            const stop = mount(host, app, {hydrate, report});
            if (life.signal.aborted || !root.contains(host)) return stop();
            stops.push(stop);
            onReady?.(name, host);
        } catch (error) {
            if (!life.signal.aborted) onError(name, error);
        }
    }

    // A template's opening tag can arrive in a different network read
    // from its contents. Only the following comment commits the fragment.
    function read(node) {
        if (ended || node.nodeType !== Node.COMMENT_NODE || node.parentNode !== root) return;
        if (node.data !== "ui-ready" && node.data !== "ui-end") return;
        // Even an early bootstrap can now see the complete shell.
        slots ??= indexSlots(root);
        if (node.data === "ui-ready") {
            const template = node.previousSibling;
            node.remove();
            if (template?.localName !== "template" || !template.hasAttribute("data-resume")) return;
            template.remove();
            reveal(template);
        } else {
            ended = true;
            observer.disconnect();
            node.remove();
            for (const key of slots.keys()) {
                onError(regionName(key), new Error("ui-web: missing region"));
            }
            slots.clear();
        }
    }

    // Install before scanning. Some responses beat the bootstrap module.
    const observer = new MutationObserver(records => {
        for (const record of records) record.addedNodes.forEach(read);
    });
    watching.add(root);
    observer.observe(root, {childList: true});
    Array.from(root.childNodes).forEach(read);
    return () => {
        if (life.signal.aborted) return;
        ended = true;
        observer.disconnect();
        watching.delete(root);
        life.abort();
        slots?.clear();
        for (const stop of stops) stop();
        stops.length = 0;
    };
}
