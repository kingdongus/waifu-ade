// A stand-in for Herdr's gpui-kit: every builder call is recorded on a plain
// element object so tests can walk the tree and read its text.
export class View {}

function make(kind, arg) {
  const el = { kind, arg, calls: [], kids: [] };
  const proxy = new Proxy(el, {
    get(t, prop) {
      if (prop in t) return t[prop];
      if (typeof prop === "symbol" || prop === "then") return undefined;
      return (...args) => {
        t.calls.push([prop, args]);
        if (prop === "trigger") t.kids.push(args[0]);
        else if (prop === "content" && t.calls.some(([name,values])=>name==="open" && values[0])) t.kids.push(args[0]);
        else if (prop === "child") t.kids.push(args[0]);
        else if (prop === "children") t.kids.push(...args[0]);
        else if (prop === "when") return args[0] ? args[1](proxy) : proxy;
        return proxy;
      };
    },
  });
  return proxy;
}

export const div = () => make("div");
export const svg = (path) => make("svg", path);
export const image = (path) => make("image", path);

class Builder {
  constructor() { this.polys = []; }
  add_polygon(points) { this.polys.push(points); return this; }
  build() { return { polys: this.polys }; }
}
export const PathBuilder = { fill: () => new Builder() };
export const Background = {};

globalThis.window = { paint_path: (path, color) => make("path", { path, color }) };
