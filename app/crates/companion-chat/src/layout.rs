//! Rich text → measured lines → chat rows with exact heights: wrapping spans, laying out
//! blocks and tables, building the rows, and how much of a reply is shown while it types.
//! Pinned by tests/goldens.rs.
//!
//! Widths come from a `measure` function (pixels of a string in the box font),
//! so the same code serves the real font and the tests' deterministic one.

use crate::text::js_space;
use companion_state::{Block, Item, ItemKind, Part, Span};
use serde::Serialize;

/// One styled run on a line. `k`: none (plain), code, bold, link, fx, head, stage, marker.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Seg {
    pub s: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub k: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fx: Option<String>,
}

impl Seg {
    fn from_span(sp: &Span) -> Seg {
        Seg { s: sp.s.clone(), k: sp.k.clone(), fx: sp.fx.clone() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cell {
    pub w: f64,
    pub segs: Vec<Seg>,
}

/// A laid-out line. Exactly one shape: text (`segs`), a gap, a code block, a table row, file refs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub segs: Vec<Seg>,
    pub indent: f64,
    pub h: f64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gap: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Block>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cells: Option<Vec<Cell>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<bool>,
    /// The item whose file references this line shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<String>,
}

impl Line {
    fn text(segs: Vec<Seg>, indent: f64, h: f64) -> Line {
        Line { segs, indent, h, gap: false, code: None, cells: None, header: None, files: None }
    }
    fn gap(h: f64) -> Line {
        Line { gap: true, ..Line::text(vec![], 0.0, h) }
    }
    pub fn is_text(&self) -> bool {
        self.code.is_none() && self.files.is_none()
    }
    /// Its characters, as the typewriter counts them (`lineText`).
    pub fn plain(&self) -> String {
        if !self.is_text() {
            return String::new();
        }
        match &self.cells {
            Some(cells) => cells.iter().flat_map(|c| c.segs.iter()).map(|g| g.s.as_str()).collect(),
            None => self.segs.iter().map(|g| g.s.as_str()).collect(),
        }
    }
}

pub type Measure<'a> = &'a dyn Fn(&str) -> f64;

/// Layout parameters.
pub struct Grid<'a> {
    pub size: f64,
    pub small: f64,
    pub line_h: f64,
    pub small_line_h: f64,
    pub portrait_box: f64,
    pub small_box: f64,
    pub small_side: f64,
    pub text_width: f64,
    pub you_width: f64,
    pub measure: Measure<'a>,
    pub measure_small: Measure<'a>,
    pub text_pad: f64,
    pub plate_h: f64,
    pub block_gap: f64,
    pub head_gap: f64,
    pub indent_step: f64,
    pub cell_pad: f64,
    pub you_pad: f64,
    pub sep_h: f64,
    pub gap: f64,
    pub stage: bool,
    /// `breakLigatures` for fonts that would join fi/fl/ff.
    pub shape: Option<fn(&str) -> String>,
    pub newest_id: String,
    pub now_ms: u64,
    /// Minutes east of UTC, for turn labels.
    pub utc_offset_min: i64,
}

impl Grid<'_> {
    fn shaped(&self, s: &str) -> String {
        match self.shape {
            Some(f) => f(s),
            None => s.to_string(),
        }
    }
}

pub const ZWNJ: char = '\u{200c}';

/// Puts a zero-width non-joiner inside fi/fl/ff/ffi/ffl so a font can't form ligatures.
pub fn break_ligatures(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    for (i, &c) in chars.iter().enumerate() {
        out.push(c);
        if c == 'f' && matches!(chars.get(i + 1), Some('f' | 'i' | 'l')) {
            out.push(ZWNJ);
        }
    }
    out
}

/// `str.split(/(\s+)/)` without empties: alternating runs of space and non-space.
fn tokens(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut prev: Option<bool> = None;
    for (i, c) in s.char_indices() {
        let sp = js_space(c);
        if prev.is_some_and(|p| p != sp) {
            out.push(&s[start..i]);
            start = i;
        }
        prev = Some(sp);
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn is_space_token(t: &str) -> bool {
    t.chars().all(js_space)
}

pub struct WrapOpts {
    pub first: f64,
    pub rest: f64,
    pub prefix: Option<Seg>,
    pub h: f64,
}

/// Wraps styled spans to `width`. The first line starts at `first` (after an
/// optional prefix such as a list marker); later lines at `rest`.
pub fn wrap_spans(spans: &[Seg], width: f64, measure: Measure, o: WrapOpts) -> Vec<Line> {
    let mut lines = vec![];
    let mut segs: Vec<Seg> = vec![];
    let mut used = 0.0;
    let mut indent = o.first;
    let mut pending_space = false;
    if let Some(p) = o.prefix {
        used = measure(&p.s);
        segs.push(p);
    }
    let minimum = measure("MMMMMM");
    let space_width = measure(" ");
    let room = |indent: f64| f64::max(minimum, width - indent);
    fn push(segs: &mut Vec<Seg>, s: &str, k: Option<&str>, fx: Option<&str>) {
        if let Some(last) = segs.last_mut()
            && last.k.as_deref() == k
            && last.fx.as_deref() == fx
        {
            last.s.push_str(s);
            return;
        }
        let fx = if k.is_some() { fx } else { None };
        segs.push(Seg { s: s.to_string(), k: k.map(String::from), fx: fx.map(String::from) });
    }
    for sp in spans {
        let (k, fx) = (sp.k.as_deref(), sp.fx.as_deref());
        for tok in tokens(&sp.s) {
            if is_space_token(tok) {
                if used > 0.0 {
                    pending_space = true;
                }
                continue;
            }
            let word_width = measure(tok);
            let space = if pending_space { space_width } else { 0.0 };
            if used > 0.0 && used + space + word_width > room(indent) {
                lines.push(Line::text(std::mem::take(&mut segs), indent, o.h));
                used = 0.0;
                indent = o.rest;
            } else if pending_space && used > 0.0 {
                // A space inside an effect stays in it (the rainbow flows across words).
                let in_fx = k == Some("fx") && segs.last().and_then(|g| g.fx.as_deref()) == fx;
                if in_fx {
                    push(&mut segs, " ", Some("fx"), fx);
                } else {
                    push(&mut segs, " ", None, None);
                }
                used += space;
            }
            pending_space = false;
            if word_width <= room(indent) - used {
                push(&mut segs, tok, k, fx);
                used += word_width;
                continue;
            }
            // Longer than the room left: break it by code point.
            let mut chunk = String::new();
            let mut chunk_width = 0.0;
            for c in tok.chars() {
                let mut buf = [0u8; 4];
                let cw = measure(c.encode_utf8(&mut buf));
                if used + chunk_width + cw > room(indent) && (used > 0.0 || !chunk.is_empty()) {
                    if !chunk.is_empty() {
                        push(&mut segs, &chunk, k, fx);
                    }
                    lines.push(Line::text(std::mem::take(&mut segs), indent, o.h));
                    used = 0.0;
                    indent = o.rest;
                    pending_space = false;
                    chunk.clear();
                    chunk_width = 0.0;
                }
                chunk.push(c);
                chunk_width += cw;
            }
            if !chunk.is_empty() {
                push(&mut segs, &chunk, k, fx);
                used += chunk_width;
            }
        }
    }
    if !segs.is_empty() || lines.is_empty() {
        lines.push(Line::text(segs, indent, o.h));
    }
    lines
}

fn segs_of(spans: &[Span], g: &Grid) -> Vec<Seg> {
    spans.iter().map(|sp| Seg { s: g.shaped(&sp.s), ..Seg::from_span(sp) }).collect()
}

/// Bold and headings take a style unless code, link or effect.
fn styled(segs: Vec<Seg>, k: &str) -> Vec<Seg> {
    segs.into_iter()
        .map(|sg| if matches!(sg.k.as_deref(), Some("code" | "link" | "fx")) { sg } else { Seg { k: Some(k.into()), ..sg } })
        .collect()
}

fn block_kind(b: &Block) -> &'static str {
    match b {
        Block::P { .. } => "p",
        Block::H { .. } => "h",
        Block::Li { .. } => "li",
        Block::Table { .. } => "table",
        Block::Stage { .. } => "stage",
        Block::Code { .. } => "code",
    }
}

/// Blocks → lines, with spacing between blocks and table grids where they fit.
pub fn layout_blocks(blocks: &[Block], g: &Grid) -> Vec<Line> {
    let mut lines = vec![];
    let width = g.text_width;
    let m = g.measure;
    let mut prev: Option<&Block> = None;
    for b in blocks {
        if matches!(b, Block::Stage { .. }) && !g.stage {
            continue;
        }
        if let Some(p) = prev {
            let gap = if matches!(b, Block::H { .. }) {
                g.head_gap
            } else if block_kind(p) == "li" && block_kind(b) == "li" {
                0.0
            } else {
                g.block_gap
            };
            if gap != 0.0 {
                lines.push(Line::gap(gap));
            }
        }
        let wrap = |segs: Vec<Seg>, first: f64, rest: f64, prefix: Option<Seg>| {
            wrap_spans(&segs, width, m, WrapOpts { first, rest, prefix, h: g.line_h })
        };
        match b {
            Block::Code { text, .. } => {
                let n = text.split('\n').count() as f64;
                lines.push(Line { code: Some(b.clone()), ..Line::text(vec![], 0.0, (n * 24.0 + 76.0).clamp(100.0, 300.0)) });
            }
            Block::P { spans } => lines.extend(wrap(segs_of(spans, g), 0.0, 0.0, None)),
            Block::H { spans } => lines.extend(wrap(styled(segs_of(spans, g), "head"), 0.0, 0.0, None)),
            Block::Stage { s } => {
                lines.extend(wrap(vec![Seg { s: format!("*{}*", g.shaped(s)), k: Some("stage".into()), fx: None }], 0.0, 0.0, None))
            }
            Block::Li { marker, depth, spans } => {
                let base = *depth as f64 * g.indent_step;
                let prefix = Seg { s: format!("{marker} "), k: Some("marker".into()), fx: None };
                let rest = base + m(&prefix.s);
                lines.extend(wrap(segs_of(spans, g), base, rest, Some(prefix)));
            }
            Block::Table { .. } => lines.extend(layout_table(b, g)),
        }
        prev = Some(b);
    }
    lines
}

/// A table as a grid of measured columns, or as "a │ b" lines when it doesn't fit.
pub fn layout_table(b: &Block, g: &Grid) -> Vec<Line> {
    let Block::Table { rows, header } = b else { return vec![] };
    let m = g.measure;
    let rows: Vec<Vec<Vec<Seg>>> = rows.iter().map(|r| r.iter().map(|cell| segs_of(cell, g)).collect()).collect();
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let text = |segs: &[Seg]| segs.iter().map(|s| s.s.as_str()).collect::<String>();
    let widths: Vec<f64> =
        (0..cols).map(|i| rows.iter().map(|r| r.get(i).map_or(0.0, |c| m(&text(c)))).fold(0.0, f64::max) + g.cell_pad * 2.0).collect();
    let total: f64 = widths.iter().sum();
    if total <= g.text_width {
        return rows
            .iter()
            .enumerate()
            .map(|(ri, r)| {
                let head = *header && ri == 0;
                let cells = widths
                    .iter()
                    .enumerate()
                    .map(|(i, &w)| {
                        let segs = r.get(i).cloned().unwrap_or_default();
                        Cell { w, segs: if head { styled(segs, "head") } else { segs } }
                    })
                    .collect();
                Line { cells: Some(cells), header: Some(head), ..Line::text(vec![], 0.0, g.line_h) }
            })
            .collect();
    }
    rows.iter()
        .flat_map(|r| {
            let mut spans = vec![];
            for (i, cell) in r.iter().enumerate() {
                if i > 0 {
                    spans.push(Seg { s: " │ ".into(), k: Some("marker".into()), fx: None });
                }
                spans.extend(cell.iter().cloned());
            }
            wrap_spans(&spans, g.text_width, m, WrapOpts { first: 0.0, rest: 0.0, prefix: None, h: g.line_h })
        })
        .collect()
}

/// Old items (no blocks): their flat parts as paragraphs and stage directions.
pub fn parts_to_blocks(parts: &[Part]) -> Vec<Block> {
    let mut out = vec![];
    for p in parts {
        match p {
            Part::Stage { s } => out.push(Block::Stage { s: s.clone() }),
            Part::Say { s } => {
                for line in s.split('\n') {
                    if !crate::text::js_trim(line).is_empty() {
                        out.push(Block::P { spans: vec![Span { s: line.to_string(), k: None, fx: None }] });
                    }
                }
            }
        }
    }
    out
}

/// An item as the chat lays it out: the record plus what the UI adds.
#[derive(Debug, Clone)]
pub struct ChatItem {
    pub item: Item,
    /// Sent, not yet in the log.
    pub pending: bool,
    /// How many file references the reply carries (shown under it).
    pub file_refs: usize,
    /// "Thinking…"-style rows that aren't in the log.
    pub temporary: bool,
}

impl ChatItem {
    pub fn new(item: Item) -> Self {
        ChatItem { item, pending: false, file_refs: 0, temporary: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// The item's id (`sep-<id>` for a turn separator).
    pub item: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sep: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nameplate: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub big: Option<bool>,
    pub height: f64,
}

/// JS `String.prototype.trimStart`.
fn trim_start_js(s: &str) -> &str {
    s.trim_start_matches(js_space)
}

/// The chat's rows with exact heights: a turn separator before each prompt;
/// the first reply of a turn carries the nameplate; the newest reply is big.
pub fn layout_rows(items: &[ChatItem], g: &Grid) -> Vec<Row> {
    let mut rows = vec![];
    let mut prev_kind: Option<ItemKind> = None;
    for ci in items {
        let it = &ci.item;
        match it.kind {
            ItemKind::You => {
                if it.ts != 0 && !ci.pending {
                    rows.push(Row {
                        item: format!("sep-{}", it.id),
                        sep: true,
                        label: Some(crate::time::turn_label(it.ts, g.now_ms, g.utc_offset_min)),
                        lines: vec![],
                        nameplate: None,
                        big: None,
                        height: g.sep_h,
                    });
                }
                let mut lines = vec![];
                for p in &it.parts {
                    let (Part::Say { s } | Part::Stage { s }) = p;
                    for line in crate::text::normalize_newlines(s).split('\n') {
                        let lead_len = line.len() - line.trim_start_matches([' ', '\t']).len();
                        let leading = line[..lead_len].replace('\t', "    ");
                        let indent = f64::min(g.you_width * 0.5, (g.measure_small)(&leading));
                        let body = g.shaped(trim_start_js(line));
                        lines.extend(wrap_spans(
                            &[Seg { s: body, k: None, fx: None }],
                            g.you_width,
                            g.measure_small,
                            WrapOpts { first: indent, rest: indent, prefix: None, h: g.small_line_h },
                        ));
                    }
                }
                let attachments = it.attachments.as_ref().is_some_and(|a| !a.is_empty());
                let sender = it.sender.is_some();
                let text = lines.len() as f64 * g.small_line_h
                    + g.you_pad
                    + if attachments { 104.0 } else { 0.0 }
                    + if sender { g.plate_h } else { 0.0 };
                let height = f64::max(text, if sender { g.small_box } else { 0.0 }) + g.gap;
                rows.push(Row { item: it.id.clone(), sep: false, label: None, lines, nameplate: Some(false), big: None, height });
            }
            ItemKind::Say => {
                let blocks = match &it.blocks {
                    Some(b) if !b.is_empty() => b.clone(),
                    _ => parts_to_blocks(&it.parts),
                };
                let mut lines = layout_blocks(&blocks, g);
                if ci.file_refs > 0 {
                    // A heading, up to three files, and a line that says how many more there are.
                    let more = if ci.file_refs > 3 { 1 } else { 0 };
                    let rows = (ci.file_refs.min(3) + more) as f64;
                    lines.push(Line { files: Some(it.id.clone()), ..Line::text(vec![], 0.0, 24.0 + rows * 24.0) });
                }
                let nameplate = prev_kind != Some(ItemKind::Say);
                let big = it.id == g.newest_id;
                let text = lines.iter().map(|l| l.h).sum::<f64>() + g.text_pad + if nameplate { g.plate_h } else { 0.0 };
                let activity = it.activity.as_ref().is_some_and(|a| !a.is_empty());
                let height = f64::max(if big { g.portrait_box } else { g.small_box }, text)
                    + g.gap
                    + if activity { g.small_line_h + 8.0 } else { 0.0 };
                rows.push(Row { item: it.id.clone(), sep: false, label: None, lines, nameplate: Some(nameplate), big: Some(big), height });
            }
        }
        prev_kind = Some(it.kind);
    }
    rows
}

/// JS `.length`: UTF-16 code units.
pub fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// JS `.slice(0, n)` on UTF-16 units, kept on a char boundary.
fn js_prefix(s: &str, n: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > n {
            return &s[..i];
        }
    }
    s
}

/// How many characters the typewriter reveals for these lines.
pub fn lines_length(lines: &[Line]) -> usize {
    lines.iter().map(|l| js_len(&l.plain())).sum()
}

/// The first `n` characters of laid-out lines, segment by segment.
pub fn visible_rich(lines: &[Line], n: usize) -> Vec<Line> {
    let mut out = vec![];
    let mut left = n as i64;
    let cut = |segs: &[Seg], left: &mut i64| -> Vec<Seg> {
        let mut res = vec![];
        for g in segs {
            if *left <= 0 {
                break;
            }
            res.push(Seg { s: js_prefix(&g.s, *left as usize).to_string(), ..g.clone() });
            *left -= js_len(&g.s) as i64;
        }
        res
    };
    for l in lines {
        if !l.is_text() {
            out.push(l.clone());
            continue;
        }
        if left <= 0 {
            continue;
        }
        match &l.cells {
            Some(cells) => {
                let cells = cells.iter().map(|c| Cell { w: c.w, segs: cut(&c.segs, &mut left) }).collect();
                out.push(Line { cells: Some(cells), ..l.clone() });
            }
            None => out.push(Line { segs: cut(&l.segs, &mut left), ..l.clone() }),
        }
    }
    out
}

/// Per-tick typewriter step: at least `chars_per_second`, and
/// fast enough to finish in about `max_type_ms`.
pub fn typewriter_step(total: usize, chars_per_second: f64, tick_ms: f64, max_type_ms: f64) -> usize {
    let per_tick = chars_per_second * tick_ms / 1000.0;
    let ticks = f64::max(1.0, max_type_ms / tick_ms);
    (per_tick.round() as usize).max(1).max((total as f64 / ticks).ceil() as usize)
}
