/** Holds the core. Requests are answered in order; between them, what changed is rendered in short pieces. */
import url from "./gen/poptune.wasm?url";

interface Core {
  memory: WebAssembly.Memory;
  alloc(n: number): number;
  release(p: number, n: number): void;
  out(): number;
  call(p: number, n: number): number;
  load(p: number, n: number): number;
  wav(p: number, n: number, rate: number): number;
  render(a: number, b: number, source: number): number;
  export(bits: number): number;
  midi(): number;
}
let w: Core;
const ready = fetch(url)
  .then((r) => WebAssembly.instantiateStreaming(r))
  .then((m) => void (w = m.instance.exports as unknown as Core));

const read = (n: number) => {
  const b = new Uint8Array(w.memory.buffer, w.out(), Math.abs(n)).slice();
  if (n < 0) throw new Error(new TextDecoder().decode(b));
  return b;
};
const give = (b: Uint8Array, f: (p: number, n: number) => number) => {
  const p = w.alloc(b.length);
  new Uint8Array(w.memory.buffer, p, b.length).set(b);
  try {
    return read(f(p, b.length));
  } finally {
    w.release(p, b.length);
  }
};
const samples = (a: number, b: number, source: boolean) => {
  const p = w.render(a, b, source ? 1 : 0);
  return new Float32Array(w.memory.buffer, p, b - a).slice();
};

const PIECE = 16384;
let todo: [number, number][] = [];
let head = 0;
let held = false;
let armed = false;
const bell = new MessageChannel();
const arm = () => {
  if (!armed && !held && todo.length) {
    armed = true;
    bell.port2.postMessage(0);
  }
};
function add(a: number, b: number) {
  const r: [number, number][] = [];
  for (const x of todo) {
    if (x[1] < a || x[0] > b) r.push(x);
    else [a, b] = [Math.min(a, x[0]), Math.max(b, x[1])];
  }
  todo = [...r, [a, b]];
}
bell.port1.onmessage = () => {
  armed = false;
  if (held || !todo.length) return;
  // first what is about to be heard
  const i = Math.max(0, todo.findIndex((x) => x[1] > head));
  const [a, b] = todo.splice(i, 1)[0];
  const s = head > a && head < b ? head : a;
  const e = Math.min(b, s + PIECE);
  if (s > a) todo.push([a, s]);
  if (e < b) todo.push([e, b]);
  const y = samples(s, e, false);
  postMessage({ piece: s, y, left: todo.reduce((t, x) => t + x[1] - x[0], 0) }, { transfer: [y.buffer] });
  arm();
};

self.onmessage = async (e: MessageEvent) => {
  const { id, kind, arg } = e.data;
  await ready;
  if (kind === "head") {
    head = arg;
    return;
  }
  if (kind === "go") {
    held = false;
    arm();
    return;
  }
  try {
    let r: unknown;
    const move: Transferable[] = [];
    if (kind === "call") {
      if (arg.do === "begin") held = true;
      if (arg.do === "commit" || arg.do === "cancel") held = false;
      const v = JSON.parse(new TextDecoder().decode(give(new TextEncoder().encode(JSON.stringify(arg)), w.call)));
      if (v?.dirty) add(v.dirty[0], v.dirty[1]);
      r = v;
    } else if (kind === "load") {
      todo = [];
      held = true; // until the page is ready to receive pieces
      r = JSON.parse(new TextDecoder().decode(give(arg, w.load)));
    } else if (kind === "render") {
      const y = samples(arg.a, arg.b, arg.source);
      move.push(y.buffer);
      r = y;
    } else if (kind === "wav") {
      const b = new Uint8Array(arg.pcm.buffer, arg.pcm.byteOffset, arg.pcm.byteLength);
      r = give(b, (p) => w.wav(p, arg.pcm.length, arg.rate));
    } else if (kind === "export") r = read(w.export(arg));
    else if (kind === "midi") r = read(w.midi());
    postMessage({ id, r }, { transfer: move });
  } catch (x) {
    postMessage({ id, error: String((x as Error).message ?? x) });
  }
  arm();
};
