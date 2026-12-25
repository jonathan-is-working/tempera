// A small pretend shell for the floating terminal. It shows the 16 terminal colors in use, and
// answers a few commands. Output is a list of [text, terminal color] pieces.
const PROMPT = [["~/tempera", 4], [" main", 5]];
const COLORS = [0, 8].flatMap((row) => [...Array.from({ length: 8 }, (_, i) => ["████ ", row + i]), ["\n"]]);
const ANSWERS = {
  colors: COLORS,
  "git status": [["On branch "], ["main", 2], ["\n  modified:   src/palette.rs\n", 1], ["  untracked:  mixer.py\n", 1]],
  "cargo test": [
    ["   Compiling", 10], [" tempera v0.1.0\n"], ["warning", 11], [": unused variable: `label`\n"],
    ["test prints_as_css ... "], ["ok\n", 2], ["test keeps_contrast ... "], ["FAILED\n", 1],
    ["error", 9], [": test failed, to rerun pass `--lib`\n"],
  ],
  help: [
    ["colors", 3], ["      the 16 terminal colors\n"], ["ls", 3], ["          list the files\n"], ["cat FILE", 3], ["    show a file\n"],
    ["git status", 3], ["  "], ["cargo test", 3], ["  examples of output\n"], ["clear", 3], ["  "], ["exit", 3], ["\n"],
  ],
};

export class Shell {
  constructor({ files, onExit }) {
    this.files = files;
    this.onExit = onExit;
    this.past = [];
    this.at = 0;
    this.output = document.createElement("div");
    this.input = document.createElement("input");
    this.input.setAttribute("aria-label", "Terminal command. Type help for a list, press Escape to close");
    this.input.spellcheck = false;
    this.input.autocapitalize = "off";
    this.input.autocomplete = "off";
    const line = document.createElement("div");
    line.className = "shell-line";
    this.print(PROMPT, line);
    this.print([[" $ ", 2]], line);
    line.lastChild.style.whiteSpace = "pre";
    line.append(this.input);
    this.node = document.createElement("div");
    this.node.className = "shell";
    this.node.append(this.output, line);
    this.node.addEventListener("click", () => { if (getSelection().isCollapsed) this.input.focus(); });
    this.input.addEventListener("keydown", (ev) => this.key(ev));
    for (const command of ["cargo test", "colors"]) this.run(command);
  }

  print(pieces, target = this.output) {
    for (const [text, color] of pieces) {
      const piece = document.createElement("span");
      if (color != null) piece.className = `term-${color}`;
      piece.textContent = text;
      target.append(piece);
    }
  }

  key(ev) {
    if (ev.key === "Enter") {
      const command = this.input.value.trim();
      this.input.value = "";
      if (command) this.past.push(command);
      this.at = this.past.length;
      this.run(command);
    } else if (ev.key === "ArrowUp" || ev.key === "ArrowDown") {
      this.at = Math.max(0, Math.min(this.past.length, this.at + (ev.key === "ArrowUp" ? -1 : 1)));
      this.input.value = this.past[this.at] ?? "";
    } else if (ev.ctrlKey && ev.key === "l") this.output.replaceChildren();
    else return;
    ev.preventDefault();
    this.node.scrollTop = this.node.scrollHeight;
  }

  run(command) {
    if (command === "clear") return this.output.replaceChildren();
    this.print([...PROMPT, [" $ ", 2], [`${command}\n`]]);
    if (command === "exit") return this.onExit();
    if (command) this.print(this.answer(command));
  }

  answer(command) {
    if (Object.hasOwn(ANSWERS, command)) return ANSWERS[command];
    if (command === "ls") return [[`${this.files().map(([name]) => name).join("  ")}\n`]];
    const [program, name] = command.split(/\s+/);
    if (program !== "cat") return [[`command not found: ${program}. Try `, 1], ["help\n", 3]];
    const file = this.files().find(([file]) => file === name);
    return file ? [[`${file[1].trimEnd()}\n`]] : [[`cat: ${name ?? "which file?"}: no such file\n`, 1]];
  }

  focus() {
    this.input.focus();
    this.node.scrollTop = this.node.scrollHeight;
  }
}
