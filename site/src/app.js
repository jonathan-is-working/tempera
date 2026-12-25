// The palette editor: framed panels driven by keyboard or mouse, next to a Neovim preview.
// Colors always come from the Rust engine; the math here only paints the color map.
import { call, startEngine, useImage as readImage } from "./engine.js";
import { Preview, paintGroups } from "./preview.js";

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
// Background, text and comments stop being usable with more chroma than this.
const NEUTRAL_MAX_CHROMA = 0.05;
const MAP_MAX_CHROMA = 0.22;

let theme = null;
let cards = [];
let role = "keyword";
let preview = null;

// ── Engine ───────────────────────────────────────────────────────────────────
let messageTimer;
function say(text) {
  $("message").textContent = text;
  clearTimeout(messageTimer);
  messageTimer = setTimeout(() => { $("message").textContent = ""; }, 4000);
}

function guard(task) {
  return (...args) => {
    const fail = (err) => say(err.message || "Something went wrong");
    try {
      return Promise.resolve(task(...args)).catch(fail);
    } catch (err) {
      return fail(err);
    }
  };
}

const act = guard((request) => {
  commitEdit();
  show(call(request));
});

// A slider previews every move, then records a single undo step once it rests.
let uncommitted = null;
let restTimer;

const edit = guard((request) => {
  if (uncommitted && (uncommitted.type !== request.type || uncommitted.role !== request.role)) commitEdit();
  uncommitted = request;
  clearTimeout(restTimer);
  restTimer = setTimeout(commitEdit, 500);
  show(call({ ...request, commit: false }));
});

function commitEdit() {
  clearTimeout(restTimer);
  if (!uncommitted) return;
  const request = { ...uncommitted, commit: true };
  uncommitted = null;
  show(call(request));
}

function show(next) {
  theme = next;
  render();
  preview?.setTheme(theme.lua);
  updateAddress();
}

const loadCards = guard(() => {
  commitEdit();
  cards = call({ type: "palettes" });
  render();
});

// ── Sharing ──────────────────────────────────────────────────────────────────
// The whole theme lives in the address, after the #, which browsers never send to a server.
function shareLink() {
  const parts = new URLSearchParams({
    name: theme.name, mode: theme.mode, harmony: theme.strategy,
    dials: [theme.chroma, theme.contrast, theme.warmth].map((v) => Math.round(v * 100)).join("_"),
    colors: theme.tokens.map((t) => t.hex.slice(1)).join("-"),
  });
  return `${location.origin}${location.pathname}#${parts}`;
}

// Browsers limit how often the address may change, so wait for a pause.
let addressTimer;
function updateAddress() {
  clearTimeout(addressTimer);
  addressTimer = setTimeout(() => window.history.replaceState(null, "", shareLink()), 400);
}

/** Opens the theme in the address. Returns false when there is none, or it is broken. */
function openAddress() {
  const parts = new URLSearchParams(location.hash.slice(1));
  if (!parts.has("colors")) return false;
  try {
    const [chroma, contrast, warmth] = (parts.get("dials") ?? "").split("_").map((v) => Number(v) / 100);
    show(call({
      type: "open", name: parts.get("name") ?? "", mode: parts.get("mode") ?? "", harmony: parts.get("harmony") ?? "",
      chroma, contrast, warmth, colors: parts.get("colors").split("-").map((hex) => `#${hex}`),
    }));
    return true;
  } catch {
    say("This link is damaged, so here is a new theme");
    return false;
  }
}

const copy = async (text, done) => {
  await navigator.clipboard.writeText(text);
  say(done);
};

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
    set: (v) => edit({ type: "dials", chroma: theme.chroma, contrast: theme.contrast, warmth: theme.warmth, [key]: v }),
  };
}

const editColor = (change) => {
  const { l, c, h } = current();
  edit({ type: "color", role, l, c, h, ...change });
};
const maxChroma = (t) => (t.chromatic ? Math.max(0.04, t.max_c) : NEUTRAL_MAX_CHROMA);
// Very dark and very light colors are painted at a mid lightness, or every hue would look alike.
const paintLight = (t) => clamp(t.l, 0.5, 0.8);
const cells = (count, color) =>
  `linear-gradient(to right, ${Array.from({ length: count }, (_, i) =>
    `${color(i / (count - 1))} ${(i / count) * 100}% ${((i + 1) / count) * 100}%`).join(", ")})`;

function buildRows() {
  rowsOf("theme").append(
    explain(choiceRow("Mode", { dark: "Dark", light: "Light" }, () => theme.mode, toggleMode),
      "Dark or light background."),
    explain(choiceRow("Harmony", HARMONIES, () => theme.strategy, (strategy) => {
      act({ type: "harmony", strategy });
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
    const flag = el("button", "warn");
    flag.tabIndex = -1;
    const lock = el("button", "lock muted");
    lock.tabIndex = -1;
    const row = el("div", "row color", chip, el("span", "name", COLOR_NAMES[token.id]), hex, flag, lock);
    explain(row, COLOR_TIPS[token.id]);
    explain(flag, "Hard to read. Click to fix it.");
    explain(lock, "A locked color never changes on its own.");
    row.setAttribute("role", "group");
    row.dataset.role = token.id;
    row.toggle = () => act({ type: "toggle_lock", role: token.id });
    row.enter = () => focusPanel("edit");
    lock.addEventListener("click", row.toggle);
    flag.addEventListener("click", () => act({ type: "make_readable", role: token.id }));
    row.addEventListener("focus", () => { role = token.id; render(); });
    row.render = () => {
      const t = theme.tokens.find((x) => x.id === token.id);
      chip.style.background = t.hex;
      hex.textContent = t.hex;
      flag.textContent = "faint";
      lock.textContent = t.locked ? "locked" : "lock";
      lock.classList.toggle("on", t.locked);
      lock.setAttribute("aria-label", `${t.locked ? "locked: unlock" : "lock"} ${COLOR_NAMES[t.id]}`);
      flag.hidden = isReadable(t);
      flag.setAttribute("aria-label", `Faint: make ${COLOR_NAMES[t.id]} readable`);
      row.setAttribute("aria-label", `${COLOR_NAMES[t.id]}, ${t.hex}${t.locked ? ", locked" : ""}`);
      row.setAttribute("aria-current", String(role === t.id));
    };
    rowsOf("colors").append(row);
  }

  const hexInput = el("input");
  hexInput.id = "hex";
  hexInput.maxLength = 7;
  hexInput.spellcheck = false;
  hexInput.setAttribute("aria-label", "Hex value");
  const setHex = () => {
    if (hexInput.value !== current().hex) act({ type: "hex", role, hex: hexInput.value });
  };
  hexInput.addEventListener("change", setHex);
  hexInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" || ev.key === "Escape") {
      if (ev.key === "Escape") hexInput.value = current().hex;
      hexRow.focus();
    }
    ev.stopPropagation();
  });
  const copyButton = el("button", "", "copy");
  copyButton.addEventListener("click", copyHex);
  const hexRow = el("div", "row hex", el("span", "", "Hex"), el("span", "", hexInput, copyButton));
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
      : `${ok ? "easy" : "hard"}, contrast ${Math.round(t.contrast)} of ${Math.round(t.target)}`;
    fix.hidden = ok;
  };

  explain(copyButton, "Copies this color code.");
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

const isReadable = (t) => t.id === "canvas" || t.contrast >= t.target - 8;

const isCurrent = (card) =>
  card.colors.every((c, i) => c === theme.tokens[i].hex);

function renderPalettes() {
  const list = rowsOf("palettes");
  if (list.cards !== cards) {
    list.cards = cards;
    const hadFocus = list.contains(document.activeElement);
    list.replaceChildren(...cards.map((card, index) => {
      const blocks = el("span", "blocks", ...card.colors.slice(3).map((color) => {
        const block = el("i");
        block.style.background = color;
        return block;
      }));
      blocks.style.background = card.colors[0];
      const mark = el("span");
      const row = el("div", "row palette", mark, el("span", "name", card.name), blocks);
      explain(row, () => (isCurrent(card)
        ? "In use now."
        : "Click to use it."));
      row.setAttribute("role", "option");
      row.enter = () => act({ type: "use_palette", index });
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
  for (const [name, color] of Object.entries(theme.ui)) root.setProperty(`--${name}`, color);
  paintGroups(theme.groups, theme.terminal);
  root.colorScheme = theme.mode;
  if (!rowsOf("theme").children.length) buildRows();
  renderPalettes();
  for (const panel of PANELS) {
    const rows = [...rowsOf(panel).children];
    for (const row of rows) row.render();
    // One Tab stop per panel; arrows move inside it.
    const active = rows.find((r) => r === rowsOf(panel).active)
      ?? rows.find((r) => r.matches('[aria-selected="true"], [aria-current="true"]')) ?? rows[0];
    for (const row of rows) row.tabIndex = row === active ? 0 : -1;
  }
  if (document.activeElement !== $("name")) $("name").value = theme.name;
  $("name").size = Math.max(8, $("name").value.length);
  $("edit-name").textContent = COLOR_NAMES[role].toLowerCase();
  document.querySelector('[data-do="undo"]').disabled = !theme.can_undo;
  document.querySelector('[data-do="redo"]').disabled = !theme.can_redo;
  document.querySelector('[data-do="unlock"]').hidden = !theme.tokens.some((t) => t.locked);
  document.querySelector('[data-do="forget"]').hidden = !theme.has_image;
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
        ctx.fillStyle = theme.ui.border;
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
    ctx.fillStyle = theme.ui.bg;
    ctx.fillRect(x, y, CELL_W, CELL_H);
    ctx.fillStyle = t.hex;
    ctx.fillRect(x + 1, y + 1, CELL_W - 2, CELL_H - 2);
  }
  // Kept 5px inside, so the frame is whole even at the edges.
  const [cellX, cellY] = place(selected);
  const x = clamp(cellX, 5, width - CELL_W - 5);
  const y = clamp(cellY, 5, height - CELL_H - 5);
  ctx.fillStyle = theme.ui.bg;
  ctx.fillRect(x - 5, y - 5, CELL_W + 10, CELL_H + 10);
  ctx.fillStyle = theme.ui.fg;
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
function toggleMode() {
  act({ type: "mode" });
  loadCards();
}

function nextHarmony() {
  const all = Object.keys(HARMONIES);
  act({ type: "harmony", strategy: all[(all.indexOf(theme.strategy) + 1) % all.length] });
  loadCards();
}

function fixContrast() {
  if (role !== "canvas") act({ type: "make_readable", role });
}

const copyHex = guard(() => copy(current().hex, `Copied ${current().hex}`));

const useImage = guard(async (file) => {
  commitEdit();
  say("Reading the image");
  const { state, picture, small } = await readImage(file);
  show(state);
  loadCards();
  say("");
  openImage(file.name, picture, small);
});

// ── Image result ─────────────────────────────────────────────────────────────
// How many themes were made in this window, so "Go back" can undo exactly those.
let imageSteps = 0;

/**
 * Finds where each color is in the picture, in percent. A spot is compared with its surroundings
 * too, so marks land inside a colored area, and marks keep some distance from each other.
 */
function locate(canvas, colors) {
  const { width, height } = canvas;
  const { data } = canvas.getContext("2d").getImageData(0, 0, width, height);
  const reach = Math.max(1, Math.round(Math.min(width, height) / 30));
  const around = [[0, 0], [reach, 0], [-reach, 0], [0, reach], [0, -reach]];
  const spots = [];
  for (const hex of colors) {
    const rgb = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    let best = null;
    for (let y = reach; y < height - reach; y += 3) {
      for (let x = reach; x < width - reach; x += 3) {
        let score = 600 * Math.hypot(x / width - 0.5, y / height - 0.5);
        for (const [dx, dy] of around) {
          const i = ((y + dy) * width + x + dx) * 4;
          for (let part = 0; part < 3; part++) score += (data[i + part] - rgb[part]) ** 2;
        }
        if (spots.some((s) => Math.hypot(s.x - x, s.y - y) < width / 10)) score += 20000;
        if (!best || score < best.score) best = { x, y, score };
      }
    }
    if (best) spots.push(best);
  }
  return spots.map(({ x, y }) => ({ left: `${(x / width) * 100}%`, top: `${(y / height) * 100}%` }));
}

function openImage(name, picture, small) {
  imageSteps = 1;
  $("image-name").textContent = name;
  picture.setAttribute("role", "img");
  picture.setAttribute("aria-label", `Your picture, ${name}`);
  const colors = theme.image_colors;
  const chip = (hex) => {
    const node = el("i");
    node.style.background = hex;
    return node;
  };
  $("image-picture").replaceChildren(picture, ...locate(small, colors).map((place, i) => {
    const mark = chip(colors[i]);
    mark.className = "spot";
    Object.assign(mark.style, place);
    return mark;
  }));
  $("image-found").replaceChildren(...colors.map(chip));
  renderImageTheme();
  $("image-dialog").showModal();
  $("image-keep").focus();
}

/** Each name is written in its own color, on the new background. */
function renderImageTheme() {
  $("image-theme").replaceChildren(...theme.tokens.map((t) => {
    const chip = el("i");
    chip.style.background = t.hex;
    const name = el("span", "", COLOR_NAMES[t.id]);
    if (t.id !== "canvas") name.style.color = t.hex;
    return el("li", "", chip, name);
  }));
}

$("image-keep").addEventListener("click", () => $("image-dialog").close());
$("image-again").addEventListener("click", () => {
  act({ type: "roll" });
  imageSteps += 1;
  loadCards();
  renderImageTheme();
});
$("image-back").addEventListener("click", () => {
  for (; imageSteps > 0; imageSteps -= 1) act({ type: "undo" });
  ACTIONS.forget();
  $("image-dialog").close();
});

/** Undo and redo. The suggested palettes follow when this crosses a dark or light change. */
function travel(type) {
  const { mode } = theme;
  act({ type });
  if (theme.mode !== mode) loadCards();
}

const ACTIONS = {
  undo: () => travel("undo"),
  redo: () => travel("redo"),
  more: loadCards,
  roll: () => { act({ type: "roll" }); loadCards(); },
  forget: () => { if (theme.has_image) act({ type: "forget_image" }); loadCards(); },
  harmony: nextHarmony,
  mode: toggleMode,
  unlock: () => act({ type: "unlock_all" }),
  lock: () => act({ type: "toggle_lock", role }),
  fix: fixContrast,
  copy: copyHex,
  image: () => $("image-file").click(),
  share: openShare,
  help: () => { $("help-dialog").showModal(); $("help").querySelector("button").focus(); },
  enter: () => document.activeElement.closest(".row")?.enter?.(),
  menu: () => preview?.openMenu(),
  terminal: () => preview?.openTerminal(),
  command: () => preview?.openCommandLine(),
  buffers: () => { preview?.step(1); preview?.focus(); },
  hover: () => { preview?.focus(); preview?.hover(); },
  leave: () => leavePreview(),
  nvim: () => preview?.focus(),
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
  u: "undo", r: "more", d: "mode", " ": "roll", x: "lock", a: "fix", y: "copy", i: "image", f: "forget", s: "share", m: "harmony", "?": "help", 5: "nvim",
};
let lastRow = null;

const leavePreview = () => (lastRow?.isConnected ? lastRow.focus() : focusPanel("palettes"));

/** Clicking a word in the preview selects the theme color it wears. */
function pickFromCode(color) {
  const toRgb = (hex) => `rgb(${[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(", ")})`;
  const token = theme.tokens.find((t) => toRgb(t.hex) === color);
  if (!token || token.id === role) return;
  commitEdit();
  role = token.id;
  rowsOf("colors").active = null;
  render();
  say(`${COLOR_NAMES[role]} selected`);
}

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

// The wheel fine-tunes the selected value. Other rows let the page scroll.
let wheel = 0;
document.addEventListener("wheel", (ev) => {
  const row = ev.target.closest?.(".row.setting");
  if (!row || row !== document.activeElement || ev.ctrlKey || !ev.deltaY) return;
  ev.preventDefault();
  if (Math.sign(wheel) !== Math.sign(ev.deltaY)) wheel = 0;
  wheel += ev.deltaMode === 0 ? ev.deltaY : ev.deltaY * 40;
  if (Math.abs(wheel) < 40) return;
  row.change(-Math.sign(wheel));
  wheel = 0;
}, { passive: false });

document.addEventListener("keydown", (ev) => {
  if (ev.target.closest("#panel-nvim") || ev.target.tagName === "INPUT" || document.querySelector("dialog[open]")) return;
  if ((ev.ctrlKey || ev.metaKey) && /^[rz]$/i.test(ev.key)) {
    if (ev.metaKey && ev.key === "r") return;
    ev.preventDefault();
    ACTIONS[ev.key === "z" ? "undo" : "redo"]();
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

// The help is a menu, as in most terminal apps: a line with an action can be clicked or run with Enter.
const HELP = [
  ["1 to 5, Tab", "Go to a panel"], ["j k, arrows", "Move"], ["h l, arrows", "Change a value"],
  ["Shift + h l", "Change it faster"], ["Enter", "Use, open or edit"], ["r", "New palettes", "more"],
  ["d", "Dark or light", "mode"], ["Space", "New random theme", "roll"], ["m", "Next harmony", "harmony"],
  ["x", "Lock or unlock the color", "lock"], ["a", "Make the color readable", "fix"], ["y", "Copy the color code", "copy"],
  ["u", "Undo", "undo"], ["Ctrl r", "Redo", "redo"], ["i", "Take colors from an image", "image"], ["f", "Forget the image", "forget"],
  ["s", "Share or download the theme", "share"],
  ["Space", "Preview: menu", "menu"], ["Space t", "Preview: terminal", "terminal"], ["L", "Preview: next file", "buffers"],
  ["K", "Preview: explain the word", "hover"], ["Shift Esc", "Leave the preview"],
];
$("help").append(...HELP.map(([keys, text, action]) => {
  const line = el(action ? "button" : "div", "", el("kbd", "", keys), text);
  if (action) line.addEventListener("click", () => { $("help-dialog").close(); ACTIONS[action](); });
  return line;
}));

/** Popups close with Esc, q, the key that opened them, or a click outside. */
function popupKeys(dialog, keys) {
  dialog.addEventListener("click", (ev) => {
    const box = dialog.getBoundingClientRect();
    const inside = ev.clientX >= box.left && ev.clientX <= box.right && ev.clientY >= box.top && ev.clientY <= box.bottom;
    if (ev.target === dialog && !inside) dialog.close();
  });
  dialog.addEventListener("keydown", (ev) => {
    if (ev.ctrlKey || ev.metaKey || ev.altKey || !keys[ev.key]) return;
    ev.preventDefault();
    ev.stopPropagation();
    if (!ev.repeat || ev.key === "j" || ev.key === "k" || ev.key.startsWith("Arrow")) keys[ev.key]();
  });
}
const moveIn = (dialog, step) => () => {
  const items = [...dialog.querySelectorAll("button:not(.corner)")];
  const at = items.indexOf(document.activeElement);
  items[at < 0 ? 0 : clamp(at + step, 0, items.length - 1)].focus();
};
for (const [dialog, keys] of [
  [$("image-dialog"), { " ": () => $("image-again").click(), u: () => $("image-back").click() }],
  [$("help-dialog"), { "?": () => $("help-dialog").close() }],
  [$("share-dialog"), { s: () => $("share-dialog").close(), l: () => $("copy-link").click(), d: () => $("download").click(), y: () => $("copy-code").click() }],
]) {
  const [down, up] = [moveIn(dialog, 1), moveIn(dialog, -1)];
  popupKeys(dialog, { q: () => dialog.close(), j: down, ArrowDown: down, k: up, ArrowUp: up, ...keys });
}

const KEY_TIPS = {
  "j k": "Up and down. Arrow keys work too.",
  "h l": "Less or more. Add Shift to go faster.",
  enter: "Uses the selected line.",
  x: "Keeps this color when the rest changes.",
  "1 to 5": "Jumps to that panel.",
  "?": "Shows every shortcut.",
  space: "Files, finder, terminal and more.",
  ":": "Runs a Vim command, like :w.",
  "shift esc": "Back to the panels.",
};

// Only what no button on screen already does. Every other key is in the top bar, the button tips or the help.
const HINTS = {
  palettes: [["j k", "move"], ["enter", "use", "enter"]],
  theme: [["j k", "move"], ["h l", "change"]],
  colors: [["j k", "move"], ["enter", "edit", "enter"], ["x", "lock", "lock"]],
  edit: [["j k", "move"], ["h l", "change"]],
  nvim: [["space", "menu", "menu"], [":", "commands", "command"], ["shift esc", "leave", "leave"]],
};

function renderKeybar() {
  const panel = document.activeElement.closest?.(".panel")?.id.replace("panel-", "");
  const hints = HINTS[panel] ?? [["1 to 5", "go to a panel"]];
  const items = hints.map(([keys, text, action]) => {
    const item = el(action ? "button" : "span", "", el("kbd", "", keys), text);
    if (action) item.dataset.do = action;
    return explain(item, KEY_TIPS[keys]);
  });
  // In Neovim, ? searches backwards, so there the full list opens with a click only.
  const help = el("button", "end", ...(panel === "nvim" ? [] : [el("kbd", "", "?")]), "keys");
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
  if (target.dataset.key) tip.append(el("kbd", "", target.dataset.key));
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

// ── Sharing window ────────────────────────────────────────────────────────
function openShare() {
  commitEdit();
  for (const node of document.querySelectorAll(".file-name")) node.textContent = theme.name;
  $("share-dialog").showModal();
  $("copy-link").focus();
}

$("name").addEventListener("change", () => act({ type: "rename", name: $("name").value }));
$("name").addEventListener("input", () => { $("name").size = Math.max(8, $("name").value.length); });
$("name").addEventListener("keydown", (ev) => { if (ev.key === "Enter") $("name").blur(); });

/** A button that copies something and says so in its own label for a moment. */
function copyFrom(button, getText, done) {
  const label = button.querySelector("span");
  const text = label.textContent;
  let timer;
  button.addEventListener("click", guard(async () => {
    await copy(getText(), done);
    label.textContent = "Copied";
    clearTimeout(timer);
    timer = setTimeout(() => { label.textContent = text; }, 2000);
  }));
}
copyFrom($("copy-link"), shareLink, "Link copied");
copyFrom($("copy-code"), () => theme.lua, "Code copied");
$("download").addEventListener("click", () => {
  const link = el("a");
  link.href = URL.createObjectURL(new Blob([theme.lua], { type: "text/x-lua" }));
  link.download = `${theme.name}.lua`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
});

// ── Start ────────────────────────────────────────────────────────────────────
guard(async () => {
  try {
    await startEngine();
  } catch {
    $("loading").textContent = "tempera could not start. It needs a browser with WebAssembly.";
    return;
  }
  if (!openAddress()) show(call({ type: "state" }));
  preview = new Preview({
    root: $("nvim"),
    onFocus: renderKeybar,
    onLeave: leavePreview,
    onPick: pickFromCode,
  });
  preview.setTheme(theme.lua);
  loadCards();
  renderKeybar();
  $("loading").remove();
  focusPanel("palettes");
  window.addEventListener("hashchange", () => { if (openAddress()) loadCards(); });
})();
