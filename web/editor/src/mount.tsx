import { createRoot } from "react-dom/client";
import { App, ed } from "./App.tsx";
import { findDisk, type Disk } from "./disk.ts";
import { type Lang, language, setLanguage } from "./i18n.ts";
import "./style.css";

export type { Disk };
export interface Options {
  /** where the projects are kept; by default the local server if there is one, else this browser */
  disk?: Disk;
  /** a project to open at once */
  project?: string;
  lang?: Lang;
}
/** Puts the editor in an element of a page; returns what removes it. One editor per page. */
export function mount(el: HTMLElement, o: Options = {}) {
  setLanguage(o.lang ?? language());
  ed.disk = o.disk ? Promise.resolve(o.disk) : findDisk();
  const root = createRoot(el);
  root.render(<App />);
  if (o.project) void ed.open(o.project);
  return async () => {
    await ed.close();
    root.unmount();
  };
}
