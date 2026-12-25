/** The open project, the view and every action of the editor. The rules of the edits are in the core. */
import { Engine } from "./engine.ts";
import { Player } from "./player.ts";
import { tr } from "./i18n.ts";
import { seamless } from "./loop.ts";
import type { Disk } from "./disk.ts";
import type { Cmd, Note, Project, Track, View } from "./types.ts";
import { lane } from "./types.ts";

export type Tool = "pointer" | "pencil" | "scissors" | "join" | "zoom" | "vibrato" | "volume";
export interface Item {
  label?: string;
  act?: () => void;
  key?: string;
  on?: boolean;
  off?: boolean;
  id?: string;
}
export const KEYS = 46;
export const RULER = 24;
export const STRIP = 20;
export const BAR = 11;
export const HEAD = RULER + STRIP;
const BLOCK = 128;

export const hz = (m: number) => 440 * 2 ** ((m - 69) / 12);
const clamp = (x: number, a: number, b: number) => Math.max(a, Math.min(b, x));

export function download(name: string, b: Uint8Array, type: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([b as BlobPart], { type }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
}

export class Editor {
  engine = new Engine();
  player = new Player();
  version = 0;
  private ears = new Set<() => void>();

  /** set by `mount` */
  disk!: Promise<Disk>;
  private put = async (name: string, part: string, body: BlobPart) =>
    (await this.disk).put(name, part, new Blob([body])).catch(() => {
      throw new Error(tr("Enregistrement impossible"));
    });

  name = "";
  project: Project | null = null;
  curve: (number | null)[] = [];
  noises: [number, number][] = [];
  depth = { undo: 0, redo: 0 };
  rate = 44100;
  frames = 0;
  hop = 441;
  out = new Float32Array(0);
  lo = new Float32Array(0);
  hi = new Float32Array(0);
  /** samples still to render */
  left = 0;
  busy = "";
  error = "";
  note = "";
  range: [number, number] = [60, 1100];

  sel = new Set<string>();
  tool: Tool = "pointer";
  cmdTool: Tool = "pointer";
  flex = true;
  midiOut = false;
  follow = true;
  reduced = false;
  waves = true;
  waveZoom = 1;

  w = 800;
  h = 500;
  /** first sample shown, samples per pixel, pitch at the top, lane height */
  t0 = 0;
  spp = 200;
  top = 72;
  laneH = 14;
  zooms: [number, number, number, number][] = [];

  playhead = 0;
  playing = false;
  comparing = false;
  tag: { x: number; y: number; lines: [string, string][] } | null = null;
  menu: { x: number; y: number; items: Item[] } | null = null;
  toolMenu: { x: number; y: number } | null = null;
  hover: { x: number; y: number } | null = null;
  band: [number, number, number, number] | null = null;
  cut: number | null = null;
  cursor = "default";
  /** the hotspot being dragged: note/parameter */
  held = "";
  /** the help tag, when a new version of the notes arrives */
  retag = () => {};

  constructor() {
    this.engine.onPiece = (a, y, left) => {
      if (!this.project || a + y.length > this.out.length) return;
      this.out.set(y, a);
      this.peaks(a, a + y.length);
      this.player.piece(a, y);
      this.left = left;
      this.emit();
    };
    this.player.onPos = (p) => {
      this.playhead = p;
      this.engine.head(p);
      if (this.follow && this.playing && !this.g) {
        const x = this.x(p);
        if (x < KEYS || x > this.w - 40) this.scrollTo(p - 0.1 * this.span());
      }
      this.emit();
    };
    this.player.onEnd = () => {
      this.playing = false;
      this.emit();
    };
  }
  subscribe = (f: () => void) => {
    this.ears.add(f);
    return () => void this.ears.delete(f);
  };
  emit = () => {
    this.version++;
    for (const f of this.ears) f();
  };
  set(v: Partial<Editor>) {
    Object.assign(this, v);
    this.emit();
  }

  // ---- geometry
  x = (t: number) => KEYS + (t - this.t0) / this.spp;
  t = (x: number) => this.t0 + (x - KEYS) * this.spp;
  /** centre of a pitch */
  y = (m: number) => HEAD + (this.top - m) * this.laneH;
  m = (y: number) => this.top - (y - HEAD) / this.laneH;
  span = () => (this.w - KEYS - BAR) * this.spp;
  lanes = () => (this.h - HEAD - BAR) / this.laneH;
  scrollTo(t: number, top = this.top) {
    this.t0 = clamp(t, 0, Math.max(0, this.frames - 0.5 * this.span()));
    this.top = clamp(top, Math.min(127, 24 + this.lanes()), 127);
  }
  zoomX(k: number, at = KEYS + (this.w - KEYS) / 2) {
    const t = this.t(at);
    this.spp = clamp(this.spp / k, (0.01 * this.rate) / this.w, this.fit());
    this.scrollTo(t - (at - KEYS) * this.spp);
    this.emit();
  }
  zoomY(k: number, at = HEAD + (this.h - HEAD) / 2) {
    const m = this.m(at);
    this.laneH = clamp(this.laneH * k, 6, 40);
    this.scrollTo(this.t0, m + (at - HEAD) / this.laneH);
    this.emit();
  }
  fit = () => Math.max(1, this.frames / Math.max(100, this.w - KEYS - BAR - 10));
  zoomFit() {
    this.zooms.push([this.t0, this.spp, this.top, this.laneH]);
    this.spp = this.fit();
    this.t0 = 0;
    this.centreNotes(true);
    this.emit();
  }
  private centreNotes(fit: boolean) {
    const ms = this.notes().map(lane);
    if (!ms.length) return;
    const [a, b] = [Math.min(...ms), Math.max(...ms)];
    if (fit) this.laneH = clamp((this.h - HEAD - BAR) / (b - a + 5), 6, 28);
    this.scrollTo(this.t0, (a + b) / 2 + this.lanes() / 2);
  }
  zoomTo(x0: number, y0: number, x1: number, y1: number) {
    this.zooms.push([this.t0, this.spp, this.top, this.laneH]);
    const [t, m] = [this.t(Math.min(x0, x1)), this.m(Math.min(y0, y1))];
    this.spp = clamp((Math.abs(x1 - x0) * this.spp) / (this.w - KEYS - BAR), (0.01 * this.rate) / this.w, this.fit());
    this.laneH = clamp((this.laneH * (this.h - HEAD - BAR)) / Math.max(10, Math.abs(y1 - y0)), 6, 40);
    this.scrollTo(t, m);
    this.emit();
  }
  zoomBack() {
    const z = this.zooms.pop();
    if (z) [this.t0, this.spp, this.top, this.laneH] = z;
    this.emit();
  }

  // ---- time
  quarter = () => (60 / this.project!.track.bpm) * this.rate;
  /** grid step in samples, or 0 */
  step(id: string): number {
    const tr = this.project!.track;
    const q = this.quarter();
    const beat = (q * 4) / tr.meter[1];
    if (id === "smart") {
      const px = [beat * tr.meter[0], beat, q / 2, q / 4, q / 8, q / 16, q / 240, q / 960].filter((s) => s / this.spp >= 10);
      return px.length ? px[px.length - 1] : beat * tr.meter[0];
    }
    return { bar: beat * tr.meter[0], beat, division: q / 4, tick: q / 960 }[id] ?? 0;
  }
  snap(t: number, free = false) {
    const s = free ? 0 : this.step(this.project!.track.snap);
    const f = this.project!.track.firstBeat;
    return Math.round(s ? f + Math.round((t - f) / s) * s : t);
  }
  /** bar.beat.division.tick */
  position(t: number, short = false) {
    const tr = this.project!.track;
    const beat = (960 * 4) / tr.meter[1];
    const k = Math.round(((t - tr.firstBeat) / this.quarter()) * 960);
    const bar = Math.floor(k / (beat * tr.meter[0]));
    const r = k - bar * beat * tr.meter[0];
    const v = [bar + (bar < 0 ? 0 : 1), Math.floor(r / beat) + 1, Math.floor((r % beat) / 240) + 1, ((r % beat) % 240) + 1];
    while (short && v.length > 1 && v[v.length - 1] === 1) v.pop();
    return v.join(".");
  }
  length = (n: number) => `${(n / this.rate).toFixed(3)} s`;

  // ---- notes
  notes = (): Note[] => this.project?.notes ?? [];
  chosen = () => this.notes().filter((n) => this.sel.has(n.id));
  /** the selection, or every note */
  scope = () => (this.sel.size ? [...this.sel] : this.notes().map((n) => n.id));
  select(ids: string[], add = false) {
    this.sel = new Set(add ? [...this.sel, ...ids] : ids);
    this.emit();
  }

  /** The level of the breaths, of the sibilants, or of one of them (`at`: its place in the source). */
  noiseCmd = (which: { kind?: "breath" | "sibilant"; at?: number }, level: { by?: number; to?: number }): Cmd => ({ op: "noise", ...which, ...level });

  private take(v: View, fresh = false) {
    const known = new Set(this.notes().map((n) => n.id));
    this.project = v.project;
    this.curve = v.curve;
    this.noises = v.noises;
    this.depth = { undo: v.undo, redo: v.redo };
    if (v.dirty) this.left = Math.max(this.left, v.dirty[1] - v.dirty[0]);
    const ids = v.project.notes.map((n) => n.id);
    const born = ids.filter((i) => !known.has(i));
    const kept = ids.filter((i) => this.sel.has(i));
    // a cut or a join leaves its result selected
    this.sel = new Set(fresh && this.sel.size && kept.length < this.sel.size ? [...kept, ...born] : kept);
    this.retag();
    this.emit();
  }
  /** Edits go one after the other. */
  private chain: Promise<unknown> = Promise.resolve();
  private queue<T>(f: () => Promise<T>): Promise<T | undefined> {
    const p = this.chain.then(f).catch((e: Error) => {
      this.say(e.message);
      return undefined;
    });
    this.chain = p;
    return p;
  }
  idle = () => this.chain;
  private timer = 0;
  say(m: string) {
    const known: Record<string, string> = {
      "too close to the edge of the note": tr("Trop près du bord de la note"),
      "select notes that follow each other": tr("Sélectionner des notes qui se suivent"),
      "there is a note here already": tr("Il y a déjà une note ici"),
      "no pitch found here": tr("Aucune hauteur trouvée ici"),
    };
    this.note = known[m] ?? m;
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.set({ note: "" }), 3500);
    this.emit();
  }

  edit(c: Cmd) {
    if (this.g) return this.chain;
    return this.queue(async () => {
      this.take(await this.engine.view({ do: "apply", c }), c.op === "split" || c.op === "join");
      this.save();
    });
  }
  track(t: Partial<Track>) {
    return this.edit(this.trackCmd(t));
  }
  trackCmd = (t: Partial<Track>): Cmd => ({ op: "track", track: { ...this.project!.track, ...t } });
  undo(back = true) {
    if (this.g) return;
    void this.queue(async () => {
      this.take(await this.engine.view({ do: back ? "undo" : "redo" }), true);
      this.save();
    });
  }

  // ---- a gesture: previews from the same start, then one undo step
  g: { next: { c: Cmd; hear?: string } | null; run: Promise<void> | null; start: Promise<unknown> } | null = null;
  begin() {
    if (this.g) return;
    this.g = { next: null, run: null, start: this.queue(() => this.engine.call({ do: "begin" })) };
  }
  preview(c: Cmd, hear?: string) {
    const g = this.g;
    if (!g) return;
    g.next = { c, hear };
    g.run ??= (async () => {
      await g.start;
      while (g.next) {
        const n = g.next;
        g.next = null;
        try {
          this.take(await this.engine.view({ do: "preview", c: n.c }));
          if (n.hear && !this.playing) await this.hear(n.hear);
        } catch (e) {
          this.say((e as Error).message);
        }
      }
      g.run = null;
    })();
  }
  /** The note as it is now, looped (C-72). */
  private async hear(id: string) {
    const n = this.notes().find((n) => n.id === id);
    if (!n) return;
    const y = await this.engine.render(Math.round(n.start), Math.round(n.start + n.len));
    if (this.g) this.player.loop(seamless(y, this.rate));
  }
  end(keep: boolean) {
    const g = this.g;
    if (!g) return this.chain;
    if (!keep) g.next = null;
    return this.queue(async () => {
      await g.run;
      this.g = null;
      this.player.loop(null);
      this.take(await this.engine.view({ do: keep ? "commit" : "cancel" }));
      if (keep) this.save();
    });
  }

  // ---- sound
  play() {
    if (!this.project) return;
    this.playing = !this.playing;
    if (this.playing) {
      if (this.playhead >= this.frames - 1) this.playhead = 0;
      this.engine.head(this.playhead);
      this.player.play(this.playhead);
    } else this.player.stop();
    this.emit();
  }
  locate(t: number) {
    this.playhead = clamp(Math.round(t), 0, this.frames);
    this.engine.head(this.playhead);
    if (this.playing) this.player.play(this.playhead);
    const x = this.x(this.playhead);
    if (x < KEYS || x > this.w) this.scrollTo(this.playhead - 0.1 * this.span());
    this.emit();
  }
  home() {
    const c = this.chosen();
    this.locate(c.length ? c[0].start : 0);
  }
  compare(on: boolean) {
    this.player.compare(on);
    this.set({ comparing: on });
  }
  tone = (m: number | null) => this.player.tone(m === null ? 0 : hz(m));
  private peaks(a: number, b: number) {
    for (let k = Math.floor(a / BLOCK); k * BLOCK < b; k++) {
      let [lo, hi] = [0, 0];
      const e = Math.min(this.out.length, (k + 1) * BLOCK);
      for (let i = k * BLOCK; i < e; i++) {
        const v = this.out[i];
        if (v < lo) lo = v;
        else if (v > hi) hi = v;
      }
      this.lo[k] = lo;
      this.hi[k] = hi;
    }
  }
  /** lowest and highest sample in [a, b) */
  extent(a: number, b: number): [number, number] {
    let [lo, hi] = [0, 0];
    a = Math.max(0, Math.floor(a));
    b = Math.min(this.out.length, Math.max(a + 1, Math.ceil(b)));
    if (b - a >= 2 * BLOCK) {
      for (let k = Math.floor(a / BLOCK); k * BLOCK < b; k++) {
        lo = Math.min(lo, this.lo[k]);
        hi = Math.max(hi, this.hi[k]);
      }
    } else
      for (let i = a; i < b; i++) {
        lo = Math.min(lo, this.out[i]);
        hi = Math.max(hi, this.out[i]);
      }
    return [lo, hi];
  }

  // ---- files
  private async work<T>(what: string, f: () => Promise<T>) {
    this.set({ busy: what, error: "" });
    try {
      return await f();
    } catch (e) {
      this.error = (e as Error).message;
    } finally {
      this.set({ busy: "" });
    }
  }
  private meta: { path: string; sha256: string } = { path: "", sha256: "" };
  private async show(v: View, info: { rate: number; frames: number }) {
    this.player.stop();
    this.playing = false;
    this.project = null;
    this.rate = info.rate;
    this.frames = info.frames;
    this.hop = Math.floor(info.rate / 100 + 0.5);
    const src = await this.engine.render(0, info.frames, true);
    this.out = src.slice();
    this.lo = new Float32Array(Math.ceil(info.frames / BLOCK));
    this.hi = new Float32Array(this.lo.length);
    this.peaks(0, info.frames);
    void this.player.open(info.rate, src.slice(), src);
    Object.assign(this, { sel: new Set(), playhead: 0, zooms: [], left: 0 });
    this.take(v);
    const n = this.notes();
    this.spp = Math.min(this.fit(), (12 * this.rate) / Math.max(300, this.w - KEYS));
    this.t0 = Math.max(0, (n[0]?.start ?? 0) - 0.5 * this.rate);
    this.centreNotes(true);
    this.engine.go();
  }
  async create(f: File) {
    await this.work(tr("Analyse en cours…"), async () => {
      let bytes = new Uint8Array(await f.arrayBuffer());
      let ext = /\.(wav|aiff?|aifc)$/i.exec(f.name)?.[1].toLowerCase() ?? "wav";
      let info;
      try {
        info = await this.engine.load(bytes);
      } catch {
        // MP3, FLAC, M4A...: decoded by the browser, kept as WAV
        const c = new OfflineAudioContext(1, 1, 44100);
        const b = await c.decodeAudioData(bytes.slice().buffer).catch(() => {
          throw new Error(tr("Ce fichier n'est pas un son lisible"));
        });
        const x = new Float32Array(b.length);
        for (let ch = 0; ch < b.numberOfChannels; ch++) b.getChannelData(ch).forEach((v, i) => (x[i] += v / b.numberOfChannels));
        bytes = (await this.engine.wav(x, b.sampleRate)) as Uint8Array<ArrayBuffer>;
        ext = "wav";
        info = await this.engine.load(bytes);
      }
      const v = await this.engine.view({ do: "analyse" });
      const names = new Set((await (await this.disk).list()).map((p) => p.name));
      const base = f.name.replace(/\.[^.]*$/, "").replace(/[^\p{L}\p{N}\p{M}_()+#&,'. -]/gu, " ").replace(/^[. ]+/, "").trim() || tr("sans nom");
      let name = base;
      for (let i = 2; names.has(name); i++) name = `${base} ${i}`;
      const sha = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
      this.meta = { path: `source.${ext}`, sha256: [...sha].map((b) => b.toString(16).padStart(2, "0")).join("") };
      await this.put(name, this.meta.path, bytes);
      this.name = name;
      this.range = [60, 1100];
      await this.show(v, info);
      await this.write(true);
      if (info.channels > 1) this.say(tr("Fichier stéréo : les voies ont été mélangées en mono"));
    });
  }
  async open(name: string) {
    await this.work(tr("Ouverture…"), async () => {
      const disk = await this.disk;
      const get = async (part: string) => {
        const r = await disk.get(name, part);
        if (!r) throw new Error(tr("Projet incomplet : {0} manque", part));
        return r;
      };
      const project = JSON.parse(await (await get("project.json")).text()) as Project;
      const analysis = JSON.parse(await (await get("analysis.json")).text());
      const history = await get("history.json").then(async (r) => JSON.parse(await r.text()), () => ({}));
      const info = await this.engine.load(new Uint8Array(await (await get(project.audio.path)).arrayBuffer()));
      const v = await this.engine.view({ do: "open", analysis, project, history });
      this.meta = { path: project.audio.path, sha256: project.audio.sha256 };
      this.name = name;
      await this.show(v, info);
    });
  }
  /** C-35: a new analysis forgets the edits. */
  async analyse(range = this.range) {
    await this.work(tr("Analyse en cours…"), async () => {
      await this.chain;
      const v = await this.engine.view({ do: "analyse", fmin: range[0], fmax: range[1] });
      this.range = range;
      await this.show(v, { rate: this.rate, frames: this.frames });
      await this.write(true);
    });
  }
  private saver = 0;
  save() {
    clearTimeout(this.saver);
    this.saver = window.setTimeout(() => void this.queue(() => this.write(false)), 400);
  }
  private async write(all: boolean) {
    clearTimeout(this.saver);
    const f = await this.engine.call<{ project: Project; analysis: unknown; history: unknown }>({ do: "files", all });
    Object.assign(f.project.audio, this.meta);
    if (all) await this.put(this.name, "analysis.json", JSON.stringify(f.analysis));
    await this.put(this.name, "history.json", JSON.stringify(f.history));
    await this.put(this.name, "project.json", JSON.stringify(f.project));
  }
  async renderFile() {
    await this.work(tr("Calcul du son…"), async () => {
      await this.chain;
      const b = await this.engine.export(24);
      let i = 1;
      while (!(await this.put(this.name, `renders/${this.name}-${i}.wav`, b as BlobPart))) i++;
      await this.give(`${this.name}-${i}.wav`, b, "audio/wav");
    });
  }
  async midiFile() {
    await this.chain;
    await this.give(`${this.name}.mid`, await this.engine.midi(), "audio/midi");
  }
  private async give(name: string, b: Uint8Array, type: string) {
    const d = await this.disk;
    if (d.save) await d.save(name, b);
    else download(name, b, type);
  }
  async close() {
    await this.chain;
    if (this.playing) this.play();
    if (this.project) await this.write(false).catch((e: Error) => this.say(e.message));
    this.set({ project: null, name: "" });
  }
}
