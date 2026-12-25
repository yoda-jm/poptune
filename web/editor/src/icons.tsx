/** Drawn for this project. */
const P: Record<string, string> = {
  pointer: "M4 2 L13 9 L8.6 9.6 L11 14 L9.2 15 L6.9 10.5 L4 13.4 Z",
  pencil: "M3 13 L3.8 9.8 L11 2.6 L13.4 5 L6.2 12.2 Z M9.4 4.2 L11.8 6.6",
  scissors: "M3 3 L12 11 M3 13 L12 5 M12 4 a1.8 1.8 0 1 0 .01 0 M12 10 a1.8 1.8 0 1 0 .01 0",
  join: "M2 5 H7 V11 H2 Z M9 5 H14 V11 H9 Z M7 8 H9",
  zoom: "M7 2.5 a4.5 4.5 0 1 0 .01 0 M10.3 10.3 L14 14 M5 7 H9 M7 5 V9",
  vibrato: "M1.5 8 C3 3 5 3 6 8 S9 13 10 8 S13 3 14.5 8",
  volume: "M2 13 L14 13 L14 3 Z",
  flex: "M2 11 H6 V8 H10 V4 H14 M2 14 H14",
  midi: "M3 3 H13 V13 H3 Z M6 3 V9 M10 3 V9 M6 9 V13 M10 9 V13",
  follow: "M8 2 V14 M2 8 H6 M4 6 L6 8 L4 10 M14 8 H10 M12 6 L10 8 L12 10",
  wave: "M2 7 V9 M4.4 5 V11 M6.8 2.5 V13.5 M9.2 5.5 V10.5 M11.6 4 V12 M14 7 V9",
  play: "M4 2.5 L13 8 L4 13.5 Z",
  stop: "M4 4 H12 V12 H4 Z",
  download: "M8 2 V10 M4.8 7 L8 10.2 L11.2 7 M2.5 13.5 H13.5",
  home: "M4 3 V13 M13 3 L6 8 L13 13 Z",
  horizontal: "M1.5 8 H14.5 M4 5.5 L1.5 8 L4 10.5 M12 5.5 L14.5 8 L12 10.5",
  vertical: "M8 1.5 V14.5 M5.5 4 L8 1.5 L10.5 4 M5.5 12 L8 14.5 L10.5 12",
};
const SOLID = new Set(["pointer", "volume", "play", "stop"]);
export const Icon = ({ n }: { n: string }) => (
  <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
    <path d={P[n]} fill={SOLID.has(n) ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.4" strokeLinejoin="round" strokeLinecap="round" />
  </svg>
);
