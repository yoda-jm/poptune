/** Where the projects are kept: the folders of the local server, or this browser when the editor is a static page.
 *  A site that embeds the editor gives its own (`mount(element, { disk })`). */
export interface Disk {
  list(): Promise<{ name: string; time: number }[]>;
  get(name: string, part: string): Promise<Blob | null>;
  /** false when the part exists and is never written over: the source, a render */
  put(name: string, part: string, body: Blob): Promise<boolean>;
  /** absent: projects are removed elsewhere */
  remove?(name: string): Promise<void>;
}
const once = (part: string) => /^(source|renders)\b/.test(part);

export class ServerDisk implements Disk {
  constructor(private base = "api/projects") {}
  private url = (name: string, part: string) => `${this.base}/${[name, ...part.split("/")].map(encodeURIComponent).join("/")}`;
  async list() {
    const r = await fetch(this.base);
    if (!r.ok || !r.headers.get("content-type")?.includes("json")) throw new Error(`HTTP ${r.status}`);
    return r.json();
  }
  async get(name: string, part: string) {
    const r = await fetch(this.url(name, part));
    return r.ok ? r.blob() : null;
  }
  async put(name: string, part: string, body: Blob) {
    const r = await fetch(this.url(name, part), { method: "PUT", body });
    if (!r.ok && r.status !== 409) throw new Error(`HTTP ${r.status}`);
    return r.ok;
  }
}

const done = <T>(q: IDBRequest<T>) =>
  new Promise<T>((ok, no) => {
    q.onsuccess = () => ok(q.result);
    q.onerror = () => no(q.error);
  });

/** IndexedDB: `files` by [project, part], `projects` by name. */
export class BrowserDisk implements Disk {
  private db: Promise<IDBDatabase>;
  constructor() {
    const q = indexedDB.open("poptune", 1);
    q.onupgradeneeded = () => {
      q.result.createObjectStore("files");
      q.result.createObjectStore("projects", { keyPath: "name" });
    };
    this.db = done(q);
  }
  private async run<T>(mode: IDBTransactionMode, f: (files: IDBObjectStore, projects: IDBObjectStore) => Promise<T>) {
    const t = (await this.db).transaction(["files", "projects"], mode);
    const end = new Promise<void>((ok, no) => {
      t.oncomplete = () => ok();
      t.onabort = t.onerror = () => no(t.error);
    });
    const [r] = await Promise.all([f(t.objectStore("files"), t.objectStore("projects")), end]);
    return r;
  }
  async list() {
    const l: { name: string; time: number }[] = await this.run("readonly", (_, p) => done(p.getAll()));
    return l.sort((a, b) => b.time - a.time);
  }
  get(name: string, part: string) {
    return this.run<Blob | null>("readonly", async (f) => (await done(f.get([name, part]))) ?? null);
  }
  put(name: string, part: string, body: Blob) {
    // a render is downloaded: a second copy would only fill the browser
    if (part.startsWith("renders/")) return Promise.resolve(true);
    // asks the browser not to empty this storage by itself
    if (once(part)) void navigator.storage?.persist?.();
    return this.run("readwrite", async (f, p) => {
      if (once(part) && (await done(f.count([name, part])))) return false;
      await done(f.put(body, [name, part]));
      // listed once complete, as in a folder
      if (part === "project.json") await done(p.put({ name, time: Date.now() }));
      return true;
    });
  }
  remove(name: string) {
    return this.run("readwrite", async (f, p) => {
      await done(f.delete(IDBKeyRange.bound([name], [name, []])));
      await done(p.delete(name));
    });
  }
}

/** The local server when it answers, else this browser. */
export async function findDisk(): Promise<Disk> {
  const s = new ServerDisk();
  return s.list().then(() => s, () => new BrowserDisk());
}
