// Disposable display-data cache shared by short-lived observer processes.
// Source identities are checked on every poll; lifecycle decisions never use this.
import { mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { stateDir } from "./paths.ts";

export function fileStamp(file: string): string {
  const s = statSync(file);
  return `${s.dev}:${s.ino}:${s.size}:${s.mtimeMs}:${s.ctimeMs}`;
}
interface Entry {
  stamp: string;
  value: unknown;
}
export class ObserverCache {
  private entries: Record<string, Entry> = {};
  private used = new Set<string>();
  private dirty = false;
  private file: string;
  private version: number;
  constructor(name: string, version = 1) {
    this.version = version;
    this.file = join(stateDir(), "observer-cache", `${name}.json`);
    try {
      if (statSync(this.file).size > 8 * 1024 * 1024) return;
      const data = JSON.parse(readFileSync(this.file, "utf8"));
      if (data.version === version && data.entries && typeof data.entries === "object" && !Array.isArray(data.entries))
        this.entries = data.entries;
    } catch {
      /* Cache loss must not stop observation. */
    }
  }
  get<T>(key: string, stamp: string, read: () => T): T {
    this.used.add(key);
    const cached = this.entries[key];
    if (cached?.stamp === stamp) return cached.value as T;
    const value = read();
    this.entries[key] = { stamp, value };
    this.dirty = true;
    return value;
  }
  /** Records a value for a stamp directly (a pass that learned something about the file it just looked at). */
  set<T>(key: string, stamp: string, value: T) {
    this.used.add(key);
    this.entries[key] = { stamp, value };
    this.dirty = true;
  }
  flush() {
    for (const key of Object.keys(this.entries))
      if (!this.used.has(key)) {
        delete this.entries[key];
        this.dirty = true;
      }
    if (!this.dirty) return;
    try {
      mkdirSync(join(stateDir(), "observer-cache"), { recursive: true, mode: 0o700 });
      const temp = `${this.file}.${process.pid}.tmp`;
      writeFileSync(temp, JSON.stringify({ version: this.version, entries: this.entries }), { mode: 0o600 });
      renameSync(temp, this.file);
    } catch {
      /* A read-only state directory simply disables the cache. */
    }
  }
}
