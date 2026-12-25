// A Neovim look-alike: CodeMirror with Vim keys, dressed with the exported highlight groups.
import { autocompletion, acceptCompletion, completeAnyWord } from "@codemirror/autocomplete";
import { defaultKeymap, history } from "@codemirror/commands";
import { javascript } from "@codemirror/lang-javascript";
import { python } from "@codemirror/lang-python";
import { rust } from "@codemirror/lang-rust";
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { diff } from "@codemirror/legacy-modes/mode/diff";
import { lua } from "@codemirror/legacy-modes/mode/lua";
import { Compartment, EditorState, RangeSet, StateField } from "@codemirror/state";
import {
  Decoration, EditorView, GutterMarker, MatchDecorator, ViewPlugin, WidgetType,
  drawSelection, gutter, highlightActiveLine, keymap, showPanel,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import { Vim, getCM, vim } from "@replit/codemirror-vim";

import canvasTsx from "./files/canvas.tsx";
import changesDiff from "./files/changes.diff";
import mixerPy from "./files/mixer.py";
import paletteRs from "./files/palette.rs";
import readmeMd from "./files/README.md";
import studioLua from "./files/studio.lua";
import { cssName, markdown, renderMarkdown } from "./markdown.js";
import { Shell } from "./shell.js";
import { Smear } from "./smear.js";

// ── Highlight groups ─────────────────────────────────────────────────────────
const SYNTAX = [
  [t.keyword, "@keyword"], [t.controlKeyword, "@keyword.conditional"], [t.definitionKeyword, "@keyword.function"],
  [t.modifier, "@keyword"], [t.moduleKeyword, "@keyword.import"], [t.operatorKeyword, "@keyword.operator"],
  [t.self, "@variable.builtin"], [t.comment, "@comment"], [t.docComment, "@comment.documentation"],
  [t.string, "@string"], [t.special(t.string), "@string.special"], [t.escape, "@string.escape"], [t.character, "@string.escape"],
  [t.number, "@number"], [t.bool, "@boolean"], [t.null, "@constant.builtin"], [t.atom, "@constant.builtin"],
  [t.typeName, "@type"], [t.className, "@type"], [t.namespace, "@module"], [t.macroName, "@function.macro"],
  [t.function(t.variableName), "@function"], [t.function(t.propertyName), "@function.method"],
  [t.function(t.definition(t.variableName)), "@function"], [t.definition(t.typeName), "@type.definition"],
  [t.propertyName, "@property"], [t.variableName, "@variable"], [t.constant(t.variableName), "@constant"],
  [t.standard(t.variableName), "@function.builtin"], [t.operator, "@operator"], [t.punctuation, "@punctuation.delimiter"],
  [t.bracket, "@punctuation.bracket"], [t.meta, "@attribute"], [t.tagName, "@tag"], [t.attributeName, "@tag.attribute"],
  [t.angleBracket, "@tag.delimiter"], [t.heading, "RenderMarkdownH4"],
  [t.heading1, "RenderMarkdownH1"], [t.heading2, "RenderMarkdownH2"], [t.heading3, "RenderMarkdownH3"],
  [t.strong, "@markup.strong"], [t.emphasis, "@markup.italic"], [t.strikethrough, "@markup.strikethrough"],
  [t.quote, "@markup.quote"], [t.link, "@markup.link.label"], [t.url, "@markup.link"],
  [t.inserted, "Added"], [t.deleted, "Removed"],
];
const syntax = syntaxHighlighting(HighlightStyle.define(SYNTAX.map(([tag, group]) => ({ tag, class: cssName(group) }))));

const sheet = document.head.appendChild(document.createElement("style"));

/** Turns the exported highlight groups into CSS, so the preview shows exactly what the file contains. */
export function paintGroups(groups, terminal) {
  const resolve = (name, depth = 0) => {
    const group = groups[name] ?? {};
    return group.link && depth < 8 ? resolve(group.link, depth + 1) : group;
  };
  const declarations = (name) => {
    const g = resolve(name);
    const lines = [g.underline && "underline", g.undercurl && "underline wavy", g.strikethrough && "line-through"].filter(Boolean);
    return [
      g.fg && `color:${g.fg}`, g.bg && `background-color:${g.bg}`, g.bold && "font-weight:700", g.italic && "font-style:italic",
      lines.length && `text-decoration:${lines.join(" ")}${g.sp ? ` ${g.sp}` : ""}`,
    ].filter(Boolean).join(";");
  };
  const rule = (selector, group) => `${selector}{${declarations(group)}}`;
  // For the places where CodeMirror brings colors of its own.
  const force = (selector, group) => `${selector}{${declarations(group).split(";").map((d) => `${d}!important`).join(";")}}`;
  sheet.textContent = [
    ...Object.keys(groups).map((name) => rule(`.${cssName(name)}`, name)),
    ...terminal.map((color, i) => `.term-${i}{color:${color}}`),
    rule(".nv .cm-editor", "Normal"),
    rule(".nv .md-h2", "RenderMarkdownH2"),
    rule(".nv .cm-activeLine", "CursorLine"),
    rule(".nv .cm-gutters", "LineNr"),
    rule(".nv .nr-now", "CursorLineNr"),
    force(".nv .cm-selectionBackground", "Visual"),
    force(".nv .cm-searchMatch", "Search"),
    force(".nv .cm-tooltip-autocomplete", "Pmenu"),
    force(".nv .cm-tooltip-autocomplete li[aria-selected]", "PmenuSel"),
    ...WORD_GROUPS.map((group) => force(`.nv .word-${cssName(group)}, .nv .word-${cssName(group)} *`, group)),
    `.nv .cm-fat-cursor{background:${resolve("Cursor").bg}!important;color:${resolve("Cursor").fg}!important}`,
    `.nv .cm-editor:not(.cm-focused) .cm-fat-cursor{background:none!important;outline:1px solid ${resolve("Cursor").bg}!important}`,
    `.nv .smear{background:${resolve("Cursor").bg}}`,
    `.nv .cm-cursor-primary{border-left:2px solid ${resolve("Cursor").bg}}`,
  ].join("\n");
}

// ── Sample files ─────────────────────────────────────────────────────────────
const FILES = [
  { name: "palette.rs", type: "rust", text: paletteRs, language: rust() },
  { name: "canvas.tsx", type: "TypeScript", text: canvasTsx, language: javascript({ jsx: true, typescript: true }) },
  { name: "mixer.py", type: "python", text: mixerPy, language: python() },
  { name: "README.md", type: "markdown", text: readmeMd, language: markdown({ python: python().language }), page: true },
  { name: "studio.lua", type: "lua", text: studioLua, language: StreamLanguage.define(lua) },
  { name: "changes.diff", type: "diff", text: changesDiff, language: StreamLanguage.define(diff) },
  { name: "your-theme.lua", type: "lua", text: "", language: StreamLanguage.define(lua), readOnly: true, isTheme: true },
];

// Icons and their colors on [dark, light], from nvim-web-devicons. They do not follow the theme there
// either. TypeScript is the square logo in its own blue, and diff is lightened to be seen on dark.
const ICONS = {
  python: ["\ue606", "#ffbc03", "#805e02"], markdown: ["\uf48a", "#dddddd", "#4a4a4a"],
  rust: ["\ue68b", "#dea584", "#6f5242"], TypeScript: ["\u{f06e6}", "#4a9be0", "#3178c6"],
  lua: ["\ue620", "#51a0cf", "#366b8a"], diff: ["\ue728", "#8a9ba3", "#41535b"],
};
const GLYPH = { branch: "\ue725", error: "\uf057", warn: "\uf071", close: "\uf00d", folder: "\uf07c", modified: "\u25cf" };

function make(tag, className, ...children) {
  const node = document.createElement(tag);
  node.className = className;
  if (tag === "button") { node.type = "button"; node.tabIndex = -1; }
  node.append(...children);
  return node;
}

function glyph(text, className = "") {
  const node = make("span", `icon ${className}`, text);
  node.setAttribute("aria-hidden", "true");
  return node;
}

function fileIcon(file) {
  const [text, dark, light] = ICONS[file.type];
  const node = glyph(text);
  node.style.color = `light-dark(${light}, ${dark})`;
  return node;
}

const DOCS = {
  solve_contrast: ["fn solve_contrast(&self, canvas: Rgb, target: f64) -> Oklch", "Finds the lightness that reaches target contrast on canvas."],
  glaze: ["pub fn glaze(&self, canvas: Rgb, vivid: bool) -> Result<Rgb, Error>", "Returns this pigment as it will appear on canvas."],
  Pigment: ["pub struct Pigment", "One pigment of the palette, stored in OKLCH."],
};

class VirtualText extends WidgetType {
  constructor(text, group) { super(); this.text = text; this.group = group; }
  eq(other) { return other.text === this.text; }
  toDOM() {
    const node = document.createElement("span");
    node.className = `virtual ${cssName(this.group)}`;
    node.textContent = `■ ${this.text}`;
    return node;
  }
}

class Sign extends GutterMarker {
  constructor(text, group) { super(); this.text = text; this.elementClass = cssName(group); }
  toDOM() { return document.createTextNode(this.text); }
}

/** Keeps decorations attached to their text while the file is edited. */
const follow = (create, provide) => StateField.define({
  create, update: (value, tr) => value.map(tr.changes), provide,
});

function decorationsFor(file) {
  if (file.type === "diff") {
    const groups = { "+": "DiffAdd", "-": "DiffDelete", "@": "DiffChange" };
    return [follow((state) => {
      const lines = [];
      for (let n = 1; n <= state.doc.lines; n++) {
        const line = state.doc.line(n);
        const group = /^(\+\+\+|---)/.test(line.text) ? null : groups[line.text[0]];
        if (group) lines.push(Decoration.line({ class: cssName(group) }).range(line.from));
      }
      return Decoration.set(lines);
    }, (f) => EditorView.decorations.from(f))];
  }
  if (file.name !== "palette.rs") return [];

  const problems = [
    ["label", "unused variable: `label`", "Warn", GLYPH.warn],
    ["missing_glaze", "cannot find value `missing_glaze` in this scope", "Error", GLYPH.error],
  ].map(([text, message, level, sign]) => ({ from: file.text.indexOf(text), text, message, level, sign }));
  const lineAt = (state, text) => state.doc.lineAt(file.text.indexOf(text)).from;
  return [
    follow((state) => Decoration.set(problems.flatMap(({ from, text, message, level }) => [
      Decoration.mark({ class: cssName(`DiagnosticUnderline${level}`) }).range(from, from + text.length),
      Decoration.widget({ widget: new VirtualText(message, `DiagnosticVirtualText${level}`), side: 1 }).range(state.doc.lineAt(from).to),
    ]), true), (f) => EditorView.decorations.from(f)),
    follow((state) => RangeSet.of([
      ...problems.map(({ from, level, sign }) => new Sign(sign, `DiagnosticSign${level}`).range(state.doc.lineAt(from).from)),
      new Sign("▎", "GitSignsAdd").range(lineAt(state, "pub chroma")),
      new Sign("▎", "GitSignsAdd").range(lineAt(state, "pub hue")),
      new Sign("▎", "GitSignsChange").range(lineAt(state, "pub fn glaze")),
    ], true), (f) => gutter({ class: "signs", markers: (view) => view.state.field(f), initialSpacer: () => new Sign(GLYPH.warn, "SignColumn") })),
  ];
}

/** Words that the parsers leave plain, but that Neovim colors. Rules are [pattern, highlight group]. */
const WORDS = [[/\bTODO\b/, "@comment.todo"], [/(?<=#\[)\w+/, "@attribute"]];
const PYTHON_WORDS = [
  [/(?<=@)\w+/, "@attribute"], [/\bfrom\b/, "@keyword.import"], [/\bself\b/, "@variable.builtin"],
  [/\b(?:str|int|float|bool|list)\b/, "@type.builtin"], [/(?<!")\bPigment\b/, "@type"], [/\b[A-Z]+_[A-Z]+\b/, "@constant"],
];
const WORD_GROUPS = [...WORDS, ...PYTHON_WORDS].map(([, group]) => group);

function colorWords(words) {
  const matcher = new MatchDecorator({
    regexp: new RegExp(words.map(([pattern]) => `(${pattern.source})`).join("|"), "g"),
    decoration: (match) => Decoration.mark({ class: `word-${cssName(words[match.slice(1).findIndex(Boolean)][1])}` }),
  });
  return ViewPlugin.define((view) => ({
    decorations: matcher.createDeco(view),
    update(u) { this.decorations = matcher.updateDeco(u, this.decorations); },
  }), { decorations: (p) => p.decorations });
}

/** Shows the line drawn above a heading on line 1, which is outside of the text. */
const keepTop = EditorView.updateListener.of((u) => {
  if (u.selectionSet && u.state.doc.lineAt(u.state.selection.main.head).number === 1) {
    requestAnimationFrame(() => { u.view.scrollDOM.scrollTop = 0; });
  }
});

class LineNumber extends GutterMarker {
  constructor(text, current) { super(); this.text = text; this.elementClass = current ? "nr-now" : ""; }
  eq(other) { return other.text === this.text && other.elementClass === this.elementClass; }
  toDOM() { return document.createTextNode(this.text); }
}
const relativeNumbers = gutter({
  class: "numbers",
  lineMarker(view, block) {
    const { doc, selection } = view.state;
    const here = doc.lineAt(selection.main.head).number;
    const n = doc.lineAt(block.from).number;
    return new LineNumber(String(n === here ? n : Math.abs(n - here)), n === here);
  },
  lineMarkerChange: (u) => u.selectionSet || u.docChanged,
  initialSpacer: () => new LineNumber("000", false),
});

// ── The editor ───────────────────────────────────────────────────────────────
export class Preview {
  constructor({ root, onFocus, onLeave, onPick }) {
    this.files = FILES.map((file) => ({ ...file, modified: false, open: true }));
    this.readOnly = new Compartment();
    this.root = root;
    this.tabs = root.querySelector(".tabs");
    [this.before, this.after] = root.querySelectorAll(".more");
    for (const [button, side] of [[this.before, -1], [this.after, 1]]) {
      button.addEventListener("click", () => { this.tabs.scrollBy({ left: side * this.tabs.clientWidth * 0.6 }); });
    }
    this.tabs.addEventListener("scroll", () => this.countHidden());
    this.tabs.addEventListener("wheel", (ev) => {
      if (this.tabs.scrollWidth <= this.tabs.clientWidth) return;
      ev.preventDefault();
      this.tabs.scrollLeft += ev.deltaY || ev.deltaX;
    }, { passive: false });
    new ResizeObserver(() => this.countHidden()).observe(this.tabs);
    this.tree = root.querySelector(".tree");
    this.body = root.querySelector(".body");
    this.mode = "NORMAL";
    this.message = "";
    for (const file of this.files) file.state = this.createState(file);
    this.file = this.files[0];
    this.view = new EditorView({ state: this.file.state, parent: this.body });
    this.smear = new Smear(this.body, this.view);
    this.listen();
    this.defineKeys();
    this.renderTabs();

    root.addEventListener("focusin", () => onFocus(true));
    root.addEventListener("focusout", (ev) => { if (!root.contains(ev.relatedTarget)) { this.hideHover(); onFocus(false); } });
    root.addEventListener("keydown", (ev) => {
      this.hideHover();
      if (this.menu && this.leaderKey(ev)) return;
      if (ev.key === "Escape" && ev.shiftKey) {
        ev.preventDefault();
        ev.stopPropagation();
        onLeave();
      }
    }, true);
    root.addEventListener("pointerdown", (ev) => {
      this.hideHover();
      if (!this.menu?.contains(ev.target)) this.closeMenu();
      if (this.window && !this.window.contains(ev.target)) this.closeWindow();
    });
    this.body.addEventListener("click", (ev) => {
      const word = ev.target.closest(".cm-line span");
      if (word && this.view.state.selection.main.empty) onPick(getComputedStyle(word).color);
    });
  }

  createState(file) {
    return EditorState.create({
      doc: file.text,
      // On a line without markup, so that every heading shows rendered.
      selection: { anchor: file.page ? file.text.indexOf("Paint") : 0 },
      extensions: [
        vim({ status: false }),
        history(),
        // Neovim does not blink its cursor.
        drawSelection({ cursorBlinkRate: 0 }),
        highlightActiveLine(),
        ...decorationsFor(file),
        // Markdown opens as a page to read: centered, wrapped, without line numbers.
        file.page ? [renderMarkdown, keepTop, EditorView.lineWrapping, EditorView.editorAttributes.of({ class: "page" })] : relativeNumbers,
        colorWords(file.type === "python" ? [...WORDS, ...PYTHON_WORDS] : WORDS),
        syntax,
        file.language ?? [],
        autocompletion({ override: file.readOnly ? [] : [completeAnyWord], icons: false }),
        keymap.of([{ key: "Tab", run: acceptCompletion }, ...defaultKeymap]),
        EditorState.readOnly.of(Boolean(file.readOnly)),
        EditorView.contentAttributes.of({ "aria-label": `${file.name}, press Shift and Escape to leave`, spellcheck: "false" }),
        showPanel.of(() => ({ dom: this.statusLine(), update: () => this.renderStatus() })),
        EditorView.updateListener.of((u) => {
          if (u.selectionSet || u.docChanged || u.focusChanged) this.smear?.moved();
          if (u.docChanged && !file.readOnly && !file.modified) {
            file.modified = true;
            this.renderTabs();
          }
        }),
      ],
    });
  }

  statusLine() {
    if (!this.status) {
      const [mode, branch, name, problems, type, place] =
        ["mode", "branch", "name", "problems", "type", "place"].map((part) => make("span", part));
      problems.append(
        make("span", cssName("DiagnosticError"), glyph(GLYPH.error), "1"),
        make("span", cssName("DiagnosticWarn"), glyph(GLYPH.warn), "1"),
      );
      branch.append(glyph(GLYPH.branch), "main");
      const line = make("div", `line ${cssName("StatusLine")}`, mode, branch, name, problems, type, place);
      const message = make("div", "message");
      this.status = make("div", "status", line, message);
      this.parts = { mode, name, problems, type, place, message };
    }
    return this.status;
  }

  renderStatus() {
    if (!this.view) return;
    const { doc, selection } = this.view.state;
    const line = doc.lineAt(selection.main.head);
    const share = Math.round((line.number / doc.lines) * 100);
    const { mode, name, problems, type, place, message } = this.parts;
    mode.textContent = this.mode;
    name.textContent = `${this.file.name}${this.file.modified ? " [+]" : ""}`;
    problems.hidden = this.file.name !== "palette.rs";
    type.replaceChildren(fileIcon(this.file), this.file.type);
    place.textContent =
      `${line.number}:${selection.main.head - line.from + 1}  ${line.number === 1 ? "Top" : share === 100 ? "Bot" : `${share}%`}`;
    message.textContent = this.message;
  }

  say(message) {
    this.message = message;
    this.renderStatus();
  }

  /** Vim state belongs to the view's plugin, which is new after every file switch. */
  listen() {
    const names = { normal: "NORMAL", insert: "INSERT", replace: "REPLACE", visual: "VISUAL" };
    getCM(this.view).on("vim-mode-change", ({ mode, subMode }) => {
      this.mode = subMode === "linewise" ? "V-LINE" : subMode === "blockwise" ? "V-BLOCK" : names[mode] ?? "NORMAL";
      this.message = "";
      this.renderStatus();
    });
    this.mode = "NORMAL";
    this.renderStatus();
  }

  open(name) {
    const file = this.files.find((f) => f.name === name);
    if (!file) return this.say(`E325: No file called ${name} here`);
    this.closeMenu();
    this.closeWindow();
    file.open = true;
    if (file !== this.file) {
      const hadFocus = this.view.hasFocus;
      this.file.state = this.view.state;
      this.file = file;
      this.view.setState(file.state);
      this.message = "";
      this.listen();
      this.syncTheme();
      if (hadFocus) this.view.focus();
      this.smear.moved();
    }
    this.renderTabs();
  }

  step(direction) {
    const open = this.files.filter((file) => file.open);
    this.open(open[(open.indexOf(this.file) + direction + open.length) % open.length].name);
  }

  /** Takes a file off the tab line. It keeps its changes and stays in the file list. */
  close(file) {
    if (this.files.filter((f) => f.open).length === 1) return this.say("This is the last open file");
    if (file === this.file) this.step(1);
    file.open = false;
    this.renderTabs();
    this.say(`Closed ${file.name}. Space e shows every file`);
  }

  setTheme(lua) {
    this.themeText = lua;
    this.syncTheme();
  }

  /** The theme buffer always shows the file as it would be exported now. */
  syncTheme() {
    if (!this.file.isTheme || this.themeText == null) return;
    const { doc } = this.view.state;
    if (doc.toString() !== this.themeText) {
      this.view.dispatch({ changes: { from: 0, to: doc.length, insert: this.themeText } });
    }
  }

  renderTabs() {
    this.tabs.className = "tabs";
    this.tabs.parentNode.classList.add(cssName("TabLineFill"));
    this.tabs.replaceChildren(...this.files.filter((file) => file.open).map((file) => {
      const name = make("button", "tab-name", fileIcon(file), file.name);
      if (file.name === "palette.rs") name.append(make("span", `count ${cssName("DiagnosticError")}`, glyph(GLYPH.error), "1"));
      name.addEventListener("click", () => { this.open(file.name); this.focus(); });
      const close = make("button", "tab-close", glyph(file.modified ? GLYPH.modified : GLYPH.close, file.modified ? "dot" : ""));
      close.setAttribute("aria-label", `Close ${file.name}`);
      close.addEventListener("click", () => { this.close(file); this.focus(); });
      const here = file === this.file;
      const tab = make("div", `tab ${here ? "here" : ""} ${cssName(here ? "TabLineSel" : "TabLine")}`, name, close);
      // The middle button closes a tab, as with the mouse in Neovim tab plugins.
      tab.addEventListener("auxclick", (ev) => { if (ev.button === 1) { this.close(file); this.focus(); } });
      // Otherwise the browser would scroll, or paste into the preview on Linux.
      for (const type of ["mousedown", "mouseup", "auxclick"]) {
        tab.addEventListener(type, (ev) => { if (ev.button === 1) ev.preventDefault(); });
      }
      return tab;
    }));
    this.tabs.querySelector(".here")?.scrollIntoView({ block: "nearest", inline: "nearest" });
    this.countHidden();
    this.renderTree();
    this.renderStatus();
  }

  /** Shows how many tabs do not fit on each side, as tab line plugins do. */
  countHidden() {
    const box = this.tabs.getBoundingClientRect();
    const tabs = [...this.tabs.children].map((tab) => tab.getBoundingClientRect());
    const left = tabs.filter((tab) => tab.left < box.left - 8).length;
    const right = tabs.filter((tab) => tab.right > box.right + 8).length;
    this.before.textContent = `‹ ${left}`;
    this.after.textContent = `${right} ›`;
    this.before.hidden = !left;
    this.after.hidden = !right;
  }

  renderTree() {
    const title = make("div", `title ${cssName("Directory")}`, glyph(GLYPH.folder), "tempera");
    this.tree.replaceChildren(title, ...this.files.map((file) => {
      const row = make("button", file === this.file ? "here" : "", fileIcon(file), file.name);
      row.addEventListener("click", () => { this.open(file.name); this.focus(); });
      return row;
    }));
  }

  toggleTree() {
    this.tree.hidden = !this.tree.hidden;
    if (this.tree.hidden) this.focus();
    else this.tree.querySelector(".here")?.focus();
  }

  // ── Space menu and floating windows ──
  leaderActions() {
    return {
      e: ["File tree", () => this.toggleTree()],
      f: ["Find", () => this.openFinder(), "\uf002"],
      t: ["Terminal", () => this.openTerminal()],
      c: ["Close tab", () => this.close(this.file)],
    };
  }

  /** The menu waits for one key, like which-key.nvim. */
  openMenu() {
    this.closeMenu();
    this.closeWindow();
    this.focus();
    const button = (className, run, ...children) => {
      const item = make("button", className, ...children);
      item.addEventListener("click", () => { this.closeMenu(); run(); });
      return item;
    };
    const part = (group, text) => make("span", cssName(group), text);
    const items = Object.entries(this.leaderActions()).map(([key, [text, run, icon]]) => button("", run,
      part("WhichKey", key), part("WhichKeySeparator", " - "), part(icon ? "WhichKeyGroup" : "WhichKeyDesc", icon ? `${icon} ${text}` : text)));
    const leave = (icon, text) => button("", () => this.focus(), part("WhichKey", icon), part("WhichKeySeparator", ` ${text}`));
    this.menu = make("div", `menu-keys ${cssName("WhichKeyNormal")}`,
      make("div", "menu-items", ...items),
      make("div", "menu-foot", part("WhichKeyGroup", "\u{f1050}"), make("div", "", leave("\u{f12b7}", "close"), leave("\u{f006e}", "back"))));
    this.root.append(this.menu);
  }

  closeMenu() {
    this.menu?.remove();
    this.menu = null;
  }

  /** Returns true when the key was meant for the menu. */
  leaderKey(ev) {
    if (["Shift", "Control", "Alt", "Meta"].includes(ev.key)) return true;
    if (ev.ctrlKey || ev.metaKey || ev.altKey || (ev.key === "Escape" && ev.shiftKey)) {
      this.closeMenu();
      return false;
    }
    ev.preventDefault();
    ev.stopPropagation();
    // Holding Space down must not close the menu it just opened.
    if (ev.repeat) return true;
    this.closeMenu();
    this.leaderActions()[ev.key]?.[1]();
    return true;
  }

  /** A centered window with a border. Escape or a click outside closes it. */
  openWindow(title, className, ...children) {
    this.closeWindow();
    const heading = make("div", `window-title ${cssName("FloatTitle")}`, title);
    this.window = make("div", `window ${className} ${cssName("NormalFloat")}`, heading, ...children);
    this.window.setAttribute("role", "dialog");
    this.window.setAttribute("aria-label", title);
    this.window.addEventListener("keydown", (ev) => {
      if (ev.key !== "Escape" || ev.shiftKey) return;
      ev.preventDefault();
      this.closeWindow();
      this.focus();
    });
    this.root.append(this.window);
  }

  closeWindow() {
    this.window?.remove();
    this.window = null;
  }

  openTerminal() {
    this.shell ??= new Shell({
      files: () => this.files.map((file) => [file.name, file === this.file ? this.view.state.doc.toString() : file.state.doc.toString()]),
      onExit: () => { this.closeWindow(); this.focus(); },
    });
    this.openWindow("Terminal", "terminal", this.shell.node);
    this.shell.focus();
  }

  /** Opens on the list, where the Vim keys move. `/` or `i` types a name, and Escape goes back to the list. */
  openFinder() {
    const input = make("input", "");
    input.placeholder = "/ to search";
    input.setAttribute("aria-label", "File name");
    input.spellcheck = false;
    const list = make("div", "found");
    list.tabIndex = -1;
    list.setAttribute("aria-label", "Files. j and k move, Enter opens, slash searches");
    let found = [];
    let at = 0;
    const choose = (file) => { this.open(file.name); this.focus(); };
    const show = () => {
      const query = input.value.toLowerCase();
      found = this.files.filter((file) => file.name.toLowerCase().includes(query));
      at = Math.max(0, Math.min(at, found.length - 1));
      list.replaceChildren(...found.map((file, i) => {
        const start = file.name.toLowerCase().indexOf(query);
        const row = make("button", i === at ? cssName("TelescopeSelection") : "", fileIcon(file), file.name.slice(0, start),
          make("span", cssName("TelescopeMatching"), file.name.slice(start, start + query.length)), file.name.slice(start + query.length));
        row.tabIndex = -1;
        row.addEventListener("click", () => choose(file));
        return row;
      }));
      if (!found.length) list.append(make("div", cssName("@comment"), "No file with this name"));
    };
    input.addEventListener("input", () => { at = 0; show(); });
    const go = (to) => {
      at = to;
      show();
      list.children[at]?.scrollIntoView({ block: "nearest" });
    };
    input.addEventListener("keydown", (ev) => {
      if (ev.isComposing) return;
      const move = { ArrowDown: 1, ArrowUp: -1 }[ev.key] ?? (ev.ctrlKey ? { n: 1, j: 1, p: -1, k: -1 }[ev.key] : undefined);
      if (move) go(at + move);
      else if (ev.key === "Enter" && found[at]) choose(found[at]);
      else if (ev.key === "Escape" && !ev.shiftKey) list.focus();
      else return;
      ev.preventDefault();
      ev.stopPropagation();
    });
    let last = "";
    list.addEventListener("keydown", (ev) => {
      if (ev.metaKey || ev.altKey || (ev.key === "Escape" && ev.shiftKey)) return;
      const move = { j: 1, ArrowDown: 1, n: ev.ctrlKey ? 1 : 0, k: -1, ArrowUp: -1, p: ev.ctrlKey ? -1 : 0 }[ev.key];
      if (ev.ctrlKey && !move) return;
      // The page has its own one-letter keys, which must not run from here.
      ev.preventDefault();
      ev.stopPropagation();
      if (move) go(at + move);
      else if (ev.key === "g" && last === "g") go(0);
      else if (ev.key === "G") go(found.length - 1);
      else if ((ev.key === "Enter" || ev.key === "l") && found[at]) choose(found[at]);
      else if (["/", "i", "a"].includes(ev.key)) input.focus();
      else if (ev.key === "Escape" || ev.key === "q") {
        this.closeWindow();
        this.focus();
      }
      last = ev.key === "g" && last !== "g" ? "g" : "";
    });
    this.openWindow("Find a file", "finder", make("label", "", make("span", cssName("TelescopeMatching"), "> "), input), list);
    at = Math.max(0, this.files.indexOf(this.file));
    show();
    list.focus();
  }

  openCommandLine() {
    this.focus();
    Vim.handleKey(getCM(this.view), ":", "user");
  }

  hover() {
    this.hideHover();
    const { state } = this.view;
    const word = state.wordAt(state.selection.main.head);
    const docs = word && DOCS[state.sliceDoc(word.from, word.to)];
    if (!docs) return this.say("No information available");
    const at = this.view.coordsAtPos(word.from);
    const box = this.body.getBoundingClientRect();
    this.float = document.createElement("div");
    this.float.className = `float ${cssName("NormalFloat")}`;
    const signature = document.createElement("div");
    signature.className = cssName("@function");
    signature.textContent = docs[0];
    this.float.append(signature, docs[1]);
    this.body.append(this.float);
    const { width, height } = this.float.getBoundingClientRect();
    const above = at.top - box.top - height - 4;
    this.float.style.left = `${Math.max(0, Math.min(at.left - box.left, box.width - width))}px`;
    this.float.style.top = `${above > 0 ? above : at.bottom - box.top + 4}px`;
  }

  hideHover() {
    this.float?.remove();
    this.float = null;
  }

  defineKeys() {
    // Space is the leader here, so it must not move the cursor.
    Vim.unmap("<Space>");
    const action = (keys, name, run) => {
      Vim.defineAction(name, run);
      Vim.mapCommand(keys, "action", name, {}, { context: "normal" });
    };
    action("<Space>", "leader", () => this.openMenu());
    action("K", "hover", () => this.hover());
    action("L", "nextFile", () => this.step(1));
    action("H", "previousFile", () => this.step(-1));

    const write = () => {
      this.file.modified = false;
      this.renderTabs();
      this.say(`"${this.file.name}" ${this.view.state.doc.lines}L written (only in this page)`);
    };
    const quit = () => this.say("This is a preview, there is nothing to quit. Shift+Esc goes back to the panels");
    // Commands run while the command line is still closing, so report just after.
    const later = (run) => (_cm, params) => setTimeout(() => run(params));
    Vim.defineEx("write", "w", later(write));
    Vim.defineEx("quit", "q", later(quit));
    Vim.defineEx("qall", "qa", later(quit));
    Vim.defineEx("wq", "wq", later(() => { write(); quit(); }));
    Vim.defineEx("edit", "e", later(({ args }) => (args ? this.open(args[0]) : this.say(`"${this.file.name}"`))));
    Vim.defineEx("bnext", "bn", later(() => this.step(1)));
    Vim.defineEx("bprevious", "bp", later(() => this.step(-1)));
    Vim.defineEx("bdelete", "bd", later(() => this.close(this.file)));
    Vim.defineEx("terminal", "term", later(() => this.openTerminal()));
    Vim.defineEx("Explore", "Ex", later(() => this.toggleTree()));

    this.tree.addEventListener("keydown", (ev) => {
      const move = { j: 1, ArrowDown: 1, k: -1, ArrowUp: -1 }[ev.key];
      const row = document.activeElement;
      if (move) (move > 0 ? row.nextElementSibling : row.previousElementSibling)?.focus?.();
      else if (ev.key === "Escape" || ev.key === "q" || ev.key === "e") this.toggleTree();
      else return;
      ev.preventDefault();
    });
  }

  focus() { this.view.focus(); }
}
