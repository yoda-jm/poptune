import { useRef, useState } from "react";
import { tr } from "./i18n.ts";
import type { Editor } from "./store.ts";
import type { Cmd, Note } from "./types.ts";
import { NAMES, retimed, strained } from "./types.ts";

export const scales = (): [string, string][] => [
  ["major", tr("Majeure (ionien)")],
  ["minor", tr("Mineure naturelle")],
  ["harmonicMinor", tr("Mineure harmonique")],
  ["melodicMinor", tr("Mineure mélodique")],
  ["dorian", tr("Dorien")],
  ["phrygian", tr("Phrygien")],
  ["lydian", tr("Lydien")],
  ["mixolydian", tr("Mixolydien")],
  ["locrian", tr("Locrien")],
  ["majorPentatonic", tr("Pentatonique majeure")],
  ["minorPentatonic", tr("Pentatonique mineure")],
  ["blues", tr("Blues")],
  ["chromatic", tr("Chromatique")],
];
const GRID = ["1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64", "1/2T", "1/4T", "1/8T", "1/16T", "1/32T"];

/** One drag of a slider is one undo step. */
function Slider(p: { ed: Editor; id: string; label: string; value: number; min: number; max: number; step?: number; show?: (v: number) => string; cmd: (v: number) => Cmd; rest: number }) {
  const [now, setNow] = useState<number | null>(null);
  const live = useRef(false);
  const v = now ?? p.value;
  const end = () => {
    if (!live.current) return;
    live.current = false;
    void p.ed.end(true).then(() => setNow(null));
  };
  const at = (x: number) => ((x - p.min) / (p.max - p.min)) * 100;
  const zero = at(Math.max(p.min, Math.min(p.max, p.min < 0 ? 0 : p.min)));
  const [a, b] = [Math.min(zero, at(v)), Math.max(zero, at(v))];
  return (
    <label className="slider">
      <span>
        {p.label} <output>{p.show ? p.show(v) : Math.round(v)}</output>
      </span>
      <input
        data-id={p.id}
        type="range"
        min={p.min}
        max={p.max}
        step={p.step ?? 1}
        value={v}
        style={{ background: `linear-gradient(90deg, var(--track) ${a}%, var(--accent) ${a}%, var(--accent) ${b}%, var(--track) ${b}%)` }}
        onChange={(e) => {
          const x = Number(e.target.value);
          if (!live.current) {
            live.current = true;
            p.ed.begin();
          }
          setNow(x);
          p.ed.preview(p.cmd(x));
        }}
        onPointerUp={end}
        onKeyUp={end}
        onBlur={end}
        onDoubleClick={() => void p.ed.edit(p.cmd(p.rest))}
      />
    </label>
  );
}
function Num(p: { id: string; label: string; value: number; min: number; max: number; set: (v: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  const done = () => {
    const v = Number((text ?? "").replace(",", "."));
    if (text !== null && text !== "" && Number.isFinite(v) && v !== p.value) p.set(Math.max(p.min, Math.min(p.max, v)));
    setText(null);
  };
  return (
    <label className="num">
      {p.label}
      <input data-id={p.id} type="text" inputMode="decimal" value={text ?? String(p.value)} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
    </label>
  );
}

export function Inspector({ ed, analyse }: { ed: Editor; analyse: (r: [number, number]) => void }) {
  const t = ed.project!.track;
  const all = ed.notes();
  const sel = ed.chosen();
  const some = sel.length ? sel : all;
  const mean = (f: (n: Note) => number) => (some.length ? Math.round(some.reduce((s, n) => s + f(n), 0) / some.length) : 0);
  const ids = () => ed.scope();
  const level = (kind: "breath" | "sibilant") => {
    const v = (ed.project!.noises ?? []).filter((z) => z.kind === kind);
    return { n: v.length, gain: v.length ? Math.round(v.reduce((s, z) => s + (z.gain ?? 0), 0) / v.length) : 0 };
  };
  const [air, hiss] = [level("breath"), level("sibilant")];
  const quantise = (track: Partial<typeof t>): Cmd => ({ op: "many", list: [ed.trackCmd(track), { op: "timeQuantize", ids: ids(), around: true }] });
  const head =
    sel.length === 0 ? tr("Aucune note sélectionnée") : sel.length === all.length ? tr("Toutes les notes sélectionnées ({0})", all.length) : sel.length === 1 ? tr("Une note sélectionnée") : tr("{0} notes sélectionnées", sel.length);
  return (
    <aside className="inspector">
      <div className="who" data-id="C-20">
        <b>{head}</b>
        <span>{tr("dans {0}", ed.name)}</span>
      </div>
      <section>
        <h3>{tr("Quantifier le temps")}</h3>
        <div className="row">
          <select data-id="C-21" value={t.timeQuantize} onChange={(e) => void ed.edit(quantise({ timeQuantize: e.target.value }))}>
            <option value="off">{tr("non")}</option>
            {GRID.map((g) => (
              <option key={g} value={g}>
                {g.endsWith("T") ? tr("{0} triolet", g.slice(0, -1)) : g}
              </option>
            ))}
          </select>
          <button data-id="C-22" title={tr("Quantifier le temps")} onClick={() => void ed.edit({ op: "timeQuantize", ids: ids(), around: true })}>
            Q
          </button>
        </div>
        <Slider ed={ed} id="C-23" label={tr("Force")} value={t.strength} min={0} max={100} rest={100} cmd={(v) => quantise({ strength: v })} />
        {some.some(retimed) && (
          <div className="moved" data-id="C-56">
            <span>
              {tr("Notes déplacées ou étirées : {0}", some.filter(retimed).length)}
              {some.some(strained) && <b title={tr("Raccourcies ou étirées de beaucoup : à vérifier à l'oreille. Elles portent un trait orange.")}>{tr("À écouter : {0}", some.filter(strained).length)}</b>}
            </span>
            <button onClick={() => void ed.edit({ op: "originalTime", ids: ids() })}>{tr("Remettre à leur place")}</button>
          </div>
        )}
      </section>
      <section>
        <h3>{tr("Quantifier sur la gamme")}</h3>
        <div className="row">
          <select data-id="C-24" value={t.scaleRoot ?? ""} onChange={(e) => void ed.track({ scaleRoot: e.target.value === "" ? null : Number(e.target.value) })}>
            <option value="">{tr("Non")}</option>
            {NAMES.map((n, i) => (
              <option key={n} value={i}>
                {n}
              </option>
            ))}
          </select>
          <select data-id="C-25" value={t.scale} onChange={(e) => void ed.track({ scale: e.target.value })}>
            {scales().map(([k, l]) => (
              <option key={k} value={k}>
                {l}
              </option>
            ))}
          </select>
          <button data-id="C-26" title={tr("Quantifier sur la gamme")} onClick={() => void ed.edit({ op: "scaleQuantize", ids: ids() })}>
            Q
          </button>
        </div>
      </section>
      <section>
        <Slider ed={ed} id="C-27" label={tr("Correction de hauteur")} value={mean((n) => n.corr)} min={0} max={100} rest={0} cmd={(v) => ({ op: "correct", ids: ids(), amount: v })} />
      </section>
      <section>
        <Slider ed={ed} id="C-28" label={tr("Gain")} value={mean((n) => n.gain)} min={-30} max={30} rest={0} cmd={(v) => ({ op: "param", ids: ids(), name: "gain", to: v })} />
      </section>
      <section title={tr("La correction n'y touche pas. Chacun se règle aussi seul, en le tirant dans la bande du bas.")}>
        <h3>{tr("Souffles et sifflantes")}</h3>
        {ed.project!.noises ? (
          <>
            {air.n > 0 && <Slider ed={ed} id="C-37" label={tr("Souffles ({0})", air.n)} value={air.gain} min={-30} max={30} rest={0} cmd={(v) => ed.noiseCmd({ kind: "breath" }, { to: v })} />}
            {hiss.n > 0 && <Slider ed={ed} id="C-38" label={tr("Sifflantes ({0})", hiss.n)} value={hiss.gain} min={-30} max={30} rest={0} cmd={(v) => ed.noiseCmd({ kind: "sibilant" }, { to: v })} />}
            {air.n + hiss.n === 0 && <span>{tr("Aucun dans cette prise")}</span>}
          </>
        ) : (
          <button data-id="C-39" onClick={() => void ed.edit({ op: "findNoises" })}>
            {tr("Les repérer")}
          </button>
        )}
      </section>
      <details>
        <summary>{tr("Piste")}</summary>
        <Slider ed={ed} id="C-31" label={tr("Suivi des formants")} value={t.formantTrack} min={0} max={1} step={0.01} rest={0} show={(v) => v.toFixed(2)} cmd={(v) => ed.trackCmd({ formantTrack: v })} />
        <Slider ed={ed} id="C-32" label={tr("Décalage des formants")} value={t.formantShift} min={-100} max={100} rest={0} cmd={(v) => ed.trackCmd({ formantShift: v })} />
        <label className="field">
          {tr("Formants")}
          <select data-id="C-33" value={t.formants} onChange={(e) => void ed.track({ formants: e.target.value as "always" })}>
            <option value="always">{tr("Toujours traiter")}</option>
            <option value="keepUnvoiced">{tr("Garder ceux des consonnes")}</option>
          </select>
        </label>
        <label className="field" title={tr("PSOLA recolle les périodes de la voix. WORLD la rechante à partir de son timbre et de son souffle.")}>
          {tr("Méthode")}
          <select data-id="C-36" value={t.engine} onChange={(e) => void ed.track({ engine: e.target.value as "world" })}>
            <option value="psola">PopTune (PSOLA)</option>
            <option value="world">WORLD</option>
          </select>
        </label>
        <div className="nums">
          <Num id="C-34" label={tr("Tempo")} value={Math.round(t.bpm * 1000) / 1000} min={20} max={400} set={(bpm) => void ed.track({ bpm })} />
          <label className="num">
            {tr("Chiffrage")}
            <select data-id="C-34-meter" value={t.meter.join("/")} onChange={(e) => void ed.track({ meter: e.target.value.split("/").map(Number) as [number, number] })}>
              {["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "9/8", "12/8"].map((m) => (
                <option key={m}>{m}</option>
              ))}
            </select>
          </label>
        </div>
        <button data-id="C-34-first" onClick={() => void ed.track({ firstBeat: ed.playhead })}>
          {tr("Première mesure ici (tête de lecture)")}
        </button>
        <div className="nums">
          <Num id="C-35-low" label={tr("Voix de (Hz)")} value={ed.range[0]} min={30} max={500} set={(v) => analyse([v, Math.max(ed.range[1], 2 * v)])} />
          <Num id="C-35-high" label={tr("à (Hz)")} value={ed.range[1]} min={200} max={2000} set={(v) => analyse([Math.min(ed.range[0], v / 2), v])} />
        </div>
      </details>
    </aside>
  );
}
