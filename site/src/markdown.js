// Shows markdown the way render-markdown.nvim does: marks are hidden and drawn as symbols,
// except on the line of the cursor, which stays raw so it can be edited.
import { Language, LanguageSupport, defineLanguageFacet, ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { StateField } from "@codemirror/state";
import { Decoration, EditorView, WidgetType } from "@codemirror/view";
import { GFM, parseCode, parser } from "@lezer/markdown";

/** The CSS class of a Neovim highlight group. */
export const cssName = (group) => `hl-${group.replace(/[^\w]/g, "_")}`;

/** `languages` maps the name after ``` to the language that colors the block. */
export function markdown(languages) {
  const code = parseCode({ codeParser: (info) => languages[info]?.parser ?? null });
  return new LanguageSupport(new Language(defineLanguageFacet(), parser.configure([GFM, code]), [], "markdown"));
}

const HEADING_ICONS = ["", "", "◆ ", "· ", "· ", "· "];
const BULLETS = ["•", "◦", "▪", "‣"];

/** Text in place of the marks. `parts` is a list of [text, highlight group]. */
class Drawn extends WidgetType {
  constructor(parts, className = "") {
    super();
    this.parts = parts;
    this.className = className;
    this.key = JSON.stringify([parts, className]);
  }
  eq(other) { return other.key === this.key; }
  toDOM() {
    const node = document.createElement("span");
    node.className = this.className;
    for (const [text, group] of this.parts) {
      const part = document.createElement("span");
      if (group) part.className = cssName(group);
      part.textContent = text;
      node.append(part);
    }
    return node;
  }
}

const hidden = Decoration.replace({});
const draw = (text, group) => Decoration.replace({ widget: new Drawn([[text, group]]) });
const mark = (group) => Decoration.mark({ class: cssName(group) });

function render(state) {
  const { doc, selection } = state;
  const first = doc.lineAt(selection.main.from).number;
  const last = doc.lineAt(selection.main.to).number;
  const isRaw = (pos) => { const n = doc.lineAt(pos).number; return n >= first && n <= last; };
  const found = [];
  const add = (decoration, from, to = from) => found.push(decoration.range(from, to));
  const taken = new Set();

  /** Draws a full line next to a block: on the empty line that is there, or on a new one. */
  const drawLine = (number, side, widget) => {
    const free = number >= 1 && number <= doc.lines && doc.line(number).length === 0 && !taken.has(number);
    if (free) {
      taken.add(number);
      add(Decoration.widget({ widget, side: 1 }), doc.line(number).from);
    } else {
      const line = doc.line(number - side);
      add(Decoration.widget({ widget, side, block: true }), side < 0 ? line.from : line.to);
    }
  };

  const table = (node) => {
    const [top, bottom] = [doc.lineAt(node.from).number, doc.lineAt(node.to).number];
    const rows = [];
    for (let n = top; n <= bottom; n++) {
      rows.push(doc.line(n).text.trim().replace(/^\||\|$/g, "").split("|").map((cell) => cell.trim()));
    }
    const widths = rows[0].map((_, i) => Math.max(...rows.map((row, n) => (n === 1 ? 0 : (row[i] ?? "").length))));
    const border = (left, middle, right, group) =>
      new Drawn([[left + widths.map((w) => "─".repeat(w + 2)).join(middle) + right, group]], "md-table");
    drawLine(top - 1, -1, border("╭", "┬", "╮", "RenderMarkdownTableHead"));
    drawLine(bottom + 1, 1, border("╰", "┴", "╯", "RenderMarkdownTableRow"));
    rows.forEach((row, n) => {
      const line = doc.line(top + n);
      if (isRaw(line.from)) return;
      const lineGroup = n < 2 ? "RenderMarkdownTableHead" : "RenderMarkdownTableRow";
      const widget = n === 1 ? border("├", "┼", "┤", lineGroup) : new Drawn([
        ["│", lineGroup],
        ...widths.flatMap((w, i) => [
          [` ${(row[i] ?? "").padEnd(w)} `, n === 0 ? "RenderMarkdownTableHead" : "@variable"], ["│", lineGroup],
        ]),
      ], "md-table");
      add(Decoration.replace({ widget }), line.from, line.to);
    });
  };

  const codeBlock = (node) => {
    const [top, bottom] = [doc.lineAt(node.from).number, doc.lineAt(node.to).number];
    const info = node.node.getChild("CodeInfo");
    const closed = bottom > top && /^\s*(```|~~~)/.test(doc.line(bottom).text);
    for (let n = top; n <= bottom; n++) {
      const line = doc.line(n);
      const edge = n === top ? " md-code-top" : n === bottom && closed ? " md-code-bottom" : "";
      add(Decoration.line({ class: `md-code ${cssName("RenderMarkdownCode")}${edge}` }), line.from);
      if (!edge || isRaw(line.from)) continue;
      const label = n === top && info ? doc.sliceString(info.from, info.to) : "";
      const widget = new Drawn(label === "python" ? [["\ue606  ", "DiagnosticWarn"], [label, "@label"]] : [[label, "@label"]], "md-language");
      add(Decoration.replace({ widget }), line.from, line.to);
    }
  };

  (ensureSyntaxTree(state, doc.length, 50) ?? syntaxTree(state)).iterate({
    enter(node) {
      const { name, from, to } = node;
      const heading = /^ATXHeading(\d)$/.exec(name);
      if (heading) {
        const level = Number(heading[1]);
        const number = doc.lineAt(from).number;
        if (level === 1) {
          const rule = new Drawn([["", ""]], `md-rule ${cssName("RenderMarkdownH1")}`);
          drawLine(number - 1, -1, rule);
          drawLine(number + 1, 1, rule);
        }
        if (level === 2) add(Decoration.line({ class: "md-h2" }), from);
        if (!isRaw(from)) {
          const text = /^#+\s*/.exec(doc.sliceString(from, to))[0];
          const icon = HEADING_ICONS[level - 1];
          add(icon ? draw(icon, `RenderMarkdownH${level}`) : hidden, from, from + text.length);
        }
        return;
      }
      if (name === "Table") { table(node); return false; }
      if (name === "FencedCode") { codeBlock(node); return false; }
      if (name === "InlineCode") add(mark("RenderMarkdownCodeInline"), from, to);
      if (name === "ListItem") { listItem(node); return; }
      if (isRaw(from)) return;
      if (name === "HorizontalRule") {
        add(Decoration.replace({ widget: new Drawn([["", ""]], `md-rule ${cssName("RenderMarkdownDash")}`) }), from, to);
      } else if (name === "QuoteMark") add(draw("▎", "RenderMarkdownQuote"), from, to);
      else if (["EmphasisMark", "StrikethroughMark"].includes(name)) add(hidden, from, to);
      else if (name === "CodeMark") add(hidden, from, to);
      else if (name === "Link") {
        const [open, close] = node.node.getChildren("LinkMark");
        if (!close || !node.node.getChild("URL")) return;
        add(draw("↗ ", "RenderMarkdownLink"), open.from, open.to);
        add(hidden, close.from, to);
      }
    },
  });

  function listItem(node) {
    const bullet = node.node.getChild("ListMark");
    if (!bullet || node.node.parent.name !== "BulletList") return;
    const line = doc.lineAt(bullet.from);
    const task = /^\s*\[([ xX-])\](?=\s)/.exec(doc.sliceString(bullet.to, line.to));
    const done = task && /x/i.test(task[1]);
    const end = task ? bullet.to + task[0].length : bullet.to;
    if (done && end + 1 < line.to) add(mark("@markup.strikethrough"), end + 1, line.to);
    if (isRaw(bullet.from)) return;
    if (task) {
      const [icon, group] = done ? ["✓", "Checked"] : task[1] === "-" ? ["◐", "Todo"] : ["☐", "Unchecked"];
      add(draw(icon, `RenderMarkdown${group}`), bullet.from, end);
    } else {
      let depth = 0;
      for (let up = node.node.parent.parent; up; up = up.parent) if (up.name === "BulletList") depth += 1;
      add(draw(BULLETS[depth % BULLETS.length], "RenderMarkdownBullet"), bullet.from, bullet.to);
    }
  }

  return Decoration.set(found, true);
}

export const renderMarkdown = StateField.define({
  create: render,
  update: (value, tr) => (tr.docChanged || tr.selection || syntaxTree(tr.state) !== syntaxTree(tr.startState) ? render(tr.state) : value),
  provide: (field) => EditorView.decorations.from(field),
});
