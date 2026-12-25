import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import type { ReactNode } from "react";
import { draw } from "./draw.ts";
import { Icon } from "./icons.tsx";
import { language, setLanguage, tr } from "./i18n.ts";
import { Inspector } from "./Inspector.tsx";
import { MOD, Pointer, allItems } from "./pointer.ts";
import type { Item, Tool } from "./store.ts";
import { Editor } from "./store.ts";

export const ed = new Editor();
const pointer = new Pointer(ed);
Object.assign(window, { poptune: { ed, pointer } });
const useEditor = () => useSyncExternalStore(ed.subscribe, () => ed.version);

export const tools = (): [Tool, string, string][] => [
  ["pointer", tr("Pointeur"), "T"],
  ["pencil", tr("Crayon"), "P"],
  ["scissors", tr("Ciseaux"), "I"],
  ["join", tr("Joindre"), "J"],
  ["zoom", tr("Zoom"), "Y"],
  ["vibrato", tr("Vibrato"), ""],
  ["volume", tr("Volume"), ""],
];

function List({ items, close }: { items: Item[]; close: () => void }) {
  return (
    <ul className="list" role="menu">
      {items.map((it, i) =>
        it.label ? (
          <li key={i}>
            <button
              role="menuitem"
              data-item={it.id}
              disabled={it.off}
              onClick={() => {
                close();
                it.act?.();
              }}
            >
              <span className="tick">{it.on ? "✓" : ""}</span>
              <span>{it.label}</span>
              <kbd>{it.key}</kbd>
            </button>
          </li>
        ) : (
          <li key={i} className="rule" />
        ),
      )}
    </ul>
  );
}
function Menu({ id, label, items, title }: { id: string; label: ReactNode; items: () => Item[]; title?: string }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !box.current?.contains(e.target as Node)) setOpen(false);
    };
    addEventListener("pointerdown", away, true);
    addEventListener("keydown", away, true);
    return () => {
      removeEventListener("pointerdown", away, true);
      removeEventListener("keydown", away, true);
    };
  }, [open]);
  return (
    <div className="menu" ref={box} data-id={id}>
      <button className="pop" title={title} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        {label}
      </button>
      {open && <List items={items()} close={() => setOpen(false)} />}
    </div>
  );
}

/** in the desktop application, an export is saved rather than downloaded */
const inApp = "__TAURI__" in globalThis;
function MenuBar({ lang }: { lang: () => void }) {
  const p = ed.project!;
  const toggle = (id: string, icon: string, title: string, on: boolean, act: () => void) => (
    <button data-id={id} className={on ? "icon on" : "icon"} title={title} aria-pressed={on} onClick={act}>
      <Icon n={icon} />
    </button>
  );
  const pick = (id: string, key: "tool" | "cmdTool", title: string) => (
    <Menu
      id={id}
      title={title}
      label={<Icon n={ed[key]} />}
      items={() => tools().map(([t, label, k]) => ({ id: t, label, key: k, on: ed[key] === t, act: () => ed.set({ [key]: t }) }))}
    />
  );
  const snaps: [string, string][] = [
    ["smart", tr("Automatique")],
    ["bar", tr("Mesure")],
    ["beat", tr("Temps")],
    ["division", tr("Division")],
    ["tick", tr("Tics")],
    ["off", tr("Aucun")],
  ];
  const z0 = useRef<[number, number] | null>(null);
  const fit = Math.log(ed.fit());
  const near = Math.log((0.01 * ed.rate) / ed.w);
  return (
    <header className="bar">
      <Menu
        id="C-01"
        label={tr("Édition")}
        items={() => [
          { id: "undo", label: tr("Annuler"), key: `${MOD}Z`, off: !ed.depth.undo, act: () => ed.undo() },
          { id: "redo", label: tr("Rétablir"), key: `⇧${MOD}Z`, off: !ed.depth.redo, act: () => ed.undo(false) },
          {},
          { id: "all", label: tr("Tout sélectionner"), key: `${MOD}A`, act: () => ed.select(ed.notes().map((n) => n.id)) },
          { id: "join", label: tr("Joindre les notes"), key: `${MOD}J`, off: ed.sel.size < 2, act: () => void ed.edit({ op: "join", ids: [...ed.sel] }) },
          { id: "delete", label: tr("Supprimer les notes"), key: tr("Suppr"), off: !ed.sel.size, act: () => void ed.edit({ op: "delete", ids: [...ed.sel] }) },
          { id: "analyse", label: tr("Analyser à nouveau…"), act: () => confirmAnalyse() },
          {},
          { id: "midi", label: tr("Exporter les notes en MIDI"), act: () => void ed.midiFile() },
          { id: "render", label: tr("Exporter le son corrigé"), act: () => void ed.renderFile() },
          {},
          { id: "close", label: tr("Fermer le projet"), act: () => void ed.close() },
        ]}
      />
      <Menu id="C-02" label={tr("Fonctions")} items={() => allItems(ed)} />
      <Menu
        id="C-03"
        label={tr("Présentation")}
        items={() => [
          { id: "reduced", label: tr("Vue réduite"), on: ed.reduced, act: () => ed.set({ reduced: !ed.reduced }) },
          { id: "waves", label: tr("Forme d'onde"), on: ed.waves, act: () => ed.set({ waves: !ed.waves }) },
          { id: "fit", label: tr("Tout voir"), act: () => ed.zoomFit() },
          {},
          { id: "fr", label: "Français", on: language() === "fr", act: () => (setLanguage("fr"), lang()) },
          { id: "en", label: "English", on: language() === "en", act: () => (setLanguage("en"), lang()) },
        ]}
      />
      <i />
      {toggle("C-04", "flex", `${tr("Afficher les notes")} (${MOD}F)`, ed.flex, () => ed.set({ flex: !ed.flex }))}
      <select data-id="C-05" title={tr("Mode")} defaultValue="pitch">
        <option value="pitch">{tr("Hauteur des notes")}</option>
      </select>
      {toggle("C-06", "midi", tr("Faire entendre la note jouée au clavier"), ed.midiOut, () => ed.set({ midiOut: !ed.midiOut }))}
      {toggle("C-07", "follow", tr("Suivre la tête de lecture"), ed.follow, () => ed.set({ follow: !ed.follow }))}
      <i />
      <button data-id="C-71" className="icon" title={`${tr("Au début")} (${tr("Entrée")})`} onClick={() => ed.home()}>
        <Icon n="home" />
      </button>
      {toggle("C-70", ed.playing ? "stop" : "play", `${tr("Lecture")} (${tr("Espace")})`, ed.playing, () => ed.play())}
      <button
        data-id="C-73"
        className={ed.comparing ? "text on" : "text"}
        title={tr("Maintenir pour entendre l'original (O)")}
        onPointerDown={() => ed.compare(true)}
        onPointerUp={() => ed.compare(false)}
        onPointerLeave={() => ed.comparing && ed.compare(false)}
      >
        {tr("Original")}
      </button>
      <i />
      {pick("C-08", "tool", `${tr("Outil du clic gauche")} (T)`)}
      {pick("C-09", "cmdTool", tr("Outil avec {0}", MOD.replace("+", "")))}
      <span className="grow">{ed.left > 0 ? tr("Calcul du son… {0} s", (ed.left / ed.rate).toFixed(0)) : ""}</span>
      <label>
        {tr("Magnétisme")}
        <select data-id="C-10" value={p.track.snap} onChange={(e) => void ed.track({ snap: e.target.value })}>
          {snaps.map(([k, l]) => (
            <option key={k} value={k}>
              {l}
            </option>
          ))}
        </select>
      </label>
      <button
        data-id="C-11"
        className={ed.waveZoom > 1 ? "icon on" : "icon"}
        title={tr("Hauteur de la forme d'onde : appuyer et glisser")}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          z0.current = [e.clientY, ed.waveZoom];
        }}
        onPointerMove={(e) => {
          if (z0.current) ed.set({ waveZoom: Math.max(1, Math.min(8, z0.current[1] * 2 ** ((z0.current[0] - e.clientY) / 50))) });
        }}
        onPointerUp={() => (z0.current = null)}
      >
        <Icon n="wave" />
      </button>
      <span className="zoom" title={tr("Zoom horizontal")}>
        <Icon n="horizontal" />
        <input
          data-id="C-12"
          aria-label={tr("Zoom horizontal")}
          type="range"
          min={0}
          max={1}
          step="any"
          value={(fit - Math.log(ed.spp)) / Math.max(0.01, fit - near)}
          onChange={(e) => ed.zoomX(ed.spp / Math.exp(fit - Number(e.target.value) * (fit - near)))}
        />
      </span>
      <span className="zoom" title={tr("Zoom vertical")}>
        <Icon n="vertical" />
        <input data-id="C-13" aria-label={tr("Zoom vertical")} type="range" min={6} max={40} step="any" value={ed.laneH} onChange={(e) => ed.zoomY(Number(e.target.value) / ed.laneH)} />
      </span>
      <button data-id="C-91" className="main" title={tr("Exporter le son corrigé")} disabled={!!ed.busy} onClick={() => void ed.renderFile()}>
        <Icon n="download" /> {inApp ? tr("Enregistrer le WAV") : tr("Télécharger le WAV")}
      </button>
    </header>
  );
}
export function confirmAnalyse(range = ed.range) {
  if (!ed.depth.undo || confirm(tr("Une nouvelle analyse efface toutes les corrections. Continuer ?"))) void ed.analyse(range);
  else ed.emit();
}

function Canvas() {
  const c = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = c.current!;
    let frame = 0;
    const paint = () => {
      frame = 0;
      const d = devicePixelRatio || 1;
      const [w, h] = [Math.round(ed.w * d), Math.round(ed.h * d)];
      if (el.width !== w || el.height !== h) [el.width, el.height] = [w, h];
      const g = el.getContext("2d")!;
      g.setTransform(d, 0, 0, d, 0, 0);
      draw(g, ed);
      el.style.cursor = ed.cursor;
    };
    const ask = () => void (frame ||= requestAnimationFrame(paint));
    const off = ed.subscribe(ask);
    const size = new ResizeObserver(([r]) => {
      ed.set({ w: Math.max(200, r.contentRect.width), h: Math.max(150, r.contentRect.height) });
    });
    size.observe(box.current!);
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      pointer.wheel(e.offsetX, e.offsetY, e);
    };
    el.addEventListener("wheel", wheel, { passive: false });
    ask();
    return () => {
      off();
      size.disconnect();
      el.removeEventListener("wheel", wheel);
      cancelAnimationFrame(frame);
    };
  }, []);
  const at = (e: { clientX: number; clientY: number }): [number, number] => {
    const r = c.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const T = ed.tag;
  return (
    <div className="canvas" ref={box}>
      <canvas
        ref={c}
        tabIndex={0}
        aria-label={tr("Notes")}
        onPointerDown={(e) => {
          e.currentTarget.focus();
          if (e.button !== 0) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          pointer.down(...at(e), e.nativeEvent);
        }}
        onPointerMove={(e) => pointer.move(...at(e), e.nativeEvent)}
        onPointerUp={(e) => e.button === 0 && pointer.up(e.nativeEvent)}
        onPointerCancel={() => pointer.up(null)}
        onPointerLeave={() => pointer.leave()}
        onDoubleClick={(e) => pointer.double(...at(e), e.nativeEvent)}
        onContextMenu={(e) => {
          e.preventDefault();
          pointer.context(...at(e));
        }}
      />
      {T && (
        <div className="tag" style={T.x > ed.w - 190 ? { right: ed.w - T.x + 14, top: T.y - 14 } : { left: T.x + 14, top: T.y - 14 }}>
          {T.lines.map(([k, v]) => (
            <div key={k}>
              {k} <b>{v}</b>
            </div>
          ))}
        </div>
      )}
      {ed.menu && (
        <div className="float" style={{ left: Math.min(ed.menu.x, ed.w - 270), top: Math.min(ed.menu.y, ed.h - 110) }}>
          <List items={ed.menu.items} close={() => ed.set({ menu: null })} />
        </div>
      )}
      {ed.toolMenu && (
        <div className="float" data-id="C-66" style={{ left: Math.min(ed.toolMenu.x, ed.w - 200), top: Math.min(ed.toolMenu.y, ed.h - 200) }}>
          <List items={tools().map(([t, label, key]) => ({ id: t, label, key, on: ed.tool === t, act: () => ed.set({ tool: t }) }))} close={() => ed.set({ toolMenu: null })} />
        </div>
      )}
      {ed.note && (
        <div className="note" role="status">
          {ed.note}
        </div>
      )}
    </div>
  );
}

function Start({ lang }: { lang: () => void }) {
  const [list, setList] = useState<{ name: string; time: number }[] | null>(null);
  const [over, setOver] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const [remove, setRemove] = useState<((name: string) => Promise<void>) | null>(null);
  const [folder, setFolder] = useState<(() => Promise<void>) | null>(null);
  const load = () => ed.disk.then((d) => (setFolder(() => d.folder ?? null), setRemove(() => d.remove?.bind(d) ?? null), d.list())).then(setList, () => setList([]));
  useEffect(() => void load(), []);
  return (
    <main
      className={over ? "start over" : "start"}
      onDragOver={(e) => {
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        if (e.dataTransfer.files[0]) void ed.create(e.dataTransfer.files[0]);
      }}
    >
      <h1>PopTune</h1>
      <p>{tr("Corriger la hauteur et le rythme d'une voix ou d'une basse, note par note. Tout reste sur cet ordinateur.")}</p>
      <button className="main" data-id="C-92" disabled={!!ed.busy} onClick={() => input.current!.click()}>
        {ed.busy || tr("Choisir un son")}
      </button>
      <p className="dim">{tr("ou le déposer ici : une seule voix ou un seul instrument, WAV, AIFF, MP3…")}</p>
      <input
        ref={input}
        type="file"
        accept="audio/*,.wav,.aif,.aiff,.mp3,.flac,.m4a,.ogg"
        hidden
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) void ed.create(f);
        }}
      />
      {ed.error && (
        <p className="error" role="alert">
          {ed.error}
        </p>
      )}
      {!!list?.length && (
        <>
          <h2>{tr("Projets")}</h2>
          <ul className="projects">
            {list.map((p) => (
              <li key={p.name}>
                <button disabled={!!ed.busy} onClick={() => void ed.open(p.name)}>
                  <span>{p.name}</span>
                  <time>{new Date(p.time).toLocaleString(language(), { dateStyle: "medium", timeStyle: "short" })}</time>
                </button>
                {remove && (
                  <button
                    className="remove"
                    aria-label={tr("Supprimer {0}", p.name)}
                    title={tr("Supprimer")}
                    disabled={!!ed.busy}
                    onClick={() => confirm(tr("Supprimer « {0} » et ses corrections de ce navigateur ? Le fichier d'origine n'est pas touché.", p.name)) && void remove(p.name).then(load)}
                  >
                    ×
                  </button>
                )}
              </li>
            ))}
          </ul>
          {remove && <p className="dim">{tr("Les projets sont gardés dans ce navigateur : effacer ses données les supprime.")}</p>}
        </>
      )}
      {folder && <button onClick={() => void folder()}>{tr("Ouvrir le dossier des projets")}</button>}
      <button className="lang" onClick={() => (setLanguage(language() === "fr" ? "en" : "fr"), lang())}>
        {language() === "fr" ? "English" : "Français"}
      </button>
    </main>
  );
}

export function App() {
  useEditor();
  const [, redraw] = useState(0);
  const lang = () => redraw((n) => n + 1);
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("select, input[type=number], input[type=text]")) return;
      // a slider keeps its arrows, a button its Enter
      if (t.matches("input[type=range]") && /^(Arrow|Home|End|Page)/.test(e.key) && !e.altKey && !e.ctrlKey && !e.metaKey) return;
      if (t.matches("button") && e.key === "Enter") return;
      if (pointer.key(e)) e.preventDefault();
    };
    const up = (e: KeyboardEvent) => pointer.keyup(e);
    // a button is not pressed again by the space that starts the sound
    const space = (e: KeyboardEvent) => e.key === " " && ed.project && (e.target as HTMLElement).matches("button") && e.preventDefault();
    addEventListener("keydown", down);
    addEventListener("keyup", up);
    addEventListener("keyup", space);
    return () => {
      removeEventListener("keydown", down);
      removeEventListener("keyup", up);
      removeEventListener("keyup", space);
    };
  }, []);
  useEffect(() => {
    document.title = ed.name ? `${ed.name} · PopTune` : "PopTune";
  }, [ed.name]);
  if (!ed.project) return <Start lang={lang} />;
  return (
    <div className="app">
      <MenuBar lang={lang} />
      <Inspector ed={ed} analyse={confirmAnalyse} />
      <Canvas />
      {ed.busy && <div className="veil">{ed.busy}</div>}
    </div>
  );
}
