// The companion leaderboard: who completed how many quests, where, and at what
// effort and payoff. Counts come from the quest board's completed quests,
// including ones dismissed from the board (the helper keeps those in `completed`).
import { div, image } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { shared } from "herdr";
import { CHARACTERS } from "./sprites.js";
import { portraitElement } from "./box.js";

const basename = (p) => String(p).split("/").filter(Boolean).at(-1) || String(p);
const estimate = (v) => (Number.isInteger(v) && v >= 1 && v <= 5 ? v : null);
const average = ([sum, n]) => (n ? sum / n : null);

/**
 * Completions per companion and project: `{ character, project, count, effort: [sum, n], impact: [sum, n] }`,
 * from the helper's summary (every completion, dismissed cards included) or, for an older helper, the cards on the board.
 */
export function completions(board) {
  if (Array.isArray(board?.completed)) return board.completed;
  const groups = new Map();
  for (const q of board?.quests || []) {
    const character = q.state === "completed" ? q.attempt?.character : undefined; // a card without a finisher counts for nobody
    if (!character) continue;
    const key = `${character}\n${q.project}`;
    if (!groups.has(key)) groups.set(key, { character, project: q.project, count: 0, effort: [0, 0], impact: [0, 0] });
    const g = groups.get(key); g.count++;
    for (const k of ["effort", "impact"]) { const v = estimate(q[k]); if (v !== null) { g[k][0] += v; g[k][1]++; } }
  }
  return [...groups.values()];
}

/**
 * Per companion: quests completed, by project, with the average effort and
 * payoff of those that carried an estimate. Most completions first; ties go
 * to the higher payoff, then the lower effort.
 */
export function leaderboard(groups) {
  const byCharacter = new Map();
  for (const g of groups) {
    if (!g?.character) continue;
    if (!byCharacter.has(g.character)) byCharacter.set(g.character, []);
    byCharacter.get(g.character).push(g);
  }
  const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
  const rows = [...byCharacter].map(([character, list]) => {
    const total = list.reduce((t, g) => ({ count: t.count + g.count, effort: add(t.effort, g.effort), impact: add(t.impact, g.impact) }), { count: 0, effort: [0, 0], impact: [0, 0] });
    const projects = list.map((g) => ({ project: String(g.project ?? ""), completed: g.count, effort: average(g.effort), impact: average(g.impact) }))
      .sort((a, b) => b.completed - a.completed || a.project.localeCompare(b.project));
    return { character, completed: total.count, effort: average(total.effort), impact: average(total.impact), projects };
  });
  return rows.sort((a, b) => b.completed - a.completed || (b.impact ?? 0) - (a.impact ?? 0) || (a.effort ?? 6) - (b.effort ?? 6) || a.character.localeCompare(b.character));
}

const fmt = (v) => (v === null ? "—" : (Math.round(v * 10) / 10).toFixed(1));
function metric(id, kind, value, size) {
  const level = value === null ? "unknown" : Math.max(1, Math.min(5, Math.round(value)));
  const label = kind === "impact" ? "Payoff" : "Effort";
  return h_flex().id(id).flex_none().gap(5).items_center()
    .tooltip(`Average ${label.toLowerCase()} of completed quests that had an estimate: ${value === null ? "none yet" : `${fmt(value)} of 5`}`)
    .child(image(`mods/companion/icons/quest-${kind}-${level}.png`).w(size).h(size * 1.25))
    .child(v_flex().gap(1).child(div().text_size(10).text_color("#c6c6da").child(label))
      .child(div().text_size(13).text_color(value === null ? "#9999a8" : kind === "impact" ? "#f0bc54" : "#f0dcd5").child(fmt(value))));
}

export function leaderboardView(owner) {
  const rows = leaderboard(completions(shared("companion.quest-board")));
  owner.leaderboardOpen ??= new Set();
  const root = v_flex().id("leaderboard").w_full().min_w(0).flex_none().gap(8).font_family("Helvetica Neue").text_size(12).text_color("#c6c6da");
  if (!rows.length) return root.child(div().id("leaderboard-empty").child("No completed quests yet. A finished quest counts for the companion who completed it."));
  rows.forEach((r, i) => {
    const ch = CHARACTERS[r.character], name = ch?.name || r.character, plate = ch?.plate || "#c6c6da", open = owner.leaderboardOpen.has(r.character);
    const toggle = (_e, cx) => { cx.stop_propagation(); if (open) owner.leaderboardOpen.delete(r.character); else owner.leaderboardOpen.add(r.character); cx.notify(); };
    const projects = `${r.projects.length} project${r.projects.length === 1 ? "" : "s"}`, handle = owner.leaderboardFocus?.get(r.character);
    root.child(h_flex().id(`leaderboard-row-${r.character}`).w_full().min_w(0).flex_none().h(56).gap(12).px(10).items_center().rounded(8)
      .bg("#202030").border(1).border_color(open ? plate : "#45455e").hover((s) => s.bg("#2b2b40")).cursor_pointer()
      .role("button").accessibility_label(`${name}: ${r.completed} quests completed across ${projects}. ${open ? "Hide" : "Show"} per-project stats`)
      .when(Boolean(handle), (el) => el.track_focus(handle).tab_stop(true))
      .on_click(toggle).on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") toggle(e, cx); })
      .child(div().w(28).flex_none().text_size(16).text_color(i < 3 ? "#f0bc54" : "#9999a8").child(`${i + 1}.`))
      .when(Boolean(ch), (el) => el.child(div().w(40).h(40).flex_none().child(portraitElement(`leaderboard-face-${r.character}`, r.character, "idle", true, true))))
      .child(v_flex().flex_1().min_w(0).gap(2).child(div().text_size(14).text_color(plate).truncate().child(name))
        .child(div().text_size(11).text_color("#9999a8").truncate().child(`${projects} · ${open ? "▾ hide" : "▸ show"} details`)))
      .child(v_flex().flex_none().items_center().gap(1).child(div().text_size(10).child("Quests"))
        .child(div().id(`leaderboard-count-${r.character}`).text_size(16).text_color("#f2f2ff").child(String(r.completed))))
      .child(metric(`leaderboard-effort-${r.character}`, "effort", r.effort, 24))
      .child(metric(`leaderboard-impact-${r.character}`, "impact", r.impact, 24)));
    if (open) r.projects.forEach((p, j) => root.child(h_flex().id(`leaderboard-project-${r.character}-${j}`).w_full().min_w(0).flex_none().h(40).gap(12).pl(60).pr(10).items_center().rounded(6).bg("#1a1a28")
      .role("list_item").accessibility_label(`${name} in ${basename(p.project)}: ${p.completed} completed, average effort ${fmt(p.effort)}, average payoff ${fmt(p.impact)}`)
      .child(div().flex_1().min_w(0).truncate().tooltip(p.project).child(basename(p.project)))
      .child(div().w(64).flex_none().text_color("#f2f2ff").child(`${p.completed} quest${p.completed === 1 ? "" : "s"}`))
      .child(metric(`leaderboard-effort-${r.character}-${j}`, "effort", p.effort, 18))
      .child(metric(`leaderboard-impact-${r.character}-${j}`, "impact", p.impact, 18))));
  });
  return root;
}
