// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0
//
// Forms posted to a server function from a page with a script (issue #338).
// Without this file the browser posts the form itself and the server sends
// it back to the page; with it, the page posts the same fields and files and
// gets the function's answer, so it can show it without a reload.

// Posts `data` (a FormData) to `action` and gives the function's answer:
// {ok: value} or {err: value}. Any other answer, or no answer, rejects.
export async function send(action, data, {fetch: get = globalThis.fetch} = {}) {
    const reply = await get(action, {
        method: "POST",
        body: data,
        headers: {accept: "application/json"},
        credentials: "same-origin",
    });
    const type = (reply.headers.get("content-type") || "").split(";")[0].trim().toLowerCase();
    if (type !== "application/json") {
        throw new Error(`form ${action}: ${reply.status} ${(await reply.text()).slice(0, 200)}`);
    }
    const answer = await reply.json();
    const keys = answer && typeof answer === "object" ? Object.keys(answer) : [];
    if (keys.length !== 1 || (keys[0] !== "ok" && keys[0] !== "err")) {
        throw new Error(`form ${action}: the answer is neither ok nor err`);
    }
    return answer;
}

// Posts every `<form data-rpc>` under `root` with `send` instead of leaving
// the page. The form gets an `rpc-answer` event with the answer as its
// detail, or `rpc-error` with the error. Call the returned function to stop.
export function enhance(root, options = {}) {
    async function submitted(event) {
        const form = event.target;
        if (form?.tagName !== "FORM" || !form.hasAttribute("data-rpc") || event.defaultPrevented) return;
        event.preventDefault();
        // The pressed button's name and value are part of the form, as in a plain post.
        const data = new FormData(form, event.submitter ?? undefined);
        let name = "rpc-answer", detail;
        try {
            detail = await send(form.action, data, options);
        } catch (error) {
            name = "rpc-error";
            detail = error;
        }
        form.dispatchEvent(new CustomEvent(name, {detail, bubbles: true}));
    }
    root.addEventListener("submit", submitted);
    return () => root.removeEventListener("submit", submitted);
}
