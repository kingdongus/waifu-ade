import { div } from "./gpui-kit.js";
export const h_flex = () => div();
export const v_flex = () => div();
/** Renders every row (tests don't scroll). */
export function v_virtual_list(id, count, sizes, key, render) {
  const el = div().id(id);
  el.calls.push(["v_virtual_list", [count, sizes]]);
  return el.children(render({ start: 0, end: count }, {}));
}
export const VirtualListScrollHandle = {
  new: () => ({
    bottoms: 0,
    scroll_to_bottom() {
      this.bottoms++;
    },
    scroll_to_item() {},
    release() {
      return true;
    },
  }),
};
export const InputState = {
  new: (opts = {}) => {
    const h = {};
    let value = opts.value ?? "";
    return {
      placeholder: opts.placeholder,
      value: () => value,
      set_value: (v) => {
        value = v;
      },
      on: (ev, fn) => {
        h[ev] = fn;
        return true;
      },
      fire: (ev, cx) => h[ev]?.({}, cx),
      focus() {},
    };
  },
};
export const TextareaState = {
  new: (opts = {}) => {
    // The real kit refuses state made while a view renders; the harness marks renders with this flag.
    if (globalThis.__gpuiRendering)
      throw new Error(
        "TextareaState.new(…) cannot run during render; create state in init() or in an event handler and keep it on the view",
      );
    const h = {};
    let value = opts.value ?? "";
    return {
      placeholder: opts.placeholder,
      value: () => value,
      set_value: (v) => {
        value = v;
      },
      replace: (t) => {
        value += t;
      }, // the caret is always at the end here
      set_selected_range() {},
      set_auto_grow() {},
      set_rows() {},
      on: (ev, fn) => {
        h[ev] = fn;
        return true;
      },
      fire: (ev, cx, e = {}) => {
        if (ev === "submit" && e.shift) value += "\n";
        return h[ev]?.(e, cx);
      },
      focus() {},
    };
  },
};
export const Textarea = { new: (state) => div().child(state.value() || state.placeholder || "") };
export const Input = { new: (state) => div().child(state.value() || state.placeholder || "") };
export const TextView = { markdown: (id, md) => div().id(id).child(md), html: (id, h) => div().id(id).child(h) };

export const Popover = { new: (id) => div().id(id) };
