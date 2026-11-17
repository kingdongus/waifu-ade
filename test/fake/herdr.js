// A stand-in for Herdr's `herdr` module, driven by globalThis.__herdr.
const s = () => globalThis.__herdr;
export const props = () => s().props;
export const terminals = () => s().terminals;
export const agents = () => s().agents;
export const panes = () => s().panes;
export const focused = () => s().focused ?? null;
export const window = () =>
  s().window ?? { platform: "macos", titlebar: "system", buttons: true, maximized: false, fullscreen: false, active: true };
export const theme = () => ({
  canvas: "#000000",
  background: "#111111",
  dim: "#777777",
  border: "#333333",
  hover: "#222222",
  foreground: "#ffffff",
});
export const settings = () => ({ zoom: s().zoom ?? 1 });
export const home = () => s().home;
export const appHome = () => `${s().home}/.config/herdr-app`;
export const readTextFile = async (p) => {
  const fs = await import("node:fs/promises");
  try {
    return await fs.readFile(p, "utf8");
  } catch {
    return null;
  }
};
export const watchFolder = () => new Promise(() => {});
export const nextCommand = () => new Promise(() => {});
export const run = (name, args) => {
  s().ran.push([name, args]);
  return null;
};
export const hc = async (args) => {
  s().hc.push(args);
  return s().hcResult ?? { code: 0, stdout: "", stderr: "" };
};
export const writeTextFile = async (p, text, expected) => {
  const fs = await import("node:fs/promises");
  const path = await import("node:path");
  let cur = null;
  try {
    cur = await fs.readFile(p, "utf8");
  } catch {}
  if (cur !== expected) throw new Error("stale snapshot");
  await fs.mkdir(path.dirname(p), { recursive: true });
  await fs.writeFile(p, text);
  return null;
};

export const exec = async (command, args) => {
  (s().execCalls ??= []).push([command, args]);
  return s().execResult ?? { code: 0, stdout: JSON.stringify({ empty: true }), stderr: "" };
};

export const shared = (key) => s().shared?.[key];
export const setShared = (key, value) => {
  (s().shared ??= {})[key] = value;
};

export const openOverlay = (spec) => {
  (s().overlays ??= []).push(spec);
  return "overlay1";
};
export const closeOverlay = (id) => {
  (s().closedOverlays ??= []).push(id);
  return null;
};

export const notify = (notification) => {
  (s().notifications ??= []).push(notification);
  return "toast1";
};
