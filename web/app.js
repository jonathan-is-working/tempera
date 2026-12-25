// The palette editor: framed panels driven by keyboard or mouse, next to a real Neovim.
// Colors always come from the Rust engine; the math here only paints the color map.
import { NvimScreen } from "/nvim.js";

const $ = (id) => document.getElementById(id);
const PANELS = ["palettes", "theme", "colors", "edit"];
const COLOR_NAMES = {
  canvas: "Background", ink: "Text", comment: "Comments", keyword: "Keywords", function: "Functions",
  string: "Strings", type: "Types", constant: "Constants", accent: "Cursor", special: "Macros",
};
const HARMONIES = {
  analogous: "Neighbors", "split-comp": "Split complement", triadic: "Triad",
  "warm-cool": "Warm and cool", "mono-accent": "One accent", tetradic: "Tetrad",
};
const HARMONY_TIPS = {
  analogous: "Color mix: similar and calm.",
  "split-comp": "Color mix: one against two opposites.",
  triadic: "Color mix: three very different colors.",
  "warm-cool": "Color mix: oranges against blues.",
  "mono-accent": "Color mix: one color, plus one that pops.",
  tetradic: "Color mix: four colors, very varied.",
};
const COLOR_TIPS = {
  canvas: "The color behind the code.",
  ink: "Normal text, like variable names.",
  comment: "Notes in the code. Quiet on purpose.",
  keyword: "Words like if, let and return.",
  function: "Function names.",
  string: "Text between quotes.",
  type: "Type names, like bool or f64.",
  constant: "Numbers, true and false.",
  accent: "The cursor, search match and titles.",
  special: "Macros, imports and special characters.",
};
const CSS_COLORS = ["bg", "bg_dim", "bg_float", "bg_highlight", "bg_selection", "border", "fg", "fg_muted", "accent", "on_accent", "warn"];
// Background, text and comments stop being usable with more chroma than this.
const NEUTRAL_MAX_CHROMA = 0.05;
const MAP_MAX_CHROMA = 0.22;

let theme = null;
let cards = [];
let role = "keyword";
let nvim = null;

// ── Requests ─────────────────────────────────────────────────────────────────
async function post(path, body = {}, headers = { "Content-Type": "application/json" }) {
  const raw = body instanceof Blob ? body : JSON.stringify(body);
  const res = await fetch(path, { method: "POST", headers, body: raw });
  const data = await res.json();
  if (!res.ok && !data.conflict) throw new Error(data.error);
  return data;
}

let messageTimer;
function say(text) {
  $("message").textContent = text;
  clearTimeout(messageTimer);
  messageTimer = setTimeout(() => { $("message").textContent = ""; }, 4000);
}

function guard(task) {
  return async (...args) => {
    try {
      return await task(...args);
    } catch (err) {
      say(err.message || "Something went wrong");
    }
  };
}

// Requests run one after the other, so a late reply can never undo a newer change.
let chain = Promise.resolve();
const inOrder = (task) => (chain = chain.then(guard(task)));

const act = (action) => {
  commitEdit();
  return inOrder(async () => show(await post("/api/action", action)));
};

// A slider previews every move, then records a single undo step once it rests.
let latest = null;
let waiting = false;
let uncommitted = null;
let restTimer;

function edit(action) {
  if (uncommitted && (uncommitted.type !== action.type || uncommitted.role !== action.role)) commitEdit();
  uncommitted = action;
  latest = action;
  clearTimeout(restTimer);
  restTimer = setTimeout(commitEdit, 500);
  applyLocally(action);
  render();
  if (waiting) return;
  waiting = true;
  inOrder(async () => {
    waiting = false;
    const sent = latest;
    const reply = await post("/api/action", { ...sent, commit: false });
    show(reply, latest !== sent || waiting);
  });
}

function commitEdit() {
  clearTimeout(restTimer);
  if (!uncommitted) return;
  const action = { ...uncommitted, commit: true };
  uncommitted = null;
  inOrder(async () => show(await post("/api/action", action), waiting));
}

function applyLocally(action) {
  if (action.type === "set_dials") {
    const { chroma, contrast, warmth } = action;
    Object.assign(theme, { chroma, contrast, warmth });
  } else {
    const { l, c, h } = action;
    Object.assign(theme.tokens.find((t) => t.id === action.role), { l, c, h });
  }
}

function show(next, keepLocal = false) {
  theme = next;
  if (keepLocal && latest) applyLocally(latest);
  render();
}

const loadCards = () => inOrder(async () => {
  cards = await post("/api/variations");
  render();
});

// ── Rows ─────────────────────────────────────────────────────────────────────
function el(tag, className = "", ...children) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (tag === "button") node.type = "button";
  node.append(...children);
  return node;
}

const tips = new WeakMap();
/** Explains an element after a short hover. `text` may be a function. */
function explain(node, text) {
  tips.set(node, text);
  return node;
}

const rowsOf = (panel) => $(`panel-${panel}`).querySelector(".rows");
const current = () => theme.tokens.find((t) => t.id === role);
const clamp = (v, low, high) => Math.min(high, Math.max(low, v));
const percent = (v) => `${Math.round(v * 100)}%`;

/** A row with a slider. `spec` gives get, set, min, max, step, text and an optional paint. */
function sliderRow(label, spec) {
  const fill = el("span", "fill");
  const mark = el("span", "mark");
  const track = el("span", spec.paint ? "slider painted" : "slider", ...(spec.paint ? [mark] : [fill, mark]));
  const value = el("span", "value");
  const row = el("div", "row setting", el("span", "", label), track, value);
  row.setAttribute("role", "slider");
  row.setAttribute("aria-label", label);

  const set = (v) => spec.set(clamp(v, spec.min, spec.max()));
  row.change = (steps) => {
    const v = spec.get() + steps * spec.step;
    if (spec.wrap) spec.set((v + 360) % 360);
    else set(v);
  };
  const drag = (ev) => {
    const box = track.getBoundingClientRect();
    set(spec.min + clamp((ev.clientX - box.left) / box.width, 0, 1) * (spec.max() - spec.min));
  };
  track.addEventListener("pointerdown", (ev) => { track.setPointerCapture(ev.pointerId); drag(ev); });
  track.addEventListener("pointermove", (ev) => { if (track.hasPointerCapture(ev.pointerId)) drag(ev); });

  row.render = () => {
    const v = spec.get();
    const share = clamp((v - spec.min) / (spec.max() - spec.min), 0, 1);
    mark.style.left = `calc(${share} * (100% - 1ch))`;
    fill.style.width = `${share * 100}%`;
    value.textContent = spec.text(v);
    row.setAttribute("aria-valuemin", spec.min);
    row.setAttribute("aria-valuemax", spec.max());
    row.setAttribute("aria-valuenow", v);
    row.setAttribute("aria-valuetext", spec.text(v));
    if (spec.paint) track.style.setProperty("--paint", spec.paint());
  };
  return row;
}

/** A row that steps through named options. */
function choiceRow(label, options, get, set) {
  const text = el("span");
  const before = el("button", "", "‹");
  const after = el("button", "", "›");
  const row = el("div", "row setting", el("span", "", label), el("span", "choice", before, text, after));
  row.setAttribute("role", "group");
  row.change = (steps) => {
    const keys = Object.keys(options);
    const next = (keys.indexOf(get()) + Math.sign(steps) + keys.length) % keys.length;
    set(keys[next]);
  };
  before.tabIndex = after.tabIndex = -1;
  before.setAttribute("aria-label", `Previous ${label}`);
  after.setAttribute("aria-label", `Next ${label}`);
  before.addEventListener("click", () => row.change(-1));
  after.addEventListener("click", () => row.change(1));
  row.enter = () => row.change(1);
  row.render = () => {
    text.textContent = options[get()];
    row.setAttribute("aria-label", `${label}: ${options[get()]}`);
  };
  return row;
}

function dial(key, min) {
  return {
    min, max: () => 1, step: 0.02, get: () => theme[key], text: percent,
    set: (v) => edit({ type: "set_dials", chroma: theme.chroma, contrast: theme.contrast, warmth: theme.warmth, [key]: v }),
  };
}

const editColor = (change) => {
  const { l, c, h } = current();
  edit({ type: "set_token_oklch", role, l, c, h, ...change });
};
const maxChroma = (t) => (t.chromatic ? Math.max(0.04, t.max_c) : NEUTRAL_MAX_CHROMA);
// Very dark and very light colors are painted at a mid lightness, or every hue would look alike.
const paintLight = (t) => clamp(t.l, 0.5, 0.8);
const cells = (count, color) =>
  `linear-gradient(to right, ${Array.from({ length: count }, (_, i) =>
    `${color(i / (count - 1))} ${(i / count) * 100}% ${((i + 1) / count) * 100}%`).join(", ")})`;

function buildRows() {
  rowsOf("theme").append(
    explain(choiceRow("Mode", { dark: "Dark", light: "Light" }, () => theme.polarity, toggleMode),
      "Dark or light background."),
    explain(choiceRow("Harmony", HARMONIES, () => theme.strategy, async (strategy) => {
      await act({ type: "set_harmony", strategy });
      loadCards();
    }), () => HARMONY_TIPS[theme.strategy]),
    explain(sliderRow("Color", dial("chroma", 0.05)),
      "Greyer or more vivid."),
    explain(sliderRow("Contrast", dial("contrast", 0.05)),
      "Softer or easier to read."),
    explain(sliderRow("Warmth", dial("warmth", -1)),
      "Bluish or yellowish background."),
  );

  for (const token of theme.tokens) {
    const chip = el("i");
    const hex = el("span", "muted");
    const flag = el("span", "warn");
    const lock = el("button", "muted");
    lock.tabIndex = -1;
    const row = el("div", "row color", chip, el("span", "name", COLOR_NAMES[token.id]), hex, flag, lock);
    explain(row, COLOR_TIPS[token.id]);
    explain(flag, "Hard to read. Press a to fix it.");
    explain(lock, "A locked color never changes on its own.");
    row.setAttribute("role", "option");
    row.dataset.role = token.id;
    row.toggle = () => act({ type: "toggle_lock", role: token.id });
    row.enter = () => focusPanel("edit");
    lock.addEventListener("click", row.toggle);
    row.addEventListener("focus", () => { role = token.id; render(); });
    row.render = () => {
      const t = theme.tokens.find((x) => x.id === token.id);
      chip.style.background = t.hex;
      hex.textContent = t.hex;
      flag.textContent = isReadable(t) ? "" : "faint";
      lock.textContent = t.locked ? "locked" : role === t.id ? "lock" : "";
      lock.setAttribute("aria-label", `${t.locked ? "Unlock" : "Lock"} ${COLOR_NAMES[t.id]}`);
      row.setAttribute("aria-selected", String(role === t.id));
    };
    rowsOf("colors").append(row);
  }

  const hexInput = el("input");
  hexInput.id = "hex";
  hexInput.maxLength = 7;
  hexInput.spellcheck = false;
  hexInput.setAttribute("aria-label", "Hex value");
  const setHex = () => {
    if (hexInput.value !== current().hex) act({ type: "set_token_hex", role, hex: hexInput.value });
  };
  hexInput.addEventListener("change", setHex);
  hexInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" || ev.key === "Escape") {
      if (ev.key === "Escape") hexInput.value = current().hex;
      hexRow.focus();
    }
    ev.stopPropagation();
  });
  const copy = el("button", "", "copy");
  copy.addEventListener("click", copyHex);
  const hexRow = el("div", "row hex", el("span", "", "Hex"), el("span", "", hexInput, copy));
  hexRow.enter = () => hexInput.select();
  hexRow.setAttribute("role", "group");
  hexRow.setAttribute("aria-label", "Hex value, press Enter to type");
  hexRow.render = () => { if (document.activeElement !== hexInput) hexInput.value = current().hex; };

  const verdict = el("span");
  const fix = el("button", "", "fix");
  fix.addEventListener("click", fixContrast);
  const readRow = el("div", "row hex", el("span", "", "Reading"), el("span", "", verdict, fix));
  readRow.enter = fixContrast;
  readRow.setAttribute("role", "group");
  readRow.setAttribute("aria-label", "Readability, press Enter to fix");
  readRow.render = () => {
    const t = current();
    const ok = isReadable(t);
    verdict.className = ok ? "muted" : "warn";
    verdict.textContent = t.id === "canvas" ? "sets the background"
      : `${ok ? "easy" : "hard"}, contrast ${Math.round(t.apca_lc)} of ${Math.round(t.target_lc)}`;
    fix.hidden = ok;
  };

  explain(copy, "Copies this color code.");
  explain(hexRow, "The color code. Click to type your own.");
  explain(fix, "Makes this color easy to read.");
  explain(readRow, () => (role === "canvas"
    ? "The other colors are compared to this one."
    : "Easy to read? Your score, then the goal."));

  rowsOf("edit").append(
    explain(sliderRow("Hue", {
      min: 0, max: () => 359, step: 3, wrap: true, get: () => current().h, text: (v) => `${Math.round(v)}°`,
      set: (h) => editColor({ h }),
      paint: () => cells(24, (x) => `oklch(${paintLight(current())} ${current().chromatic ? 0.12 : 0.05} ${x * 359})`),
    }), "Red, yellow, green, blue..."),
    explain(sliderRow("Intensity", {
      min: 0, max: () => maxChroma(current()), step: 0.004, get: () => current().c,
      text: (v) => percent(v / maxChroma(current())), set: (c) => editColor({ c }),
      paint: () => cells(24, (x) => `oklch(${paintLight(current())} ${x * maxChroma(current())} ${current().h})`),
    }), "From grey to vivid."),
    explain(sliderRow("Lightness", {
      min: 0.05, max: () => 0.99, step: 0.01, get: () => current().l, text: percent,
      set: (l) => editColor({ l }),
      paint: () => cells(24, (x) => `oklch(${0.05 + x * 0.94} ${current().c} ${current().h})`),
    }), "From dark to bright."),
    hexRow,
    readRow,
  );
}

const isReadable = (t) => t.id === "canvas" || t.apca_lc >= t.target_lc - 8;

const isCurrent = (card) =>
  card.derived.bg === theme.derived.bg && card.swatches.every((c, i) => c === theme.tokens[i + 1].hex);

function renderPalettes() {
  const list = rowsOf("palettes");
  if (list.cards !== cards) {
    list.cards = cards;
    const hadFocus = list.contains(document.activeElement);
    list.replaceChildren(...cards.map((card, index) => {
      const blocks = el("span", "blocks", ...card.swatches.slice(2).map((color) => {
        const block = el("i");
        block.style.background = color;
        return block;
      }));
      blocks.style.background = card.derived.bg;
      const mark = el("span");
      const row = el("div", "row palette", mark, el("span", "name", card.name), blocks);
      explain(row, () => (isCurrent(card)
        ? "In use now."
        : "Click to use it."));
      row.setAttribute("role", "option");
      row.enter = () => {
        commitEdit();
        return inOrder(async () => show(await post("/api/adopt-variation", { index })));
      };
      row.addEventListener("click", row.enter);
      row.render = () => {
        mark.textContent = isCurrent(card) ? "●" : " ";
        row.setAttribute("aria-selected", String(isCurrent(card)));
      };
      return row;
    }));
    if (hadFocus) list.firstChild?.focus();
  }
}

function render() {
  const root = document.documentElement.style;
  for (const name of CSS_COLORS) root.setProperty(`--${name.replaceAll("_", "-")}`, theme.derived[name]);
  root.colorScheme = theme.polarity;
  if (!rowsOf("theme").children.length) buildRows();
  renderPalettes();
  for (const panel of PANELS) {
    const rows = [...rowsOf(panel).children];
    for (const row of rows) row.render();
    // One Tab stop per panel; arrows move inside it.
    const active = rows.find((r) => r === rowsOf(panel).active)
      ?? rows.find((r) => r.getAttribute("aria-selected") === "true") ?? rows[0];
    for (const row of rows) row.tabIndex = row === active ? 0 : -1;
  }
  $("theme-name").textContent = theme.name;
  $("edit-name").textContent = COLOR_NAMES[role].toLowerCase();
  document.querySelector('[data-do="undo"]').disabled = !theme.can_undo;
  document.querySelector('[data-do="redo"]').disabled = !theme.can_redo;
  document.querySelector('[data-do="unlock"]').hidden = !theme.tokens.some((t) => t.locked);
  document.querySelector('[data-do="forget"]').hidden = !theme.image_mood;
  drawMap();
}

// ── Color map: hue across, intensity up, in character cells ──────────────────
const CELL_W = 8;
const CELL_H = 11;
const map = $("picker");
const mapCanvas = map.querySelector("canvas");
const mapTop = () => (current().chromatic ? MAP_MAX_CHROMA : NEUTRAL_MAX_CHROMA);

function inGamut(L, C, H) {
  const a = C * Math.cos((H * Math.PI) / 180);
  const b = C * Math.sin((H * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ].every((v) => v >= -0.002 && v <= 1.002);
}

function drawMap() {
  const cols = Math.floor(map.clientWidth / CELL_W);
  const rows = Math.floor(map.clientHeight / CELL_H);
  if (!theme || cols < 2 || rows < 2) return;
  const dpr = window.devicePixelRatio || 1;
  const width = cols * CELL_W;
  const height = rows * CELL_H;
  mapCanvas.width = width * dpr;
  mapCanvas.height = height * dpr;
  mapCanvas.style.width = `${width}px`;
  mapCanvas.style.height = `${height}px`;
  const ctx = mapCanvas.getContext("2d");
  ctx.scale(dpr, dpr);

  const selected = current();
  const light = paintLight(selected);
  for (let y = 0; y < rows; y++) {
    const c = (1 - y / (rows - 1)) * mapTop();
    for (let x = 0; x < cols; x++) {
      const h = (x / cols) * 360;
      if (inGamut(light, c, h)) {
        ctx.fillStyle = `oklch(${light} ${c} ${h})`;
        ctx.fillRect(x * CELL_W, y * CELL_H, CELL_W, CELL_H);
      } else {
        ctx.fillStyle = theme.derived.border;
        ctx.fillRect(x * CELL_W + 3, y * CELL_H + 5, 1, 1);
      }
    }
  }

  const place = (t) => [
    clamp(Math.floor((t.h / 360) * cols), 0, cols - 1) * CELL_W,
    clamp(Math.round((1 - t.c / mapTop()) * (rows - 1)), 0, rows - 1) * CELL_H,
  ];
  for (const t of theme.tokens) {
    if (t === selected || t.chromatic !== selected.chromatic) continue;
    const [x, y] = place(t);
    ctx.fillStyle = theme.derived.bg;
    ctx.fillRect(x, y, CELL_W, CELL_H);
    ctx.fillStyle = t.hex;
    ctx.fillRect(x + 1, y + 1, CELL_W - 2, CELL_H - 2);
  }
  // Kept 5px inside, so the frame is whole even at the edges.
  const [cellX, cellY] = place(selected);
  const x = clamp(cellX, 5, width - CELL_W - 5);
  const y = clamp(cellY, 5, height - CELL_H - 5);
  ctx.fillStyle = theme.derived.bg;
  ctx.fillRect(x - 5, y - 5, CELL_W + 10, CELL_H + 10);
  ctx.fillStyle = theme.derived.fg;
  ctx.fillRect(x - 3, y - 3, CELL_W + 6, CELL_H + 6);
  ctx.fillStyle = selected.hex;
  ctx.fillRect(x - 1, y - 1, CELL_W + 2, CELL_H + 2);
}

function pickFromMap(ev) {
  const box = mapCanvas.getBoundingClientRect();
  editColor({
    h: clamp((ev.clientX - box.left) / box.width, 0, 0.999) * 360,
    c: Math.min((1 - clamp((ev.clientY - box.top) / box.height, 0, 1)) * mapTop(), maxChroma(current())),
  });
}
map.addEventListener("pointerdown", (ev) => {
  ev.preventDefault();
  map.setPointerCapture(ev.pointerId);
  rowsOf("edit").firstChild.focus();
  pickFromMap(ev);
});
map.addEventListener("pointermove", (ev) => { if (map.hasPointerCapture(ev.pointerId)) pickFromMap(ev); });
new ResizeObserver(drawMap).observe(map);

// ── Actions ──────────────────────────────────────────────────────────────────
async function toggleMode() {
  await act({ type: "toggle_polarity" });
  loadCards();
}

function fixContrast() {
  if (role !== "canvas") act({ type: "auto_contrast", role });
}

const copyHex = guard(async () => {
  await navigator.clipboard.writeText(current().hex);
  say(`Copied ${current().hex}`);
});

const useImage = (file) => {
  commitEdit();
  inOrder(async () => {
    say("Reading the image");
    show(await post("/api/image", file, { "X-Filename": file.name.replace(/[^\x20-\x7e]/g, "_") }));
    say(`Colors taken from ${file.name}`);
  });
  loadCards();
};

const ACTIONS = {
  undo: () => act({ type: "undo" }),
  redo: () => act({ type: "redo" }),
  more: () => { commitEdit(); loadCards(); },
  roll: () => {
    commitEdit();
    inOrder(async () => show(await post("/api/roll")));
    loadCards();
  },
  forget: async () => { await act({ type: "clear_image" }); loadCards(); },
  mode: toggleMode,
  unlock: () => act({ type: "unlock_all" }),
  lock: () => act({ type: "toggle_lock", role }),
  fix: fixContrast,
  copy: copyHex,
  image: () => $("image-file").click(),
  save: openSave,
  help: () => $("help-dialog").showModal(),
  nvim: () => nvim?.focus(),
};

document.addEventListener("click", (ev) => {
  const action = ev.target.closest("[data-do]")?.dataset.do;
  if (action) ACTIONS[action]();
  if (ev.target.closest("[data-close]")) ev.target.closest("dialog").close();
});

$("image-file").addEventListener("change", () => {
  const [file] = $("image-file").files;
  $("image-file").value = "";
  if (file) useImage(file);
});
document.addEventListener("dragover", (ev) => ev.preventDefault());
document.addEventListener("drop", (ev) => {
  ev.preventDefault();
  const file = [...ev.dataTransfer.files].find((f) => f.type.startsWith("image/"));
  if (file) useImage(file);
});

// ── Keyboard ─────────────────────────────────────────────────────────────────
const KEYS = {
  u: "undo", r: "more", d: "mode", " ": "roll", x: "lock", a: "fix", y: "copy", i: "image", s: "save", "?": "help", 5: "nvim",
};
let lastRow = null;

function focusPanel(panel) {
  rowsOf(panel).querySelector('.row[tabindex="0"]')?.focus();
}

document.addEventListener("focusin", (ev) => {
  const row = ev.target.closest(".row");
  if (row) {
    lastRow = row;
    row.parentNode.active = row;
    for (const other of row.parentNode.children) other.tabIndex = other === row ? 0 : -1;
  }
  renderKeybar();
});

document.addEventListener("pointerdown", (ev) => {
  if (!ev.target.closest("button, input")) ev.target.closest(".row")?.focus();
});

document.addEventListener("keydown", (ev) => {
  if (ev.target === $("keys") || ev.target.tagName === "INPUT" || document.querySelector("dialog[open]")) return;
  if (ev.ctrlKey && ev.key === "r") {
    ev.preventDefault();
    ACTIONS.redo();
    return;
  }
  if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
  // A focused button keeps its own Enter and Space, but holding the key acts only once.
  if (ev.target.tagName === "BUTTON" && (ev.key === "Enter" || ev.key === " ")) {
    if (ev.repeat) ev.preventDefault();
    return;
  }

  const row = document.activeElement.closest?.(".row");
  const steps = ev.shiftKey ? 5 : 1;
  const key = ev.key.length === 1 && ev.key !== "?" ? ev.key.toLowerCase() : ev.key;
  const move = { j: 1, ArrowDown: 1, k: -1, ArrowUp: -1 }[key];
  const change = { l: steps, ArrowRight: steps, h: -steps, ArrowLeft: -steps }[key];

  if (move) {
    if (row) (move > 0 ? row.nextElementSibling : row.previousElementSibling)?.focus();
    else focusPanel("palettes");
  } else if (change) row?.change?.(change);
  else if (key === "Enter") { if (!ev.repeat) row?.enter?.(); }
  else if (PANELS[key - 1]) focusPanel(PANELS[key - 1]);
  // Holding a key runs its action once. Only moving and changing a value repeat.
  else if (KEYS[key]) { if (!ev.repeat) ACTIONS[KEYS[key]](); }
  else return;
  ev.preventDefault();
});

const HELP = [
  ["1 to 5, Tab", "Go to a panel"], ["j k, arrows", "Move"], ["h l, arrows", "Change a value"],
  ["Shift + h l", "Change it faster"], ["Enter", "Use, open or edit"], ["r", "New palettes, locked colors stay"],
  ["d", "Dark or light"], ["Space", "Roll a whole new theme"], ["x", "Lock or unlock the color"], ["a", "Make the color readable"],
  ["y", "Copy its hex value"], ["u, Ctrl r", "Undo, redo"], ["i", "Take colors from an image"], ["s", "Save"],
  ["Shift Esc", "Leave Neovim"],
];
for (const [keys, text] of HELP) $("help").append(el("dt", "", keys), el("dd", "", text));

const KEY_TIPS = {
  "j k": "Up and down. Arrow keys work too.",
  "h l": "Less or more. Add Shift to go faster.",
  enter: "Uses the selected line.",
  r: "Shows three new palettes.",
  d: "Dark or light background.",
  x: "Keeps this color when the rest changes.",
  a: "Makes this color easy to read.",
  y: "Copies this color code.",
  "1 to 4": "Jumps to that panel.",
  5: "Type in Neovim.",
  "?": "Shows every shortcut.",
  "space e": "Shows or hides the files.",
  "space f": "Finds a file.",
  "H L": "Previous or next file.",
  K: "Explains the word under the cursor. Try glaze.",
  "space w": "Use instead of Ctrl+W, which closes the tab.",
  "shift esc": "Back to the panels.",
};

const HINTS = {
  palettes: [["j k", "move"], ["enter", "use"], ["r", "new ones", "more"]],
  theme: [["j k", "move"], ["h l", "change"], ["d", "dark or light", "mode"]],
  colors: [["j k", "move"], ["enter", "edit"], ["x", "lock", "lock"], ["y", "copy", "copy"]],
  edit: [["j k", "move"], ["h l", "change"], ["a", "make readable", "fix"], ["y", "copy", "copy"]],
  nvim: [["space e", "files"], ["space f", "find"], ["H L", "buffers"], ["K", "hover"], ["space w", "windows"], ["shift esc", "back to the editor"]],
};

function renderKeybar() {
  const panel = document.activeElement.closest?.(".panel")?.id.replace("panel-", "");
  const hints = HINTS[panel] ?? [["1 to 4", "edit the theme"], ["5", "use Neovim", "nvim"]];
  const items = hints.map(([keys, text, action]) => {
    const item = el(action ? "button" : "span", "", el("kbd", "", keys), text);
    if (action) item.dataset.do = action;
    return explain(item, KEY_TIPS[keys]);
  });
  // In Neovim, ? searches backwards, so there the full list opens with a click only.
  const help = el("button", "end", ...(panel === "nvim" ? [] : [el("kbd", "", "?")]), "all keys");
  help.dataset.do = "help";
  items.push(explain(help, KEY_TIPS["?"]));
  $("keybar").replaceChildren(...items);
}
// Keep focus on the row while its key hint is clicked.
$("keybar").addEventListener("pointerdown", (ev) => ev.preventDefault());

// ── Explanations ─────────────────────────────────────────────────────────────
// Long enough not to flash while the pointer crosses the page, short enough to feel immediate.
const HOVER_DELAY = 400;
// Right after one explanation, the next one shows at once, so a panel can be read by sliding over it.
const WARM_TIME = 300;
let hiddenAt = -Infinity;
let tipTarget = null;
let tipTimer;

function findTip(node) {
  for (let el = node; el instanceof Element; el = el.parentElement) {
    const text = tips.get(el) ?? el.dataset.tip;
    if (text) return [el, text];
  }
  return [null, null];
}

function hideTip() {
  clearTimeout(tipTimer);
  if (!$("tip").matches(":popover-open")) return;
  $("tip").hidePopover();
  hiddenAt = performance.now();
}

function showTip(target, text, pointerX) {
  if (!target.isConnected) return;
  const tip = $("tip");
  tip.textContent = typeof text === "function" ? text() : text;
  tip.showPopover();
  const at = target.getBoundingClientRect();
  const { width, height } = tip.getBoundingClientRect();
  const below = at.bottom + 4;
  const above = at.top - height - 4;
  const top = below + height <= innerHeight - 8 ? below : above;
  tip.style.left = `${clamp(pointerX - 16, 8, Math.max(8, innerWidth - width - 8))}px`;
  tip.style.top = `${Math.max(8, top)}px`;
}

let pointerX = 0;
document.addEventListener("pointermove", (ev) => { pointerX = ev.clientX; }, { passive: true });
document.addEventListener("pointerover", (ev) => {
  const [target, text] = findTip(ev.target);
  if (target === tipTarget) return;
  hideTip();
  tipTarget = target;
  if (target && ev.pointerType !== "touch" && !ev.buttons) {
    const warm = performance.now() - hiddenAt < WARM_TIME;
    tipTimer = setTimeout(() => showTip(target, text, pointerX), warm ? 0 : HOVER_DELAY);
  }
});
document.documentElement.addEventListener("pointerleave", () => { hideTip(); tipTarget = null; });
// Acting on something means it no longer needs explaining.
for (const type of ["pointerdown", "keydown", "wheel"]) {
  document.addEventListener(type, () => { hideTip(); hiddenAt = -Infinity; }, { capture: true, passive: true });
}

// ── Saving ───────────────────────────────────────────────────────────────────
function clearSaveResult(text = "") {
  $("save-result").textContent = text;
  $("save-main").hidden = false;
  $("save-copy").hidden = $("save-replace").hidden = true;
}

function openSave() {
  commitEdit();
  $("name").value = theme.name;
  clearSaveResult("Saved as a single Lua file in your Neovim colors folder.");
  $("save-dialog").showModal();
  $("name").select();
}

const save = (options = {}) => inOrder(async () => {
  const reply = await post("/api/export", { name: $("name").value, ...options });
  if (reply.conflict) {
    clearSaveResult("You already have a theme with this name.");
    $("save-main").hidden = true;
    $("save-copy").textContent = `Save as ${reply.suggested_name}`;
    $("save-copy").hidden = $("save-replace").hidden = false;
    return;
  }
  show(reply.state);
  $("name").value = reply.name;
  clearSaveResult(`Saved. In your Neovim, run ${reply.command}`);
  $("save-main").hidden = true;
});

$("name").addEventListener("input", () => clearSaveResult());
$("save-form").addEventListener("submit", (ev) => {
  ev.preventDefault();
  if (!$("save-main").hidden) save();
});
$("save-copy").addEventListener("click", () => save({ unique: true }));
$("save-replace").addEventListener("click", () => save({ force: true }));
$("download").addEventListener("click", async () => {
  await act({ type: "set_name", name: $("name").value });
  const link = el("a");
  link.href = URL.createObjectURL(new Blob([theme.lua], { type: "text/x-lua" }));
  link.download = `${theme.name}.lua`;
  link.click();
  URL.revokeObjectURL(link.href);
});

// ── Neovim ───────────────────────────────────────────────────────────────────
function showNotice(text, action) {
  $("notice-text").textContent = text;
  $("notice-action").hidden = !action;
  $("notice-action").textContent = action ?? "";
  $("notice").hidden = false;
}

async function startNvim() {
  const token = document.querySelector('meta[name="tempera-token"]').content;
  if (!token) {
    showNotice("The live preview needs Neovim on this computer, and tempera opened from a local address. You can still build and save a theme.");
    return;
  }

  let focused = false;
  const screen = new NvimScreen({
    screen: $("screen"), canvas: $("grid"), keys: $("keys"), token,
    onFocus: (value) => { focused = value; renderKeybar(); },
    onLeave: () => (lastRow?.isConnected ? lastRow.focus() : focusPanel("palettes")),
    onClosed: (reason) => {
      const hadFocus = focused;
      $("keys").blur();
      const messages = {
        exited: ["You quit Neovim.", "Open it again"],
        superseded: ["Neovim is open in another tab.", "Use it here"],
        lost: ["The connection to tempera was lost.", "Try again"],
      };
      showNotice(...messages[reason]);
      if (hadFocus) $("notice-action").focus();
    },
  });

  const connect = async (takeFocus) => {
    try {
      await screen.open();
      nvim = screen;
      $("notice").hidden = true;
      if (takeFocus) screen.focus();
    } catch (err) {
      showNotice(`Neovim did not start: ${err.message}`, "Try again");
    }
  };
  $("notice-action").addEventListener("click", () => connect(true));
  // Ctrl+W closes the tab before Neovim can see it, so ask first while the editor has focus.
  window.addEventListener("beforeunload", (ev) => { if (focused) ev.preventDefault(); });
  await connect(false);
}

// ── Start ────────────────────────────────────────────────────────────────────
guard(async () => {
  const res = await fetch("/api/state");
  show(await res.json());
  renderKeybar();
  await loadCards();
  if (document.activeElement === document.body) focusPanel("palettes");
})();
startNvim();
