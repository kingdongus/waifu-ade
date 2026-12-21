import { spawnSync } from "node:child_process";
import { home, waifuHome } from "./paths.ts";
import { findBin } from "./herdr.ts";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { ADAPTERS } from "./adapters/registry.ts";

import { antigravityIssue } from "./antigravity-plugin.ts";

export function harnessAvailable(program: string) {
  return program === "agy" ? !antigravityIssue() : !!findBin(program);
}

export type HarnessPreference = { enabled?: boolean; model?: string; efforts?: Record<string, string> };
export type CharacterHarnessPreference = { harness?: string; model?: string; efforts?: Record<string, string> };
export type LaunchPreferences = {
  harnesses?: Record<string, HarnessPreference>;
  character_harnesses?: Record<string, CharacterHarnessPreference>;
};
export function launchPreferences(): LaunchPreferences {
  try {
    const settings = JSON.parse(readFileSync(join(waifuHome(), "app-settings.json"), "utf8"));
    for (const key of ["harnesses", "character_harnesses"]) {
      if (settings[key] != null && (typeof settings[key] !== "object" || Array.isArray(settings[key])))
        throw Error(`Invalid ${key} preferences`);
    }
    return settings;
  } catch (e: any) {
    if (e.code === "ENOENT") return {};
    throw Error(`Cannot read harness preferences: ${e.message}`);
  }
}
export function harnessPreferences(): Record<string, HarnessPreference> {
  return launchPreferences().harnesses ?? {};
}
/** Fresh launches only. A disabled/unavailable override stays saved but uses the normal selection path. */
export function characterLaunch(
  character: string,
  fallback: (overrideBlocked?: boolean) => string,
  extra: string[],
  settings = launchPreferences(),
  available: (program: string) => boolean = harnessAvailable,
): { agent: string; extra: string[] } {
  const pref = settings.character_harnesses?.[character];
  const harness = pref?.harness;
  if (
    harness &&
    Object.hasOwn(ADAPTERS, harness) &&
    settings.harnesses?.[harness]?.enabled !== false &&
    available(ADAPTERS[harness].program)
  ) {
    return { agent: harness, extra: harnessArgs(harness, extra, { [harness]: pref }) };
  }
  const agent = fallback(!!harness);
  return { agent, extra: harnessArgs(agent, extra, settings.harnesses ?? {}) };
}
/** Explicit model/effort arguments and resume records take precedence over defaults. */
export function harnessArgs(agent: string, extra: string[], prefs = harnessPreferences()): string[] {
  const p = prefs[agent];
  if (!p) return extra;
  const hasModel = extra.some(
    (a) => a === "-m" || a === "--model" || a.startsWith("--model=") || /^-m.+/.test(a) || /^(?:--config=)?model\s*=/.test(a),
  );
  const hasEffort = extra.some((a) => a === "--effort" || a.startsWith("--effort=") || a.includes("model_reasoning_effort"));
  if (hasModel) return extra;
  const model = p.model || "",
    effort = p.efforts?.[model] || "";
  const args: string[] = [];
  if (model) args.push("--model", agent === "opencode" && effort ? `${model}#${effort}` : model);
  if (effort && !hasEffort && (agent === "claude" || agent === "antigravity")) args.push("--effort", effort);
  if (effort && !hasEffort && agent === "codex") args.push("-c", `model_reasoning_effort=${JSON.stringify(effort)}`);
  return [...args, ...extra];
}

export type ModelChoice = { id: string; efforts: string[] };
export type HarnessChoice = { id: string; installed: boolean; models: ModelChoice[]; error?: string };

export function harnessCatalog(): HarnessChoice[] {
  return Object.values(ADAPTERS).map(({ id, program }) => {
    const bin = findBin(program);
    const row: HarnessChoice = { id, installed: !!bin, models: [] };
    if (id === "claude")
      row.models = ["sonnet", "opus", "fable", "haiku"].map((id) => ({ id, efforts: ["low", "medium", "high", "xhigh", "max"] }));
    if (id === "codex") {
      try {
        const cache = JSON.parse(readFileSync(join(process.env.CODEX_HOME || join(home(), ".codex"), "models_cache.json"), "utf8"));
        row.models = cache.models
          .filter((m: any) => typeof m.slug === "string" && m.visibility !== "hide")
          .map((m: any) => ({
            id: m.slug,
            efforts: (m.supported_reasoning_levels ?? []).map((e: any) => e.effort).filter((e: any) => typeof e === "string"),
          }));
      } catch {
        row.error = "Open Codex once to refresh its model catalog, or enter a model ID.";
      }
    }
    if (id === "antigravity") {
      const issue = antigravityIssue(bin);
      if (issue) {
        row.installed = false;
        row.error = issue;
      } else {
        const models = spawnSync(bin!, ["models"], { encoding: "utf8", timeout: 5000 });
        if (models.status === 0) row.models = antigravityModels(models.stdout);
        if (!row.models.length) row.error = "Enter a model from agy models or use the Antigravity default.";
      }
    }
    if (id === "opencode" && bin) {
      const result = spawnSync(bin, ["models", "--verbose"], { encoding: "utf8", timeout: 8000, maxBuffer: 16 * 1024 * 1024 });
      if (result.status === 0) {
        for (const match of result.stdout.matchAll(/^([^\n]+)\n(\{[\s\S]*?^\})/gm)) {
          try {
            const m = JSON.parse(match[2]);
            if (m.capabilities?.toolcall !== false) row.models.push({ id: match[1].trim(), efforts: Object.keys(m.variants ?? {}) });
          } catch {}
        }
      }
      if (!row.models.length) row.error = "OpenCode model catalog unavailable. Enter a provider/model ID.";
    }
    return row;
  });
}

// agy models lists a selectable ID followed by its display name. Different
// effort variants have distinct IDs, so keep the full ID as advertised.
export function antigravityModels(output: string): ModelChoice[] {
  const ids = new Set<string>();
  for (const line of output.split("\n")) {
    const id = line
      .trim()
      .replace(/^[-*•]\s+/, "")
      .split(/\s+/)[0];
    if (/^[a-z0-9][a-z0-9._/]*-[a-z0-9._/-]+$/.test(id)) ids.add(id);
  }
  return [...ids].map((id) => ({ id, efforts: [] }));
}
