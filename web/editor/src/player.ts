import worklet from "./worklet.js?url";

export class Player {
  private ctx: AudioContext | null = null;
  private node: AudioWorkletNode | null = null;
  private starting: Promise<void> = Promise.resolve();
  playing = false;
  onPos: (p: number) => void = () => {};
  onEnd: () => void = () => {};

  open(rate: number, out: Float32Array, src: Float32Array) {
    this.starting = (async () => {
      if (this.ctx?.sampleRate !== rate) {
        await this.ctx?.close();
        this.ctx = new AudioContext({ sampleRate: rate });
        await this.ctx.audioWorklet.addModule(worklet);
        this.node = new AudioWorkletNode(this.ctx, "poptune-player", { outputChannelCount: [2] });
        this.node.connect(this.ctx.destination);
        this.node.port.onmessage = ({ data }) => {
          if (data.end) {
            this.playing = false;
            this.onEnd();
          } else if (this.playing) this.onPos(data.pos);
        };
      }
      this.playing = false;
      this.node!.port.postMessage({ set: { out, src } });
    })();
    return this.starting;
  }
  private async send(m: unknown) {
    await this.starting;
    if (this.ctx?.state === "suspended") await this.ctx.resume();
    this.node?.port.postMessage(m);
  }
  play(from: number) {
    this.playing = true;
    void this.send({ play: Math.max(0, Math.round(from)) });
  }
  stop() {
    this.playing = false;
    void this.send({ stop: true });
  }
  piece = (a: number, y: Float32Array) => this.node?.port.postMessage({ a, y });
  loop = (y: Float32Array | null) => void this.send({ loop: y });
  compare = (on: boolean) => void this.send({ compare: on });
  /** Frequency of the reference tone, 0 = silent. */
  tone = (hz: number) => void this.send({ tone: hz });
}
