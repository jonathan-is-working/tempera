// tempera web studio — zero-dependency client talking directly to the Rust OKLCH/APCA engine.

const state = {
  data: null,
  selectedRole: "keyword",
  activeTab: "rust",
  showFloat: false,
  variations: [],
  toastTimer: null,
  wheelDragging: null,
  sliderDragging: false,
  pendingTune: null,
  tuneInFlight: false,
};

// ── DOM References ──────────────────────────────────────────────────────────
const $ = (id) => document.getElementById(id);

const els = {
  themeTitle: $("theme-title"),
  seedPill: $("seed-pill"),
  healthPill: $("health-pill"),
  healthLc: $("health-lc"),
  healthDe: $("health-de"),
  harmonySelect: $("harmony-select"),
  btnPolarity: $("btn-polarity"),
  polarityIcon: $("polarity-icon"),
  polarityLabel: $("polarity-label"),
  btnVariations: $("btn-variations"),
  btnImage: $("btn-image"),
  imageFileInput: $("image-file-input"),
  btnUndo: $("btn-undo"),
  btnRedo: $("btn-redo"),
  btnNvim: $("btn-nvim"),
  btnRoll: $("btn-roll"),
  btnExport: $("btn-export"),
  btnHelp: $("btn-help"),
  btnUnlockAll: $("btn-unlock-all"),
  lockHint: $("lock-hint"),
  wheelCanvas: $("oklch-wheel"),
  wheelReadout: $("wheel-readout"),
  swatchList: $("swatch-list"),
  inspChip: $("insp-chip"),
  inspName: $("insp-name"),
  inspHex: $("insp-hex"),
  inspDesc: $("insp-desc"),
  btnAutoLc: $("btn-auto-lc"),
  btnCopyHex: $("btn-copy-hex"),
  trackL: $("track-l-canvas"),
  trackC: $("track-c-canvas"),
  trackH: $("track-h-canvas"),
  sliderL: $("slider-l"),
  sliderC: $("slider-c"),
  sliderH: $("slider-h"),
  valL: $("val-l"),
  valC: $("val-c"),
  valH: $("val-h"),
  inspLc: $("insp-lc"),
  inspWcag: $("insp-wcag"),
  inspTarget: $("insp-target"),
  dialChroma: $("dial-chroma"),
  dialContrast: $("dial-contrast"),
  dialWarmth: $("dial-warmth"),
  dialChromaVal: $("dial-chroma-val"),
  dialContrastVal: $("dial-contrast-val"),
  dialWarmthVal: $("dial-warmth-val"),
  codeViewport: $("code-viewport"),
  lspFloat: $("lsp-float"),
  btnFloatToggle: $("btn-float-toggle"),
  slFile: $("sl-file"),
  slFt: $("sl-ft"),
  ansiStrip: $("ansi-strip"),
  imageMoodLabel: $("image-mood-label"),
  imageMoodContent: $("image-mood-content"),
  dropOverlay: $("drop-overlay"),
  modalVariations: $("modal-variations"),
  variationsGrid: $("variations-grid"),
  btnVarReroll: $("btn-var-reroll"),
  modalExport: $("modal-export"),
  exportNameInput: $("export-name-input"),
  exportPathPreview: $("export-path-preview"),
  exportGuardBanner: $("export-guard-banner"),
  btnExportSave: $("btn-export-save"),
  btnExportUnique: $("btn-export-unique"),
  btnExportForce: $("btn-export-force"),
  btnExportDownload: $("btn-export-download"),
  btnExportCopy: $("btn-export-copy"),
  exportLuaPreview: $("export-lua-preview"),
  modalSeed: $("modal-seed"),
  seedInput: $("seed-input"),
  btnSeedApply: $("btn-seed-apply"),
  modalHelp: $("modal-help"),
  toast: $("toast"),
};

// ── API Client ──────────────────────────────────────────────────────────────
async function apiGet(path) {
  const res = await fetch(path);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

async function apiPost(path, body) {
  const res = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body ?? {}),
  });
  const data = await res.json();
  if (!res.ok && !data.conflict) {
    throw new Error(data.error || `HTTP ${res.status}`);
  }
  return { status: res.status, data };
}

async function dispatchAction(action) {
  try {
    const { data } = await apiPost("/api/action", action);
    applyStudioState(data);
  } catch (err) {
    showToast(err.message);
  }
}

// Coalesced high-frequency updates for smooth 60fps wheel & slider dragging
function queueLiveAction(action) {
  state.pendingTune = action;
  if (!state.tuneInFlight) flushPendingTune();
}

async function flushPendingTune() {
  if (!state.pendingTune) return;
  const next = state.pendingTune;
  state.pendingTune = null;
  state.tuneInFlight = true;
  try {
    const { data } = await apiPost("/api/action", next);
    applyStudioState(data);
  } catch (err) {
    showToast(err.message);
  } finally {
    state.tuneInFlight = false;
    if (state.pendingTune) flushPendingTune();
  }
}

// ── Lightweight OKLCH -> sRGB strictly for rendering canvas gradient backgrounds ─
// (Actual palette colors & gamut mapping always come from the Rust backend.)
function oklchToCssRgb(L, C, Hdeg) {
  const rad = (Hdeg * Math.PI) / 180;
  const a = C * Math.cos(rad);
  const b = C * Math.sin(rad);

  const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
  const s_ = L - 0.0894841775 * a - 1.2914855480 * b;

  const l = l_ * l_ * l_;
  const m = m_ * m_ * m_;
  const s = s_ * s_ * s_;

  const lr = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const lg = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const lb = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

  const inGamut = lr >= -0.002 && lr <= 1.002 && lg >= -0.002 && lg <= 1.002 && lb >= -0.002 && lb <= 1.002;
  const enc = (c) => {
    const x = Math.min(1, Math.max(0, c));
    const v = x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055;
    return Math.round(v * 255);
  };
  return { r: enc(lr), g: enc(lg), b: enc(lb), inGamut };
}

// ── State Rendering ─────────────────────────────────────────────────────────
function applyStudioState(data) {
  state.data = data;
  applyThemeCssVars(data.derived);
  renderHeader(data);
  renderSwatches(data);
  renderInspector(data);
  renderDials(data);
  renderWheel(data);
  renderEditor(data);
  renderSpecimenRibbon(data);
}

function applyThemeCssVars(d) {
  const root = document.documentElement.style;
  const map = {
    "--bg": d.bg,
    "--bg-dim": d.bg_dim,
    "--bg-float": d.bg_float,
    "--bg-highlight": d.bg_highlight,
    "--bg-selection": d.bg_selection,
    "--bg-search": d.bg_search,
    "--border": d.border,
    "--fg": d.fg,
    "--fg-muted": d.fg_muted,
    "--fg-subtle": d.fg_subtle,
    "--comment": d.comment,
    "--keyword": d.keyword,
    "--func": d.func,
    "--string": d.string,
    "--type": d.type,
    "--constant": d.constant,
    "--accent": d.accent,
    "--special": d.special,
    "--on-accent": d.on_accent,
    "--error": d.error,
    "--warn": d.warn,
    "--info": d.info,
    "--hint": d.hint,
    "--error-bg": d.error_bg,
    "--warn-bg": d.warn_bg,
    "--info-bg": d.info_bg,
    "--hint-bg": d.hint_bg,
    "--diff-add": d.diff_add,
    "--diff-change": d.diff_change,
    "--diff-delete": d.diff_delete,
    "--diff-add-bg": d.diff_add_bg,
    "--diff-change-bg": d.diff_change_bg,
    "--diff-delete-bg": d.diff_delete_bg,
    "--diff-text-bg": d.diff_text_bg,
  };
  for (const [k, v] of Object.entries(map)) {
    root.setProperty(k, v);
  }
}

function renderHeader(data) {
  els.themeTitle.textContent = data.name;
  els.seedPill.textContent = `#${data.seed_hex}`;
  els.harmonySelect.value = data.strategy;

  const isDark = data.polarity === "dark";
  els.polarityIcon.textContent = isDark ? "☾" : "☀";
  els.polarityLabel.textContent = isDark ? "Dark" : "Light";

  els.healthLc.textContent = `Lc ${Math.round(data.min_apca)}`;
  els.healthDe.textContent = `ΔE ${data.min_distinctness.toFixed(2)}`;
  els.healthPill.classList.remove("warn", "bad");
  if (data.min_apca < 46) els.healthPill.classList.add("bad");
  else if (data.min_apca < 58) els.healthPill.classList.add("warn");

  els.btnUndo.disabled = !data.can_undo;
  els.btnRedo.disabled = !data.can_redo;

  if (data.nvim_available || data.live_sync) {
    els.btnNvim.hidden = false;
    els.btnNvim.classList.toggle("live", data.live_sync);
  } else {
    els.btnNvim.hidden = true;
  }
}

function renderSwatches(data) {
  const lockedCount = data.tokens.filter((t) => t.locked).length;
  els.btnUnlockAll.hidden = lockedCount === 0;
  els.lockHint.hidden = lockedCount > 0;

  els.swatchList.innerHTML = "";
  for (const tok of data.tokens) {
    const row = document.createElement("div");
    row.className = "swatch-row" + (tok.id === state.selectedRole ? " selected" : "");
    row.setAttribute("role", "option");
    row.setAttribute("aria-selected", String(tok.id === state.selectedRole));
    row.dataset.role = tok.id;

    const chip = document.createElement("span");
    chip.className = "swatch-chip";
    chip.style.background = tok.hex;

    const lockBtn = document.createElement("button");
    lockBtn.className = "lock-btn" + (tok.locked ? " locked" : "");
    lockBtn.textContent = tok.locked ? "●" : "○";
    lockBtn.title = tok.locked ? "Unlock pigment (l)" : "Lock pigment (l)";
    lockBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      dispatchAction({ type: "toggle_lock", role: tok.id });
    });

    const label = document.createElement("span");
    label.className = "swatch-label";
    label.textContent = tok.label;

    const hex = document.createElement("span");
    hex.className = "swatch-hex mono";
    hex.textContent = tok.hex;

    const lc = document.createElement("span");
    lc.className = "swatch-lc mono";
    if (tok.id === "canvas") {
      lc.textContent = data.polarity;
    } else {
      lc.textContent = `Lc ${Math.round(tok.apca_lc)}`;
      const threshold = tok.id === "comment" ? 34 : 58;
      if (tok.apca_lc >= threshold) lc.classList.add("ok");
      else if (tok.apca_lc >= threshold - 12) lc.classList.add("warn");
      else lc.classList.add("bad");
    }

    row.append(chip, lockBtn, label, hex, lc);
    row.addEventListener("click", () => selectRole(tok.id));
    els.swatchList.appendChild(row);
  }
}

function getSelectedToken(data = state.data) {
  return data.tokens.find((t) => t.id === state.selectedRole) || data.tokens[3];
}

function selectRole(roleId) {
  state.selectedRole = roleId;
  if (!state.data) return;
  renderSwatches(state.data);
  renderInspector(state.data);
  renderWheel(state.data);
}

function renderInspector(data) {
  const tok = getSelectedToken(data);
  els.inspChip.style.background = tok.hex;
  els.inspName.textContent = tok.label;
  if (document.activeElement !== els.inspHex) {
    els.inspHex.value = tok.hex;
  }
  els.inspDesc.textContent = tok.description;
  els.btnAutoLc.disabled = tok.id === "canvas";

  els.sliderL.value = tok.l.toFixed(3);
  els.sliderC.max = Math.max(0.04, tok.max_c).toFixed(3);
  els.sliderC.value = Math.min(tok.c, tok.max_c).toFixed(3);
  els.sliderH.value = Math.round(tok.h);

  els.valL.textContent = tok.l.toFixed(2);
  els.valC.textContent = tok.c.toFixed(3);
  els.valH.textContent = `${Math.round(tok.h)}°`;

  if (tok.id === "canvas") {
    els.inspLc.textContent = "base";
    els.inspWcag.textContent = "—";
    els.inspTarget.textContent = `${data.polarity} surface`;
  } else {
    els.inspLc.textContent = `Lc ${Math.round(tok.apca_lc)}`;
    els.inspWcag.textContent = `${tok.wcag.toFixed(1)}:1`;
    els.inspTarget.textContent = `target Lc ${Math.round(tok.target_lc)}`;
  }

  paintTrack(els.trackL, (t) => oklchToCssRgb(0.06 + t * 0.92, tok.c, tok.h));
  paintTrack(els.trackC, (t) => oklchToCssRgb(tok.l, t * Math.max(0.02, tok.max_c), tok.h));
  paintTrack(els.trackH, (t) => oklchToCssRgb(Math.min(0.78, Math.max(0.45, tok.l)), Math.max(0.09, tok.c), t * 360));
}

function paintTrack(canvas, sampleFn) {
  const ctx = canvas.getContext("2d");
  const w = canvas.width;
  const h = canvas.height;
  for (let x = 0; x < w; x++) {
    const t = x / (w - 1);
    const { r, g, b } = sampleFn(t);
    ctx.fillStyle = `rgb(${r},${g},${b})`;
    ctx.fillRect(x, 0, 1, h);
  }
}

function renderDials(data) {
  if (!state.sliderDragging) {
    els.dialChroma.value = data.chroma.toFixed(2);
    els.dialContrast.value = data.contrast.toFixed(2);
    els.dialWarmth.value = data.warmth.toFixed(2);
  }
  els.dialChromaVal.textContent = `${Math.round(data.chroma * 100)}%`;
  els.dialContrastVal.textContent = `${Math.round(data.contrast * 100)}%`;
  const wPct = Math.round(data.warmth * 100);
  els.dialWarmthVal.textContent = wPct > 0 ? `+${wPct}` : `${wPct}`;
}

// ── Signature Element: Interactive OKLCH Perceptual Harmony Wheel ───────────
const WHEEL_MAX_C = 0.21;

function wheelGeom() {
  const size = 184;
  const cx = size / 2;
  const cy = size / 2;
  const radius = 78;
  return { size, cx, cy, radius };
}

function renderWheel(data) {
  const canvas = els.wheelCanvas;
  const dpr = window.devicePixelRatio || 1;
  const { size, cx, cy, radius } = wheelGeom(canvas);

  if (canvas.width !== size * dpr || canvas.height !== size * dpr) {
    canvas.width = size * dpr;
    canvas.height = size * dpr;
  }

  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, size, size);

  const isDark = data.polarity === "dark";
  const discL = isDark ? 0.68 : 0.56;

  // Render smooth perceptual OKLCH Hue-Chroma disc via ImageData at 1x CSS px then draw
  const imgW = size;
  const imgData = ctx.createImageData(imgW, imgW);
  const bgRgb = hexToRgbObj(data.derived.bg);

  for (let y = 0; y < imgW; y++) {
    for (let x = 0; x < imgW; x++) {
      const dx = x - cx;
      const dy = y - cy;
      const dist = Math.hypot(dx, dy);
      if (dist > radius + 1) continue;

      const c = (dist / radius) * WHEEL_MAX_C;
      const h = ((Math.atan2(dy, dx) * 180) / Math.PI + 360) % 360;
      const col = oklchToCssRgb(discL, c, h);

      // Subtle atmospheric blend toward canvas so the disc integrates softly into the studio
      const edgeFade = dist > radius - 1.5 ? Math.max(0, 1 - (dist - (radius - 1.5)) / 2) : 1;
      const alpha = (col.inGamut ? 0.34 : 0.12) * edgeFade;
      const idx = (y * imgW + x) * 4;
      imgData.data[idx] = Math.round(bgRgb.r * (1 - alpha) + col.r * alpha);
      imgData.data[idx + 1] = Math.round(bgRgb.g * (1 - alpha) + col.g * alpha);
      imgData.data[idx + 2] = Math.round(bgRgb.b * (1 - alpha) + col.b * alpha);
      imgData.data[idx + 3] = Math.round(255 * edgeFade);
    }
  }

  const off = document.createElement("canvas");
  off.width = imgW;
  off.height = imgW;
  off.getContext("2d").putImageData(imgData, 0, 0);
  ctx.drawImage(off, 0, 0, size, size);

  // Subtle concentric chroma rings + cardinal degree ticks
  ctx.strokeStyle = data.derived.border;
  ctx.lineWidth = 1;
  for (const frac of [0.35, 0.7, 1.0]) {
    ctx.beginPath();
    ctx.arc(cx, cy, radius * frac, 0, Math.PI * 2);
    ctx.stroke();
  }
  for (let deg = 0; deg < 360; deg += 45) {
    const rad = (deg * Math.PI) / 180;
    const inner = radius + 2;
    const outer = radius + (deg % 90 === 0 ? 6 : 4);
    ctx.beginPath();
    ctx.moveTo(cx + Math.cos(rad) * inner, cy + Math.sin(rad) * inner);
    ctx.lineTo(cx + Math.cos(rad) * outer, cy + Math.sin(rad) * outer);
    ctx.stroke();
  }

  // Compute coordinates of the 7 chromatic pigments
  const chromatic = data.tokens.filter((t) => t.chromatic);
  const pins = chromatic.map((tok) => {
    const r = Math.min(radius, (tok.c / WHEEL_MAX_C) * radius);
    const rad = (tok.h * Math.PI) / 180;
    return {
      tok,
      x: cx + Math.cos(rad) * r,
      y: cy + Math.sin(rad) * r,
    };
  });

  // Harmony geometry chords from center + subtle polygon connecting syntax accents
  ctx.save();
  ctx.strokeStyle = data.derived.fg_subtle;
  ctx.globalAlpha = 0.42;
  ctx.lineWidth = 1;
  for (const p of pins) {
    ctx.beginPath();
    ctx.moveTo(cx, cy);
    ctx.lineTo(p.x, p.y);
    ctx.stroke();
  }
  ctx.restore();

  // Center neutral canvas anchor dot
  ctx.beginPath();
  ctx.arc(cx, cy, 4.5, 0, Math.PI * 2);
  ctx.fillStyle = data.derived.bg;
  ctx.fill();
  ctx.strokeStyle = data.derived.fg_subtle;
  ctx.lineWidth = 1.2;
  ctx.stroke();

  // Draw pins (selected pin last so it sits cleanly on top)
  pins.sort((a, b) => (a.tok.id === state.selectedRole ? 1 : b.tok.id === state.selectedRole ? -1 : 0));

  for (const p of pins) {
    const isSel = p.tok.id === state.selectedRole;
    const pinR = isSel ? 9 : 6.5;

    if (isSel) {
      ctx.beginPath();
      ctx.arc(p.x, p.y, pinR + 4, 0, Math.PI * 2);
      ctx.strokeStyle = data.derived.accent;
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }

    ctx.beginPath();
    ctx.arc(p.x, p.y, pinR, 0, Math.PI * 2);
    ctx.fillStyle = p.tok.hex;
    ctx.fill();
    ctx.strokeStyle = data.derived.bg_dim;
    ctx.lineWidth = 1.8;
    ctx.stroke();

    if (p.tok.locked) {
      ctx.beginPath();
      ctx.arc(p.x, p.y, 2.4, 0, Math.PI * 2);
      ctx.fillStyle = data.derived.bg_dim;
      ctx.fill();
    }
  }

  const sel = getSelectedToken(data);
  els.wheelReadout.textContent = `${sel.label} · H ${Math.round(sel.h)}° · C ${sel.c.toFixed(3)}`;
}

function wheelPointerToHC(ev) {
  const rect = els.wheelCanvas.getBoundingClientRect();
  const { size, cx, cy, radius } = wheelGeom(els.wheelCanvas);
  const scaleX = size / rect.width;
  const scaleY = size / rect.height;
  const x = (ev.clientX - rect.left) * scaleX;
  const y = (ev.clientY - rect.top) * scaleY;
  const dx = x - cx;
  const dy = y - cy;
  const dist = Math.min(radius, Math.hypot(dx, dy));
  const c = (dist / radius) * WHEEL_MAX_C;
  const h = ((Math.atan2(dy, dx) * 180) / Math.PI + 360) % 360;
  return { x, y, c, h };
}

function findNearestWheelPin(x, y) {
  if (!state.data) return null;
  const { cx, cy, radius } = wheelGeom(els.wheelCanvas);
  let best = null;
  let bestDist = 18;
  for (const tok of state.data.tokens.filter((t) => t.chromatic)) {
    const r = Math.min(radius, (tok.c / WHEEL_MAX_C) * radius);
    const rad = (tok.h * Math.PI) / 180;
    const px = cx + Math.cos(rad) * r;
    const py = cy + Math.sin(rad) * r;
    const d = Math.hypot(x - px, y - py);
    if (d < bestDist) {
      bestDist = d;
      best = tok;
    }
  }
  return best;
}

els.wheelCanvas.addEventListener("pointerdown", (ev) => {
  if (!state.data) return;
  const pt = wheelPointerToHC(ev);
  const hit = findNearestWheelPin(pt.x, pt.y);
  if (hit) {
    state.selectedRole = hit.id;
  }
  const active = getSelectedToken();
  state.wheelDragging = active.id;
  document.body.classList.add("dragging-color");
  els.wheelCanvas.setPointerCapture(ev.pointerId);
  queueLiveAction({
    type: "set_token_oklch",
    role: active.id,
    l: active.l,
    c: pt.c,
    h: pt.h,
    commit: false,
  });
});

els.wheelCanvas.addEventListener("pointermove", (ev) => {
  if (!state.wheelDragging || !state.data) return;
  const pt = wheelPointerToHC(ev);
  const active = getSelectedToken();
  queueLiveAction({
    type: "set_token_oklch",
    role: state.wheelDragging,
    l: active.l,
    c: pt.c,
    h: pt.h,
    commit: false,
  });
});

function endWheelDrag(ev) {
  if (!state.wheelDragging || !state.data) return;
  const pt = wheelPointerToHC(ev);
  const active = getSelectedToken();
  const role = state.wheelDragging;
  state.wheelDragging = null;
  document.body.classList.remove("dragging-color");
  queueLiveAction({
    type: "set_token_oklch",
    role,
    l: active.l,
    c: pt.c,
    h: pt.h,
    commit: true,
  });
}

els.wheelCanvas.addEventListener("pointerup", endWheelDrag);
els.wheelCanvas.addEventListener("pointercancel", endWheelDrag);

// ── Live Neovim Code Buffers ────────────────────────────────────────────────
const BUFFERS = {
  rust: {
    file: "src/palette.rs",
    ft: "rust",
    lines: [
      { html: `<span class="tok-comment">/// Synthesize a perceptual pigment harmonized in OKLCH.</span>` },
      { html: `<span class="tok-special">#[derive(</span><span class="tok-type">Debug</span><span class="tok-punct">,</span> <span class="tok-type">Clone</span><span class="tok-punct">,</span> <span class="tok-type">Copy</span><span class="tok-special">)]</span>` },
      { html: `<span class="tok-keyword">pub struct</span> <span class="tok-type-def">Pigment</span> <span class="tok-punct">{</span>` },
      { html: `    <span class="tok-keyword">pub</span> lightness<span class="tok-punct">:</span> <span class="tok-type-builtin">f64</span><span class="tok-punct">,</span>` },
      { sign: ["▎", "sign-add"], html: `    <span class="tok-keyword">pub</span> chroma<span class="tok-punct">:</span> <span class="tok-type-builtin">f64</span><span class="tok-punct">,</span>    <span class="tok-comment">// perceptually uniform</span>` },
      { html: `    <span class="tok-keyword">pub</span> hue_deg<span class="tok-punct">:</span> <span class="tok-type-builtin">f64</span><span class="tok-punct">,</span>` },
      { html: `<span class="tok-punct">}</span>` },
      { html: `` },
      { html: `<span class="tok-keyword">impl</span> <span class="tok-type">Pigment</span> <span class="tok-punct">{</span>` },
      { html: `    <span class="tok-keyword">pub const</span> <span class="tok-const">MIN_LC</span><span class="tok-punct">:</span> <span class="tok-type-builtin">f64</span> <span class="tok-op">=</span> <span class="tok-const">64.0</span><span class="tok-punct">;</span>` },
      { html: `` },
      {
        sign: ["▎", "sign-chg"],
        cls: "cursorline",
        html: `    <span class="tok-keyword">pub fn</span> <span class="tok-func">glaze</span><span class="tok-punct">(</span><span class="tok-special">&amp;self</span><span class="tok-punct">,</span> <span class="tok-param">canvas</span><span class="tok-punct">:</span> <span class="tok-type">Rgb</span><span class="tok-punct">,</span> <span class="tok-param">vivid</span><span class="tok-punct">:</span> <span class="tok-type-builtin">bool</span><span class="tok-punct">)</span> <span class="tok-op">-&gt;</span> <span class="tok-type">Result</span><span class="tok-punct">&lt;</span><span class="tok-type">Rgb</span><span class="tok-punct">&gt; {</span>`,
      },
      { html: `        <span class="tok-keyword">let</span> target <span class="tok-op">=</span> <span class="tok-keyword">if</span> vivid <span class="tok-punct">{</span> <span class="tok-type">Self</span><span class="tok-punct">::</span><span class="tok-const">MIN_LC</span> <span class="tok-op">+</span> <span class="tok-const">8.0</span> <span class="tok-punct">}</span> <span class="tok-keyword">else</span> <span class="tok-punct">{</span> <span class="tok-type">Self</span><span class="tok-punct">::</span><span class="tok-const">MIN_LC</span> <span class="tok-punct">};</span>` },
      {
        sign: ["▲", "sign-warn"],
        html: `        <span class="tok-keyword">let</span> label <span class="tok-op">=</span> <span class="tok-string">"tempera::</span><span class="tok-special">\\x1b</span><span class="tok-string">oklch"</span><span class="tok-punct">;</span><span class="vtext-warn">▲ unused variable \`label\`</span>`,
      },
      {
        sign: ["▎", "sign-add"],
        html: `        <span class="tok-keyword">let</span> mapped <span class="tok-op">=</span> <span class="tok-special">self</span><span class="tok-punct">.</span><span class="tok-func">solve_apca</span><span class="tok-punct">(</span><span class="tok-visual">canvas, target</span><span class="tok-punct">)</span><span class="tok-op">?;</span>`,
      },
      { html: `        <span class="tok-keyword">match</span> mapped<span class="tok-punct">.</span><span class="tok-func">is_in_gamut</span><span class="tok-punct">() {</span>` },
      { html: `            <span class="tok-bool">true</span> <span class="tok-op">=&gt;</span> <span class="tok-type">Ok</span><span class="tok-punct">(</span><span class="tok-cursearch">mapped</span><span class="tok-punct">.</span><span class="tok-func">to_rgb</span><span class="tok-punct">()),</span>` },
      {
        sign: ["●", "sign-err"],
        html: `            <span class="tok-bool">false</span> <span class="tok-op">=&gt;</span> <span class="tok-special">bail!</span><span class="tok-punct">(</span><span class="tok-string">"out of sRGB gamut: {}"</span><span class="tok-punct">,</span> <span class="tok-search">mapped</span><span class="tok-punct">),</span><span class="vtext-err">● gamut fallback</span>`,
      },
      { html: `        <span class="tok-punct">}</span>` },
      { html: `    <span class="tok-punct">}</span>` },
      { html: `<span class="tok-punct">}</span>` },
      { html: `` },
      { sign: ["◆", "sign-info"], html: `<span class="tok-comment">// <span class="tok-todo">TODO</span> verify dark &amp; light polarity balance</span>` },
    ],
  },
  lua: {
    file: "lua/tempera/studio.lua",
    ft: "lua",
    lines: [
      { html: `<span class="tok-comment">-- Standalone Neovim colorscheme module</span>` },
      { html: `<span class="tok-keyword">local</span> M <span class="tok-op">=</span> <span class="tok-punct">{}</span>` },
      { html: `` },
      { html: `<span class="tok-keyword">local</span> defaults <span class="tok-op">=</span> <span class="tok-punct">{</span>` },
      { html: `  contrast <span class="tok-op">=</span> <span class="tok-const">0.55</span><span class="tok-punct">,</span>` },
      { sign: ["▎", "sign-add"], html: `  transparent <span class="tok-op">=</span> <span class="tok-bool">false</span><span class="tok-punct">,</span>` },
      { html: `  italic_comments <span class="tok-op">=</span> <span class="tok-bool">true</span><span class="tok-punct">,</span>` },
      { html: `<span class="tok-punct">}</span>` },
      { html: `` },
      {
        sign: ["▎", "sign-chg"],
        cls: "cursorline",
        html: `<span class="tok-keyword">function</span> <span class="tok-type">M</span><span class="tok-punct">.</span><span class="tok-func">apply</span><span class="tok-punct">(</span><span class="tok-param">palette</span><span class="tok-punct">,</span> <span class="tok-param">opts</span><span class="tok-punct">)</span>`,
      },
      { html: `  <span class="tok-keyword">local</span> cfg <span class="tok-op">=</span> <span class="tok-special">vim</span><span class="tok-punct">.</span><span class="tok-func">tbl_deep_extend</span><span class="tok-punct">(</span><span class="tok-string">"force"</span><span class="tok-punct">,</span> <span class="tok-visual">defaults, opts</span> <span class="tok-keyword">or</span> <span class="tok-punct">{})</span>` },
      { html: `  <span class="tok-keyword">for</span> group<span class="tok-punct">,</span> spec <span class="tok-keyword">in</span> <span class="tok-special">pairs</span><span class="tok-punct">(</span><span class="tok-cursearch">palette</span><span class="tok-punct">.</span>groups<span class="tok-punct">)</span> <span class="tok-keyword">do</span>` },
      {
        sign: ["◆", "sign-info"],
        html: `    <span class="tok-special">vim</span><span class="tok-punct">.</span>api<span class="tok-punct">.</span><span class="tok-func">nvim_set_hl</span><span class="tok-punct">(</span><span class="tok-const">0</span><span class="tok-punct">,</span> group<span class="tok-punct">,</span> spec<span class="tok-punct">)</span><span class="vtext-info">◆ 150+ groups applied</span>`,
      },
      { html: `  <span class="tok-keyword">end</span>` },
      { html: `  <span class="tok-keyword-italic">return</span> cfg` },
      { html: `<span class="tok-keyword">end</span>` },
      { html: `` },
      { html: `<span class="tok-keyword-italic">return</span> M` },
    ],
  },
  tsx: {
    file: "ui/canvas.tsx",
    ft: "typescriptreact",
    lines: [
      { html: `<span class="tok-special">import</span> <span class="tok-punct">{</span> <span class="tok-func">useMemo</span> <span class="tok-punct">}</span> <span class="tok-special">from</span> <span class="tok-string">"react"</span><span class="tok-punct">;</span>` },
      { html: `` },
      { html: `<span class="tok-keyword">interface</span> <span class="tok-type-def">SwatchProps</span> <span class="tok-punct">{</span>` },
      { html: `  role<span class="tok-punct">:</span> <span class="tok-type-builtin">string</span><span class="tok-punct">;</span>` },
      { sign: ["▎", "sign-add"], html: `  hex<span class="tok-punct">:</span> <span class="tok-string">\`#\${string}\`</span><span class="tok-punct">;</span>` },
      { html: `  contrastLc<span class="tok-punct">:</span> <span class="tok-type-builtin">number</span><span class="tok-punct">;</span>` },
      { html: `<span class="tok-punct">}</span>` },
      { html: `` },
      {
        cls: "cursorline",
        html: `<span class="tok-keyword">export function</span> <span class="tok-func">PigmentChip</span><span class="tok-punct">({</span> <span class="tok-param">role</span><span class="tok-punct">,</span> <span class="tok-param">hex</span><span class="tok-punct">,</span> <span class="tok-param">contrastLc</span> <span class="tok-punct">}:</span> <span class="tok-type">SwatchProps</span><span class="tok-punct">) {</span>`,
      },
      {
        sign: ["▎", "sign-chg"],
        html: `  <span class="tok-keyword">const</span> passing <span class="tok-op">=</span> <span class="tok-func">useMemo</span><span class="tok-punct">(() =&gt;</span> <span class="tok-type">Math</span><span class="tok-punct">.</span><span class="tok-func">abs</span><span class="tok-punct">(</span><span class="tok-cursearch">contrastLc</span><span class="tok-punct">)</span> <span class="tok-op">&gt;=</span> <span class="tok-const">60</span><span class="tok-punct">, [</span><span class="tok-search">contrastLc</span><span class="tok-punct">]);</span>`,
      },
      { html: `` },
      { html: `  <span class="tok-keyword-italic">return</span> <span class="tok-punct">(</span>` },
      { html: `    <span class="tok-punct">&lt;</span><span class="tok-tag">article</span> <span class="tok-attr">data-passing</span><span class="tok-op">=</span><span class="tok-special">{</span>passing<span class="tok-special">}</span><span class="tok-punct">&gt;</span>` },
      { html: `      <span class="tok-punct">&lt;</span><span class="tok-tag">span</span> <span class="tok-attr">className</span><span class="tok-op">=</span><span class="tok-string">"swatch-label"</span><span class="tok-punct">&gt;</span><span class="tok-special">{</span><span class="tok-visual">role</span><span class="tok-special">}</span><span class="tok-punct">&lt;/</span><span class="tok-tag">span</span><span class="tok-punct">&gt;</span>` },
      {
        sign: ["▲", "sign-warn"],
        html: `      <span class="tok-punct">&lt;</span><span class="tok-tag">code</span><span class="tok-punct">&gt;</span><span class="tok-special">{</span>hex<span class="tok-special">}</span><span class="tok-punct">&lt;/</span><span class="tok-tag">code</span><span class="tok-punct">&gt;</span><span class="vtext-warn">▲ verify light polarity</span>`,
      },
      { html: `    <span class="tok-punct">&lt;/</span><span class="tok-tag">article</span><span class="tok-punct">&gt;</span>` },
      { html: `  <span class="tok-punct">);</span>` },
      { html: `<span class="tok-punct">}</span>` },
    ],
  },
  diff: {
    file: "git/inspect.diff",
    ft: "diff",
    lines: [
      { html: `<span class="tok-comment">diff --git a/src/harmony.rs b/src/harmony.rs</span>` },
      { html: `<span class="tok-heading">@@ -42,7 +42,9 @@ fn score_candidate(pal: &amp;Palette) -&gt; f64</span>` },
      { html: `  <span class="tok-keyword">let</span> bg <span class="tok-op">=</span> pal<span class="tok-punct">.</span><span class="tok-func">rgb</span><span class="tok-punct">(</span><span class="tok-type">TokenRole</span><span class="tok-punct">::</span>Bg<span class="tok-punct">);</span>` },
      { sign: ["▁", "sign-del"], cls: "diff-del", html: `<span class="tok-removed">- let contrast = naive_rgb_distance(fg, bg);</span>` },
      { sign: ["▎", "sign-add"], cls: "diff-add", html: `<span class="tok-added">+ let contrast =</span> <span class="tok-func">apca_lc</span><span class="tok-punct">(</span>fg<span class="tok-punct">,</span> bg<span class="tok-punct">).</span><span class="tok-func">abs</span><span class="tok-punct">();</span>` },
      { sign: ["▎", "sign-add"], cls: "diff-add", html: `<span class="tok-added">+ let chroma_ok =</span> <span class="tok-func">gamut_safe_chroma</span><span class="tok-punct">(</span>l<span class="tok-punct">,</span> h<span class="tok-punct">);</span>` },
      { sign: ["▎", "sign-chg"], cls: "diff-chg", html: `<span class="tok-changed">~ score +=</span> <span class="tok-difftext">distinctness_bonus</span><span class="tok-punct">(</span>pal<span class="tok-punct">)</span> <span class="tok-op">*</span> <span class="tok-const">180.0</span><span class="tok-punct">;</span>` },
      { html: `  <span class="tok-keyword-italic">return</span> score<span class="tok-punct">;</span>` },
    ],
  },
};

function renderEditor(data) {
  if (state.activeTab === "output") {
    els.slFile.textContent = `colors/${data.name}.lua`;
    els.slFt.textContent = "lua";
    const pre = document.createElement("pre");
    pre.className = "lua-full-view mono";
    pre.textContent = data.lua;
    els.codeViewport.innerHTML = "";
    els.codeViewport.appendChild(pre);
    return;
  }

  const buf = BUFFERS[state.activeTab] || BUFFERS.rust;
  els.slFile.textContent = buf.file;
  els.slFt.textContent = buf.ft;

  const frag = document.createDocumentFragment();
  buf.lines.forEach((line, idx) => {
    const row = document.createElement("div");
    row.className = "code-line" + (line.cls ? ` ${line.cls}` : "");

    const sign = document.createElement("span");
    sign.className = "gutter-sign" + (line.sign ? ` ${line.sign[1]}` : "");
    sign.textContent = line.sign ? line.sign[0] : "";

    const nr = document.createElement("span");
    nr.className = "gutter-nr";
    nr.textContent = String(idx + 1);

    const code = document.createElement("span");
    code.innerHTML = line.html || " ";

    row.append(sign, nr, code);
    frag.appendChild(row);
  });

  els.codeViewport.innerHTML = "";
  els.codeViewport.appendChild(frag);
}

function renderSpecimenRibbon(data) {
  els.ansiStrip.innerHTML = "";
  data.derived.terminal.forEach((hex, idx) => {
    const dot = document.createElement("span");
    dot.className = "ansi-dot";
    dot.style.background = hex;
    dot.title = `terminal_color_${idx}: ${hex}`;
    els.ansiStrip.appendChild(dot);
  });

  els.imageMoodContent.innerHTML = "";
  if (data.image_mood) {
    els.imageMoodLabel.textContent = data.image_mood.display_name;
    const dots = document.createElement("div");
    dots.className = "mood-dots";
    data.image_mood.swatches.slice(0, 8).forEach((hex) => {
      const d = document.createElement("span");
      d.className = "mood-dot";
      d.style.background = hex;
      d.title = hex;
      dots.appendChild(d);
    });
    const clr = document.createElement("button");
    clr.className = "mini-btn";
    clr.textContent = "Clear";
    clr.addEventListener("click", () => dispatchAction({ type: "clear_image" }));
    els.imageMoodContent.append(dots, clr);
  } else {
    els.imageMoodLabel.textContent = "Image Mood";
    const btn = document.createElement("button");
    btn.className = "mood-drop-btn";
    btn.textContent = "Drop or pick image →";
    btn.addEventListener("click", () => els.imageFileInput.click());
    els.imageMoodContent.appendChild(btn);
  }
}

// ── Variations Gallery ──────────────────────────────────────────────────────
async function openVariationsModal() {
  els.modalVariations.hidden = false;
  els.variationsGrid.innerHTML = `<div class="muted mono">Generating 4 contrast-scored variations…</div>`;
  try {
    const { data } = await apiPost("/api/variations", {});
    state.variations = data;
    renderVariationsGrid(data);
  } catch (err) {
    showToast(err.message);
  }
}

function renderVariationsGrid(cards) {
  els.variationsGrid.innerHTML = "";
  cards.forEach((card, idx) => {
    const d = card.derived;
    const el = document.createElement("div");
    el.className = "var-card";
    el.style.background = d.bg;
    el.style.color = d.fg;
    el.style.borderColor = d.border;

    const head = document.createElement("div");
    head.className = "var-card-head";
    head.innerHTML = `
      <span class="var-card-title" style="color:${d.fg}">${idx + 1}. ${escapeHtml(card.name)}</span>
      <span class="var-card-meta mono" style="color:${d.fg_muted}">${card.strategy} · Lc ${Math.round(card.min_apca)}</span>
    `;

    const sw = document.createElement("div");
    sw.className = "var-swatches";
    card.swatches.forEach((hex) => {
      const b = document.createElement("span");
      b.className = "var-swatch-bar";
      b.style.background = hex;
      sw.appendChild(b);
    });

    const code = document.createElement("div");
    code.className = "var-code mono";
    code.style.background = d.bg_dim;
    code.innerHTML =
      `<span style="color:${d.comment};font-style:italic">// #${card.seed_hex}</span>\n` +
      `<span style="color:${d.keyword}">pub fn</span> <span style="color:${d.func}">glaze</span><span style="color:${d.fg_muted}">(</span>c<span style="color:${d.fg_muted}">:</span> <span style="color:${d.type}">Oklch</span><span style="color:${d.fg_muted}">) -&gt;</span> <span style="color:${d.type}">Rgb</span>\n` +
      `  <span style="color:${d.keyword}">let</span> s <span style="color:${d.fg_muted}">=</span> <span style="color:${d.string}">"tempera"</span><span style="color:${d.fg_muted}">;</span> <span style="color:${d.constant}">68.0</span>`;

    el.append(head, sw, code);
    el.addEventListener("click", () => adoptVariation(idx));
    els.variationsGrid.appendChild(el);
  });
}

async function adoptVariation(index) {
  try {
    const { data } = await apiPost("/api/adopt-variation", { index });
    els.modalVariations.hidden = true;
    applyStudioState(data);
    showToast(`Adopted '${data.name}'`);
  } catch (err) {
    showToast(err.message);
  }
}

// ── Image Mood Upload (Drag-and-Drop or File Picker) ────────────────────────
async function uploadImageFile(file) {
  if (!file) return;
  showToast(`Extracting Oklab mood from ${file.name}…`);
  try {
    const buf = await file.arrayBuffer();
    const res = await fetch("/api/image", {
      method: "POST",
      headers: {
        "Content-Type": "application/octet-stream",
        "X-Filename": file.name,
      },
      body: buf,
    });
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || `HTTP ${res.status}`);
    applyStudioState(data);
    showToast(`Extracted mood from ${file.name}`);
  } catch (err) {
    showToast(`Image error: ${err.message}`);
  }
}

// ── Safe Export Modal ───────────────────────────────────────────────────────
function openExportModal() {
  if (!state.data) return;
  els.exportNameInput.value = state.data.name;
  els.exportPathPreview.textContent = state.data.default_export_path;
  els.exportLuaPreview.textContent = state.data.lua;
  els.exportGuardBanner.hidden = true;
  els.btnExportUnique.hidden = true;
  els.btnExportForce.hidden = true;
  els.modalExport.hidden = false;
  els.exportNameInput.focus();
}

async function runExport({ force = false, unique = false } = {}) {
  const name = els.exportNameInput.value.trim();
  try {
    const { status, data } = await apiPost("/api/export", { name, force, unique });
    if (status === 409 && data.conflict) {
      els.exportGuardBanner.textContent = data.message;
      els.exportGuardBanner.hidden = false;
      els.btnExportUnique.hidden = false;
      els.btnExportUnique.textContent = `Save as "${data.suggested_name}"`;
      els.btnExportForce.hidden = false;
      return;
    }
    els.modalExport.hidden = true;
    applyStudioState(data.state);
    showToast(`Saved ${data.path}  →  ${data.command}`);
  } catch (err) {
    showToast(err.message);
  }
}

function downloadLuaFile() {
  if (!state.data) return;
  const slug = (els.exportNameInput.value.trim() || state.data.name).replace(/[^a-z0-9_-]+/gi, "-");
  const blob = new Blob([state.data.lua], { type: "text/x-lua;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `${slug}.lua`;
  a.click();
  URL.revokeObjectURL(url);
  showToast(`Downloaded ${slug}.lua`);
}

// ── Event Wiring ────────────────────────────────────────────────────────────
els.btnRoll.addEventListener("click", async () => {
  const { data } = await apiPost("/api/roll", {});
  applyStudioState(data);
});

els.harmonySelect.addEventListener("change", () => {
  dispatchAction({ type: "set_harmony", strategy: els.harmonySelect.value });
});

els.btnPolarity.addEventListener("click", () => dispatchAction({ type: "toggle_polarity" }));
els.btnVariations.addEventListener("click", openVariationsModal);
els.btnVarReroll.addEventListener("click", openVariationsModal);
els.btnImage.addEventListener("click", () => els.imageFileInput.click());
els.imageFileInput.addEventListener("change", () => {
  if (els.imageFileInput.files[0]) {
    uploadImageFile(els.imageFileInput.files[0]);
    els.imageFileInput.value = "";
  }
});

els.btnUndo.addEventListener("click", () => dispatchAction({ type: "undo" }));
els.btnRedo.addEventListener("click", () => dispatchAction({ type: "redo" }));
els.btnNvim.addEventListener("click", () => dispatchAction({ type: "toggle_nvim_sync" }));
els.btnUnlockAll.addEventListener("click", () => dispatchAction({ type: "unlock_all" }));
els.btnAutoLc.addEventListener("click", () => dispatchAction({ type: "auto_contrast", role: state.selectedRole }));

els.btnCopyHex.addEventListener("click", async () => {
  const tok = getSelectedToken();
  try {
    await navigator.clipboard.writeText(tok.hex);
    showToast(`Copied ${tok.label} = ${tok.hex}`);
  } catch {
    showToast(`${tok.label} = ${tok.hex}`);
  }
});

els.inspHex.addEventListener("change", () => {
  const val = els.inspHex.value.trim();
  if (/^#?[0-9a-fA-F]{6}$/.test(val)) {
    const hex = val.startsWith("#") ? val : `#${val}`;
    dispatchAction({ type: "set_token_hex", role: state.selectedRole, hex });
  } else if (state.data) {
    els.inspHex.value = getSelectedToken().hex;
  }
});

// Live L / C / H sliders
function wireOklchSlider(slider) {
  slider.addEventListener("pointerdown", () => {
    document.body.classList.add("dragging-color");
  });
  slider.addEventListener("input", () => {
    queueLiveAction({
      type: "set_token_oklch",
      role: state.selectedRole,
      l: parseFloat(els.sliderL.value),
      c: parseFloat(els.sliderC.value),
      h: parseFloat(els.sliderH.value),
      commit: false,
    });
  });
  slider.addEventListener("change", () => {
    document.body.classList.remove("dragging-color");
    queueLiveAction({
      type: "set_token_oklch",
      role: state.selectedRole,
      l: parseFloat(els.sliderL.value),
      c: parseFloat(els.sliderC.value),
      h: parseFloat(els.sliderH.value),
      commit: true,
    });
  });
}
wireOklchSlider(els.sliderL);
wireOklchSlider(els.sliderC);
wireOklchSlider(els.sliderH);

// Global atmosphere dials
function wireDial(dial) {
  dial.addEventListener("pointerdown", () => {
    state.sliderDragging = true;
    document.body.classList.add("dragging-color");
  });
  dial.addEventListener("input", () => {
    queueLiveAction({
      type: "set_dials",
      chroma: parseFloat(els.dialChroma.value),
      contrast: parseFloat(els.dialContrast.value),
      warmth: parseFloat(els.dialWarmth.value),
      commit: false,
    });
  });
  dial.addEventListener("change", () => {
    state.sliderDragging = false;
    document.body.classList.remove("dragging-color");
    queueLiveAction({
      type: "set_dials",
      chroma: parseFloat(els.dialChroma.value),
      contrast: parseFloat(els.dialContrast.value),
      warmth: parseFloat(els.dialWarmth.value),
      commit: true,
    });
  });
}
wireDial(els.dialChroma);
wireDial(els.dialContrast);
wireDial(els.dialWarmth);

// Preview Tabs
document.querySelectorAll(".tab").forEach((btn) => {
  btn.addEventListener("click", () => switchTab(btn.dataset.tab));
});

function switchTab(tabId) {
  state.activeTab = tabId;
  document.querySelectorAll(".tab").forEach((b) => {
    const active = b.dataset.tab === tabId;
    b.classList.toggle("active", active);
    b.setAttribute("aria-selected", String(active));
  });
  if (state.data) renderEditor(state.data);
}

els.btnFloatToggle.addEventListener("click", () => {
  state.showFloat = !state.showFloat;
  els.lspFloat.hidden = !state.showFloat;
  els.btnFloatToggle.classList.toggle("active", state.showFloat);
});

// Export, Seed, Rename & Help Modals
els.btnExport.addEventListener("click", openExportModal);
els.btnExportSave.addEventListener("click", () => runExport({ force: false, unique: false }));
els.btnExportUnique.addEventListener("click", () => runExport({ force: false, unique: true }));
els.btnExportForce.addEventListener("click", () => runExport({ force: true, unique: false }));
els.btnExportDownload.addEventListener("click", downloadLuaFile);
els.btnExportCopy.addEventListener("click", async () => {
  if (!state.data) return;
  try {
    await navigator.clipboard.writeText(state.data.lua);
    showToast("Copied standalone Lua colorscheme");
  } catch {
    showToast("Select and copy from the Lua preview");
  }
});

els.themeTitle.addEventListener("click", openExportModal);

els.seedPill.addEventListener("click", () => {
  if (!state.data) return;
  els.seedInput.value = state.data.seed_hex;
  els.modalSeed.hidden = false;
  els.seedInput.focus();
  els.seedInput.select();
});

els.btnSeedApply.addEventListener("click", async () => {
  const val = els.seedInput.value.trim();
  if (!val) return;
  await dispatchAction({ type: "set_seed", seed: val });
  els.modalSeed.hidden = true;
});

els.seedInput.addEventListener("keydown", (ev) => {
  if (ev.key === "Enter") els.btnSeedApply.click();
});

els.btnHelp.addEventListener("click", () => {
  els.modalHelp.hidden = false;
});

document.querySelectorAll(".modal-close").forEach((btn) => {
  btn.addEventListener("click", () => {
    $(btn.dataset.close).hidden = true;
  });
});

document.querySelectorAll(".modal-backdrop").forEach((backdrop) => {
  backdrop.addEventListener("click", (ev) => {
    if (ev.target === backdrop) backdrop.hidden = true;
  });
});

// Full-Window Drag-and-Drop Image Mood Extraction
let dragDepth = 0;
window.addEventListener("dragenter", (ev) => {
  if (ev.dataTransfer?.types?.includes("Files")) {
    dragDepth++;
    els.dropOverlay.classList.add("active");
  }
});
window.addEventListener("dragover", (ev) => {
  ev.preventDefault();
});
window.addEventListener("dragleave", () => {
  dragDepth = Math.max(0, dragDepth - 1);
  if (dragDepth === 0) els.dropOverlay.classList.remove("active");
});
window.addEventListener("drop", (ev) => {
  ev.preventDefault();
  dragDepth = 0;
  els.dropOverlay.classList.remove("active");
  const file = ev.dataTransfer?.files?.[0];
  if (file) uploadImageFile(file);
});

// ── Keyboard-First Vim Parity ───────────────────────────────────────────────
window.addEventListener("keydown", (ev) => {
  const tag = document.activeElement?.tagName;
  const typing = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

  if (ev.key === "Escape") {
    els.modalVariations.hidden = true;
    els.modalExport.hidden = true;
    els.modalSeed.hidden = true;
    els.modalHelp.hidden = true;
    return;
  }

  if (typing) return;

  // Variations modal shortcuts
  if (!els.modalVariations.hidden) {
    if (ev.key === " ") {
      ev.preventDefault();
      openVariationsModal();
    } else if (["1", "2", "3", "4"].includes(ev.key)) {
      adoptVariation(Number(ev.key) - 1);
    }
    return;
  }

  if (!els.modalExport.hidden || !els.modalSeed.hidden || !els.modalHelp.hidden) {
    return;
  }

  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "r") {
    ev.preventDefault();
    dispatchAction({ type: "redo" });
    return;
  }
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "z") {
    ev.preventDefault();
    dispatchAction({ type: ev.shiftKey ? "redo" : "undo" });
    return;
  }

  switch (ev.key) {
    case " ":
      ev.preventDefault();
      els.btnRoll.click();
      break;
    case "j":
      stepSelectedRole(1);
      break;
    case "k":
      stepSelectedRole(-1);
      break;
    case "l":
      dispatchAction({ type: "toggle_lock", role: state.selectedRole });
      break;
    case "L":
      dispatchAction({ type: "unlock_all" });
      break;
    case "t":
      dispatchAction({ type: "toggle_polarity" });
      break;
    case "m": {
      const opts = Array.from(els.harmonySelect.options).map((o) => o.value);
      const next = opts[(opts.indexOf(els.harmonySelect.value) + 1) % opts.length];
      dispatchAction({ type: "set_harmony", strategy: next });
      break;
    }
    case "v":
      openVariationsModal();
      break;
    case "e":
      openExportModal();
      break;
    case "a":
      dispatchAction({ type: "auto_contrast", role: state.selectedRole });
      break;
    case "p":
      els.btnFloatToggle.click();
      break;
    case "u":
      dispatchAction({ type: "undo" });
      break;
    case "y":
      els.btnCopyHex.click();
      break;
    case "n":
      dispatchAction({ type: "toggle_nvim_sync" });
      break;
    case "1": switchTab("rust"); break;
    case "2": switchTab("lua"); break;
    case "3": switchTab("tsx"); break;
    case "4": switchTab("diff"); break;
    case "5": switchTab("output"); break;
    case "?":
      els.modalHelp.hidden = false;
      break;
  }
});

function stepSelectedRole(delta) {
  if (!state.data) return;
  const ids = state.data.tokens.map((t) => t.id);
  const idx = ids.indexOf(state.selectedRole);
  const next = ids[(idx + delta + ids.length) % ids.length];
  selectRole(next);
}

// ── Helpers ─────────────────────────────────────────────────────────────────
function showToast(msg) {
  els.toast.textContent = msg;
  els.toast.classList.add("show");
  clearTimeout(state.toastTimer);
  state.toastTimer = setTimeout(() => els.toast.classList.remove("show"), 3200);
}

function hexToRgbObj(hex) {
  const n = parseInt(hex.slice(1), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

function escapeHtml(s) {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

// ── Boot ────────────────────────────────────────────────────────────────────
(async function init() {
  try {
    const data = await apiGet("/api/state");
    applyStudioState(data);
  } catch (err) {
    showToast(`Failed to connect to tempera studio: ${err.message}`);
  }
})();
