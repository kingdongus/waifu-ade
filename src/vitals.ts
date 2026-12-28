/** Reported provider values only: never infer quota from message counts or spend. */
export interface Vitals {
  ts: number;
  health: { remaining: number; windowMinutes: number; resetsAt?: number } | null;
  mana: { remaining: number; capacity?: number; used?: number } | null;
  /** What the session has spent so far, where the harness says so (OpenCode or Antigravity). */
  usage?: Usage;
}
/** Tokens since the session began: `input` is what was sent fresh, `cached` what was read from the cache. */
export interface Usage {
  input: number;
  cached: number;
  cacheWrite: number;
  output: number;
  /** US dollars, as the provider priced it. */
  cost?: number;
}
/** A reported usage with every count a finite number that is not negative, or nothing. */
export function usageOf(value: any): Usage | undefined {
  const n = (x: unknown) => (typeof x === "number" && Number.isFinite(x) && x >= 0 ? x : null);
  const [input, cached, cacheWrite, output] = [n(value?.input), n(value?.cached), n(value?.cacheWrite), n(value?.output)];
  if (input === null || cached === null || cacheWrite === null || output === null) return undefined;
  const cost = n(value?.cost);
  return { input, cached, cacheWrite, output, ...(cost === null ? {} : { cost }) };
}
const finite = (x: unknown): x is number => typeof x === "number" && Number.isFinite(x);
const percent = (x: unknown): number | null => (finite(x) && x >= 0 && x <= 100 ? x : null);
function allowance(value: any, windowMinutes: number, now: number, field: string) {
  const used = percent(value?.[field]);
  const reset = value?.resets_at;
  if (used === null || !finite(windowMinutes) || windowMinutes <= 0 || (finite(reset) && reset * 1000 <= now)) return null;
  return { remaining: 100 - used, windowMinutes, ...(finite(reset) ? { resetsAt: reset * 1000 } : {}) };
}
export function claudeVitals(value: any, now = Date.now()): Vitals {
  const context = value?.context_window;
  const remaining =
    percent(context?.remaining_percentage) ?? (percent(context?.used_percentage) === null ? null : 100 - context.used_percentage);
  return {
    ts: now,
    health:
      allowance(value?.rate_limits?.five_hour, 300, now, "used_percentage") ??
      allowance(value?.rate_limits?.seven_day, 10080, now, "used_percentage"),
    mana:
      remaining === null
        ? null
        : {
            remaining,
            ...(finite(context?.context_window_size) && context.context_window_size > 0 ? { capacity: context.context_window_size } : {}),
          },
  };
}
export interface CodexVitalReport {
  ts: number;
  mana: Vitals["mana"];
  limits: { used_percent?: number; window_minutes?: number; resets_at?: number }[];
}
/** Keep only provider measurements in observer caches, never transcript text. */
export function codexVitalReport(text: string): CodexVitalReport | null {
  let context: Vitals["mana"] = null,
    limits: CodexVitalReport["limits"] = [],
    contextSeen = false,
    healthSeen = false,
    ts = 0;
  for (const line of text.split("\n").reverse()) {
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    if (e.type !== "event_msg" || e.payload?.type !== "token_count") continue;
    const p = e.payload;
    const at = Date.parse(e.timestamp);
    if (!Number.isFinite(at)) continue;
    ts = Math.max(ts, at);
    if (!contextSeen && p.info) {
      contextSeen = true;
      const capacity = p.info.model_context_window,
        used = p.info.last_token_usage?.total_tokens;
      if (finite(capacity) && capacity > 0 && finite(used) && used >= 0)
        context = { remaining: Math.max(0, 100 - (used / capacity) * 100), capacity, used };
    }
    if (!healthSeen && p.rate_limits) {
      healthSeen = true;
      // The shortest advertised window is the session allowance; some plans expose only a week.
      limits = [p.rate_limits.primary, p.rate_limits.secondary]
        .filter(Boolean)
        .map((w) => ({ used_percent: w.used_percent, window_minutes: w.window_minutes, resets_at: w.resets_at }));
    }
    if (contextSeen && healthSeen) break;
  }
  return ts ? { ts, limits, mana: context } : null;
}
export function codexVitalsFromReport(report: CodexVitalReport | null, now = Date.now()): Vitals | null {
  if (!report) return null;
  const health =
    [...report.limits]
      .sort((a, b) => (a.window_minutes ?? Infinity) - (b.window_minutes ?? Infinity))
      .map((w) => allowance(w, w.window_minutes ?? 0, now, "used_percent"))
      .find(Boolean) ?? null;
  return { ts: report.ts, health, mana: report.mana };
}
export function codexVitals(text: string, now = Date.now()): Vitals | null {
  return codexVitalsFromReport(codexVitalReport(text), now);
}
