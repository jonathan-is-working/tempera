// The cursor stretches from where it was to where it goes, as with smear-cursor.nvim.
// Each corner of the cursor slides to its new place. The corners nearest to the target go faster
// than the ones behind, and that difference draws the trail.
const FRAME = 17; // The speeds below are the part of the way done in this many milliseconds.
const HEAD = 0.65;
const TAIL = 0.4;
const LONGEST = 25; // In columns. Typing leaves almost no trail.
const calm = matchMedia("(prefers-reduced-motion: reduce)");

const cornersOf = (r) => [[r.left, r.top], [r.right, r.top], [r.right, r.bottom], [r.left, r.bottom]];
const distance = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);

export class Smear {
  /** `box` holds the editor and is the area in which the trail can be drawn. */
  constructor(box, view) {
    this.box = box;
    this.view = view;
    this.trail = document.createElement("div");
    this.trail.className = "smear";
    this.trail.setAttribute("aria-hidden", "true");
    box.append(this.trail);
    this.corners = null;
    this.moving = 0;
  }

  /** The real cursor, which the editor has already put in its new place. */
  target() {
    const cursor = [...this.box.querySelectorAll(".cm-cursor-primary")].find((el) => el.offsetHeight);
    return cursor && this.view.hasFocus ? cornersOf(cursor.getBoundingClientRect()) : null;
  }

  /** Call after the cursor moved. The new position is on the page at the next frame. */
  moved() {
    if (this.moving) return;
    this.before = performance.now() - FRAME;
    this.moving = requestAnimationFrame((now) => this.step(now));
  }

  step(now) {
    this.moving = 0;
    const target = this.target();
    const scroll = this.view.scrollDOM.scrollTop;
    if (!target || !this.corners || calm.matches) return this.stop(target, scroll);

    // The trail follows the text when the page scrolls, but it stays inside of the editor.
    const area = this.box.getBoundingClientRect();
    const shift = this.scroll - scroll;
    this.scroll = scroll;
    const from = !shift ? this.corners
      : this.corners.map(([x, y]) => [x, Math.max(area.top, Math.min(area.bottom, y + shift))]);

    const middle = [(target[0][0] + target[2][0]) / 2, (target[0][1] + target[2][1]) / 2];
    const away = from.map((corner) => distance(corner, middle));
    const near = Math.min(...away);
    const spread = Math.max(...away) - near;
    const frames = Math.min(4, Math.max(0, now - this.before) / FRAME);
    this.before = now;
    const next = from.map((corner, i) => {
      const speed = HEAD + (TAIL - HEAD) * (spread ? (away[i] - near) / spread : 0);
      const part = 1 - (1 - speed) ** frames;
      return corner.map((v, axis) => v + (target[i][axis] - v) * part);
    });

    const cell = this.view.defaultCharacterWidth;
    const head = next[away.indexOf(near)];
    const length = Math.max(...next.map((corner) => distance(corner, head)));
    const bar = target[1][0] - target[0][0] < cell / 2;
    const longest = (bar ? 3 : LONGEST) * cell;
    this.corners = length > longest ? next.map((corner) => corner.map((v, axis) => head[axis] + (v - head[axis]) * longest / length)) : next;

    if (Math.max(...this.corners.map((corner, i) => distance(corner, target[i]))) < cell / 2) return this.stop(target, scroll);
    this.trail.style.clipPath = `polygon(${this.corners.map(([x, y]) => `${x - area.left}px ${y - area.top}px`).join(",")})`;
    this.box.classList.add("smearing");
    this.moving = requestAnimationFrame((t) => this.step(t));
  }

  stop(target, scroll) {
    this.box.classList.remove("smearing");
    if (target) this.corners = target;
    this.scroll = scroll;
  }
}
