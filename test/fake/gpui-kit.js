// A stand-in for Herdr's gpui-kit: every builder call is recorded on a plain
// element object so tests can walk the tree and read its text.
export class View {}

// gpui::Role in snake_case, from gpui-kit.d.ts (Herdr 0.1.14): the real kit refuses
// any other name at render time, so a wrong role must fail here too.
export const ROLES = new Set([
  "unknown",
  "text_run",
  "cell",
  "label",
  "image",
  "link",
  "row",
  "list_item",
  "list_marker",
  "tree_item",
  "list_box_option",
  "menu_item",
  "menu_list_option",
  "paragraph",
  "check_box",
  "radio_button",
  "text_input",
  "button",
  "default_button",
  "pane",
  "row_header",
  "column_header",
  "row_group",
  "list",
  "table",
  "layout_table_cell",
  "layout_table_row",
  "layout_table",
  "switch",
  "menu",
  "multiline_text_input",
  "search_input",
  "date_input",
  "date_time_input",
  "week_input",
  "month_input",
  "time_input",
  "email_input",
  "number_input",
  "password_input",
  "phone_number_input",
  "url_input",
  "abbr",
  "alert",
  "alert_dialog",
  "application",
  "article",
  "audio",
  "banner",
  "blockquote",
  "canvas",
  "caption",
  "caret",
  "code",
  "color_well",
  "combo_box",
  "editable_combo_box",
  "complementary",
  "comment",
  "content_deletion",
  "content_insertion",
  "content_info",
  "definition",
  "description_list",
  "details",
  "dialog",
  "disclosure_triangle",
  "document",
  "embedded_object",
  "emphasis",
  "feed",
  "figure_caption",
  "figure",
  "footer",
  "form",
  "grid",
  "grid_cell",
  "group",
  "header",
  "heading",
  "iframe",
  "iframe_presentational",
  "ime_candidate",
  "keyboard",
  "legend",
  "line_break",
  "list_box",
  "log",
  "main",
  "mark",
  "marquee",
  "math",
  "menu_bar",
  "menu_item_check_box",
  "menu_item_radio",
  "menu_list_popup",
  "meter",
  "navigation",
  "note",
  "plugin_object",
  "progress_indicator",
  "radio_group",
  "region",
  "root_web_area",
  "ruby",
  "ruby_annotation",
  "scroll_bar",
  "scroll_view",
  "search",
  "section",
  "section_footer",
  "section_header",
  "slider",
  "spin_button",
  "splitter",
  "status",
  "strong",
  "suggestion",
  "svg_root",
  "tab",
  "tab_list",
  "tab_panel",
  "term",
  "time",
  "timer",
  "title_bar",
  "toolbar",
  "tooltip",
  "tree",
  "tree_grid",
  "video",
  "web_view",
  "window",
  "pdf_actionable_highlight",
  "pdf_root",
  "graphics_document",
  "graphics_object",
  "graphics_symbol",
  "doc_abstract",
  "doc_acknowledgements",
  "doc_afterword",
  "doc_appendix",
  "doc_back_link",
  "doc_biblio_entry",
  "doc_bibliography",
  "doc_biblio_ref",
  "doc_chapter",
  "doc_colophon",
  "doc_conclusion",
  "doc_cover",
  "doc_credit",
  "doc_credits",
  "doc_dedication",
  "doc_endnote",
  "doc_endnotes",
  "doc_epigraph",
  "doc_epilogue",
  "doc_errata",
  "doc_example",
  "doc_footnote",
  "doc_foreword",
  "doc_glossary",
  "doc_gloss_ref",
  "doc_index",
  "doc_introduction",
  "doc_note_ref",
  "doc_notice",
  "doc_page_break",
  "doc_page_footer",
  "doc_page_header",
  "doc_page_list",
  "doc_part",
  "doc_preface",
  "doc_prologue",
  "doc_pullquote",
  "doc_qna",
  "doc_subtitle",
  "doc_tip",
  "doc_toc",
  "list_grid",
  "terminal",
]);

function make(kind, arg) {
  const el = { kind, arg, calls: [], kids: [] };
  const proxy = new Proxy(el, {
    get(t, prop) {
      if (prop in t) return t[prop];
      if (typeof prop === "symbol" || prop === "then") return undefined;
      return (...args) => {
        if (prop === "role" && !ROLES.has(args[0]))
          throw new Error(
            `unknown accessibility role '${args[0]}'; the names mirror gpui::Role in snake_case — see the Role type in gpui-kit.d.ts`,
          );
        t.calls.push([prop, args]);
        if (prop === "trigger") t.kids.push(args[0]);
        else if (prop === "content" && t.calls.some(([name, values]) => name === "open" && values[0])) t.kids.push(args[0]);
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
  constructor() {
    this.polys = [];
  }
  add_polygon(points) {
    this.polys.push(points);
    return this;
  }
  build() {
    return { polys: this.polys };
  }
}
export const PathBuilder = { fill: () => new Builder() };
export const Background = {};

globalThis.window = { paint_path: (path, color) => make("path", { path, color }) };
