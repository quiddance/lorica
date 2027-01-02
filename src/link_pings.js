// Lorica link-pings v1. Apache-2.0. Dedicated isolated world only.
((anchors, areas) => {
  "use strict";
  if (window !== top || location.protocol !== "https:" ||
      globalThis.origin !== location.origin || document.prerendering) return;
  const key = Symbol.for("lorica.link-pings.v1");
  const previous = globalThis[key];
  if (previous?.anchors === anchors && previous.areas === areas) return;
  previous?.stop();

  // One activation at a time. No document scans, observers or URL rewrites.
  let pending;
  function restore() {
    if (!pending) return;
    const { link, value, timer } = pending;
    pending = undefined;
    clearTimeout(timer);
    if (link.ownerDocument === document && !link.hasAttribute("ping")) {
      link.setAttribute("ping", value);
    }
  }

  function activate(event) {
    if (pending || !event.isTrusted || event.defaultPrevented ||
        event.button !== (event.type === "click" ? 0 : 1)) return;
    let link = event.target;
    for (let depth = 0; link && depth < 32; ++depth, link = link.parentElement) {
      if (!(link instanceof HTMLAnchorElement || link instanceof HTMLAreaElement)) continue;
      if (!(link instanceof HTMLAnchorElement ? anchors : areas) ||
          !link.hasAttribute("href") || link.ownerDocument !== document) return;
      const value = link.getAttribute("ping");
      if (!value || value.length > 4096) return;
      // A microtask may precede the browser's default link action.
      pending = { link, value, timer: setTimeout(restore, 0) };
      link.removeAttribute("ping");
      return;
    }
  }

  function stop(event) {
    if (event && !event.isTrusted) return;
    window.removeEventListener("click", activate, true);
    window.removeEventListener("auxclick", activate, true);
    window.removeEventListener("pagehide", stop, true);
    delete globalThis[key];
    restore();
  }
  globalThis[key] = { anchors, areas, stop };
  window.addEventListener("click", activate, true);
  window.addEventListener("auxclick", activate, true);
  window.addEventListener("pagehide", stop, true);
})
