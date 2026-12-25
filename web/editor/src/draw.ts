/** The canvas: ruler, keyboard, lanes, waveform, notes, curve. */
import type { Editor } from "./store.ts";
import { BAR, HEAD, KEYS, RULER } from "./store.ts";
import type { Note } from "./types.ts";
import { black, centre, dev, lane, pitchName, retimed, strained } from "./types.ts";

export const C = {
  bg: "#101716",
  white: "#1d2625",
  black: "#141b1a",
  line: "#2b3735",
  bar: "#3d4d4a",
  wave: "#33443f",
  note: "#26705f",
  edge: "#0b100f",
  sel: "#47c7ae",
  frame: "#8fe3d2",
  rim: "#4fa08f",
  hollow: "rgba(9,14,13,.72)",
  curve: "#e6f5f1",
  text: "#c9d6d3",
  dim: "#7f918d",
  strip: "#cfeee6",
  head: "#f4f7f6",
  warn: "#ff6b5e",
  breath: "#d9a45b",
  sibilant: "#7f9fe8",
  strain: "#ffb02e",
};
export const MID = (_: Editor) => HEAD + 90;
/** pixels for 50 cents in the reduced view */
export const HALF = 60;

/** height of the strip of the breaths and sibilants, at the bottom */
export const NOISE = 15;

export interface Box {
  n: Note;
  x: number;
  w: number;
  /** one lane high, at the pitch heard */
  y: number;
  h: number;
  /** the part inside the note's lane, filled; the rest is hollow: above when sharp, below when flat */
  fy: number;
  fh: number;
}
export function box(e: Editor, n: Note): Box {
  const x = e.x(n.start);
  const h = e.laneH;
  const y = e.y(centre(n)) - h / 2;
  const over = e.y(lane(n)) - h / 2 - y;
  return { n, x, w: Math.max(2, n.len / e.spp), y, h, fy: y + Math.max(0, over), fh: h - Math.abs(over) };
}
/** The six hotspots, in the order: drift in, fine, drift out, gain, vibrato, formant. */
export const SPOTS = ["driftIn", "fine", "driftOut", "gain", "vibrato", "formant"] as const;
export type Spot = (typeof SPOTS)[number];
export function spots(b: Box): [Spot, number, number][] {
  const [t, u] = [b.y - 9, b.y + b.h + 9];
  const [l, m, r] = [b.x + 5, b.x + b.w / 2, b.x + b.w - 5];
  // on a narrow note the outer ones move outwards
  const gap = Math.max(0, 14 - (m - l));
  return [
    ["driftIn", l - gap, t],
    ["fine", m, t],
    ["driftOut", r + gap, t],
    ["gain", l - gap, u],
    ["vibrato", m, u],
    ["formant", r + gap, u],
  ];
}

export function draw(g: CanvasRenderingContext2D, e: Editor) {
  const { w, h } = e;
  const p = e.project;
  g.fillStyle = C.bg;
  g.fillRect(0, 0, w, h);
  if (!p) return;
  const floor = h - BAR;
  const right = w - BAR;
  const [t0, t1] = [e.t0, e.t(right)];
  g.save();
  g.beginPath();
  g.rect(KEYS, HEAD, right - KEYS, floor - HEAD);
  g.clip();
  // lanes
  if (!e.reduced)
    for (let m = Math.floor(e.m(floor)) - 1; m <= e.top + 1; m++) {
      const y = e.y(m) - e.laneH / 2;
      g.fillStyle = black(m) ? C.black : C.white;
      g.fillRect(KEYS, y, right - KEYS, e.laneH);
      if (m % 12 === 0 || m % 12 === 5) {
        g.fillStyle = C.line;
        g.fillRect(KEYS, Math.round(y + e.laneH), right - KEYS, 1);
      }
    }
  // grid
  const f = p.track.firstBeat;
  const beat = e.step("beat");
  const bar = e.step("bar");
  let step = e.step("smart");
  if (step / e.spp < 10) step = bar * 2 ** Math.ceil(Math.log2((10 * e.spp) / bar));
  const marks: [number, number][] = [];
  for (let k = Math.ceil((t0 - f) / step); f + k * step < t1; k++) {
    const t = f + k * step;
    const on = (s: number) => Math.abs((t - f) / s - Math.round((t - f) / s)) < 1e-6;
    marks.push([t, on(bar) ? 2 : on(beat) ? 1 : 0]);
  }
  for (const [t, k] of marks) {
    g.fillStyle = k === 2 ? C.bar : C.line;
    g.globalAlpha = k ? 1 : 0.6;
    g.fillRect(Math.round(e.x(t)), HEAD, 1, floor - HEAD);
  }
  g.globalAlpha = 1;
  // waveform
  const mid = e.reduced ? MID(e) : (HEAD + floor) / 2;
  if (e.waves) {
    const amp = (e.reduced ? HALF : 0.36 * (floor - HEAD)) * e.waveZoom;
    g.fillStyle = C.wave;
    g.beginPath();
    for (let x = KEYS; x < right; x++) {
      const t = e.t(x);
      if (t >= e.frames) break;
      const [lo, hi] = e.extent(t, t + e.spp);
      g.rect(x, mid - hi * amp, 1, Math.max(1, (hi - lo) * amp));
    }
    g.fill();
  }
  const shown = e.notes().filter((n) => n.start < t1 && n.start + n.len > t0);
  if (e.flex && e.reduced) {
    g.fillStyle = C.dim;
    g.fillRect(KEYS, mid, right - KEYS, 1);
    for (const n of shown) {
      const b = box(e, n);
      const y = (dev(n) / 50) * HALF;
      g.fillStyle = e.sel.has(n.id) ? C.sel : C.note;
      g.fillRect(b.x, Math.min(mid - 2, mid - y), b.w - 1, Math.max(4, Math.abs(y) + 2));
      g.strokeStyle = C.edge;
      g.strokeRect(b.x + 0.5, Math.min(mid - 2, mid - y) + 0.5, b.w - 2, Math.max(4, Math.abs(y) + 2));
    }
  } else if (e.flex) {
    // where a note moved in time was sung
    g.strokeStyle = C.dim;
    g.setLineDash([3, 3]);
    for (const n of e.notes()) {
      if (!retimed(n) || n.srcStart > t1 || n.srcStart + n.srcLen < t0) continue;
      const b = box(e, n);
      g.strokeRect(e.x(n.srcStart) + 0.5, b.y + 0.5, Math.max(2, n.srcLen / e.spp) - 1, b.h - 1);
    }
    g.setLineDash([]);
    for (const n of shown) {
      const b = box(e, n);
      const on = e.sel.has(n.id);
      g.fillStyle = C.hollow;
      g.fillRect(b.x, b.y, b.w, b.h);
      g.fillStyle = on ? C.sel : C.note;
      g.fillRect(b.x, b.fy, b.w, b.fh);
      g.lineWidth = 1;
      g.strokeStyle = on ? C.frame : C.rim;
      g.strokeRect(b.x + 0.5, b.y + 0.5, b.w - 1, b.h - 1);
      if (strained(n)) {
        g.fillStyle = C.strain;
        g.fillRect(b.x + 1, b.y + b.h - 4, b.w - 2, 3);
      }
    }
    curve(g, e, shown);
    for (const n of shown.filter((n) => e.sel.has(n.id)))
      for (const [k, x, y] of spots(box(e, n))) {
        g.beginPath();
        g.arc(x, y, 4, 0, 7);
        const over = e.hover && Math.hypot(e.hover.x - x, e.hover.y - y) < 7;
        g.fillStyle = over || e.held === `${n.id}/${k}` ? C.frame : "#1c4a44";
        g.fill();
        g.strokeStyle = C.sel;
        g.lineWidth = 1.2;
        g.stroke();
      }
  }
  if (e.flex) noises(g, e, t0, t1, floor);
  if (e.cut !== null) {
    g.setLineDash([3, 3]);
    g.strokeStyle = C.head;
    g.beginPath();
    g.moveTo(e.x(e.cut) + 0.5, HEAD);
    g.lineTo(e.x(e.cut) + 0.5, floor);
    g.stroke();
    g.setLineDash([]);
  }
  if (e.band) {
    const [a, b, c, d] = e.band;
    g.fillStyle = "rgba(143,227,210,.12)";
    g.strokeStyle = C.frame;
    g.fillRect(Math.min(a, c), Math.min(b, d), Math.abs(c - a), Math.abs(d - b));
    g.strokeRect(Math.min(a, c) + 0.5, Math.min(b, d) + 0.5, Math.abs(c - a), Math.abs(d - b));
  }
  g.restore();
  ruler(g, e, marks, right);
  keyboard(g, e, floor);
  bars(g, e, right, floor);
  // playhead
  const x = Math.round(e.x(e.playhead));
  if (x >= KEYS && x < right) {
    g.fillStyle = C.head;
    g.fillRect(x, RULER - 8, 1, floor - RULER + 8);
    g.beginPath();
    g.moveTo(x - 5, RULER - 9);
    g.lineTo(x + 6, RULER - 9);
    g.lineTo(x + 0.5, RULER);
    g.fill();
  }
}

/** The breath or sibilant under a point of the strip. */
export function noiseAt(e: Editor, x: number, y: number): number {
  const floor = e.h - BAR;
  if (y < floor - NOISE || y >= floor) return -1;
  return e.noises.findIndex(([a, b]) => x >= e.x(a) - 2 && x < Math.max(e.x(b), e.x(a) + 6));
}
function noises(g: CanvasRenderingContext2D, e: Editor, t0: number, t1: number, floor: number) {
  const list = e.project!.noises ?? [];
  const over = e.hover ? noiseAt(e, e.hover.x, e.hover.y) : -1;
  g.font = "10px system-ui, sans-serif";
  g.textBaseline = "middle";
  e.noises.forEach(([a, b], i) => {
    const z = list[i];
    if (!z || b < t0 || a > t1) return;
    const [x, w] = [e.x(a), Math.max(2, (b - a) / e.spp)];
    g.fillStyle = C[z.kind];
    g.globalAlpha = 0.1;
    g.fillRect(x, HEAD, w, floor - HEAD - NOISE);
    g.globalAlpha = e.held === `noise/${i}` || (!e.held && over === i) ? 1 : 0.7;
    g.fillRect(x, floor - NOISE, w, NOISE - 1);
    g.globalAlpha = 1;
    if (z.gain && w > 18) {
      g.fillStyle = C.edge;
      g.fillText(`${z.gain > 0 ? "+" : ""}${z.gain}`, x + 3, floor - NOISE / 2);
    }
  });
}

function curve(g: CanvasRenderingContext2D, e: Editor, shown: Note[]) {
  g.strokeStyle = C.curve;
  g.lineWidth = 1.3;
  g.lineJoin = "round";
  g.beginPath();
  const all = e.notes();
  for (const n of shown) {
    const next = all[all.indexOf(n) + 1];
    // over the note, and on to the next one while the voice goes on
    const end = Math.min(next?.start ?? e.frames, n.start + n.len + 0.25 * e.rate);
    let pen = false;
    const stride = Math.max(1, Math.floor(e.spp / e.hop));
    for (let k = Math.ceil(n.start / e.hop); k * e.hop <= end; k += stride) {
      const m = e.curve[k];
      if (m === null || m === undefined) {
        if (k * e.hop > n.start + n.len) break;
        pen = false;
        continue;
      }
      const [x, y] = [e.x(k * e.hop), e.y(m)];
      if (pen) g.lineTo(x, y);
      else g.moveTo(x, y);
      pen = true;
    }
  }
  g.stroke();
}

function ruler(g: CanvasRenderingContext2D, e: Editor, marks: [number, number][], right: number) {
  g.fillStyle = "#18211f";
  g.fillRect(KEYS, 0, right - KEYS, RULER);
  g.fillStyle = C.strip;
  g.fillRect(KEYS, RULER, right - KEYS, HEAD - RULER);
  g.save();
  g.beginPath();
  g.rect(KEYS, 0, right - KEYS, HEAD);
  g.clip();
  g.font = "11px system-ui, sans-serif";
  g.textBaseline = "middle";
  // labels on the heaviest marks that leave room
  const gap = 58;
  const step = marks.length > 1 ? (marks[1][0] - marks[0][0]) / e.spp : gap;
  const need = step >= gap ? 0 : marks.filter((m) => m[1] >= 1).length < 2 || spread(e, marks, 1) >= gap ? 1 : 2;
  let last = -1e9;
  for (const [t, k] of marks) {
    const x = Math.round(e.x(t));
    const label = k >= need && x - last >= gap - 1;
    g.fillStyle = C.bar;
    g.fillRect(x, label ? 6 : RULER - 5, 1, label ? RULER : 5);
    g.fillStyle = "rgba(16,23,22,.35)";
    g.fillRect(x, HEAD - 6, 1, 6);
    if (label) {
      g.fillStyle = C.text;
      g.fillText(e.position(t, true), x + 4, 10);
      last = x;
    }
  }
  // peaks over full scale (C-74)
  g.fillStyle = C.warn;
  for (let x = KEYS; x < right; x++) {
    const t = e.t(x);
    if (t >= e.frames) break;
    const [lo, hi] = e.extent(t, t + e.spp);
    if (hi > 1 || lo < -1) g.fillRect(x, 0, 1, 4);
  }
  g.fillStyle = "#17403a";
  g.font = "600 11px system-ui, sans-serif";
  g.fillText(e.name, Math.max(KEYS + 8, e.x(0) + 8), RULER + STRIP_MID);
  g.restore();
  g.fillStyle = "#18211f";
  g.fillRect(0, 0, KEYS, HEAD);
}
const STRIP_MID = 10;
function spread(e: Editor, marks: [number, number][], k: number) {
  const v = marks.filter((m) => m[1] >= k);
  return v.length > 1 ? (v[1][0] - v[0][0]) / e.spp : 1e9;
}

function keyboard(g: CanvasRenderingContext2D, e: Editor, floor: number) {
  g.save();
  g.beginPath();
  g.rect(0, HEAD, KEYS, floor - HEAD);
  g.clip();
  g.fillStyle = e.reduced ? "#18211f" : "#dfe7e5";
  g.fillRect(0, HEAD, KEYS, floor - HEAD);
  if (!e.reduced) {
    const lit = new Set(e.chosen().map(lane));
    const h = e.laneH;
    for (let m = Math.floor(e.m(floor)) - 1; m <= e.top + 1; m++) {
      const y = e.y(m) - h / 2;
      if (black(m)) {
        g.fillStyle = lit.has(m) ? "#2f9c88" : "#141b1a";
        g.fillRect(0, y, KEYS * 0.6, h);
        g.fillStyle = "#8d9b98";
        g.fillRect(KEYS * 0.6, y + h / 2, KEYS * 0.4, 1);
      } else {
        if (lit.has(m)) {
          g.fillStyle = "#6fd0bd";
          g.fillRect(0, y, KEYS, h);
        }
        if (m % 12 === 0 || m % 12 === 5) {
          g.fillStyle = "#8d9b98";
          g.fillRect(0, y + h, KEYS, 1);
        }
        if (m % 12 === 0) {
          g.fillStyle = "#22302d";
          g.font = "10px system-ui, sans-serif";
          g.textAlign = "right";
          g.textBaseline = "middle";
          g.fillText(pitchName(m), KEYS - 3, y + h / 2);
          g.textAlign = "left";
        }
      }
    }
  }
  g.restore();
  g.fillStyle = C.edge;
  g.fillRect(KEYS - 1, HEAD, 1, floor - HEAD);
}

/** Scroll bars: [position, length] in pixels. */
export function thumbs(e: Editor) {
  const [w, h] = [e.w - KEYS - BAR, e.h - HEAD - BAR];
  const sx = Math.max(24, Math.min(w, (e.span() / Math.max(1, e.frames)) * w));
  const sy = Math.max(24, Math.min(h, (e.lanes() / 103) * h));
  return {
    x: [KEYS + (e.t0 / Math.max(1, e.frames)) * (w - 0), sx],
    y: [HEAD + ((127 - e.top) / 103) * h, sy],
  } as { x: [number, number]; y: [number, number] };
}
function bars(g: CanvasRenderingContext2D, e: Editor, right: number, floor: number) {
  g.fillStyle = "#18211f";
  g.fillRect(0, floor, e.w, BAR);
  g.fillRect(right, 0, BAR, e.h);
  const t = thumbs(e);
  g.fillStyle = "#4a5c58";
  g.fillRect(t.x[0], floor + 3, Math.min(t.x[1], right - t.x[0]), BAR - 5);
  if (!e.reduced) g.fillRect(right + 3, t.y[0], BAR - 5, t.y[1]);
}
