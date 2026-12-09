(() => {
  "use strict";

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));

  const state = {
    token: new URLSearchParams(location.search).get("token") || "",
    version: "0.1.0",
    examples: [],
    busy: false,
    trace: null,
    step: 0,
    result: null,
  };

  let toastTimer = 0;

  function toast(message, kind = "") {
    const element = $("#toast");
    if (!element) return;
    element.textContent = message;
    element.className = `toast show ${kind}`.trim();
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      element.className = "toast";
    }, 4200);
  }

  function setStatus(text, kind = "idle") {
    const pill = $("#status-pill");
    if (!pill) return;
    pill.textContent = text;
    pill.className = `pill ${kind}`;
    const footer = $("#footer-status");
    if (footer) footer.textContent = text;
  }

  async function api(path, options = {}) {
    const headers = Object.assign(
      { Accept: "application/json" },
      options.headers || {}
    );
    if (state.token) headers["X-Qubit-Token"] = state.token;
    if (options.body !== undefined && typeof options.body !== "string") {
      headers["Content-Type"] = "application/json";
      options.body = JSON.stringify(options.body);
    }
    const response = await fetch(path, {
      method: options.method || "GET",
      headers,
      body: options.body,
      credentials: "same-origin",
    });
    const text = await response.text();
    let payload = null;
    try {
      payload = text ? JSON.parse(text) : null;
    } catch {
      payload = { error: text.slice(0, 300) || `HTTP ${response.status}` };
    }
    if (!response.ok) {
      const message =
        (payload && (payload.error || payload.message)) ||
        `request failed (${response.status})`;
      throw new Error(message);
    }
    return payload;
  }

  function switchTab(name) {
    $$(".tab").forEach((tab) => {
      tab.classList.toggle("active", tab.dataset.tab === name);
    });
    $$(".tab-body").forEach((body) => {
      body.classList.toggle("active", body.id === `tab-${name}`);
    });
  }

  function bindTabs() {
    const tabs = $("#tabs");
    if (!tabs) return;
    tabs.addEventListener("click", (event) => {
      const tab = event.target.closest(".tab");
      if (!tab) return;
      switchTab(tab.dataset.tab);
    });
  }

  async function loadExamples() {
    const select = $("#example-select");
    if (!select) return;
    try {
      const payload = await api("/api/examples");
      state.examples = payload.examples || [];
      select.innerHTML = "";
      for (const example of state.examples) {
        const option = document.createElement("option");
        option.value = example.id;
        option.textContent = example.name;
        select.appendChild(option);
      }
    } catch (error) {
      toast(`Could not load examples: ${error.message}`, "error");
    }
  }

  async function boot() {
    if (state.token) {
      const url = new URL(location.href);
      url.searchParams.delete("token");
      history.replaceState(null, "", url.pathname + url.search + url.hash);
    }
    bindTabs();
    try {
      const health = await api("/api/health");
      state.version = health.version || state.version;
      const versionLabel = $("#version-label");
      if (versionLabel) versionLabel.textContent = state.version;
      setStatus("ready", "ok");
    } catch (error) {
      setStatus("offline", "error");
      toast(error.message, "error");
    }
    await loadExamples();
    document.documentElement.dataset.booted = "1";
  }

  window.QubitStudio = { state, api, toast, setStatus, switchTab, boot };
  boot();
})();
