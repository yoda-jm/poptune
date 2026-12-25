/** Mouse and keys on the canvas. A gesture sends previews of one command, then is kept or cancelled. */
import type { Editor, Item, Tool } from "./store.ts";
import { BAR, HEAD, KEYS } from "./store.ts";
import type { Box, Spot } from "./draw.ts";
import { HALF, MID, box, noiseAt, spots, thumbs } from "./draw.ts";
import type { Cmd, Note } from "./types.ts";
import { dev, lane, pitchName, retimed, stretch } from "./types.ts";
import { tr } from "./i18n.ts";

export const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
export const mod = (e: { ctrlKey: boolean; metaKey: boolean }) => (isMac ? e.metaKey : e.ctrlKey);
export const MOD = isMac ? "⌘" : "Ctrl+";

export const spotName = (s: Spot | "volume") =>
  ({
    driftIn: tr("Dérive de hauteur"),
    driftOut: tr("Dérive de hauteur"),
    fine: tr("Hauteur fine"),
    gain: tr("Gain"),
    volume: tr("Gain"),
    vibrato: tr("Vibrato"),
    formant: tr("Décalage des formants"),
  })[s];
const signed = (v: number) => `${Math.round(v)}`;
export const percent = (n: Note) => `${Math.round(100 * stretch(n))} %`;
/** How far a note is from where it was sung, and what became of the notes around it. */
function shift(e: Editor, n: Note): [string, string][] {
  const d = (n.start - n.srcStart) / e.rate;
  const i = e.notes().indexOf(n);
  const near = [-1, 1].map((step) => {
    // the first one that gives way; the very short ones only go along
    for (let k = i + step; ; k += step) {
      const q = e.notes()[k];
      if (!q || !retimed(q)) return null;
      if (q.len !== q.srcLen) return percent(q);
    }
  });
  const out: [string, string][] = [[tr("Décalage"), `${d > 0 ? "+" : ""}${d.toFixed(3)} s`]];
  if (near[0]) out.push([tr("Note d'avant"), near[0]]);
  if (near[1]) out.push([tr("Note d'après"), near[1]]);
  return out;
}

type Hit =
  | { on: "spot"; b: Box; spot: Spot }
  | { on: "left" | "right" | "note"; b: Box }
  | { on: "noise"; i: number }
  | { on: "grid" | "keys" | "ruler" | "bottom" | "side" | "none" };

export function hit(e: Editor, x: number, y: number): Hit {
  if (!e.project) return { on: "none" };
  if (y > e.h - BAR) return { on: "bottom" };
  if (x > e.w - BAR) return { on: "side" };
  if (x < KEYS) return { on: y > HEAD ? "keys" : "none" };
  if (y < HEAD) return { on: "ruler" };
  if (!e.flex) return { on: "grid" };
  const i = noiseAt(e, x, y);
  if (i >= 0) return { on: "noise", i };
  const t = e.t(x);
  if (e.reduced) {
    const n = e.notes().find((n) => n.start <= t && t < n.start + n.len);
    if (!n) return { on: "grid" };
    const top = (dev(n) / 50) * HALF;
    const d = MID(e) - y;
    return d >= Math.min(0, top) - 6 && d <= Math.max(0, top) + 6 ? { on: "note", b: box(e, n) } : { on: "grid" };
  }
  const bs = e
    .notes()
    .filter((n) => e.x(n.start) < x + 30 && e.x(n.start + n.len) > x - 30)
    .map((n) => box(e, n));
  for (const b of bs)
    if (e.sel.has(b.n.id)) for (const [spot, sx, sy] of spots(b)) if (Math.hypot(sx - x, sy - y) <= 7) return { on: "spot", b, spot };
  // the block, and the frame of its lane
  const inside = (b: Box) => y >= b.y && y < b.y + b.h;
  let best: Hit | null = null;
  for (const b of bs.filter(inside)) {
    const grab = Math.min(6, b.w / 4);
    if (x >= b.x && x < b.x + b.w) {
      if (x < b.x + grab) return { on: "left", b };
      if (x >= b.x + b.w - grab) return { on: "right", b };
      return { on: "note", b };
    }
    if (x >= b.x - 3 && x < b.x) best ??= { on: "left", b };
    if (x >= b.x + b.w && x <= b.x + b.w + 3) best ??= { on: "right", b };
  }
  return best ?? { on: "grid" };
}

type Drag = {
  move: (x: number, y: number, ev: PointerEvent) => void;
  up?: (moved: boolean, ev: PointerEvent | null) => void;
  x: number;
  y: number;
  moved: boolean;
};

export class Pointer {
  d: Drag | null = null;
  e: Editor;
  constructor(e: Editor) {
    this.e = e;
    e.retag = () => this.d && this.retag();
  }
  tool = (ev: { ctrlKey: boolean; metaKey: boolean }): Tool => (mod(ev) ? this.e.cmdTool : this.e.tool);

  down(x: number, y: number, ev: PointerEvent) {
    const e = this.e;
    if (e.g || this.d) return;
    e.menu = e.toolMenu = null;
    const start = (move: Drag["move"], up?: Drag["up"]) => (this.d = { move, up, x, y, moved: false });
    const h = hit(e, x, y);
    if (h.on === "bottom" || h.on === "side") {
      const [t0, top] = [e.t0, e.top];
      const b = thumbs(e);
      const out = h.on === "bottom" ? x < b.x[0] || x > b.x[0] + b.x[1] : y < b.y[0] || y > b.y[0] + b.y[1];
      if (out) {
        if (h.on === "bottom") e.scrollTo(e.t0 + Math.sign(x - b.x[0]) * 0.9 * e.span());
        else e.scrollTo(e.t0, e.top - Math.sign(y - b.y[0]) * 0.9 * e.lanes());
        return e.emit();
      }
      start((mx, my) => {
        if (h.on === "bottom") e.scrollTo(t0 + ((mx - x) / (e.w - KEYS - BAR)) * e.frames);
        else e.scrollTo(e.t0, top - ((my - y) / (e.h - HEAD - BAR)) * 103);
        e.emit();
      });
      return;
    }
    if (h.on === "keys") {
      if (e.reduced) return;
      const sound = (my: number) => e.tone(Math.round(e.m(my)));
      sound(y);
      start((_, my) => sound(my), () => e.tone(null));
      return;
    }
    if (h.on === "ruler") {
      e.locate(e.t(x));
      start((mx) => e.locate(e.t(mx)));
      return;
    }
    if (h.on === "none") return;
    if (h.on === "noise") {
      const z = e.project!.noises![h.i];
      e.held = `noise/${h.i}`;
      const show = (my: number) => {
        this.tags = { x, y: my, lines: () => this.noise(h.i) };
        this.retag();
      };
      show(y);
      start(
        (_, my) => {
          e.begin();
          e.preview(e.noiseCmd({ at: z.start }, { by: (y - my) / 4 }));
          show(my);
        },
        (moved, u) => {
          e.held = "";
          if (e.g) void e.end(moved && !!u);
        },
      );
      return;
    }
    const tool = this.tool(ev);
    if (tool === "zoom") {
      start(
        (mx, my) => e.set({ band: [x, y, mx, my] }),
        (moved, u) => {
          const b = e.band;
          e.band = null;
          if (moved && b && u) e.zoomTo(...b);
          else if (u) e.zoomBack();
          else e.emit();
        },
      );
      return;
    }
    if (tool === "pencil" && !e.reduced) {
      if (h.on !== "grid") return "b" in h ? e.select([h.b.n.id]) : undefined;
      const t = Math.round(e.t(x));
      start(
        (mx) => e.set({ band: [x, y - e.laneH / 2, mx, y + e.laneH / 2] }),
        (moved, u) => {
          const b = e.band;
          e.band = null;
          if (u) void e.edit({ op: "draw", from: t, to: moved && b ? Math.round(e.t(b[2])) : t });
        },
      );
      return;
    }
    if (h.on === "grid") {
      if (tool !== "pointer") return;
      const before = ev.shiftKey ? [...e.sel] : [];
      start(
        (mx, my) => {
          e.band = [x, y, mx, my];
          const [a, b] = [e.t(Math.min(x, mx)), e.t(Math.max(x, mx))];
          const [lo, hi] = [Math.min(y, my), Math.max(y, my)];
          const over = (n: Note) => {
            if (n.start >= b || n.start + n.len <= a) return false;
            if (e.reduced) return true;
            const q = box(e, n);
            return q.y < hi && q.y + q.h > lo;
          };
          e.select([...before, ...e.notes().filter(over).map((n) => n.id)]);
        },
        (moved) => {
          e.band = null;
          if (!moved) e.select(before);
          e.emit();
        },
      );
      return;
    }
    if (!("b" in h)) return;
    const n = h.b.n;
    if (tool === "scissors") {
      void e.edit({ op: "split", id: n.id, at: e.snap(e.t(x), this.free(ev)) });
      e.cut = null;
      return;
    }
    if (tool === "join") {
      if (e.sel.has(n.id) && e.sel.size > 1) void e.edit({ op: "join", ids: [...e.sel] });
      else e.select([n.id], ev.shiftKey);
      return;
    }
    if (h.on !== "spot") {
      if (ev.shiftKey && !this.free(ev) && tool === "pointer") {
        if (e.sel.has(n.id)) e.select([...e.sel].filter((i) => i !== n.id));
        else e.select([n.id], true);
        return;
      }
      if (!e.sel.has(n.id)) e.select([n.id]);
    }
    const ids = [...e.sel];
    const again = !(h.on === "spot") && ids.length > 1;
    if (e.midiOut) e.tone(lane(n));
    // held without moving, the note is heard
    const hold = h.on === "note" && tool === "pointer" ? setTimeout(() => {
      if (this.d?.moved === false) {
        e.begin();
        e.preview({ op: "param", ids, name: "gain", by: 0 }, n.id);
      }
    }, 250) : 0;
    const finish = (moved: boolean, u: PointerEvent | null) => {
      clearTimeout(hold);
      if (e.midiOut) e.tone(null);
      e.held = "";
      if (e.g) void e.end(moved && !!u);
      // a click on one of several selected notes keeps that one
      else if (!moved && again && u) e.select([n.id]);
    };
    if (e.reduced) {
      const zero = Math.abs(y - MID(e)) <= 5;
      start((_, my) => {
        e.begin();
        const c: Cmd = zero
          ? { op: "transpose", ids, by: Math.round((y - my) / 12), keep: true }
          : { op: "fine", ids, by: ((y - my) / HALF) * 50 };
        e.preview(c, n.id);
        this.tag(x, my, n.id, zero ? (q) => [[tr("Hauteur"), pitchName(lane(q))]] : (q) => [[spotName("fine"), signed(dev(q))]]);
      }, finish);
      return;
    }
    if (h.on === "spot" || tool === "vibrato" || tool === "volume") {
      const spot: Spot = h.on === "spot" ? h.spot : tool === "vibrato" ? "vibrato" : "gain";
      e.held = `${n.id}/${spot}`;
      const unit = spot === "gain" ? 0.25 : 1;
      // Shift, pressed or released on the way, only changes what follows
      let [last, sum] = [y, 0];
      const show = () => this.tag(x, y, n.id, (q) => [[spotName(spot), signed(spot === "fine" ? dev(q) : q[spot])]]);
      show();
      start((_, my, m) => {
        sum += (last - my) * unit * (m.shiftKey && spot !== "gain" ? 0.25 : 1);
        last = my;
        e.begin();
        e.preview(spot === "fine" ? { op: "fine", ids, by: sum } : { op: "param", ids, name: spot, by: sum }, n.id);
        show();
      }, finish);
      return;
    }
    if (h.on === "left" || h.on === "right") {
      const edge = h.on === "left" ? n.start : n.start + n.len;
      start((mx, _, m) => {
        e.begin();
        const by = e.snap(edge + (mx - x) * e.spp, this.free(m)) - edge;
        e.preview({ op: "resize", id: n.id, edge: h.on === "left" ? "start" : "end", by, around: true });
        this.tag(mx, y, n.id, (q) => [
          [tr("Position"), e.position(q.start)],
          [tr("Durée"), `${e.length(q.len)} (${percent(q)})`],
        ]);
      }, finish);
      return;
    }
    // the note itself: up and down, or left and right, whichever comes first
    let along: "x" | "y" | null = null;
    start((mx, my, m) => {
      if (!along) {
        along = Math.abs(mx - x) > Math.abs(my - y) ? "x" : "y";
        // a note moved in time is not looped: it would sound out of its place
        clearTimeout(hold);
        if (along === "x") e.player.loop(null);
      }
      e.begin();
      if (along === "y") {
        const by = Math.round((y - my) / e.laneH);
        e.preview({ op: "transpose", ids, by, keep: m.altKey }, n.id);
        if (e.midiOut) e.tone(lane(n) + by);
      } else e.preview({ op: "move", ids, by: e.snap(n.start + (mx - x) * e.spp, this.free(m)) - n.start, around: true });
      this.tag(mx, my, n.id, (q) => [
        [tr("Position"), e.position(q.start)],
        ...(along === "x" ? shift(e, q) : [[tr("Hauteur"), pitchName(lane(q))] as [string, string]]),
      ]);
    }, finish);
  }
  private free = (ev: { ctrlKey: boolean; shiftKey: boolean }) => ev.ctrlKey && ev.shiftKey;
  private tags: { x: number; y: number; lines: () => [string, string][] | null } | null = null;
  private noise = (i: number): [string, string][] | null => {
    const z = this.e.project?.noises?.[i];
    return z ? [[z.kind === "breath" ? tr("Souffle") : tr("Sifflante"), `${z.gain ?? 0} dB`]] : null;
  };
  /** The help tag follows the note as the core last returned it. */
  private tag(x: number, y: number, id: string, f: (n: Note) => [string, string][]) {
    const lines = () => {
      const n = this.e.notes().find((n) => n.id === id);
      return n ? f(n) : null;
    };
    this.tags = { x, y, lines };
    this.retag();
  }
  retag() {
    const t = this.tags;
    const lines = t?.lines();
    this.e.tag = t && lines ? { x: t.x, y: t.y, lines } : null;
  }
  move(x: number, y: number, ev: PointerEvent) {
    const e = this.e;
    e.hover = { x, y };
    const d = this.d;
    if (d) {
      if (!d.moved && Math.hypot(x - d.x, y - d.y) < 3) return;
      d.moved = true;
      d.move(x, y, ev);
      return;
    }
    const h = hit(e, x, y);
    const tool = this.tool(ev);
    const over = "b" in h;
    e.cut = null;
    if (tool === "scissors" && over && !e.reduced) {
      const t = e.snap(e.t(x), this.free(ev));
      if (t > h.b.n.start && t < h.b.n.start + h.b.n.len) e.cut = t;
    }
    e.cursor =
      h.on === "ruler" || h.on === "keys"
        ? "pointer"
        : h.on === "noise"
        ? "ns-resize"
        : tool === "zoom" && (over || h.on === "grid")
          ? "zoom-in"
          : tool === "pencil" && h.on === "grid"
          ? "crosshair"
          : !over
            ? "default"
            : tool === "scissors"
              ? "crosshair"
              : tool === "join"
                ? "copy"
                : h.on === "spot" || tool === "vibrato" || tool === "volume" || e.reduced
                  ? "ns-resize"
                  : h.on === "left" || h.on === "right"
                    ? "ew-resize"
                    : "grab";
    e.emit();
  }
  up(ev: PointerEvent | null) {
    const d = this.d;
    this.d = null;
    this.tags = null;
    this.e.tag = null;
    d?.up?.(d.moved, ev);
    this.e.emit();
  }
  leave() {
    if (this.d) return;
    this.e.set({ hover: null, cut: null });
  }
  double(x: number, y: number, ev: MouseEvent) {
    const e = this.e;
    const h = hit(e, x, y);
    if (h.on === "noise") void e.edit(e.noiseCmd({ at: e.project!.noises![h.i].start }, { to: 0 }));
    else if ((h.on === "grid" || h.on === "note") && ev.shiftKey) e.select(e.notes().map((n) => n.id));
    else if (h.on === "note" && e.tool === "pointer" && !ev.shiftKey) void e.edit({ op: "original", ids: [h.b.n.id] });
  }
  context(x: number, y: number) {
    const e = this.e;
    if (this.d || e.g || !e.flex) return;
    const h = hit(e, x, y);
    if ("b" in h) {
      if (!e.sel.has(h.b.n.id)) e.select([h.b.n.id]);
      const ids = [...e.sel];
      e.set({
        menu: {
          x,
          y,
          items: [
            { id: "perfect", label: tr("Mettre à la hauteur juste"), act: () => void e.edit({ op: "perfect", ids }) },
            { id: "original", label: tr("Remettre la hauteur d'origine"), act: () => void e.edit({ op: "original", ids }) },
            { id: "curve", label: tr("Réinitialiser la courbe de hauteur"), act: () => void e.edit({ op: "resetCurve", ids }) },
            { id: "time", label: tr("Remettre à sa place dans le temps"), off: !e.chosen().some(retimed), act: () => void e.edit({ op: "originalTime", ids }) },
          ],
        },
      });
    } else if (h.on === "grid" || h.on === "ruler") e.set({ menu: { x, y, items: allItems(e) } });
  }
  wheel(x: number, y: number, ev: WheelEvent) {
    const e = this.e;
    const k = ev.deltaMode === 1 ? 20 : ev.deltaMode === 2 ? 300 : 1;
    const [dx, dy] = ev.shiftKey && !ev.deltaX ? [ev.deltaY * k, 0] : [ev.deltaX * k, ev.deltaY * k];
    if (ev.ctrlKey || ev.metaKey) return e.zoomX(2 ** (-dy / 240), x);
    if (ev.altKey) return e.zoomY(2 ** (-dy / 240), y);
    e.scrollTo(e.t0 + dx * e.spp, e.reduced ? e.top : e.top - dy / e.laneH);
    e.emit();
  }

  key(ev: KeyboardEvent): boolean {
    const e = this.e;
    if (!e.project) return false;
    const k = ev.key.toLowerCase();
    if (k === "escape") {
      if (this.d) this.up(null);
      e.set({ menu: null, toolMenu: null });
      return true;
    }
    if (e.g || this.d) return k === " " || k === "tab";
    if (e.toolMenu && !mod(ev)) {
      const t = ({ t: "pointer", p: "pencil", i: "scissors", j: "join", y: "zoom" } as Record<string, Tool>)[k];
      if (t) e.set({ tool: t });
      e.set({ toolMenu: null });
      return true;
    }
    const ids = [...e.sel];
    const arrow = ({ arrowup: [0, 1], arrowdown: [0, -1], arrowleft: [-1, 0], arrowright: [1, 0] } as Record<string, [number, number]>)[k];
    if (arrow && mod(ev)) {
      if (arrow[0]) e.zoomX(arrow[0] > 0 ? 1.25 : 0.8);
      else e.zoomY(arrow[1] > 0 ? 1.15 : 1 / 1.15);
      return true;
    }
    if (arrow && ev.altKey) {
      if (!ids.length) return true;
      if (arrow[1]) void e.edit({ op: "transpose", ids, by: arrow[1] });
      else if (!e.reduced) void e.edit({ op: "move", ids, by: Math.round(arrow[0] * (e.step(e.project.track.snap) || 0.01 * e.rate)), around: true });
      return true;
    }
    if (mod(ev)) {
      const act: Record<string, () => void> = {
        z: () => e.undo(!ev.shiftKey),
        y: () => e.undo(false),
        a: () => e.select(e.notes().map((n) => n.id)),
        j: () => void e.edit({ op: "join", ids }),
        f: () => e.set({ flex: !e.flex }),
      };
      act[k]?.();
      return k in act;
    }
    if (ev.altKey) return false;
    if (k === " ") e.play();
    else if (k === "delete" || k === "backspace") {
      if (ids.length) void e.edit({ op: "delete", ids });
    } else if (k === "enter") e.home();
    else if (k === "t") e.set({ toolMenu: e.hover ?? { x: KEYS + 40, y: HEAD + 40 } });
    else if (k === "o") {
      if (!ev.repeat) e.compare(true);
    } else return false;
    return true;
  }
  keyup(ev: KeyboardEvent) {
    if (ev.key.toLowerCase() === "o" && this.e.comparing) this.e.compare(false);
  }
}

export const allItems = (e: Editor): Item[] => {
  const ids = e.notes().map((n) => n.id);
  return [
    { id: "allPerfect", label: tr("Tout mettre à la hauteur juste"), act: () => void e.edit({ op: "perfect", ids }) },
    { id: "allOriginal", label: tr("Tout remettre à la hauteur d'origine"), act: () => void e.edit({ op: "original", ids }) },
    { id: "allTime", label: tr("Tout remettre à sa place dans le temps"), off: !e.notes().some(retimed), act: () => void e.edit({ op: "originalTime", ids }) },
    { id: "resetAll", label: tr("Tout réinitialiser"), act: () => void e.edit({ op: "resetAll" }) },
  ];
};
