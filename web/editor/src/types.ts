export interface Note {
  id: string;
  start: number;
  len: number;
  srcStart: number;
  srcLen: number;
  pitch: number;
  energy: number;
  fine: number;
  semi: number;
  target: number | null;
  driftIn: number;
  driftOut: number;
  vibrato: number;
  gain: number;
  formant: number;
  corr: number;
}
/** A breath or a sibilant, in samples of the source. */
export interface Noise {
  start: number;
  len: number;
  kind: "breath" | "sibilant";
  gain?: number;
}
export interface Track {
  formantTrack: number;
  formantShift: number;
  formants: "keepUnvoiced" | "always";
  engine: "psola" | "world";
  bpm: number;
  meter: [number, number];
  firstBeat: number;
  scaleRoot: number | null;
  scale: string;
  timeQuantize: string;
  strength: number;
  snap: string;
}
export interface Project {
  format: string;
  version: number;
  audio: { path: string; sha256: string; rate: number; frames: number };
  track: Track;
  notes: Note[];
  /** absent: not looked for yet */
  noises?: Noise[];
  nextId: number;
}
export interface View {
  project: Project;
  curve: (number | null)[];
  /** where each noise sounds */
  noises: [number, number][];
  undo: number;
  redo: number;
  dirty: [number, number] | null;
}
export type Cmd = { op: string; [k: string]: unknown };

/** The core leaves out the values that are at rest. */
export function full(v: View): View {
  v.project.notes = v.project.notes.map((n) => ({ ...{ driftIn: 0, driftOut: 0, vibrato: 100, gain: 0, formant: 0, corr: 0 }, ...n }));
  return v;
}
export const centre = (n: Note) => n.pitch + n.fine + n.semi;
export const lane = (n: Note) => Math.floor(centre(n) + 0.5);
/** Cents from the lane. */
export const dev = (n: Note) => 100 * (centre(n) - lane(n));
/** How long the note is, as a share of what was sung. */
export const stretch = (n: Note) => n.len / n.srcLen;
export const retimed = (n: Note) => n.start !== n.srcStart || n.len !== n.srcLen;
/** Stretched or shortened so much that it is worth a listen. */
export const strained = (n: Note) => stretch(n) < 0.6 || stretch(n) > 1.7;
export const NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
export const pitchName = (m: number) => `${NAMES[((m % 12) + 12) % 12]}${Math.floor(m / 12) - 2}`;
export const black = (m: number) => [1, 3, 6, 8, 10].includes(((m % 12) + 12) % 12);
