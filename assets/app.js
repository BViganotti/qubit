(() => {
  "use strict";

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
  const SVG_NS = "http://www.w3.org/2000/svg";

  const GATES = {
    h: { label: "H", arity: 1, cls: "h" },
    x: { label: "X", arity: 1, cls: "x" },
    y: { label: "Y", arity: 1, cls: "y" },
    z: { label: "Z", arity: 1, cls: "z" },
    s: { label: "S", arity: 1, cls: "s" },
    sdg: { label: "S†", arity: 1, cls: "s" },
    t: { label: "T", arity: 1, cls: "t" },
    tdg: { label: "T†", arity: 1, cls: "t" },
    rx: { label: "Rx", arity: 1, cls: "r", param: true },
    ry: { label: "Ry", arity: 1, cls: "r", param: true },
    rz: { label: "Rz", arity: 1, cls: "r", param: true },
    u1: { label: "P", arity: 1, cls: "r", param: true },
    cx: { label: "CX", arity: 2, cls: "cx" },
    cy: { label: "CY", arity: 2, cls: "cx" },
    cz: { label: "CZ", arity: 2, cls: "cz" },
    swap: { label: "SW", arity: 2, cls: "swap" },
    cswap: { label: "CSW", arity: 3, cls: "ccx" },
    ccx: { label: "CCX", arity: 3, cls: "ccx" },
    reset: { label: "|0", arity: 1, cls: "r", reset: true },
    measure: { label: "M", arity: 1, cls: "m", classical: true },
    barrier: { label: "BAR", arity: 1, cls: "barrier", global: true },
  };

  const NOISE_CHANNELS = [
    {
      id: "bit_flip",
      name: "Bit flip",
      desc: "X error with probability p",
      tone: "x",
    },
    {
      id: "phase_flip",
      name: "Phase flip",
      desc: "Z error with probability p",
      tone: "z",
    },
    {
      id: "depolarizing",
      name: "Depolarizing",
      desc: "Uniform X/Y/Z error, total probability p",
      tone: "r",
    },
    {
      id: "amplitude_damping",
      name: "Amplitude damping",
      desc: "Energy decay |1⟩ → |0⟩ with rate gamma",
      tone: "r",
    },
  ];

  const state = {
    token: new URLSearchParams(location.search).get("token") || "",
    version: "0.1.0",
    examples: [],
    model: { numQubits: 3, numClbits: 3, ops: [] },
    nextOpId: 1,
    tool: null,
    pending: [],
    erase: false,
    parameter: "pi/2",
    history: [],
    busy: false,
    result: null,
    trace: null,
    step: 0,
    selectedStep: null,
    editorDirty: false,
    noise: {
      bit_flip: { enabled: false, p: 0.02 },
      phase_flip: { enabled: false, p: 0.02 },
      depolarizing: { enabled: false, p: 0.02 },
      amplitude_damping: { enabled: false, p: 0.02 },
    },
    eventSource: null,
    lastHistogram: null,
    playing: false,
    playTimer: 0,
  };

  let toastTimer = 0;
  let progressTimer = 0;

  function escapeHtml(text) {
    return String(text)
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;")
      .replaceAll("'", "&#39;");
  }

  function toast(message, kind = "") {
    const element = $("#toast");
    if (!element) return;
    element.textContent = message;
    element.className = `toast show ${kind}`.trim();
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      element.className = "toast";
    }, 4800);
  }

  function setStatus(text, kind = "idle") {
    const pill = $("#status-pill");
    if (!pill) return;
    pill.textContent = text;
    pill.className = `pill ${kind}`;
    const footer = $("#footer-status");
    if (footer) footer.textContent = text;
  }

  function setProgress(percent) {
    let bar = $("#loading-bar");
    if (!bar) {
      bar = document.createElement("div");
      bar.id = "loading-bar";
      bar.className = "loading-bar";
      document.body.appendChild(bar);
    }
    bar.style.width = `${Math.max(0, Math.min(100, percent))}%`;
    clearTimeout(progressTimer);
    if (percent <= 0 || percent >= 100) {
      progressTimer = setTimeout(() => {
        bar.style.width = "0";
      }, 400);
    }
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

  function bindTabs() {
    const tabs = $("#tabs");
    if (!tabs) return;
    tabs.addEventListener("click", (event) => {
      const tab = event.target.closest(".tab");
      if (!tab) return;
      switchTab(tab.dataset.tab);
    });
  }

  function switchTab(name) {
    $$(".tab").forEach((tab) => {
      tab.classList.toggle("active", tab.dataset.tab === name);
    });
    $$(".tab-body").forEach((body) => {
      body.classList.toggle("active", body.id === `tab-${name}`);
    });
    if (name === "histogram" && state.lastHistogram) {
      requestAnimationFrame(drawHistogram);
    }
    if (name === "qasm") {
      syncEditor(true);
    }
  }

  /* ------------------------------------------------------------------ */
  /* Safe angle expressions                                              */
  /* ------------------------------------------------------------------ */

  function tokenizeAngle(text) {
    const tokens = [];
    let index = 0;
    while (index < text.length) {
      const rest = text.slice(index);
      const space = rest.match(/^\s+/);
      if (space) {
        index += space[0].length;
        continue;
      }
      const number = rest.match(/^(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?/);
      if (number) {
        tokens.push({ type: "number", value: Number(number[0]) });
        index += number[0].length;
        continue;
      }
      const ident = rest.match(/^[A-Za-z_][A-Za-z0-9_]*/);
      if (ident) {
        tokens.push({ type: "ident", value: ident[0].toLowerCase() });
        index += ident[0].length;
        continue;
      }
      if ("+-*/^()".includes(rest[0])) {
        tokens.push({ type: "symbol", value: rest[0] });
        index += 1;
        continue;
      }
      throw new Error(`unexpected character in angle: ${rest[0]}`);
    }
    return tokens;
  }

  function angleValue(text) {
    let tokens;
    try {
      tokens = tokenizeAngle(String(text));
    } catch {
      return Number.NaN;
    }
    let pos = 0;
    const peek = () => tokens[pos];
    const eat = (symbol) => {
      if (peek() && peek().type === "symbol" && peek().value === symbol) {
        pos += 1;
        return true;
      }
      return false;
    };
    function expression() {
      let value = term();
      for (;;) {
        if (eat("+")) value += term();
        else if (eat("-")) value -= term();
        else return value;
      }
    }
    function term() {
      let value = unary();
      for (;;) {
        if (eat("*")) value *= unary();
        else if (eat("/")) {
          const divisor = unary();
          if (divisor === 0) throw new Error("division by zero");
          value /= divisor;
        } else return value;
      }
    }
    function unary() {
      if (eat("-")) return -unary();
      if (eat("+")) return unary();
      return power();
    }
    function power() {
      const base = primary();
      if (eat("^")) return Math.pow(base, unary());
      return base;
    }
    function primary() {
      const token = peek();
      if (!token) throw new Error("missing angle value");
      if (token.type === "number") {
        pos += 1;
        return token.value;
      }
      if (token.type === "ident") {
        pos += 1;
        if (token.value === "pi") return Math.PI;
        if (["sin", "cos", "tan", "exp", "ln", "sqrt"].includes(token.value)) {
          if (!eat("(")) throw new Error("function needs parentheses");
          const argument = expression();
          if (!eat(")")) throw new Error("missing closing parenthesis");
          return {
            sin: Math.sin,
            cos: Math.cos,
            tan: Math.tan,
            exp: Math.exp,
            ln: Math.log,
            sqrt: Math.sqrt,
          }[token.value](argument);
        }
        throw new Error(`unknown angle identifier ${token.value}`);
      }
      if (eat("(")) {
        const value = expression();
        if (!eat(")")) throw new Error("missing closing parenthesis");
        return value;
      }
      throw new Error("invalid angle expression");
    }
    try {
      const value = expression();
      if (pos !== tokens.length || !Number.isFinite(value)) return Number.NaN;
      return value;
    } catch {
      return Number.NaN;
    }
  }

  function formatNumber(value) {
    if (!Number.isFinite(value)) return "0";
    if (Object.is(value, -0)) return "0";
    return String(Number(value.toPrecision(12)));
  }

  /* ------------------------------------------------------------------ */
  /* Circuit model                                                       */
  /* ------------------------------------------------------------------ */

  function snapshot() {
    state.history.push(JSON.stringify(state.model));
    if (state.history.length > 60) state.history.shift();
  }

  function undo() {
    const previous = state.history.pop();
    if (!previous) {
      toast("Nothing to undo");
      return;
    }
    try {
      state.model = JSON.parse(previous);
      state.pending = [];
      state.result = null;
      state.trace = null;
      state.selectedStep = null;
      renderAll();
    } catch {
      toast("Undo snapshot was invalid", "error");
    }
  }

  function maxColumn() {
    return state.model.ops.reduce((max, op) => Math.max(max, op.column), 0);
  }

  function columnHasCollision(column, qubits) {
    return state.model.ops.some(
      (op) =>
        op.column === column &&
        op.qubits &&
        op.qubits.some((qubit) => qubits.includes(qubit))
    );
  }

  function chooseColumn(base, qubits) {
    let column = Math.max(0, base);
    while (columnHasCollision(column, qubits)) column += 1;
    return column;
  }

  function addGate(kind, qubits, column) {
    const info = GATES[kind];
    if (!info) return;
    let params = [];
    if (info.param) {
      const value = angleValue(state.parameter);
      if (!Number.isFinite(value)) {
        toast(`Invalid angle: ${state.parameter}`, "error");
        return;
      }
      params = [value];
    }
    const cleanQubits = qubits.filter(
      (qubit, index) =>
        Number.isInteger(qubit) &&
        qubit >= 0 &&
        qubit < state.model.numQubits &&
        qubits.indexOf(qubit) === index
    );
    if (cleanQubits.length !== info.arity) {
      toast(`${info.label} needs ${info.arity} distinct qubit${info.arity > 1 ? "s" : ""}`, "error");
      return;
    }
    snapshot();
    state.model.ops.push({
      id: state.nextOpId++,
      type: "gate",
      kind,
      qubits: cleanQubits,
      params,
      column: chooseColumn(column, cleanQubits),
    });
    state.result = null;
    state.trace = null;
    state.selectedStep = null;
    renderAll();
  }

  function addMeasure(qubit, column) {
    if (state.model.numClbits === 0) {
      state.model.numClbits = state.model.numQubits;
    }
    const cbit = Math.min(qubit, Math.max(0, state.model.numClbits - 1));
    snapshot();
    state.model.ops.push({
      id: state.nextOpId++,
      type: "measure",
      qubit,
      cbit,
      column: chooseColumn(column, [qubit]),
    });
    state.result = null;
    state.trace = null;
    state.selectedStep = null;
    renderAll();
  }

  function addBarrier(column) {
    const qubits = Array.from({ length: state.model.numQubits }, (_, index) => index);
    snapshot();
    state.model.ops.push({
      id: state.nextOpId++,
      type: "barrier",
      qubits,
      column: chooseColumn(column, qubits),
    });
    state.result = null;
    state.trace = null;
    renderAll();
  }

  function addReset(qubit, column) {
    snapshot();
    state.model.ops.push({
      id: state.nextOpId++,
      type: "reset",
      qubit,
      column: chooseColumn(column, [qubit]),
    });
    state.result = null;
    state.trace = null;
    state.selectedStep = null;
    renderAll();
  }

  function removeOp(index) {
    if (index < 0 || index >= state.model.ops.length) return;
    snapshot();
    state.model.ops.splice(index, 1);
    state.result = null;
    state.trace = null;
    state.selectedStep = null;
    renderAll();
  }

  function clearCircuit() {
    if (state.model.ops.length === 0) return;
    snapshot();
    state.model.ops = [];
    state.result = null;
    state.trace = null;
    state.selectedStep = null;
    renderAll();
  }

  function setQubits(value) {
    const qubits = Math.max(1, Math.min(8, Number(value) || 1));
    if (qubits === state.model.numQubits) return;
    snapshot();
    state.model.numQubits = qubits;
    state.model.numClbits = Math.max(qubits, Math.min(state.model.numClbits, 8));
    if (state.model.numClbits < qubits) state.model.numClbits = qubits;
    state.model.ops = state.model.ops.filter((op) => {
      if (op.type === "barrier") {
        op.qubits = op.qubits.filter((qubit) => qubit < qubits);
        return op.qubits.length > 0;
      }
      if (op.type === "measure") return op.qubit < qubits && op.cbit < state.model.numClbits;
      return (op.qubits || []).every((qubit) => qubit < qubits);
    });
    state.pending = [];
    state.result = null;
    state.trace = null;
    renderAll();
  }

  function operationQasm(op) {
    if (op.type === "gate") {
      const info = GATES[op.kind];
      if (!info) return "";
      const params =
        op.params && op.params.length
          ? `(${op.params.map(formatNumber).join(", ")})`
          : "";
      const args = op.qubits.map((qubit) => `q[${qubit}]`).join(", ");
      return `${op.kind}${params} ${args};`;
    }
    if (op.type === "measure") return `measure q[${op.qubit}] -> c[${op.cbit}];`;
    if (op.type === "reset") return `reset q[${op.qubit}];`;
    if (op.type === "barrier") {
      return `barrier ${op.qubits.map((qubit) => `q[${qubit}]`).join(", ")};`;
    }
    return "";
  }

  function toQasm() {
    const lines = [
      "OPENQASM 2.0;",
      'include "qelib1.inc";',
      `qreg q[${state.model.numQubits}];`,
    ];
    if (state.model.numClbits > 0) lines.push(`creg c[${state.model.numClbits}];`);
    const ops = [...state.model.ops].sort((a, b) => {
      if (a.column !== b.column) return a.column - b.column;
      return a.id - b.id;
    });
    for (const op of ops) {
      const line = operationQasm(op);
      if (line) lines.push(line);
    }
    return `${lines.join("\n")}\n`;
  }

  function modelFromPayload(payload) {
    const circuit = payload.circuit || {};
    const model = {
      numQubits: Math.max(1, Number(circuit.num_qubits) || 1),
      numClbits: Math.max(0, Number(circuit.num_clbits) || 0),
      ops: [],
    };
    const operations = payload.operations || [];
    operations.forEach((operation, index) => {
      if (operation.type === "gate") {
        model.ops.push({
          id: state.nextOpId++,
          type: "gate",
          kind: operation.kind,
          qubits: (operation.qubits || []).map(Number),
          params: (operation.params || []).map(Number),
          column: index,
        });
      } else if (operation.type === "measure") {
        model.ops.push({
          id: state.nextOpId++,
          type: "measure",
          qubit: Number(operation.qubit),
          cbit: Number(operation.cbit),
          column: index,
        });
      } else if (operation.type === "reset") {
        model.ops.push({
          id: state.nextOpId++,
          type: "reset",
          qubit: Number(operation.qubit),
          column: index,
        });
      } else if (operation.type === "barrier") {
        model.ops.push({
          id: state.nextOpId++,
          type: "barrier",
          qubits: (operation.qubits || []).map(Number),
          column: index,
        });
      }
    });
    return model;
  }

  async function loadQasm(text, options = {}) {
    try {
      const payload = await api("/api/validate", {
        method: "POST",
        body: { qasm: text },
      });
      state.model = modelFromPayload(payload);
      state.pending = [];
      state.result = null;
      state.trace = null;
      state.selectedStep = null;
      state.editorDirty = false;
      const editor = $("#qasm-editor");
      if (editor) editor.value = payload.qasm || text;
      renderAll();
      if (options.announce) toast("QASM loaded into composer", "ok");
      return true;
    } catch (error) {
      state.editorDirty = true;
      toast(`QASM rejected: ${error.message}`, "error");
      return false;
    }
  }

  /* ------------------------------------------------------------------ */
  /* SVG circuit renderer                                                */
  /* ------------------------------------------------------------------ */

  function shortLabel(op) {
    if (op.type === "measure") return "M";
    if (op.type === "reset") return "|0⟩";
    const info = GATES[op.kind];
    return info ? info.label : "?";
  }

  function opTitle(op) {
    if (op.type === "gate") {
      const info = GATES[op.kind];
      const params = op.params && op.params.length
        ? ` (${op.params.map(formatNumber).join(", ")})`
        : "";
      return `${info ? info.label : op.kind}${params} on ${op.qubits.map((q) => `q[${q}]`).join(", ")}`;
    }
    if (op.type === "measure") return `measure q[${op.qubit}] → c[${op.cbit}]`;
    if (op.type === "barrier") return "barrier";
    if (op.type === "reset") return `reset q[${op.qubit}]`;
    return "";
  }

  function renderCircuit() {
    const svg = $("#circuit-svg");
    if (!svg) return;
    const n = state.model.numQubits;
    const left = 68;
    const top = 34;
    const rowHeight = 44;
    const columnWidth = 58;
    const maxCol = Math.max(8, maxColumn() + 2);
    const width = Math.max(680, left + maxCol * columnWidth + 40);
    const height = top + n * rowHeight + 28;
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    svg.setAttribute("width", String(width));
    svg.setAttribute("height", String(height));
    const parts = [];

    for (let col = 0; col < maxCol; col += 1) {
      const x = left + col * columnWidth;
      parts.push(
        `<line class="column-guide" x1="${x}" y1="${top - 14}" x2="${x}" y2="${top + (n - 1) * rowHeight + 16}"/>`
      );
      parts.push(
        `<text class="column-index" x="${x}" y="${top - 22}">${col + 1}</text>`
      );
    }
    for (let q = 0; q < n; q += 1) {
      const y = top + q * rowHeight;
      parts.push(
        `<line class="wire" x1="${left - 22}" y1="${y}" x2="${width - 24}" y2="${y}"/>`
      );
      parts.push(
        `<text class="wire-label" x="${left - 34}" y="${y + 4}" text-anchor="end">q${q}</text>`
      );
      parts.push(
        `<text class="wire-label-q" x="${left - 34}" y="${y + 16}" text-anchor="end">|0⟩</text>`
      );
    }

    for (let col = 0; col < maxCol; col += 1) {
      const x = left + col * columnWidth;
      for (let q = 0; q < n; q += 1) {
        const y = top + q * rowHeight;
        parts.push(
          `<rect class="cell-hit" x="${x - 25}" y="${y - 17}" width="50" height="34" data-column="${col}" data-qubit="${q}"><title>add at column ${col + 1}, q[${q}]</title></rect>`
        );
      }
    }

    const ordered = [...state.model.ops]
      .map((op, index) => ({ op, index }))
      .sort((a, b) => {
        if (a.op.column !== b.op.column) return a.op.column - b.op.column;
        return a.op.id - b.op.id;
      });

    for (const { op, index } of ordered) {
      const x = left + op.column * columnWidth;
      if (op.type === "barrier") {
        const y1 = top - 6;
        const y2 = top + (n - 1) * rowHeight + 6;
        parts.push(
          `<g class="gate-hit barrier-group" data-op="${index}"><line class="barrier-line" x1="${x}" y1="${y1}" x2="${x}" y2="${y2}"/><text class="barrier-text" x="${x}" y="${top - 12}">barrier</text><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "gate" && op.qubits.length === 1) {
        const y = top + op.qubits[0] * rowHeight;
        const cls = GATES[op.kind] ? GATES[op.kind].cls : "r";
        parts.push(
          `<g class="gate-hit gate-${cls}" data-op="${index}"><rect class="gate-box" x="${x - 18}" y="${y - 14}" width="36" height="28" rx="5"/><text class="gate-text" x="${x}" y="${y + 1}">${escapeHtml(shortLabel(op))}</text><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "measure") {
        const y = top + op.qubit * rowHeight;
        parts.push(
          `<g class="gate-hit gate-m" data-op="${index}"><rect class="measure-box" x="${x - 20}" y="${y - 15}" width="40" height="30" rx="4"/><path class="measure-line" d="M ${x + 2} ${y + 7} A 9 9 0 1 1 ${x + 8} ${y + 10}"/><text class="gate-text" x="${x}" y="${y + 1}">M</text><text class="barrier-text" x="${x}" y="${y + 24}" style="fill:var(--dim)">c${op.cbit}</text><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "reset") {
        const y = top + op.qubit * rowHeight;
        parts.push(
          `<g class="gate-hit gate-r" data-op="${index}"><rect class="gate-box" x="${x - 18}" y="${y - 14}" width="36" height="28" rx="5"/><text class="gate-text" x="${x}" y="${y + 1}">|0</text><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "gate" && op.kind === "cx") {
        const control = op.qubits[0];
        const target = op.qubits[1];
        const y1 = top + control * rowHeight;
        const y2 = top + target * rowHeight;
        parts.push(
          `<g class="gate-hit gate-cx" data-op="${index}"><line class="ctrl-line" x1="${x}" y1="${y1}" x2="${x}" y2="${y2}"/><circle class="ctrl-dot" cx="${x}" cy="${y1}" r="4"/><circle class="target-ring" cx="${x}" cy="${y2}" r="12"/><line class="ctrl-line" x1="${x - 7}" y1="${y2}" x2="${x + 7}" y2="${y2}"/><line class="ctrl-line" x1="${x}" y1="${y2 - 7}" x2="${x}" y2="${y2 + 7}"/><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "gate" && op.kind === "cy") {
        const control = op.qubits[0];
        const target = op.qubits[1];
        const y1 = top + control * rowHeight;
        const y2 = top + target * rowHeight;
        parts.push(
          `<g class="gate-hit gate-cx" data-op="${index}"><line class="ctrl-line" x1="${x}" y1="${y1}" x2="${x}" y2="${y2}"/><circle class="ctrl-dot" cx="${x}" cy="${y1}" r="4"/><rect class="gate-box" x="${x - 15}" y="${y2 - 12}" width="30" height="24" rx="4"/><text class="gate-text" x="${x}" y="${y2 + 1}">Y</text><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "gate" && op.kind === "cz") {
        const control = op.qubits[0];
        const target = op.qubits[1];
        const y1 = top + control * rowHeight;
        const y2 = top + target * rowHeight;
        parts.push(
          `<g class="gate-hit gate-cz" data-op="${index}"><line class="ctrl-line" x1="${x}" y1="${y1}" x2="${x}" y2="${y2}"/><circle class="ctrl-dot" cx="${x}" cy="${y1}" r="4"/><circle class="ctrl-dot" cx="${x}" cy="${y2}" r="4"/><circle class="target-ring" cx="${x}" cy="${y2}" r="12"/><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "gate" && op.kind === "swap") {
        const y1 = top + op.qubits[0] * rowHeight;
        const y2 = top + op.qubits[1] * rowHeight;
        parts.push(
          `<g class="gate-hit gate-swap" data-op="${index}"><line class="ctrl-line" x1="${x}" y1="${y1}" x2="${x}" y2="${y2}"/><text class="gate-text" x="${x}" y="${y1}" style="fill:#67e8f9">×</text><text class="gate-text" x="${x}" y="${y2}" style="fill:#67e8f9">×</text><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "gate" && op.kind === "cswap") {
        const [control, first, second] = op.qubits;
        const yc = top + control * rowHeight;
        const y1 = top + first * rowHeight;
        const y2 = top + second * rowHeight;
        parts.push(
          `<g class="gate-hit gate-ccx" data-op="${index}"><line class="ctrl-line" x1="${x}" y1="${Math.min(yc, y1, y2)}" x2="${x}" y2="${Math.max(yc, y1, y2)}"/><circle class="ctrl-dot" cx="${x}" cy="${yc}" r="4"/><text class="gate-text" x="${x}" y="${y1}" style="fill:#67e8f9">×</text><text class="gate-text" x="${x}" y="${y2}" style="fill:#67e8f9">×</text><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      if (op.type === "gate" && op.kind === "ccx") {
        const [c1, c2, target] = op.qubits;
        const yc1 = top + c1 * rowHeight;
        const yc2 = top + c2 * rowHeight;
        const yt = top + target * rowHeight;
        const topY = Math.min(yc1, yc2);
        const bottomY = Math.max(yc1, yc2);
        parts.push(
          `<g class="gate-hit gate-ccx" data-op="${index}"><line class="ctrl-line" x1="${x}" y1="${topY}" x2="${x}" y2="${yt}"/><circle class="ctrl-dot" cx="${x}" cy="${yc1}" r="4"/><circle class="ctrl-dot" cx="${x}" cy="${yc2}" r="4"/><circle class="target-ring" cx="${x}" cy="${yt}" r="12"/><line class="ctrl-line" x1="${x - 6}" y1="${yt}" x2="${x + 6}" y2="${yt}"/><line class="ctrl-line" x1="${x}" y1="${yt - 6}" x2="${x}" y2="${yt + 6}"/><title>${escapeHtml(opTitle(op))}</title></g>`
        );
        continue;
      }
      // Fallback for an unknown multi-qubit gate.
      const ys = op.qubits.map((q) => top + q * rowHeight);
      const minY = Math.min(...ys);
      const maxY = Math.max(...ys);
      parts.push(
        `<g class="gate-hit gate-cx" data-op="${index}"><line class="ctrl-line" x1="${x}" y1="${minY}" x2="${x}" y2="${maxY}"/><rect class="gate-box" x="${x - 18}" y="${minY - 14}" width="36" height="28" rx="5"/><text class="gate-text" x="${x}" y="${minY + 1}">${escapeHtml(shortLabel(op))}</text><title>${escapeHtml(opTitle(op))}</title></g>`
      );
    }

    for (const qubit of state.pending) {
      const col = state.pending.length > 0 ? Math.min(maxCol - 1, maxColumn() + 1) : 0;
      const x = left + col * columnWidth;
      const y = top + qubit * rowHeight;
      parts.push(
        `<circle cx="${x}" cy="${y}" r="16" fill="none" stroke="var(--accent)" stroke-width="1.2" stroke-dasharray="3 3"><animate attributeName="opacity" values="0.5;1;0.5" dur="1.4s" repeatCount="indefinite"/></circle>`
      );
    }
    svg.innerHTML = parts.join("");
    const empty = $("#circuit-empty");
    if (empty) empty.classList.toggle("hidden", state.model.ops.length > 0);
  }

  function updateToolHint() {
    const hint = $("#tool-hint");
    if (!hint) return;
    if (state.erase) {
      hint.textContent = "Erase mode: click a gate to remove it.";
      return;
    }
    if (!state.tool) {
      hint.textContent = "Pick a gate, then click a wire.";
      return;
    }
    const info = GATES[state.tool];
    if (!info) {
      hint.textContent = "Pick a gate, then click a wire.";
      return;
    }
    if (info.global) {
      hint.textContent = `${info.label}: click any wire to insert a barrier.`;
    } else if (info.arity === 1) {
      hint.textContent = `${info.label}: click a wire to place the gate.`;
    } else if (state.pending.length === 0) {
      hint.textContent = `${info.label}: click control / first wire (1 of ${info.arity}).`;
    } else {
      hint.textContent = `${info.label}: selected q[${state.pending.join("], q[")}] · click ${info.arity - state.pending.length} more.`;
    }
  }

  function renderPaletteSelection() {
    $$(".gate-btn").forEach((button) => {
      button.classList.toggle("selected", !state.erase && button.dataset.kind === state.tool);
    });
    const erase = $("#btn-erase");
    if (erase) erase.classList.toggle("active", state.erase);
    updateToolHint();
  }

  function renderSummary() {
    const summary = $("#circuit-summary");
    if (!summary) return;
    const gates = state.model.ops.filter((op) => op.type === "gate").length;
    const measures = state.model.ops.filter((op) => op.type === "measure").length;
    summary.textContent = `${state.model.ops.length} ops · ${gates} gates · ${measures} M`;
    const count = $("#qubit-count");
    if (count && document.activeElement !== count) count.value = String(state.model.numQubits);
  }

  function syncEditor(force = false) {
    const editor = $("#qasm-editor");
    if (!editor) return;
    if (force || !state.editorDirty) {
      editor.value = toQasm();
      state.editorDirty = false;
    }
  }

  function renderAll() {
    renderCircuit();
    renderPaletteSelection();
    renderSummary();
    syncEditor(false);
    renderNoiseSummary();
    if (state.result) {
      renderResult(state.result, state.selectedStep);
    } else {
      renderEmptyState();
    }
  }

  function renderEmptyState() {
    $("#stat-norm").textContent = "—";
    $("#stat-dim").textContent = "—";
    $("#stat-measured").textContent = "—";
    $("#amplitude-table").innerHTML = '<p class="empty-note">No state yet. Run the circuit.</p>';
    $("#probability-bars").innerHTML = "";
    $("#measurement-list").innerHTML = '<p class="empty-note">No measurement records.</p>';
    $("#step-range").max = "0";
    $("#step-range").value = "0";
    $("#step-label").textContent = "no trace";
    $("#histogram-list").innerHTML = '<p class="empty-note">Run with shots to populate.</p>';
    $("#histogram-meta").textContent = "—";
    $("#check-chip").textContent = "not run";
    $("#check-chip").className = "mini-chip";
    $("#diag-unitarity").textContent = "—";
    $("#diag-norm").textContent = "—";
    $("#diag-hash").textContent = "—";
    $("#diag-elapsed").textContent = "—";
    $("#diag-shots").textContent = "—";
    $("#diag-noise").textContent = "—";
    state.lastHistogram = null;
    clearCanvas();
  }

  function clearCanvas() {
    const canvas = $("#histogram-canvas");
    if (!canvas) return;
    const context = canvas.getContext("2d");
    if (context) context.clearRect(0, 0, canvas.width, canvas.height);
  }

  function basisBits(index, width) {
    let bits = "";
    for (let bit = width - 1; bit >= 0; bit -= 1) {
      bits += String((index >>> bit) & 1);
    }
    return bits;
  }

  function currentStateView(result, step) {
    const steps = result.steps || [];
    if (steps.length === 0 || step === null || step === undefined) {
      return {
        steps,
        index: steps.length,
        label: "final",
        norm: result.stats ? result.stats.state_norm : 1,
        probabilities: result.probabilities || [],
        amplitudes: result.amplitudes || null,
        measurement: null,
        operation: "final state",
      };
    }
    const index = Math.max(0, Math.min(Number(step), steps.length));
    if (index === 0) {
      const qubits = result.circuit ? Number(result.circuit.num_qubits) : 1;
      return {
        steps,
        index,
        label: "initial",
        norm: 1,
        probabilities: [{ index: 0, bits: "0".repeat(qubits), p: 1 }],
        amplitudes: null,
        measurement: null,
        operation: "initial |0…0⟩",
      };
    }
    const snapshot = steps[index - 1];
    let probabilities = snapshot.probabilities
      ? snapshot.probabilities.map((p, i) => ({
          index: i,
          bits: basisBits(i, result.circuit.num_qubits),
          p,
        }))
      : null;
    if (!probabilities && index === steps.length) probabilities = result.probabilities || [];
    return {
      steps,
      index,
      label: `step ${index}`,
      norm: snapshot.norm,
      probabilities: probabilities || [],
      amplitudes: snapshot.amplitudes || null,
      measurement: snapshot.measurement || null,
      operation: snapshot.operation || `step ${index}`,
      classical: snapshot.classical || [],
    };
  }

  function renderAmplitudes(view, qubits) {
    const table = $("#amplitude-table");
    const note = $("#amp-note");
    if (!table) return;
    if (note) note.textContent = view.label === "final" ? "final state" : view.label;
    const rows = [];
    if (view.amplitudes) {
      view.amplitudes.forEach((amplitude, index) => {
        const re = Number(amplitude[0]);
        const im = Number(amplitude[1]);
        const probability = re * re + im * im;
        rows.push({ index, re, im, magnitude: Math.sqrt(probability), p: probability });
      });
    } else if (view.probabilities) {
      for (const entry of view.probabilities) {
        rows.push({
          index: Number(entry.index),
          re: null,
          im: null,
          magnitude: Math.sqrt(Math.max(0, Number(entry.p) || 0)),
          p: Number(entry.p) || 0,
        });
      }
    }
    rows.sort((a, b) => b.p - a.p || a.index - b.index);
    const display = rows.filter((row) => row.p > 1e-12).slice(0, 28);
    if (display.length === 0) {
      table.innerHTML = '<p class="empty-note">No populated amplitudes.</p>';
      return;
    }
    display.sort((a, b) => a.index - b.index);
    const body = display
      .map(
        (row) => `<tr>
          <td>${basisBits(row.index, qubits)}</td>
          <td>${row.re === null ? "—" : formatNumber(row.re)}</td>
          <td>${row.im === null ? "—" : formatNumber(row.im)}</td>
          <td class="amp-mag">${formatNumber(row.magnitude)}</td>
          <td>${(row.p * 100).toFixed(3)}%</td>
        </tr>`
      )
      .join("");
    table.innerHTML = `<table class="amp-table"><thead><tr><th>basis</th><th>re</th><th>im</th><th>|amp|</th><th>p</th></tr></thead><tbody>${body}</tbody></table>`;
  }

  function renderProbabilityBars(view) {
    const container = $("#probability-bars");
    if (!container) return;
    const entries = (view.probabilities || [])
      .filter((entry) => Number(entry.p) > 1e-12)
      .slice(0, 12);
    if (entries.length === 0) {
      container.innerHTML = '<p class="empty-note">No probability mass.</p>';
      return;
    }
    container.innerHTML = entries
      .map(
        (entry) => `<div class="prob-row">
          <span class="prob-label">${escapeHtml(entry.bits || String(entry.index))}</span>
          <span class="prob-track"><span class="prob-fill" style="width:${Math.min(100, Math.max(0, Number(entry.p) * 100))}%"></span></span>
          <span class="prob-value">${(Number(entry.p) * 100).toFixed(2)}%</span>
        </div>`
      )
      .join("");
  }

  function renderMeasurements(view, allMeasurements) {
    const container = $("#measurement-list");
    if (!container) return;
    let measurements = [];
    if (view.measurement) {
      measurements = [view.measurement];
    } else if (view.index === view.steps.length) {
      measurements = allMeasurements || [];
    }
    if (measurements.length === 0) {
      container.innerHTML = '<p class="empty-note">No measurement records at this step.</p>';
      return;
    }
    container.innerHTML = measurements
      .map(
        (measurement) => `<div class="measurement-row">
          <span>q[${measurement.qubit}] → c</span>
          <span>p₁=${Number(measurement.probability_one).toFixed(3)}</span>
          <strong class="${Number(measurement.value) === 1 ? "badge-one" : ""}">${measurement.value}</strong>
        </div>`
      )
      .join("");
  }

  function renderStepControls(result, step) {
    const range = $("#step-range");
    const label = $("#step-label");
    const steps = result.steps || [];
    if (!range || !label) return;
    if (steps.length === 0) {
      range.max = "0";
      range.value = "0";
      label.textContent = "no trace";
      return;
    }
    range.max = String(steps.length);
    range.value = String(step === null ? steps.length : step);
    const view = currentStateView(result, step);
    label.textContent = view.index === 0
      ? "initial state"
      : `${view.index}/${steps.length} · ${view.operation}`;
    label.title = view.operation;
  }

  function renderResult(result, selectedStep = null) {
    const qubits = Math.max(1, Number(result.circuit ? result.circuit.num_qubits : 1));
    const view = currentStateView(result, selectedStep);
    $("#stat-norm").textContent = Number(view.norm).toFixed(9);
    $("#stat-dim").textContent = String(2 ** qubits);
    const measurements =
      view.measurement ? 1 : (result.measurements || []).length;
    $("#stat-measured").textContent = String(measurements);
    const chip = $("#state-step-chip");
    if (chip) chip.textContent = view.label === "final" ? "final" : view.label;
    renderAmplitudes(view, qubits);
    renderProbabilityBars(view);
    renderMeasurements(view, result.measurements || []);
    renderStepControls(result, selectedStep);
    renderDiagnostics(result);
    if (result.histogram) {
      state.lastHistogram = result.histogram;
      renderHistogramList(result.histogram);
      const meta = $("#histogram-meta");
      if (meta) {
        meta.textContent = `${result.histogram.total} shots · ${result.histogram.distinct} outcomes · ${result.histogram.width} bits`;
      }
      const tab = $('.tab[data-tab="histogram"]');
      if (tab && tab.classList.contains("active")) requestAnimationFrame(drawHistogram);
    }
  }

  function renderDiagnostics(result) {
    const stats = result.stats || {};
    $("#diag-unitarity").textContent =
      typeof stats.unitarity_max_error === "number"
        ? stats.unitarity_max_error.toExponential(2)
        : "—";
    $("#diag-norm").textContent =
      typeof stats.state_norm === "number" ? stats.state_norm.toFixed(12) : "—";
    $("#diag-hash").textContent = stats.trace_hash || "—";
    $("#diag-elapsed").textContent =
      typeof stats.elapsed_ms === "number" ? `${stats.elapsed_ms.toFixed(1)} ms` : "—";
    $("#diag-shots").textContent = result.shots != null ? String(result.shots) : "—";
    const noise = result.noise || {};
    $("#diag-noise").textContent = noise.events != null ? String(noise.events) : "0";
    const chip = $("#check-chip");
    if (chip) {
      const ok = stats.unitary !== false && Math.abs((stats.state_norm || 1) - 1) < 1e-8;
      chip.textContent = ok ? "invariants pass" : "check failed";
      chip.className = `mini-chip ${ok ? "ok" : "bad"}`;
    }
  }

  function renderHistogramList(histogram) {
    const list = $("#histogram-list");
    if (!list) return;
    const entries = [...(histogram.entries || [])];
    if (entries.length === 0) {
      list.innerHTML = '<p class="empty-note">No shot outcomes.</p>';
      return;
    }
    entries.sort((a, b) => b.count - a.count || String(a.key).localeCompare(String(b.key)));
    const display = entries.slice(0, 80);
    list.innerHTML = display
      .map(
        (entry) => `<div class="hist-row">
          <span class="hist-key">${entry.bits}</span>
          <span class="hist-count">${entry.count}</span>
          <span class="hist-p">${(Number(entry.p) * 100).toFixed(2)}%</span>
        </div>`
      )
      .join("");
  }

  function drawHistogram() {
    const histogram = state.lastHistogram;
    const canvas = $("#histogram-canvas");
    if (!canvas || !histogram) return;
    const parent = canvas.parentElement;
    const cssWidth = Math.max(280, parent ? parent.clientWidth - 18 : 380);
    const cssHeight = 300;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(cssWidth * dpr);
    canvas.height = Math.round(cssHeight * dpr);
    canvas.style.width = `${cssWidth}px`;
    canvas.style.height = `${cssHeight}px`;
    const context = canvas.getContext("2d");
    if (!context) return;
    context.setTransform(dpr, 0, 0, dpr, 0, 0);
    context.clearRect(0, 0, cssWidth, cssHeight);
    const entries = [...(histogram.entries || [])]
      .sort((a, b) => Number(a.key) - Number(b.key))
      .slice(0, 40);
    if (entries.length === 0) return;
    const margin = { left: 40, right: 14, top: 16, bottom: 52 };
    const plotWidth = cssWidth - margin.left - margin.right;
    const plotHeight = cssHeight - margin.top - margin.bottom;
    const maxCount = Math.max(...entries.map((entry) => entry.count), 1);
    const slot = plotWidth / entries.length;
    const barWidth = Math.max(3, Math.min(28, slot * 0.72));
    context.strokeStyle = "rgba(47, 74, 102, 0.7)";
    context.lineWidth = 1;
    for (let line = 0; line <= 4; line += 1) {
      const y = margin.top + (plotHeight * line) / 4;
      context.beginPath();
      context.moveTo(margin.left, y);
      context.lineTo(cssWidth - margin.right, y);
      context.stroke();
      context.fillStyle = "rgba(139, 161, 184, 0.7)";
      context.font = "10px ui-monospace, monospace";
      context.textAlign = "right";
      context.textBaseline = "middle";
      context.fillText(String(Math.round((maxCount * (4 - line)) / 4)), margin.left - 6, y);
    }
    entries.forEach((entry, index) => {
      const x = margin.left + slot * index + (slot - barWidth) / 2;
      const height = Math.max(1, (entry.count / maxCount) * plotHeight);
      const y = margin.top + plotHeight - height;
      const gradient = context.createLinearGradient(0, y, 0, y + height);
      gradient.addColorStop(0, "#5eead4");
      gradient.addColorStop(1, "#1d7fa6");
      context.fillStyle = gradient;
      context.fillRect(x, y, barWidth, height);
      context.fillStyle = "rgba(231, 238, 247, 0.9)";
      context.font = "9px ui-monospace, monospace";
      context.textAlign = "center";
      context.textBaseline = "bottom";
      if (entries.length <= 20) context.fillText(String(entry.count), x + barWidth / 2, y - 2);
      context.save();
      context.translate(x + barWidth / 2, margin.top + plotHeight + 8);
      context.rotate(-Math.PI / 3);
      context.fillStyle = "rgba(139, 161, 184, 0.9)";
      context.textAlign = "right";
      context.textBaseline = "middle";
      context.fillText(entry.bits, 0, 0);
      context.restore();
    });
    context.fillStyle = "rgba(139, 161, 184, 0.9)";
    context.font = "10px ui-monospace, monospace";
    context.textAlign = "left";
    context.textBaseline = "top";
    context.fillText(`${histogram.total} shots`, margin.left, 2);
  }

  function buildNoiseConfig() {
    const entries = [];
    for (const channel of NOISE_CHANNELS) {
      const config = state.noise[channel.id];
      if (!config || !config.enabled || config.p <= 0) continue;
      entries.push({
        channel: channel.id,
        probability: config.p,
      });
    }
    return entries;
  }

  function initNoiseRows() {
    const container = $("#noise-rows");
    if (!container) return;
    container.innerHTML = NOISE_CHANNELS.map((channel) => {
      const config = state.noise[channel.id];
      return `<div class="noise-row" data-channel="${channel.id}">
        <div class="noise-row-head">
          <label class="noise-name"><input type="checkbox" data-noise-toggle="${channel.id}" ${config.enabled ? "checked" : ""}> ${escapeHtml(channel.name)}</label>
          <span class="noise-prob" data-noise-value="${channel.id}">${(config.p * 100).toFixed(1)}%</span>
        </div>
        <div class="noise-desc">${escapeHtml(channel.desc)}</div>
        <input class="range" type="range" min="0" max="500" step="1" value="${Math.round(config.p * 1000)}" data-noise-range="${channel.id}" aria-label="${escapeHtml(channel.name)} probability">
      </div>`;
    }).join("");
    container.addEventListener("input", (event) => {
      const target = event.target;
      const channelId = target.dataset.noiseRange;
      if (channelId && state.noise[channelId]) {
        const value = Number(target.value) / 1000;
        state.noise[channelId].p = Math.max(0, Math.min(0.5, value));
        const label = container.querySelector(`[data-noise-value="${channelId}"]`);
        if (label) label.textContent = `${(state.noise[channelId].p * 100).toFixed(1)}%`;
        renderNoiseSummary();
        markResultStale();
      }
    });
    container.addEventListener("change", (event) => {
      const target = event.target;
      const channelId = target.dataset.noiseToggle;
      if (channelId && state.noise[channelId]) {
        state.noise[channelId].enabled = target.checked;
        renderNoiseSummary();
        markResultStale();
      }
    });
  }

  function renderNoiseSummary() {
    const count = NOISE_CHANNELS.filter((channel) => state.noise[channel.id].enabled).length;
    const label = $("#noise-enabled");
    if (label) label.textContent = String(count);
  }

  function markResultStale() {
    if (!state.result) return;
    const footer = $("#footer-status");
    if (footer) footer.textContent = "config changed — run again";
  }

  function handleSimulationResult(result) {
    stopPlayback();
    state.result = result;
    state.trace = result.steps || null;
    state.selectedStep = state.trace && state.trace.length ? state.trace.length : null;
    renderResult(result, state.selectedStep);
    setStatus("done", "ok");
    setProgress(100);
    if (state.trace && state.trace.length) {
      switchTab("state");
    }
  }

  async function runSimulation() {
    if (state.busy) return;
    stopPlayback();
    if (state.model.numQubits < 1) {
      toast("Add at least one qubit", "error");
      return;
    }
    const editor = $("#qasm-editor");
    if (state.editorDirty && editor) {
      const loaded = await loadQasm(editor.value, { announce: false });
      if (!loaded) return;
    }
    const shotsInput = $("#shots");
    const seedInput = $("#seed");
    const recordInput = $("#record-steps");
    const shots = Math.max(1, Math.min(100000, Number(shotsInput.value) || 1));
    const seed = Math.max(0, Number(seedInput.value) || 0);
    const trace = recordInput.checked;
    const qasm = toQasm();
    state.busy = true;
    setStatus("queued", "running");
    setProgress(4);
    $("#btn-run").disabled = true;
    $("#btn-optimize").disabled = true;
    try {
      const created = await api("/api/jobs", {
        method: "POST",
        body: {
          qasm,
          shots,
          seed,
          trace,
          max_steps: 128,
          noise: buildNoiseConfig(),
        },
      });
      const id = created.id;
      const source = new EventSource(
        `/api/events?id=${encodeURIComponent(id)}&token=${encodeURIComponent(state.token)}`
      );
      state.eventSource = source;
      let finished = false;
      const timeout = setTimeout(() => {
        if (!finished) {
          source.close();
          state.busy = false;
          $("#btn-run").disabled = false;
          $("#btn-optimize").disabled = false;
          setStatus("timeout", "error");
          toast("Simulation timed out", "error");
        }
      }, 45000);
      source.onmessage = (event) => {
        let payload;
        try {
          payload = JSON.parse(event.data);
        } catch {
          return;
        }
        if (payload.type === "progress") {
          const percent = Number(payload.percent) || 10;
          setStatus(`${payload.stage || "working"} ${percent}%`, "running");
          setProgress(percent);
        } else if (payload.type === "result") {
          finished = true;
          state.busy = false;
          clearTimeout(timeout);
          $("#btn-run").disabled = false;
          $("#btn-optimize").disabled = false;
          handleSimulationResult(payload.result);
          source.close();
          state.eventSource = null;
        } else if (payload.type === "error") {
          finished = true;
          state.busy = false;
          clearTimeout(timeout);
          $("#btn-run").disabled = false;
          $("#btn-optimize").disabled = false;
          setStatus("error", "error");
          toast(payload.error || "Simulation failed", "error");
          source.close();
          state.eventSource = null;
        } else if (payload.type === "done") {
          if (!finished) {
            state.busy = false;
            $("#btn-run").disabled = false;
            $("#btn-optimize").disabled = false;
            setStatus("done", "ok");
          }
          finished = true;
          clearTimeout(timeout);
          source.close();
          state.eventSource = null;
          setProgress(100);
        }
      };
      source.onerror = () => {
        if (!finished) {
          finished = true;
          state.busy = false;
          $("#btn-run").disabled = false;
          $("#btn-optimize").disabled = false;
          setStatus("stream error", "error");
          toast("SSE stream closed before a result arrived", "error");
          source.close();
          state.eventSource = null;
        }
      };
    } catch (error) {
      state.busy = false;
      $("#btn-run").disabled = false;
      $("#btn-optimize").disabled = false;
      setStatus("error", "error");
      toast(error.message, "error");
    }
  }

  function selectStep(value) {
    if (!state.result) return;
    const max = state.result.steps ? state.result.steps.length : 0;
    const step = Math.max(0, Math.min(max, Number(value) || 0));
    state.selectedStep = step;
    renderResult(state.result, step);
  }

  function stopPlayback() {
    state.playing = false;
    clearInterval(state.playTimer);
    state.playTimer = 0;
    const button = $("#btn-play");
    if (button) {
      button.textContent = "▶";
      button.classList.remove("active");
    }
  }

  function togglePlayback() {
    const steps = state.result && state.result.steps ? state.result.steps : [];
    if (steps.length === 0) {
      toast("Run with capture trace to play the inspector");
      return;
    }
    if (state.playing) {
      stopPlayback();
      return;
    }
    state.playing = true;
    const button = $("#btn-play");
    if (button) {
      button.textContent = "❚❚";
      button.classList.add("active");
    }
    if (state.selectedStep == null || state.selectedStep >= steps.length) {
      selectStep(0);
    }
    state.playTimer = setInterval(() => {
      if (!state.result || !state.result.steps) {
        stopPlayback();
        return;
      }
      const current = state.selectedStep == null ? 0 : state.selectedStep;
      if (current >= state.result.steps.length) {
        stopPlayback();
        return;
      }
      selectStep(current + 1);
      if (state.selectedStep >= state.result.steps.length) stopPlayback();
    }, 500);
  }

  function renderOptReport(payload) {
    const container = $("#opt-report");
    if (!container) return;
    const stats = payload.stats || {};
    const equivalence = payload.equivalence || {};
    const status = equivalence.status || "unsupported";
    const statusClass = status === "equivalent" ? "ok" : status === "not_equivalent" ? "bad" : "";
    container.innerHTML = `
      <div class="opt-line"><span>operations</span><strong>${stats.original_ops} → ${stats.optimized_ops}</strong></div>
      <div class="opt-line"><span>cancelled</span><strong>${stats.cancelled}</strong></div>
      <div class="opt-line"><span>commuted</span><strong>${stats.commuted}</strong></div>
      <div class="opt-line"><span>merged</span><strong>${stats.merged}</strong></div>
      <div class="opt-line"><span>equivalence</span><strong class="opt-status ${statusClass}">${escapeHtml(status)}</strong></div>
      ${equivalence.reason ? `<p class="empty-note">${escapeHtml(equivalence.reason)}</p>` : ""}
      ${typeof equivalence.max_error === "number" ? `<div class="opt-line"><span>max error</span><strong>${equivalence.max_error.toExponential(2)}</strong></div>` : ""}
    `;
  }

  async function optimizeCircuit() {
    if (state.busy) return;
    const qasm = state.editorDirty ? $("#qasm-editor").value : toQasm();
    setStatus("optimizing", "running");
    try {
      const payload = await api("/api/optimize", {
        method: "POST",
        body: { qasm, passes: 16, equiv_qubits: 8 },
      });
      renderOptReport(payload);
      if (payload.changed) {
        const editor = $("#qasm-editor");
        editor.value = payload.qasm;
        state.editorDirty = false;
        await loadQasm(payload.qasm, { announce: false });
        toast(
          `Optimized ${payload.stats.original_ops} → ${payload.stats.optimized_ops} operations · ${payload.equivalence.status}`,
          "ok"
        );
      } else {
        toast(`No rewrites found · equivalence ${payload.equivalence.status}`);
      }
      setStatus("ready", "ok");
      switchTab("diagnostics");
    } catch (error) {
      setStatus("error", "error");
      toast(error.message, "error");
    }
  }

  async function formatQasm() {
    const editor = $("#qasm-editor");
    try {
      const payload = await api("/api/format", {
        method: "POST",
        body: { qasm: editor.value },
      });
      editor.value = payload.qasm;
      state.editorDirty = false;
      toast("Canonical QASM written", "ok");
    } catch (error) {
      toast(error.message, "error");
    }
  }

  function downloadQasm() {
    const text = $("#qasm-editor").value;
    const blob = new Blob([text], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = "qubit-circuit.qasm";
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 2000);
    toast("QASM downloaded", "ok");
  }

  async function copyTraceHash() {
    const hash = $("#diag-hash").textContent;
    if (!hash || hash === "—") {
      toast("Run the circuit first");
      return;
    }
    try {
      await navigator.clipboard.writeText(hash);
      toast("Trace hash copied", "ok");
    } catch {
      toast(hash, "ok");
    }
  }

  async function copyQasm() {
    const editor = $("#qasm-editor");
    try {
      await navigator.clipboard.writeText(editor.value);
      toast("QASM copied", "ok");
    } catch {
      editor.select();
      document.execCommand("copy");
      toast("QASM copied", "ok");
    }
  }

  function resetViewForNewModel() {
    state.result = null;
    state.trace = null;
    state.selectedStep = null;
    renderEmptyState();
  }

  async function loadExample(id, announce = true) {
    const example = state.examples.find((entry) => entry.id === id);
    if (!example) return false;
    const select = $("#example-select");
    if (select) select.value = id;
    const ok = await loadQasm(example.qasm, { announce: false });
    if (ok && announce) toast(`${example.name} loaded`, "ok");
    return ok;
  }

  function bindPalette() {
    $$(".gate-btn").forEach((button) => {
      button.addEventListener("click", () => {
        const kind = button.dataset.kind;
        if (!GATES[kind]) return;
        state.erase = false;
        state.tool = state.tool === kind ? null : kind;
        state.pending = [];
        renderPaletteSelection();
        renderCircuit();
      });
    });
    $("#btn-erase").addEventListener("click", () => {
      state.erase = !state.erase;
      state.tool = null;
      state.pending = [];
      renderPaletteSelection();
      renderCircuit();
    });
    $("#btn-undo").addEventListener("click", undo);
    $("#btn-clear").addEventListener("click", clearCircuit);
    $("#qubit-count").addEventListener("change", (event) => setQubits(event.target.value));
    $("#param-angle").addEventListener("input", (event) => {
      state.parameter = event.target.value;
    });
  }

  function bindCircuit() {
    const svg = $("#circuit-svg");
    svg.addEventListener("click", (event) => {
      const cell = event.target.closest(".cell-hit");
      if (cell) {
        const column = Number(cell.dataset.column);
        const qubit = Number(cell.dataset.qubit);
        handleCellClick(qubit, column);
        return;
      }
      const gate = event.target.closest(".gate-hit");
      if (gate && state.erase) {
        removeOp(Number(gate.dataset.op));
      }
    });
    $("#btn-step-prev").addEventListener("click", () => {
      if (!state.result) return;
      const total = state.result.steps ? state.result.steps.length : 0;
      selectStep((state.selectedStep == null ? total : state.selectedStep) - 1);
    });
    $("#btn-step-next").addEventListener("click", () => {
      if (!state.result) return;
      selectStep((state.selectedStep == null ? 0 : state.selectedStep) + 1);
    });
    $("#btn-play").addEventListener("click", togglePlayback);
    $("#step-range").addEventListener("input", (event) => selectStep(event.target.value));
    $("#btn-run").addEventListener("click", runSimulation);
    $("#btn-optimize").addEventListener("click", optimizeCircuit);
    $("#record-steps").addEventListener("change", markResultStale);
    $("#shots").addEventListener("change", markResultStale);
    $("#seed").addEventListener("change", markResultStale);
  }

  function handleCellClick(qubit, column) {
    if (state.erase) return;
    if (!state.tool) {
      toast("Pick a gate in the palette first");
      return;
    }
    const info = GATES[state.tool];
    if (!info) return;
    if (state.tool === "measure") {
      addMeasure(qubit, column);
      return;
    }
    if (state.tool === "barrier") {
      addBarrier(column);
      return;
    }
    if (state.tool === "reset") {
      addReset(qubit, column);
      return;
    }
    if (info.arity === 1) {
      addGate(state.tool, [qubit], column);
      return;
    }
    if (state.pending.includes(qubit)) {
      toast(`q[${qubit}] is already selected for ${info.label}`, "error");
      return;
    }
    state.pending.push(qubit);
    if (state.pending.length === info.arity) {
      const qubits = [...state.pending];
      state.pending = [];
      addGate(state.tool, qubits, column);
    } else {
      updateToolHint();
      renderCircuit();
    }
  }

  function bindEditor() {
    const editor = $("#qasm-editor");
    editor.addEventListener("input", () => {
      state.editorDirty = true;
    });
    $("#btn-load-qasm").addEventListener("click", async () => {
      await loadQasm(editor.value, { announce: true });
    });
    $("#btn-format-qasm").addEventListener("click", formatQasm);
    $("#btn-copy-qasm").addEventListener("click", copyQasm);
    $("#btn-download-qasm").addEventListener("click", downloadQasm);
    $("#btn-copy-hash").addEventListener("click", copyTraceHash);
    $("#example-select").addEventListener("change", (event) => {
      loadExample(event.target.value, true);
    });
  }

  function bindKeyboard() {
    document.addEventListener("keydown", (event) => {
      const tag = document.activeElement && document.activeElement.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (event.key === "Escape") {
        state.tool = null;
        state.erase = false;
        state.pending = [];
        renderPaletteSelection();
        renderCircuit();
      } else if (event.key === "ArrowLeft" && state.result) {
        const total = state.result.steps ? state.result.steps.length : 0;
        selectStep((state.selectedStep == null ? total : state.selectedStep) - 1);
      } else if (event.key === "ArrowRight" && state.result) {
        selectStep((state.selectedStep == null ? 0 : state.selectedStep) + 1);
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "z") {
        event.preventDefault();
        undo();
      } else if (event.key === "?") {
        toast("Shortcuts: Esc clears the tool · ←/→ steps the trace · Cmd/Ctrl+Z undoes · ? shows this help");
      } else if (event.key === " ") {
        event.preventDefault();
        togglePlayback();
      }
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
        option.title = example.description || "";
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
    bindPalette();
    bindCircuit();
    bindEditor();
    bindKeyboard();
    initNoiseRows();
    renderNoiseSummary();
    try {
      const health = await api("/api/health");
      state.version = health.version || state.version;
      const versionLabel = $("#version-label");
      if (versionLabel) versionLabel.textContent = state.version;
      setStatus("ready", "ok");
    } catch (error) {
      setStatus("offline", "error");
      toast(error.message, "error");
      return;
    }
    await loadExamples();
    const preferred =
      state.examples.find((example) => example.id === "bell") || state.examples[0];
    if (preferred) {
      await loadExample(preferred.id, false);
    } else {
      renderAll();
    }
    document.documentElement.dataset.booted = "1";
  }

  window.QubitStudio = {
    state,
    api,
    toast,
    setStatus,
    switchTab,
    loadQasm,
    toQasm,
    renderAll,
    angleValue,
    runSimulation,
    optimizeCircuit,
  };
  boot();
})();

