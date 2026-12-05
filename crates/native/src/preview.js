(() => {
  const script = new URL(document.currentScript.src);
  const version = script.searchParams.get("v");
  const base = new URL(document.currentScript.dataset.base || "/", script.origin).pathname.replace(/\/$/, "");
  let events;
  let notice;

  function disconnect() {
    events?.close();
    events = undefined;
  }

  function showError(message) {
    if (!notice) {
      const css = document.createElement("link");
      css.rel = "stylesheet";
      css.href = new URL(".torchietto-preview.css", script);
      document.head.append(css);

      notice = document.createElement("aside");
      notice.id = "torchietto-preview-error";
      notice.setAttribute("role", "alert");
      const title = document.createElement("strong");
      title.textContent = "Preview build failed";
      const dismiss = document.createElement("button");
      dismiss.type = "button";
      dismiss.textContent = "Dismiss";
      dismiss.addEventListener("click", () => { notice.hidden = true; });
      notice.append(title, dismiss, document.createElement("pre"));
      document.body.append(notice);
    }
    notice.querySelector("pre").textContent = message;
    notice.hidden = false;
  }

  function connect() {
    if (events || document.hidden) return;
    events = new EventSource(new URL("/.torchietto-events", script));
    events.onmessage = ({ data }) => {
      const state = JSON.parse(data);
      if (state.version !== version) {
        disconnect();
        const url = new URL(location.href);
        const nextBase = new URL(state.base || "/", script.origin).pathname.replace(/\/$/, "");
        if (nextBase !== base && (url.pathname === base || url.pathname.startsWith(base + "/"))) {
          url.pathname = nextBase + (url.pathname.slice(base.length) || "/");
          location.replace(url);
        } else {
          location.reload();
        }
      } else if (state.error) {
        showError(state.error);
      }
    };
  }

  document.addEventListener("visibilitychange", () => {
    if (document.hidden) disconnect();
    else connect();
  });
  window.addEventListener("pagehide", disconnect);
  window.addEventListener("pageshow", connect);
  connect();
})();
