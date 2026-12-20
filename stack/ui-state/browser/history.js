// Supply a renderer that resolves the current pathname in Rust. On the web
// the browser is the only history stack, including its Back and Forward UI.
export function browserHistory(render, {parameters = false} = {}) {
    function address(url) {
        if (!parameters) return url.pathname;
        // URL.hash loses the distinction between an empty '#' and no '#'.
        const start = url.href.search(/[?#]/);
        return start < 0 ? url.pathname : url.pathname + url.href.slice(start);
    }
    const show = () => render(address(window.location));
    show();
    window.addEventListener("popstate", show);
    let live = true;
    return {
        // Pass the rooted path returned by href. pushState emits no popstate.
        push(path) {
            if (!live) return;
            const url = new URL(path, window.location.href);
            if (url.origin !== window.location.origin || address(url) !== path) {
                throw new TypeError("Expected a rooted route path");
            }
            window.history.pushState(null, "", url.href);
            show();
        },
        back() {
            if (live) window.history.back();
        },
        forward() {
            if (live) window.history.forward();
        },
        dispose() {
            live = false;
            window.removeEventListener("popstate", show);
        },
    };
}
