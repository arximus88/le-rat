// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0
//
// pwa.js: registers the worker that ui-pwa wrote and offers its updates.
// register(url, onUpdate) calls onUpdate(apply) once a new version is
// installed and waiting; apply() lets it take over and reloads the page
// once it does. The page never reloads unless apply was called, so an
// update never interrupts what the user is doing.

export function register(url = "./sw.js", onUpdate = () => {}) {
  if (!("serviceWorker" in navigator)) return Promise.resolve(null);
  let applying = false;
  navigator.serviceWorker.addEventListener("controllerchange", () => {
    if (applying) location.reload();
  });
  const offer = (worker) => {
    onUpdate(() => {
      applying = true;
      worker.postMessage("ui-pwa:apply");
    });
  };
  return navigator.serviceWorker.register(url).then((registration) => {
    // A version that was already waiting when this page loaded.
    if (registration.waiting && navigator.serviceWorker.controller) offer(registration.waiting);
    registration.addEventListener("updatefound", () => {
      const worker = registration.installing;
      if (!worker) return;
      worker.addEventListener("statechange", () => {
        // With no controller this is the first install, not an update.
        if (worker.state === "installed" && navigator.serviceWorker.controller) offer(worker);
      });
    });
    return registration;
  });
}
