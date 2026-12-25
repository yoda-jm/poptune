import type { Cmd, View } from "./types.ts";
import { full } from "./types.ts";

/** The worker, as promises. */
export class Engine {
  private w = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
  private n = 0;
  private wait = new Map<number, [(v: never) => void, (e: Error) => void]>();
  onPiece: (a: number, y: Float32Array, left: number) => void = () => {};

  constructor() {
    this.w.onmessage = ({ data }) => {
      if (data.y) return this.onPiece(data.piece, data.y, data.left);
      const p = this.wait.get(data.id);
      this.wait.delete(data.id);
      if (data.error !== undefined) p?.[1](new Error(data.error));
      else p?.[0](data.r as never);
    };
  }
  private ask<T>(kind: string, arg?: unknown): Promise<T> {
    const id = ++this.n;
    return new Promise<T>((ok, no) => {
      this.wait.set(id, [ok as never, no]);
      this.w.postMessage({ id, kind, arg });
    });
  }
  call = <T>(q: { do: string; [k: string]: unknown }) => this.ask<T>("call", q);
  view = async (q: { do: string; c?: Cmd; [k: string]: unknown }) => full(await this.call<View>(q));
  load = (b: Uint8Array) => this.ask<{ rate: number; channels: number; frames: number }>("load", b);
  render = (a: number, b: number, source = false) => this.ask<Float32Array>("render", { a, b, source });
  wav = (pcm: Float32Array, rate: number) => this.ask<Uint8Array>("wav", { pcm, rate });
  export = (bits: number) => this.ask<Uint8Array>("export", bits);
  midi = () => this.ask<Uint8Array>("midi");
  /** Pieces may come. */
  go = () => this.w.postMessage({ kind: "go" });
  head = (t: number) => this.w.postMessage({ kind: "head", arg: Math.round(t) });
}
