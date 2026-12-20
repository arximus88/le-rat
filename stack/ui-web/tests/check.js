import {watchStream} from "./stream.js";

function check(ok, message) {
    if (!ok) throw new Error(message);
}

const send = path => fetch(path, {method: "POST"});
let finished = false;
function finish(message) {
    if (finished) return;
    finished = true;
    document.body.textContent = message;
    send("/done");
}

// Bootstrap between a template and its completion marker. A malformed
// sibling at end of stream must not stop this host from hydrating.
function split_template(module, snapshot) {
    return new Promise((pass, fail) => {
        const root = document.createElement("div");
        root.dataset.uiStream = "";
        const slot = root.appendChild(document.createElement("div"));
        slot.dataset.suspense = "part";
        root.appendChild(document.createElement("div")).dataset.suspense = "%";
        const template = root.appendChild(document.createElement("template"));
        template.dataset.resume = "part";
        template.content.append(snapshot);
        let missing = false;
        const stop = watchStream(root, () => module, {
            onError(name, error) {
                if (name === "%") missing = true;
                else fail(error);
            },
            onReady(name, host) {
                check(missing && name === "part" && host === snapshot, "isolated completion");
                stop();
                pass();
            },
        });
        check(root.contains(slot) && !root.contains(snapshot), "template revealed too soon");
        root.append(document.createComment("ui-ready"), document.createComment("ui-end"));
    });
}

function fast_is_interactive_before_slow_arrives() {
    const root = document.querySelector("[data-ui-stream]");
    const slots = root.querySelectorAll("[data-suspense]");
    check(slots[0]?.textContent === "Slow" && slots[1]?.textContent === "Fast", "missing shell");
    const module = WebAssembly.compileStreaming(fetch("/counter.wasm"));
    let fast;
    const stop = watchStream(root, () => module, {
        onError(name, error) { finish(name + " " + error); },
        onReady(name, host) {
            const button = host.querySelector("button");
            const snapshot = host.cloneNode(true);
            button.click();
            if (name === 'fast"&%\r\0雪') {
                check(document.readyState === "loading", "buffered response");
                check(root.contains(slots[0]) && button.textContent === "Count 42", "fast first");
                fast = button;
                send("/slow");
            } else {
                check(name === "slow" && button.textContent === "Count 9", "independent slow counter");
                fast.click();
                check(root.contains(fast) && fast.textContent === "Count 43", "fast still live");
                stop();
                check(!root.contains(fast) && !root.contains(button), "teardown");
                split_template(module, snapshot).then(() => finish("passed"), error => finish(String(error)));
            }
        },
    });
    send("/fast");
}

try {
    fast_is_interactive_before_slow_arrives();
} catch (error) {
    finish(String(error));
}
