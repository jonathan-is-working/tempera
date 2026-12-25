// Renders the embedded Neovim on a canvas and sends it keyboard and mouse input.
// Protocol: https://neovim.io/doc/user/ui.html (ext_linegrid)

const FONT_SIZE = 14;
const LINE_HEIGHT = 1.55;
const FAMILY = getComputedStyle(document.documentElement).getPropertyValue("--mono");

const KEY_NAMES = {
  Enter: "CR", Escape: "Esc", Backspace: "BS", Tab: "Tab", Delete: "Del", Insert: "Insert",
  ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
  Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
};

export class NvimScreen {
  constructor({ screen, canvas, keys, token, onClosed, onFocus, onLeave }) {
    Object.assign(this, { screen, canvas, keys, token, onClosed, onFocus, onLeave });
    this.ctx = canvas.getContext("2d");
    this.outbox = [];
    this.sending = false;
    this.connection = 0;
    this.reset();
    this.measure();
    this.bindInput();
    new ResizeObserver(() => this.fit()).observe(screen);
  }

  reset() {
    this.cols = 0;
    this.rows = 0;
    this.cells = [];
    this.highlights = new Map([[0, {}]]);
    this.colors = { fg: "#ffffff", bg: "#000000", sp: "#ff0000" };
    this.cursor = { row: 0, col: 0 };
    this.modes = [];
    this.mode = 0;
    this.busy = false;
    this.dirty = new Set();
  }

  // ── Connection ─────────────────────────────────────────────────────────────
  async open() {
    const connection = ++this.connection;
    this.reset();
    this.outbox = [];
    this.measure();
    const size = this.targetSize();
    this.requested = size;
    const { epoch } = await this.post("open", size);
    this.poll(connection, epoch);
  }

  async poll(connection, epoch) {
    let closed = null;
    while (!closed && connection === this.connection) {
      try {
        const reply = await this.post("poll", { epoch });
        if (connection !== this.connection) return;
        for (const batch of reply.batches ?? []) this.handle(batch);
        closed = reply.closed;
      } catch {
        closed = "lost";
      }
    }
    if (closed && connection === this.connection) this.onClosed(closed);
  }

  async post(route, body) {
    const res = await fetch(`/api/nvim/${route}`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Tempera-Token": this.token },
      body: JSON.stringify(body),
    });
    const data = await res.json();
    if (!res.ok) throw new Error(data.error);
    return data;
  }

  // One request at a time keeps keystrokes in order.
  async send(event) {
    const last = this.outbox.at(-1);
    if (event.type === "keys" && last?.type === "keys") last.keys += event.keys;
    else this.outbox.push(event);
    if (this.sending) return;
    this.sending = true;
    try {
      while (this.outbox.length) await this.post("input", this.outbox.splice(0));
    } catch {
      this.outbox = [];
    } finally {
      this.sending = false;
    }
  }

  // ── Size ───────────────────────────────────────────────────────────────────
  measure() {
    this.dpr = window.devicePixelRatio || 1;
    this.ctx.font = `${FONT_SIZE}px ${FAMILY}`;
    this.ctx.letterSpacing = "0px";
    const natural = this.ctx.measureText("M").width;
    this.cw = Math.round(natural * this.dpr) / this.dpr;
    this.ch = Math.round(FONT_SIZE * LINE_HEIGHT * this.dpr) / this.dpr;
    this.spacing = this.cw - natural;
  }

  targetSize() {
    return {
      cols: Math.max(20, Math.floor(this.screen.clientWidth / this.cw)),
      rows: Math.max(6, Math.floor(this.screen.clientHeight / this.ch)),
    };
  }

  fit() {
    if (!this.requested) return;
    if ((window.devicePixelRatio || 1) !== this.dpr) {
      this.measure();
      this.resizeCanvas();
    }
    const size = this.targetSize();
    if (size.cols === this.requested.cols && size.rows === this.requested.rows) return;
    this.requested = size;
    this.send({ type: "resize", ...size });
  }

  resizeCanvas() {
    const width = this.cols * this.cw;
    const height = this.rows * this.ch;
    this.canvas.width = Math.round(width * this.dpr);
    this.canvas.height = Math.round(height * this.dpr);
    this.canvas.style.width = `${width}px`;
    this.canvas.style.height = `${height}px`;
    this.markAll();
    this.draw();
  }

  // ── Redraw events ──────────────────────────────────────────────────────────
  handle(batch) {
    for (const [name, ...calls] of batch) {
      const handler = this[`on_${name}`];
      if (handler) for (const args of calls) handler.apply(this, args);
    }
  }

  on_grid_resize(_grid, cols, rows) {
    const old = this.cells;
    this.cells = Array.from({ length: rows }, (_, r) =>
      Array.from({ length: cols }, (_, c) => old[r]?.[c] ?? { text: " ", hl: 0 }));
    this.cols = cols;
    this.rows = rows;
    this.resizeCanvas();
  }

  on_default_colors_set(fg, bg, sp) {
    this.colors = { fg: hex(fg, "#ffffff"), bg: hex(bg, "#000000"), sp: hex(sp, "#ff0000") };
    this.screen.style.background = this.colors.bg;
    this.markAll();
  }

  on_hl_attr_define(id, attrs) {
    this.highlights.set(id, attrs);
    this.markAll();
  }

  on_grid_clear() {
    for (const row of this.cells) for (let c = 0; c < row.length; c++) row[c] = { text: " ", hl: 0 };
    this.markAll();
  }

  on_grid_line(_grid, row, start, cells) {
    let col = start;
    let hl = 0;
    for (const [text, id, repeat = 1] of cells) {
      if (id != null) hl = id;
      for (let i = 0; i < repeat; i++) this.cells[row][col++] = { text, hl };
    }
    this.dirty.add(row);
  }

  on_grid_scroll(_grid, top, bottom, left, right, count) {
    const down = count > 0;
    const first = down ? top : bottom - 1;
    const last = down ? bottom - count : top - count - 1;
    for (let r = first; r !== last; r += down ? 1 : -1) {
      for (let c = left; c < right; c++) this.cells[r][c] = this.cells[r + count][c];
    }
    for (let r = top; r < bottom; r++) this.dirty.add(r);
  }

  on_grid_cursor_goto(_grid, row, col) {
    this.dirty.add(this.cursor.row);
    this.cursor = { row, col };
    this.dirty.add(row);
    this.keys.style.transform = `translate(${col * this.cw}px, ${row * this.ch}px)`;
  }

  on_mode_info_set(_enabled, modes) { this.modes = modes; }
  on_mode_change(_name, index) { this.mode = index; this.dirty.add(this.cursor.row); }
  on_busy_start() { this.busy = true; this.dirty.add(this.cursor.row); }
  on_busy_stop() { this.busy = false; this.dirty.add(this.cursor.row); }
  on_flush() { this.draw(); }

  markAll() { for (let r = 0; r < this.rows; r++) this.dirty.add(r); }

  // ── Drawing ────────────────────────────────────────────────────────────────
  style(id) {
    const a = this.highlights.get(id) ?? {};
    let fg = hex(a.foreground, this.colors.fg);
    let bg = hex(a.background, this.colors.bg);
    if (a.reverse) [fg, bg] = [bg, fg];
    return { ...a, fg, bg, sp: hex(a.special, this.colors.sp) };
  }

  draw() {
    const { ctx, dpr } = this;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.textBaseline = "middle";
    ctx.letterSpacing = `${this.spacing}px`;
    for (const row of this.dirty) if (row < this.rows) this.drawRow(row);
    this.dirty.clear();
    this.drawCursor();
  }

  drawRow(row) {
    const line = this.cells[row];
    const runs = [];
    for (let c = 0; c < this.cols; c++) {
      const run = runs.at(-1);
      if (run && run.hl === line[c].hl) run.end = c + 1;
      else runs.push({ hl: line[c].hl, start: c, end: c + 1 });
    }
    // Backgrounds first, so wide or slanted glyphs are not cut by the next run.
    for (const run of runs) {
      run.style = this.style(run.hl);
      this.ctx.fillStyle = run.style.bg;
      this.ctx.fillRect(run.start * this.cw, row * this.ch, (run.end - run.start) * this.cw, this.ch);
    }
    for (const run of runs) this.drawText(row, run.start, line.slice(run.start, run.end), run.style, run.style.fg);
  }

  drawText(row, col, cells, style, color) {
    const { ctx, cw, ch } = this;
    const x = col * cw;
    const y = row * ch;
    ctx.font = `${style.italic ? "italic " : ""}${style.bold ? "700 " : ""}${FONT_SIZE}px ${FAMILY}`;
    ctx.fillStyle = color;
    const text = cells.map((cell) => cell.text).join("");
    if (/^[\x20-\x7e]*$/.test(text)) {
      if (text.trim()) ctx.fillText(text, x, y + ch / 2);
    } else {
      cells.forEach((cell, i) => {
        if (cell.text.trim()) ctx.fillText(cell.text, x + i * cw, y + ch / 2);
      });
    }

    const width = cells.length * cw;
    ctx.strokeStyle = style.sp;
    ctx.lineWidth = 1;
    if (style.undercurl) {
      ctx.beginPath();
      for (let dx = 0; dx <= width; dx += 1) ctx.lineTo(x + dx, y + ch - 3 + Math.sin(dx * 1.1) * 1.3);
      ctx.stroke();
    } else if (style.underline || style.underdouble || style.underdotted || style.underdashed) {
      ctx.fillStyle = style.special == null ? color : style.sp;
      ctx.fillRect(x, y + ch - 3, width, 1);
    }
    if (style.strikethrough) ctx.fillRect(x, y + ch / 2, width, 1);
  }

  drawCursor() {
    const cell = this.cells[this.cursor.row]?.[this.cursor.col];
    if (!cell || this.busy) return;
    const { ctx, cw, ch } = this;
    const info = this.modes[this.mode] ?? {};
    const x = this.cursor.col * cw;
    const y = this.cursor.row * ch;
    const under = this.style(cell.hl);
    const own = info.attr_id ? this.style(info.attr_id) : { fg: under.bg, bg: under.fg };
    const share = (info.cell_percentage || 100) / 100;

    if (document.activeElement !== this.keys) {
      ctx.strokeStyle = own.bg;
      ctx.lineWidth = 1;
      ctx.strokeRect(x + 0.5, y + 0.5, cw - 1, ch - 1);
      return;
    }
    ctx.fillStyle = own.bg;
    if (info.cursor_shape === "vertical") ctx.fillRect(x, y, Math.max(2, cw * share), ch);
    else if (info.cursor_shape === "horizontal") ctx.fillRect(x, y + ch * (1 - share), cw, ch * share);
    else {
      ctx.fillRect(x, y, cw, ch);
      this.drawText(this.cursor.row, this.cursor.col, [cell], under, own.fg);
    }
  }

  // ── Input ──────────────────────────────────────────────────────────────────
  focus() { this.keys.focus({ preventScroll: true }); }

  bindInput() {
    const { keys, screen } = this;

    for (const type of ["focus", "blur"]) {
      keys.addEventListener(type, () => {
        this.dirty.add(this.cursor.row);
        this.draw();
        this.onFocus(type === "focus");
      });
    }

    keys.addEventListener("keydown", (ev) => {
      if (ev.isComposing || ev.key === "Dead" || ev.key === "Process") return;
      if (ev.key === "Escape" && ev.shiftKey) {
        ev.preventDefault();
        this.onLeave();
        return;
      }
      const input = translateKey(ev);
      if (!input) return;
      ev.preventDefault();
      this.send({ type: "keys", keys: input });
    });

    // Printable text arrives here, including accents and AltGr characters.
    const flushText = () => {
      const text = keys.value;
      keys.value = "";
      if (text) this.send({ type: "keys", keys: text.replaceAll("<", "<lt>") });
    };
    keys.addEventListener("input", (ev) => { if (!ev.isComposing) flushText(); });
    keys.addEventListener("compositionend", flushText);
    keys.addEventListener("paste", (ev) => {
      ev.preventDefault();
      const text = ev.clipboardData.getData("text/plain");
      if (text) this.send({ type: "paste", text });
    });

    this.bindMouse(screen);
  }

  bindMouse(screen) {
    const buttons = ["left", "middle", "right"];
    let held = null;
    let lastCell = "";

    const mouse = (ev, button, action) => {
      const box = this.canvas.getBoundingClientRect();
      const col = clamp(Math.floor((ev.clientX - box.left) / this.cw), 0, this.cols - 1);
      const row = clamp(Math.floor((ev.clientY - box.top) / this.ch), 0, this.rows - 1);
      const cell = `${row},${col}`;
      if (action === "drag" && cell === lastCell) return;
      lastCell = cell;
      const modifier = (ev.ctrlKey ? "C" : "") + (ev.shiftKey ? "S" : "") + (ev.altKey ? "A" : "");
      this.send({ type: "mouse", button, action, modifier, row, col });
    };

    screen.addEventListener("pointerdown", (ev) => {
      if (ev.target.closest(".notice")) return;
      ev.preventDefault();
      this.focus();
      held = buttons[ev.button];
      if (!held) return;
      screen.setPointerCapture(ev.pointerId);
      mouse(ev, held, "press");
    });
    screen.addEventListener("pointermove", (ev) => { if (held) mouse(ev, held, "drag"); });
    const release = (ev) => {
      if (held) mouse(ev, held, "release");
      held = null;
    };
    screen.addEventListener("pointerup", release);
    screen.addEventListener("pointercancel", release);
    screen.addEventListener("contextmenu", (ev) => ev.preventDefault());

    let travel = 0;
    screen.addEventListener("wheel", (ev) => {
      if (ev.ctrlKey || ev.target.closest(".notice")) return;
      ev.preventDefault();
      travel += ev.deltaMode === 1 ? ev.deltaY * this.ch : ev.deltaY;
      const notch = this.ch * 3;
      while (Math.abs(travel) >= notch) {
        mouse(ev, "wheel", travel > 0 ? "down" : "up");
        travel -= Math.sign(travel) * notch;
      }
    }, { passive: false });
  }
}

// Returns Neovim key notation, or null when the browser should produce the text itself.
function translateKey(ev) {
  if (ev.metaKey) return null;
  const altGraph = ev.getModifierState("AltGraph");
  const ctrl = ev.ctrlKey && !altGraph;
  const alt = ev.altKey && !altGraph;
  const named = KEY_NAMES[ev.key] ?? (/^F\d{1,2}$/.test(ev.key) ? ev.key : null);

  if (!named) {
    if (ev.key.length !== 1 || (!ctrl && !alt)) return null;
    // Ctrl+Shift+V pastes and Ctrl+Shift+C copies in the browser.
    if (ctrl && ev.shiftKey && /^[vc]$/i.test(ev.key)) return null;
  }
  const name = named ?? (ev.key === " " ? "Space" : ev.key === "<" ? "lt" : ev.key);
  const shift = named && ev.shiftKey;
  return `<${ctrl ? "C-" : ""}${shift ? "S-" : ""}${alt ? "A-" : ""}${name}>`;
}

function hex(value, fallback) {
  return value == null || value < 0 ? fallback : `#${value.toString(16).padStart(6, "0")}`;
}

function clamp(value, low, high) {
  return Math.min(high, Math.max(low, value));
}
