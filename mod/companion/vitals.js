import { div, image } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";

const valid = n => typeof n === "number" && Number.isFinite(n) && n >= 0 && n <= 100;
export function resourceState(record, now = Date.now()) {
  const health = record?.health;
  const mana = record?.mana;
  const old = !Number.isFinite(record?.ts) || now - record.ts > 30 * 60 * 1000;
  return {
    health: valid(health?.remaining) && (!health.resetsAt || health.resetsAt > now) ? health.remaining : null,
    stale: old,
    mana: valid(mana?.remaining) ? mana.remaining : null,
  };
}
const windowName = minutes => minutes >= 1440 ? `${Math.round(minutes / 1440)}d` : minutes >= 60 ? `${Math.round(minutes / 60)}h` : `${minutes}m`;

/** Static pixel art: no timers or per-pixel layout work in the render path. */
export function resourceMeters(record, compact = false, key = "vitals", now = Date.now()) {
  const state = resourceState(record, now);
  const count = compact ? 5 : 10, side = compact ? 12 : 18, bar = compact ? 78 : 126;
  const hp = state.health === null ? "?" : `${Math.round(state.health)}%`;
  const mp = state.mana === null ? "?" : `${Math.round(state.mana)}%`;
  const sampled = Number.isFinite(record?.ts) ? ` Last reported ${new Date(record.ts).toLocaleTimeString()}.` : "";
  const healthTip = state.health === null
    ? `Health: allowance unavailable or awaiting a fresh report.${sampled}`
    : `Health: ${hp} of the ${windowName(record.health.windowMinutes)} account allowance remaining. Shared across sessions.${state.stale ? " Last known reading; awaiting an agent update." : ""}${record.health.resetsAt ? ` Resets ${new Date(record.health.resetsAt).toLocaleString()}.` : ""}${sampled}`;
  const manaTip = state.mana === null ? "Mana: context capacity not yet reported."
    : `Mana: ${mp} context remaining.${record.mana.capacity ? ` Capacity: ${record.mana.capacity.toLocaleString()} tokens.` : ""} Refills when context is compacted.${sampled}`;
  const hearts = h_flex().id(`${key}-health`).flex_none().items_center().gap(compact ? 1 : 2).tooltip(healthTip).accessibility_label(healthTip)
    .child(div().text_size(compact ? 9 : 11).text_color("#C9A86A").child("HP"))
    .children(Array.from({ length: count }, (_, i) => {
      const quarter = state.health === null ? "unknown" : Math.max(0, Math.min(4, Math.round((state.health / 100 * count - i) * 4)));
      return image(`mods/companion/icons/heart-${quarter}.png`).w(side).h(side);
    }))
    .child(div().text_size(compact ? 9 : 11).text_color(state.health === null ? "#888296" : "#F3B9B7").child(hp))
    .when(state.health !== null && state.stale, el => el.child(div().ml(3).text_size(compact ? 9 : 11).text_color("#A7A3C2").child("old")));
  const magic = h_flex().id(`${key}-mana`).flex_none().items_center().gap(4).tooltip(manaTip).accessibility_label(manaTip)
    .child(div().text_size(compact ? 9 : 11).text_color("#C9A86A").child("MP"))
    .child(div().w(bar + 4).h(compact ? 9 : 12).p(1).border(1).border_color("#C9A86A").bg("#172329")
      .child(div().id(`${key}-mana-fill`).w(state.mana === null ? 0 : bar * state.mana / 100).h_full().bg(state.mana !== null && state.mana <= 15 ? "#CFAC5D" : "#64D899")))
    .child(div().text_size(compact ? 9 : 11).text_color(state.mana === null ? "#888296" : "#9CE6B8").child(mp));
  return (compact ? v_flex().gap(2) : h_flex().flex_wrap().gap(10)).id(key).min_w(0).flex_none().child(hearts).child(magic);
}
