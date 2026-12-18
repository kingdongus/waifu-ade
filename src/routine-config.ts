import { DatabaseSync } from "node:sqlite";
import { chmodSync, mkdirSync, readFileSync, realpathSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { isAbsolute, join } from "node:path";
import { createHash, randomBytes } from "node:crypto";
import { Herdr } from "./herdr.ts";
import { LABEL, waifuHome } from "./paths.ts";
import { findCharacter } from "./roster/characters.ts";

export interface RoutineConfig {
  id: string;
  name: string;
  text: string;
  project: string;
  character: string;
  terminal: string;
  spawn: string;
  spawn_new: boolean;
  cron: string;
  at: string;
  days: number;
  enabled: boolean;
  created: number;
  last_run: number | null;
  last_day: number | null;
  paused_until: number | null;
  note: string | null;
}

export function validateCron(expression: string): void {
  const aliases: Record<string, string> = {
    "@yearly": "0 0 1 1 *",
    "@annually": "0 0 1 1 *",
    "@monthly": "0 0 1 * *",
    "@weekly": "0 0 * * 0",
    "@daily": "0 0 * * *",
    "@midnight": "0 0 * * *",
    "@hourly": "0 * * * *",
  };
  const trimmed = expression.trim();
  const parts = (Object.hasOwn(aliases, trimmed) ? aliases[trimmed] : trimmed).split(/\s+/);
  if (parts.length !== 5) throw Error("Use five cron fields: minute hour day-of-month month weekday.");
  const bounds = [
    [0, 59],
    [0, 23],
    [1, 31],
    [1, 12],
    [0, 7],
  ];
  parts.forEach((part, index) => {
    const [min, max] = bounds[index];
    const names =
      index === 3
        ? "JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC".split(" ")
        : index === 4
          ? "SUN MON TUE WED THU FRI SAT".split(" ")
          : [];
    const number = (word: string): number => {
      const named = names.indexOf(word.toUpperCase());
      const value = named >= 0 ? named + min : /^\+?\d+$/.test(word) ? Number(word) : NaN;
      if (!Number.isInteger(value) || value < min || value > max) throw Error(`Invalid cron value in field ${index + 1}: ${word}`);
      return value;
    };
    for (const entry of part.split(",")) {
      const [range, step, ...extra] = entry.split("/");
      if (extra.length || (step !== undefined && (!/^\+?\d+$/.test(step) || Number(step) < 1 || Number(step) > max + 1)))
        throw Error("A cron step must be positive and within its field.");
      if (range === "*") continue;
      const [start, end, ...rest] = range.split("-");
      if (rest.length || number(start) > (end === undefined ? max : number(end))) throw Error("Cron ranges must run from low to high.");
    }
  });
}

export function readRoutines(): { routines: RoutineConfig[] } {
  let text: string;
  try {
    text = readFileSync(join(waifuHome(), "routines.json"), "utf8");
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") return { routines: [] };
    throw error;
  }
  const data = JSON.parse(text);
  if (
    !data ||
    !Array.isArray(data.routines) ||
    data.routines.some((routine: unknown) => !routine || typeof routine !== "object" || Array.isArray(routine))
  )
    throw Error("Invalid routines file; it has not been changed.");
  for (const routine of data.routines) {
    for (const field of ["id", "name", "text", "project", "character", "at"])
      if (typeof routine[field] !== "string") throw Error(`Invalid routine ${field}; the file has not been changed.`);
    for (const field of ["cron", "terminal", "spawn"])
      if (routine[field] !== undefined && typeof routine[field] !== "string")
        throw Error(`Invalid routine ${field}; the file has not been changed.`);
    for (const field of ["spawn_new", "enabled"])
      if (routine[field] !== undefined && typeof routine[field] !== "boolean")
        throw Error(`Invalid routine ${field}; the file has not been changed.`);
    for (const field of ["created", "last_run", "last_day", "paused_until", "days"])
      if (
        (routine[field] === null && ["created", "days"].includes(field)) ||
        (routine[field] != null &&
          (!Number.isSafeInteger(routine[field]) ||
            (field !== "last_day" && routine[field] < 0) ||
            (field === "days" && routine[field] > 255)))
      )
        throw Error(`Invalid routine ${field}; the file has not been changed.`);
    if (routine.note != null && typeof routine.note !== "string") throw Error("Invalid routine note; the file has not been changed.");
  }
  return data;
}

export function createRoutine(input: unknown, h = new Herdr()): { routine: RoutineConfig; created: boolean; note: string } {
  if (!input || typeof input !== "object" || Array.isArray(input)) throw Error("Supply a routine JSON object.");
  const data = input as Record<string, unknown>;
  const allowed = ["name", "text", "target", "project", "character", "cron", "at", "days", "key"];
  for (const key of Object.keys(data)) if (!allowed.includes(key)) throw Error(`Unknown routine field: ${key}`);
  const string = (key: string, required = false, limit = 20000): string => {
    const value = data[key];
    if (value === undefined && !required) return "";
    if (typeof value !== "string" || (required && !value.trim()) || value.length > limit)
      throw Error(`Invalid ${key}; supply ${required ? "a nonempty" : "a"} string of at most ${limit} characters.`);
    return value.trim();
  };
  const name = string("name", true, 200);
  const text = string("text", true);
  const target = string("target", false, 200) || "self";
  const key = string("key", false, 200);
  const hasCron = data.cron !== undefined;
  if (hasCron && (data.at !== undefined || data.days !== undefined)) throw Error("Choose cron OR at/days, not both.");
  const cron = hasCron ? string("cron", true, 500) : "";
  const at = hasCron ? "09:00" : string("at", true, 5);
  let days = 31;
  if (hasCron) validateCron(cron);
  else {
    if (!/^\d{2}:\d{2}$/.test(at) || Number(at.slice(0, 2)) > 23 || Number(at.slice(3)) > 59)
      throw Error("Use a 24-hour time such as 09:00.");
    if (data.days !== undefined) {
      const names = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
      if (!Array.isArray(data.days) || !data.days.length) throw Error('days must be a nonempty array such as ["Mon","Fri"].');
      days = 0;
      for (const day of data.days) {
        const index = typeof day === "string" ? names.indexOf(day.toUpperCase()) : -1;
        if (index < 0) throw Error(`Unknown weekday: ${String(day)}`);
        days |= 1 << index;
      }
    }
  }
  let project = string("project", false, 4096);
  let character = string("character", false, 200);
  let terminal = "";
  let spawn = "";
  const spawnNew = target === "new";
  const liveTarget = (address: string) => {
    if (!address || address.includes("/")) throw Error("Choose a local waifu terminal, or target new with a project.");
    const live = h.terminal(address);
    if (!live || live.state !== "live" || !live.labels[LABEL.character] || !live.labels[LABEL.project] || !live.labels[LABEL.spawn])
      throw Error("The target must be a live local waifu session with project and spawn labels.");
    return live;
  };
  if (spawnNew) {
    if (!project) project = liveTarget(process.env.HC_TERMINAL_ID || "").labels[LABEL.project];
    if (!isAbsolute(project) || !statSync(project).isDirectory()) throw Error("Choose an existing absolute project folder.");
    project = realpathSync(project);
    if (character && character !== "random") {
      const found = findCharacter(character);
      if (!found) throw Error("Unknown character. Use waifu ls to list the roster, or character random.");
      character = found.id;
    } else character = "";
  } else {
    if (data.project !== undefined || data.character !== undefined)
      throw Error("Existing targets use their session's project and character; omit project and character.");
    terminal = target === "self" ? process.env.HC_TERMINAL_ID || "" : target;
    const live = liveTarget(terminal);
    project = live.labels[LABEL.project];
    character = live.labels[LABEL.character];
    spawn = live.labels[LABEL.spawn];
  }
  const routine: RoutineConfig = {
    id: key
      ? `r-${createHash("sha256")
          .update(JSON.stringify([project, key]))
          .digest("hex")}`
      : `r-${randomBytes(12).toString("hex")}`,
    name,
    text,
    project,
    character,
    terminal,
    spawn,
    spawn_new: spawnNew,
    cron,
    at,
    days,
    enabled: true,
    created: Date.now(),
    last_run: null,
    last_day: null,
    paused_until: null,
    note: null,
  };
  const home = waifuHome();
  mkdirSync(home, { recursive: true, mode: 0o700 });
  const lockPath = join(home, "routine-settings.sqlite3");
  const db = new DatabaseSync(lockPath);
  const temporary = join(home, `routines.${randomBytes(12).toString("hex")}.tmp`);
  try {
    chmodSync(lockPath, 0o600);
    db.exec("PRAGMA busy_timeout=5000; BEGIN IMMEDIATE");
    const saved = readRoutines();
    const existing = saved.routines.find((item) => item.id === routine.id);
    if (existing) {
      const fields = ["name", "text", "project", "character", "terminal", "spawn", "spawn_new", "cron", "at", "days"] as const;
      if (fields.some((field) => existing[field] !== routine[field]))
        throw Error("That key already identifies a different routine; inspect routine list before creating another.");
      db.exec("COMMIT");
      return { routine: existing, created: false, note: "Already exists; no schedule or state changed." };
    }
    saved.routines.push(routine);
    writeFileSync(temporary, JSON.stringify(saved, null, 2) + "\n", { mode: 0o600, flag: "wx" });
    renameSync(temporary, join(home, "routines.json"));
    db.exec("COMMIT");
    return {
      routine,
      created: true,
      note: "Scheduled in the Mac's local timezone. ADE must be open; it checks every 30 seconds. No run was launched now.",
    };
  } finally {
    db.close();
    rmSync(temporary, { force: true });
  }
}
