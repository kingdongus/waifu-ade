//! A companion's terminal: `terminal.attach` → libghostty-vt → GPUI.
//!
//! Attaches read-only (`observe`) and becomes an active viewer only when you
//! click into it or type, so looking never resizes the agent's terminal under
//! another client. Input goes through Ghostty's own key, mouse
//! and paste encoders, so cursor-key modes, kitty keyboard and bracketed paste
//! follow the program.

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use ghostty_vt::key::{self, Key, Mods};
use ghostty_vt::mouse;
use ghostty_vt::render::{CellIterator, CursorVisualStyle, RenderState, RowIterator};
use ghostty_vt::screen::CellWide;
use ghostty_vt::style::RgbColor;
use ghostty_vt::terminal::{Event, Mode, Options, ScrollViewport, Terminal};
use gpui::prelude::*;
use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, FocusHandle, Font, FontFallbacks, FontStyle, FontWeight, Hsla, KeyDownEvent,
    ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, ScrollEvent, SharedString,
    StrikethroughStyle, Task, TextRun, UnderlineStyle, Window, canvas, div, fill, font, point, px, size,
};
use hc_client::{AttachParams, Attachment, Client, Display, StreamMsg};
use std::cell::Cell;
use std::rc::Rc;

const FONT_SIZE: f32 = 13.0;
const LINE: f32 = 1.25;
const HISTORY: usize = 2000;

/// Keep fractional trackpad motion until it adds up to a terminal row.
fn scroll_lines(remainder: &mut f32, dy: f32, cell_height: f32) -> isize {
    *remainder -= dy / cell_height;
    let lines = remainder.trunc() as isize;
    *remainder -= lines as f32;
    lines
}

/// Wheel buttons 4/5 let a mouse-aware TUI scroll its own alternate screen.
fn wheel_input(emu: &Terminal, at: (u16, u16), cell: (f32, f32), lines: isize) -> Vec<u8> {
    let mut out = vec![];
    let (Ok(mut encoder), Ok(mut event)) = (mouse::Encoder::new(), mouse::Event::new()) else { return out };
    let (cw, ch) = (cell.0.round().max(1.) as u32, cell.1.round().max(1.) as u32);
    encoder.set_options_from_terminal(emu).set_size(mouse::EncoderSize {
        screen_width: u32::from(emu.cols().unwrap_or(80)) * cw,
        screen_height: u32::from(emu.rows().unwrap_or(24)) * ch,
        cell_width: cw,
        cell_height: ch,
        padding_top: 0,
        padding_bottom: 0,
        padding_left: 0,
        padding_right: 0,
    });
    event
        .set_action(mouse::Action::Press)
        .set_button(Some(if lines < 0 { mouse::Button::Four } else { mouse::Button::Five }))
        .set_position(mouse::Position { x: at.0 as f32 * cw as f32, y: at.1 as f32 * ch as f32 });
    for _ in 0..lines.unsigned_abs().min(100) {
        let _ = encoder.encode_to_vec(&event, &mut out);
    }
    out
}

/// The terminal font: `COMPANION_TERM_FONT`, else MesloLGS NF when installed (powerline/Nerd glyphs), else Menlo.
fn term_font(cx: &App) -> Font {
    let names = cx.text_system().all_font_names();
    let has = |n: &str| names.iter().any(|x| x == n);
    let family = std::env::var("COMPANION_TERM_FONT")
        .ok()
        .filter(|f| has(f))
        .unwrap_or_else(|| if has("MesloLGS NF") { "MesloLGS NF".into() } else { "Menlo".into() });
    let fallbacks: Vec<String> = ["MesloLGS NF", "Symbols Nerd Font Mono", "Symbols Nerd Font", "Menlo", "Apple Color Emoji"]
        .iter()
        .filter(|f| has(f) && **f != family)
        .map(|f| f.to_string())
        .collect();
    let mut f = font(SharedString::from(family));
    f.fallbacks = Some(FontFallbacks::from_fonts(fallbacks));
    f
}

fn rgb(c: RgbColor) -> Hsla {
    Rgba { r: c.r as f32 / 255.0, g: c.g as f32 / 255.0, b: c.b as f32 / 255.0, a: 1.0 }.into()
}

fn hex(c: RgbColor) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// gpui's key name → Ghostty's physical key.
pub fn map_key(name: &str) -> Option<Key> {
    use Key::*;
    let k = match name {
        "enter" => Enter,
        "tab" => Tab,
        "backspace" => Backspace,
        "escape" => Escape,
        "space" | " " => Space,
        "up" => ArrowUp,
        "down" => ArrowDown,
        "left" => ArrowLeft,
        "right" => ArrowRight,
        "home" => Home,
        "end" => End,
        "pageup" => PageUp,
        "pagedown" => PageDown,
        "delete" => Delete,
        "insert" => Insert,
        "-" => Minus,
        "=" => Equal,
        "[" => BracketLeft,
        "]" => BracketRight,
        "\\" => Backslash,
        ";" => Semicolon,
        "'" => Quote,
        "," => Comma,
        "." => Period,
        "/" => Slash,
        "`" => Backquote,
        _ => {
            let mut chars = name.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return match name {
                    "f1" => Some(F1),
                    "f2" => Some(F2),
                    "f3" => Some(F3),
                    "f4" => Some(F4),
                    "f5" => Some(F5),
                    "f6" => Some(F6),
                    "f7" => Some(F7),
                    "f8" => Some(F8),
                    "f9" => Some(F9),
                    "f10" => Some(F10),
                    "f11" => Some(F11),
                    "f12" => Some(F12),
                    _ => None,
                };
            };
            const LETTERS: [Key; 26] = [A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z];
            const DIGITS: [Key; 10] = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
            match c.to_ascii_lowercase() {
                c @ 'a'..='z' => LETTERS[(c as u8 - b'a') as usize],
                c @ '0'..='9' => DIGITS[(c as u8 - b'0') as usize],
                _ => Unidentified,
            }
        }
    };
    Some(k)
}

/// One run of cells that share a look, painted at its column.
struct PaintRun {
    col: u16,
    text: String,
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

/// Cursor column, row, shape and colour.
type PaintCursor = (u16, u16, CursorVisualStyle, Hsla);

#[derive(Default)]
struct PaintRow {
    bgs: Vec<(u16, u16, Hsla)>,
    runs: Vec<PaintRun>,
}

pub enum Phase {
    Attaching,
    Live,
    Ended(String),
}

pub struct TerminalView {
    pub address: String,
    client: Option<Client>,
    attach: Option<Attachment>,
    /// Active (may type and resize) rather than observing.
    active: bool,
    pub phase: Phase,
    emu: Terminal,
    render: RenderState,
    rows_it: RowIterator,
    cells_it: CellIterator,
    keys: key::Encoder,
    key_ev: key::Event,
    font: Font,
    cell: (f32, f32),
    /// The grid the pane has room for (set while painting).
    fits: Rc<Cell<(u16, u16)>>,
    origin: Rc<Cell<Point<Pixels>>>,
    /// The first grid row shown (an observed grid can be taller than the pane).
    first_row: Rc<Cell<u16>>,
    /// Keys typed while becoming active, sent once attached.
    queued: Vec<u8>,
    selection: Option<((u16, u16), (u16, u16))>,
    selecting: bool,
    scroll_remainder: f32,
    /// The link under the pointer while ⌘ is held: its target and its cells (row, from, to).
    hover_link: Option<Link>,
    /// Where the pointer last was, for ⌘ pressed or let go without a move.
    pointer: Option<Point<Pixels>>,
    pub title: String,
    pub focus: FocusHandle,
    was_focused: bool,
    generation: u64,
    _reader: Option<Task<()>>,
}

impl TerminalView {
    pub fn new(address: String, client: Option<Client>, cx: &mut Context<Self>) -> Self {
        Self::new_mode(address, client, false, cx)
    }

    pub fn new_active(address: String, client: Option<Client>, cx: &mut Context<Self>) -> Self {
        Self::new_mode(address, client, true, cx)
    }

    fn new_mode(address: String, client: Option<Client>, active: bool, cx: &mut Context<Self>) -> Self {
        let font = term_font(cx);
        let tsys = cx.text_system();
        let id = tsys.resolve_font(&font);
        let w = tsys.advance(id, px(FONT_SIZE), 'M').map_or(FONT_SIZE * 0.6, |s| f32::from(s.width));
        let cell = (w, (FONT_SIZE * LINE).round());
        let mut v = TerminalView {
            address,
            client,
            attach: None,
            active: false,
            phase: Phase::Attaching,
            emu: Terminal::new(Options { cols: 80, rows: 24, max_scrollback: 10_000_000 }).expect("terminal"),
            render: RenderState::new().expect("render state"),
            rows_it: RowIterator::new().expect("rows"),
            cells_it: CellIterator::new().expect("cells"),
            keys: key::Encoder::new().expect("key encoder"),
            key_ev: key::Event::new().expect("key event"),
            font,
            cell,
            fits: Rc::new(Cell::new((0, 0))),
            origin: Rc::new(Cell::new(Point::default())),
            first_row: Rc::new(Cell::new(0)),
            queued: vec![],
            selection: None,
            hover_link: None,
            pointer: None,
            selecting: false,
            scroll_remainder: 0.,
            title: String::new(),
            focus: cx.focus_handle(),
            was_focused: false,
            generation: 0,
            _reader: None,
        };
        v.connect(active, cx);
        v
    }

    pub fn set_client(&mut self, client: Option<Client>, cx: &mut Context<Self>) {
        let reconnect = self.client.is_none() && client.is_some();
        self.client = client;
        if reconnect {
            self.connect(self.active, cx);
        }
    }

    /// (Re)attaches: observe first, active once you interact.
    fn connect(&mut self, active: bool, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            self.phase = Phase::Ended(companion_hub::copy::NOT_CONNECTED.into());
            return;
        };
        self.attach = None; // detaches the old stream (CLOSE)
        self.generation += 1;
        let generation = self.generation;
        self.active = active;
        self.phase = Phase::Attaching;
        let (fc, fr) = self.fits.get();
        let (cols, rows) = if active && fc > 0 && fr > 0 { (fc, fr) } else { (80, 24) };
        let display = self.display();
        let params = AttachParams {
            terminal: self.address.clone(),
            cols,
            rows,
            observe: !active,
            history: HISTORY,
            resize_notifications: !active,
            display,
            ..Default::default()
        };
        let (tx, rx) = unbounded::<StreamMsg>();
        let job = cx.background_executor().spawn(async move {
            let mut a = client.attach(&params)?;
            let inbound = a.stream.take_receiver();
            std::thread::Builder::new()
                .name("hc-term-reader".into())
                .spawn(move || {
                    while let Ok(m) = inbound.recv() {
                        let end = matches!(m, StreamMsg::Closed(_));
                        if tx.unbounded_send(m).is_err() || end {
                            break;
                        }
                    }
                })
                .map_err(|e| hc_client::Error::Io(e.to_string()))?;
            Ok::<Attachment, hc_client::Error>(a)
        });
        self._reader = Some(cx.spawn(async move |this, cx| {
            let attached = job.await;
            let ok = this
                .update(cx, |v, cx| {
                    if v.generation != generation {
                        return false;
                    }
                    match attached {
                        Ok(a) => {
                            let t = &a.info.terminal;
                            let (c, r) = if v.active { (cols, rows) } else { (t.cols.max(1), t.rows.max(1)) };
                            v.scroll_remainder = 0.;
                            v.emu = Terminal::new(Options { cols: c, rows: r, max_scrollback: 10_000_000 }).expect("terminal");
                            let _ = v.emu.resize(c, r, v.cell.0 as u32, v.cell.1 as u32);
                            if v.active {
                                // Claim the size and say what we look like: the core takes the
                                // grid from RESIZE, not from the attach request alone.
                                let _ = a.resize(c, r);
                                let _ = a.facts(&v.display());
                            }
                            v.attach = Some(a);
                            v.phase = Phase::Live;
                            if !v.queued.is_empty() {
                                let q = std::mem::take(&mut v.queued);
                                v.send(&q);
                            }
                            cx.notify();
                            true
                        }
                        Err(e) => {
                            v.phase = Phase::Ended(e.to_string());
                            cx.notify();
                            false
                        }
                    }
                })
                .unwrap_or(false);
            if !ok {
                return;
            }
            pump(this, rx, generation, cx).await;
        }));
    }

    fn display(&self) -> Display {
        let fg = self.emu.default_fg_color().ok().flatten().unwrap_or(RgbColor { r: 0xe6, g: 0xe6, b: 0xe6 });
        let bg = self.emu.default_bg_color().ok().flatten().unwrap_or(RgbColor { r: 0x11, g: 0x11, b: 0x1b });
        Display { fg: Some(hex(fg)), bg: Some(hex(bg)), cursor: None, cell: Some([self.cell.0.round() as u32, self.cell.1 as u32]) }
    }

    fn apply(&mut self, m: StreamMsg, cx: &mut Context<Self>) {
        match m {
            StreamMsg::Data(d) => {
                self.emu.vt_write(&d);
                // New output can move the text under a held ⌘: the underline waits for the next move.
                self.hover_link = None;
                let replies: Vec<Vec<u8>> = self
                    .emu
                    .events()
                    .filter_map(|e| match e {
                        Event::PtyWrite(b) => Some(b),
                        Event::TitleChanged(t) => {
                            self.title = t;
                            None
                        }
                        _ => None,
                    })
                    .collect();
                if let Some(a) = &self.attach {
                    let _ = a.stream.credit(d.len());
                    if self.active {
                        for r in replies {
                            let _ = a.automatic_input(&r);
                        }
                    }
                }
            }
            StreamMsg::Resize { cols, rows } => {
                if !self.active {
                    let _ = self.emu.resize(cols, rows, self.cell.0 as u32, self.cell.1 as u32);
                }
            }
            StreamMsg::Closed(reason) => {
                self.attach = None;
                self.phase = Phase::Ended(match reason.as_ref().and_then(|r| r["reason"].as_str()) {
                    Some("exited") => "The program ended.".into(),
                    Some(r) => format!("The terminal closed ({r})."),
                    None => "Lost the connection to the core.".into(),
                });
            }
        }
        cx.notify();
    }

    fn send(&mut self, bytes: &[u8]) {
        if let Some(a) = &self.attach {
            let _ = a.input(bytes);
        }
    }

    /// Typing or clicking in makes this the active viewer.
    fn take_over(&mut self, cx: &mut Context<Self>) {
        if !self.active {
            self.connect(true, cx);
        }
    }

    fn input(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.scroll_remainder = 0.;
        self.emu.scroll_viewport(ScrollViewport::Bottom);
        if self.active && matches!(self.phase, Phase::Live) {
            self.send(bytes);
        } else {
            self.queued.extend_from_slice(bytes);
            self.take_over(cx);
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = k.modifiers;
        if m.shift && !m.control && !m.alt && !m.platform {
            let scroll = match k.key.as_str() {
                "pageup" => Some(ScrollViewport::Delta(-(self.fits.get().1.max(2) as isize - 1))),
                "pagedown" => Some(ScrollViewport::Delta(self.fits.get().1.max(2) as isize - 1)),
                "home" => Some(ScrollViewport::Top),
                "end" => Some(ScrollViewport::Bottom),
                _ => None,
            };
            if let Some(scroll) = scroll {
                self.scroll_remainder = 0.;
                self.selection = None;
                self.hover_link = None;
                self.emu.scroll_viewport(scroll);
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        if m.platform {
            match k.key.as_str() {
                "c" => self.copy(cx),
                "v" => self.paste(cx),
                _ => return, // other ⌘ shortcuts belong to the app
            }
            cx.stop_propagation();
            return;
        }
        let Some(key) = map_key(&k.key) else { return };
        let mut mods = Mods::empty();
        mods.set(Mods::SHIFT, m.shift);
        mods.set(Mods::ALT, m.alt);
        mods.set(Mods::CTRL, m.control);
        let text = k.key_char.clone().filter(|t| !t.chars().any(char::is_control));
        let unshifted = k.key.chars().next().filter(|_| k.key.chars().count() == 1);
        if self.press(key, mods, text, unshifted, ev.is_held, window, cx) {
            cx.stop_propagation();
        }
    }

    /// Tab and Shift-Tab arrive as actions: the window's own Tab binding (moving the focus) would
    /// otherwise take them before the terminal's key handler, and the shell would never complete.
    fn tab(&mut self, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut mods = Mods::empty();
        mods.set(Mods::SHIFT, shift);
        self.press(Key::Tab, mods, None, None, false, window, cx);
    }

    /// Encodes one key for the program, as its keyboard modes ask, and sends it. Whether it sent anything.
    #[allow(clippy::too_many_arguments)]
    fn press(
        &mut self,
        key: Key,
        mods: Mods,
        text: Option<String>,
        unshifted: Option<char>,
        held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.keys.set_options_from_terminal(&self.emu);
        self.key_ev
            .set_action(if held { key::Action::Repeat } else { key::Action::Press })
            .set_key(key)
            .set_mods(mods)
            .set_utf8(text.clone());
        if let Some(c) = unshifted {
            self.key_ev.set_unshifted_codepoint(c);
        }
        let mut out = vec![];
        if self.keys.encode_to_vec(&self.key_ev, &mut out).is_ok() && !out.is_empty() {
            self.selection = None;
            self.input(&out, cx);
            window.refresh();
            true
        } else if let Some(t) = text {
            self.input(t.as_bytes(), cx);
            true
        } else {
            false
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else { return };
        let bracketed = self.emu.mode(Mode::BRACKETED_PASTE).unwrap_or(false);
        let mut data = text.into_bytes();
        let mut buf = vec![0u8; data.len() + 16];
        if let Ok(n) = ghostty_vt::paste::encode(&mut data, bracketed, &mut buf) {
            buf.truncate(n);
            self.input(&buf, cx);
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(((c0, r0), (c1, r1))) = self.ordered_selection() else { return };
        let lines = self.screen_lines();
        let mut out = vec![];
        for r in r0..=r1 {
            let Some(line) = lines.get(r as usize) else { break };
            let (a, b) = (if r == r0 { c0 } else { 0 } as usize, if r == r1 { c1 as usize + 1 } else { line.len() });
            out.push(line.iter().skip(a).take(b.saturating_sub(a)).map(String::as_str).collect::<String>().trim_end().to_string());
        }
        cx.write_to_clipboard(ClipboardItem::new_string(out.join("\n")));
    }

    fn ordered_selection(&self) -> Option<((u16, u16), (u16, u16))> {
        let (a, b) = self.selection?;
        Some(if (a.1, a.0) <= (b.1, b.0) { (a, b) } else { (b, a) })
    }

    /// The visible screen, one `String` per cell (empty cells as spaces).
    fn screen_lines(&mut self) -> Vec<Vec<String>> {
        self.screen_rows().into_iter().map(|(line, _)| line).collect()
    }

    /// The visible rows (see `read_rows`).
    fn screen_rows(&mut self) -> Vec<(Vec<String>, bool)> {
        read_rows(&self.emu, &mut self.render, &mut self.rows_it, &mut self.cells_it)
    }

    /// The self-test's first link on screen: its centre in the window and its target.
    pub fn first_link_spot(&mut self) -> Option<(Point<Pixels>, String)> {
        let rows = self.screen_rows();
        let first = self.first_row.get();
        for y in first..rows.len() as u16 {
            for x in 0..rows[y as usize].0.len() as u16 {
                if let Some((url, _)) = find_link(&self.emu, &rows, (x, y)) {
                    let o = self.origin.get();
                    let at = point(o.x + px((x as f32 + 0.5) * self.cell.0), o.y + px(((y - first) as f32 + 0.5) * self.cell.1));
                    return Some((at, url));
                }
            }
        }
        None
    }

    fn link_at(&mut self, at: (u16, u16)) -> Option<Link> {
        let rows = self.screen_rows();
        find_link(&self.emu, &rows, at)
    }

    /// With ⌘ held, the link under the pointer is underlined and the pointer becomes a hand.
    fn hover(&mut self, cmd: bool, cx: &mut Context<Self>) {
        let next = if cmd { self.pointer.map(|p| self.cell_at(p)).and_then(|at| self.link_at(at)) } else { None };
        if next != self.hover_link {
            self.hover_link = next;
            cx.notify();
        }
    }

    fn cell_at(&self, p: Point<Pixels>) -> (u16, u16) {
        let o = self.origin.get();
        let x = (f32::from(p.x - o.x) / self.cell.0).max(0.0) as u16;
        let y = (f32::from(p.y - o.y) / self.cell.1).max(0.0) as u16 + self.first_row.get();
        (x, y)
    }

    /// Fits the grid to the pane while active (the core relays it to the program).
    fn fit(&mut self) {
        let (c, r) = self.fits.get();
        if !self.active || c == 0 || r == 0 {
            return;
        }
        let (cols, rows) = (self.emu.cols().unwrap_or(0), self.emu.rows().unwrap_or(0));
        if (c, r) != (cols, rows) {
            let _ = self.emu.resize(c, r, self.cell.0 as u32, self.cell.1 as u32);
            if let Some(a) = &self.attach {
                let _ = a.resize(c, r);
                let _ = a.facts(&self.display());
            }
        }
    }

    /// Everything the canvas paints this frame.
    fn snapshot(&mut self) -> (Vec<PaintRow>, Option<PaintCursor>, Hsla) {
        let mut out = vec![];
        let Ok(snap) = self.render.update(&self.emu) else { return (out, None, gpui::black()) };
        let colors = snap.colors().ok();
        let fg0 = colors.as_ref().map_or(RgbColor { r: 230, g: 230, b: 230 }, |c| c.foreground);
        let bg0 = colors.as_ref().map_or(RgbColor { r: 17, g: 17, b: 27 }, |c| c.background);
        let cursor = snap.cursor().ok().and_then(|c| {
            let v = c.viewport.filter(|_| c.visible)?;
            let color = snap.cursor_color().ok().flatten().unwrap_or(fg0);
            Some((v.x, v.y, c.visual_style, rgb(color)))
        });
        let Ok(mut rows) = self.rows_it.update(&snap) else { return (out, cursor, rgb(bg0)) };
        while let Some(row) = rows.next() {
            let mut pr = PaintRow::default();
            if let Ok(mut cells) = self.cells_it.update(row) {
                let mut col: u16 = 0;
                while let Some(cell) = cells.next() {
                    let x = col;
                    col += 1;
                    let wide = cell.raw_cell().ok().and_then(|c| c.wide().ok());
                    if matches!(wide, Some(CellWide::SpacerTail | CellWide::SpacerHead)) {
                        continue;
                    }
                    let style = cell.style().ok();
                    let (mut fg, mut bg) = (cell.fg_color().ok().flatten(), cell.bg_color().ok().flatten());
                    if style.is_some_and(|s| s.inverse) {
                        (fg, bg) = (Some(bg.unwrap_or(bg0)), Some(fg.unwrap_or(fg0)));
                    }
                    let span = if matches!(wide, Some(CellWide::Wide)) { 2 } else { 1 };
                    if let Some(b) = bg {
                        let c = rgb(b);
                        match pr.bgs.last_mut() {
                            Some((s, n, last)) if *last == c && *s + *n == x => *n += span,
                            _ => pr.bgs.push((x, span, c)),
                        }
                    }
                    let g = cell.graphemes().unwrap_or_default();
                    if g.is_empty() || style.is_some_and(|s| s.invisible) {
                        continue;
                    }
                    let text: String = g.into_iter().collect();
                    let mut color = rgb(fg.unwrap_or(fg0));
                    let (bold, italic) = (style.is_some_and(|s| s.bold), style.is_some_and(|s| s.italic));
                    if style.is_some_and(|s| s.faint) {
                        color.a = 0.6;
                    }
                    let underline = style.is_some_and(|s| !matches!(s.underline, ghostty_vt::style::Underline::None));
                    let strike = style.is_some_and(|s| s.strikethrough);
                    let simple = span == 1 && text.is_ascii();
                    match pr.runs.last_mut() {
                        Some(r)
                            if simple
                                && r.text.is_ascii()
                                && r.col as usize + r.text.len() == x as usize
                                && r.color == color
                                && r.bold == bold
                                && r.italic == italic
                                && r.underline == underline
                                && r.strike == strike =>
                        {
                            r.text.push_str(&text)
                        }
                        _ => pr.runs.push(PaintRun { col: x, text, color, bold, italic, underline, strike }),
                    }
                }
            }
            out.push(pr);
        }
        (out, cursor, rgb(bg0))
    }
}

/// A link in the terminal: its target and its cells, one `(row, from, to)` stretch per row.
type Link = (String, Vec<(u16, u16, u16)>);

/// The visible rows: one `String` per cell (empty cells as spaces) and whether the row soft-wraps into
/// the next.
fn read_rows(emu: &Terminal, render: &mut RenderState, rows_it: &mut RowIterator, cells_it: &mut CellIterator) -> Vec<(Vec<String>, bool)> {
    let mut out = vec![];
    let Ok(snap) = render.update(emu) else { return out };
    let Ok(mut rows) = rows_it.update(&snap) else { return out };
    while let Some(row) = rows.next() {
        let wrapped = row.raw_row().ok().and_then(|r| r.is_wrapped().ok()).unwrap_or(false);
        let mut line = vec![];
        if let Ok(mut cells) = cells_it.update(row) {
            while let Some(cell) = cells.next() {
                let g = cell.graphemes().unwrap_or_default();
                line.push(if g.is_empty() { " ".into() } else { g.into_iter().collect() });
            }
        }
        out.push((line, wrapped));
    }
    out
}

/// The link at a viewport cell: an OSC 8 hyperlink the program set, else a URL in the text (soft-wrapped
/// rows read as one line). Only web and mail links count. Its target and its cells, one stretch per row.
fn find_link(emu: &Terminal, rows: &[(Vec<String>, bool)], (x, y): (u16, u16)) -> Option<Link> {
    let uri = |x: u16| -> Option<String> {
        let at = ghostty_vt::terminal::Point::Viewport(ghostty_vt::terminal::PointCoordinate { x, y: y as u32 });
        let mut buf = [0u8; 2048];
        let n = emu.grid_ref(at).ok()?.hyperlink_uri(&mut buf).ok()?;
        (n > 0).then(|| String::from_utf8_lossy(&buf[..n]).into_owned())
    };
    if let Some(url) = uri(x).and_then(|u| companion_chat::links::resolve(&u)) {
        let cols = emu.cols().unwrap_or(0);
        let (mut a, mut b) = (x, x + 1);
        while a > 0 && uri(a - 1).as_deref() == Some(url.as_str()) {
            a -= 1;
        }
        while b < cols && uri(b).as_deref() == Some(url.as_str()) {
            b += 1;
        }
        return Some((url, vec![(y, a, b)]));
    }
    let y = y as usize;
    if y >= rows.len() {
        return None;
    }
    let (mut first, mut last) = (y, y);
    while first > 0 && rows[first - 1].1 {
        first -= 1;
    }
    while last + 1 < rows.len() && rows[last].1 {
        last += 1;
    }
    let mut cells: Vec<String> = vec![];
    let mut place: Vec<(u16, u16)> = vec![];
    for (r, (line, _)) in rows.iter().enumerate().take(last + 1).skip(first) {
        for (c, s) in line.iter().enumerate() {
            cells.push(s.clone());
            place.push((r as u16, c as u16));
        }
    }
    let at = place.iter().position(|&p| p == (y as u16, x))?;
    let (url, span) = companion_chat::links::url_at(&cells, at)?;
    let mut spans: Vec<(u16, u16, u16)> = vec![];
    for &(r, c) in &place[span] {
        match spans.last_mut() {
            Some((row, _, to)) if *row == r => *to = c + 1,
            _ => spans.push((r, c, c + 1)),
        }
    }
    Some((url, spans))
}

/// Feeds stream messages to the view as they arrive (no polling).
async fn pump(this: gpui::WeakEntity<TerminalView>, mut rx: UnboundedReceiver<StreamMsg>, generation: u64, cx: &mut gpui::AsyncApp) {
    while let Some(first) = rx.next().await {
        let mut batch = vec![first];
        while let Ok(m) = rx.try_recv() {
            batch.push(m);
        }
        let end = batch.iter().any(|m| matches!(m, StreamMsg::Closed(_)));
        let alive = this
            .update(cx, |v, cx| {
                if v.generation != generation {
                    return false;
                }
                for m in batch {
                    v.apply(m, cx);
                }
                true
            })
            .unwrap_or(false);
        if !alive || end {
            break;
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        if focused != self.was_focused {
            self.was_focused = focused;
            if let Some(a) = &self.attach
                && self.active
            {
                let _ = a.focus(focused);
            }
        }
        self.fit();
        let (rows, cursor, bg) = self.snapshot();
        let sel = self.ordered_selection();
        let link = self.hover_link.as_ref().map(|(_, spans)| spans.clone()).unwrap_or_default();
        let (cw, ch) = self.cell;
        let font = self.font.clone();
        let fits = self.fits.clone();
        let origin = self.origin.clone();
        let first_row = self.first_row.clone();
        let total_rows = rows.len() as u16;
        let cursor_row = cursor.map(|c| c.1);
        let focused_now = focused;
        let grid = canvas(
            move |bounds: Bounds<Pixels>, _, _| {
                let fit_rows = (f32::from(bounds.size.height) / ch).floor().max(1.0) as u16;
                fits.set(((f32::from(bounds.size.width) / cw).floor().max(1.0) as u16, fit_rows));
                origin.set(bounds.origin);
                // A grid taller than the pane shows the rows around the cursor (the prompt), else the bottom.
                let first = if total_rows > fit_rows {
                    let anchor = cursor_row.map_or(total_rows, |c| c + 1);
                    anchor.saturating_sub(fit_rows).min(total_rows - fit_rows)
                } else {
                    0
                };
                first_row.set(first);
                first
            },
            move |bounds: Bounds<Pixels>, first: u16, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_quad(fill(bounds, bg));
                    let o = bounds.origin;
                    for (y, r) in rows.iter().enumerate().skip(first as usize) {
                        let top = o.y + px((y as u16 - first) as f32 * ch);
                        if top > o.y + bounds.size.height {
                            break;
                        }
                        for (x, n, c) in &r.bgs {
                            window
                                .paint_quad(fill(Bounds::new(point(o.x + px(*x as f32 * cw), top), size(px(*n as f32 * cw), px(ch))), *c));
                        }
                        if let Some(((c0, r0), (c1, r1))) = sel
                            && (r0..=r1).contains(&(y as u16))
                        {
                            let a = if y as u16 == r0 { c0 } else { 0 };
                            let b = if y as u16 == r1 { c1 + 1 } else { (f32::from(bounds.size.width) / cw) as u16 };
                            window.paint_quad(fill(
                                Bounds::new(point(o.x + px(a as f32 * cw), top), size(px((b.saturating_sub(a)) as f32 * cw), px(ch))),
                                gpui::rgba(0x7aa2f755),
                            ));
                        }
                        for run in &r.runs {
                            let mut f = font.clone();
                            if run.bold {
                                f.weight = FontWeight::BOLD;
                            }
                            if run.italic {
                                f.style = FontStyle::Italic;
                            }
                            let tr = TextRun {
                                len: run.text.len(),
                                font: f,
                                color: run.color,
                                background_color: None,
                                underline: run.underline.then(|| UnderlineStyle { thickness: px(1.), color: Some(run.color), wavy: false }),
                                strikethrough: run.strike.then(|| StrikethroughStyle { thickness: px(1.), color: Some(run.color) }),
                            };
                            let line = window.text_system().shape_line(run.text.clone().into(), px(FONT_SIZE), &[tr], None);
                            let _ = line.paint(point(o.x + px(run.col as f32 * cw), top), px(ch), gpui::TextAlign::Left, None, window, cx);
                        }
                    }
                    for &(y, a, b) in link.iter().filter(|s| s.0 >= first) {
                        let top = o.y + px((y - first) as f32 * ch + ch - 1.5);
                        window.paint_quad(fill(
                            Bounds::new(point(o.x + px(a as f32 * cw), top), size(px((b - a) as f32 * cw), px(1.))),
                            gpui::rgb(0x7aa2f7),
                        ));
                    }
                    if let Some((x, y, style, color)) = cursor.filter(|c| c.1 >= first) {
                        let at = point(o.x + px(x as f32 * cw), o.y + px((y - first) as f32 * ch));
                        let mut c = color;
                        let b = match style {
                            CursorVisualStyle::Bar => Bounds::new(at, size(px(2.), px(ch))),
                            CursorVisualStyle::Underline => Bounds::new(point(at.x, at.y + px(ch - 2.)), size(px(cw), px(2.))),
                            _ => {
                                c.a = if focused_now { 0.55 } else { 0.25 };
                                Bounds::new(at, size(px(cw), px(ch)))
                            }
                        };
                        window.paint_quad(fill(b, c));
                    }
                });
            },
        )
        .size_full();
        let note = match &self.phase {
            Phase::Attaching => Some("Attaching…".to_string()),
            Phase::Ended(why) => Some(why.clone()),
            Phase::Live if !self.active => Some("Watching · click or type to take over".into()),
            Phase::Live => None,
        };
        div()
            .id(SharedString::from(format!("term-{}", self.address)))
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .key_context("CompanionTerminal")
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, window, cx| v.on_key(ev, window, cx)))
            .on_action(cx.listener(|v, _: &crate::TerminalTab, window, cx| v.tab(false, window, cx)))
            .on_action(cx.listener(|v, _: &crate::TerminalBackTab, window, cx| v.tab(true, window, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, ev: &MouseDownEvent, window, cx| {
                    // ⌘-click opens a link and does nothing else (no selection, no take-over).
                    if ev.modifiers.platform
                        && let Some((url, _)) = v.link_at(v.cell_at(ev.position))
                    {
                        crate::open_link(&url, cx);
                        return;
                    }
                    window.focus(&v.focus, cx);
                    let at = v.cell_at(ev.position);
                    v.selection = Some((at, at));
                    v.selecting = true;
                    v.take_over(cx);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|v, ev: &MouseMoveEvent, _, cx| {
                v.pointer = Some(ev.position);
                v.hover(ev.modifiers.platform && !v.selecting, cx);
                if v.selecting
                    && let Some((a, _)) = v.selection
                {
                    v.selection = Some((a, v.cell_at(ev.position)));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _: &MouseUpEvent, _, cx| {
                    let marking = std::mem::take(&mut v.selecting);
                    if v.selection.is_some_and(|(a, b)| a == b) {
                        v.selection = None;
                    }
                    // What was marked is copied at once.
                    if marking && v.selection.is_some() {
                        v.copy(cx);
                    }
                    cx.notify();
                }),
            )
            .on_modifiers_changed(cx.listener(|v, ev: &ModifiersChangedEvent, _, cx| v.hover(ev.modifiers.platform, cx)))
            .when(self.hover_link.is_some(), |d| d.cursor_pointer())
            .on_scroll(cx.listener(|v, ev: &ScrollEvent, _, cx| {
                let dy = f32::from(ev.delta.pixel_delta(px(v.cell.1)).y);
                let lines = scroll_lines(&mut v.scroll_remainder, dy, v.cell.1);
                cx.stop_propagation();
                if lines == 0 {
                    return;
                }
                v.hover_link = None;
                v.selection = None;
                v.selecting = false;
                if !ev.modifiers.shift && v.emu.is_mouse_tracking().unwrap_or(false) {
                    let at = v.cell_at(ev.position);
                    let bytes = wheel_input(&v.emu, at, v.cell, lines);
                    if !bytes.is_empty() {
                        v.input(&bytes, cx);
                    }
                } else {
                    v.emu.scroll_viewport(ScrollViewport::Delta(lines));
                }
                cx.notify();
            }))
            .child(grid)
            .children(note.map(|n| {
                div()
                    .absolute()
                    .top(px(4.))
                    .right(px(8.))
                    .px(px(6.))
                    .py(px(1.))
                    .bg(gpui::rgba(0x000000aa))
                    .text_size(px(crate::tokens::text::CAPTION))
                    .text_color(gpui::rgb(0xa7a3c2))
                    .child(n)
            }))
    }
}

impl TerminalView {
    /// For the self-test: what typing does, without a keyboard.
    pub fn type_for_test(&mut self, text: &str, cx: &mut Context<Self>) {
        self.input(text.as_bytes(), cx);
    }
    pub fn debug_state(&mut self) -> String {
        let phase = match &self.phase {
            Phase::Attaching => "attaching".to_string(),
            Phase::Live => "live".into(),
            Phase::Ended(w) => format!("ended: {w}"),
        };
        let lines = self.screen_lines();
        let text: Vec<String> = lines.iter().map(|l| l.concat().trim_end().to_string()).filter(|l| !l.is_empty()).collect();
        format!(
            "{phase} active={} grid={}x{} last_lines={:?}",
            self.active,
            self.emu.cols().unwrap_or(0),
            self.emu.rows().unwrap_or(0),
            text.iter().rev().take(3).rev().collect::<Vec<_>>()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trackpad_motion_reaches_history_and_returns_to_live_output() {
        let mut emu = Terminal::new(Options { cols: 20, rows: 4, max_scrollback: 100_000 }).unwrap();
        for i in 0..20 {
            emu.vt_write(format!("line {i:02}\r\n").as_bytes());
        }
        let (mut render, mut rows, mut cells) = (RenderState::new().unwrap(), RowIterator::new().unwrap(), CellIterator::new().unwrap());
        let mut visible =
            |emu: &Terminal| read_rows(emu, &mut render, &mut rows, &mut cells).iter().map(|r| r.0.concat()).collect::<String>();
        let bottom = visible(&emu);
        assert!(bottom.contains("line 19"));
        let mut remainder = 0.;
        // All these events were individually rounded to zero before the fix.
        for _ in 0..64 {
            let lines = scroll_lines(&mut remainder, 2., 16.);
            emu.scroll_viewport(ScrollViewport::Delta(lines));
        }
        let history = visible(&emu);
        assert!(history.contains("line 09"), "{history}");
        assert!(!history.contains("line 19"));
        for _ in 0..64 {
            let lines = scroll_lines(&mut remainder, -2., 16.);
            emu.scroll_viewport(ScrollViewport::Delta(lines));
        }
        assert_eq!(visible(&emu), bottom);
    }

    #[test]
    fn wheel_reports_follow_the_programs_mouse_mode() {
        let mut emu = Terminal::new(Options { cols: 80, rows: 24, max_scrollback: 100_000 }).unwrap();
        assert!(wheel_input(&emu, (4, 2), (8., 16.), -1).is_empty());
        emu.vt_write(b"\x1b[?1049h\x1b[?1000h\x1b[?1006h");
        assert_eq!(wheel_input(&emu, (4, 2), (8., 16.), -2), b"\x1b[<64;5;3M\x1b[<64;5;3M");
        assert_eq!(wheel_input(&emu, (4, 2), (8., 16.), 1), b"\x1b[<65;5;3M");
        emu.vt_write(b"\x1b[?1000l");
        assert!(wheel_input(&emu, (4, 2), (8., 16.), -1).is_empty());
    }

    #[test]
    fn links_in_text_and_osc8_are_found_across_wrapped_rows() {
        let mut emu = Terminal::new(Options { cols: 20, rows: 4, max_scrollback: 0 }).unwrap();
        let (mut render, mut rows_it, mut cells_it) =
            (RenderState::new().unwrap(), RowIterator::new().unwrap(), CellIterator::new().unwrap());
        // 34 characters: the URL wraps from row 0 into row 1.
        emu.vt_write(b"see https://example.com/abcdef ok\r\n");
        emu.vt_write(b"\x1b]8;;https://osc.example/\x1b\\click\x1b]8;;\x1b\\ here\r\n");
        emu.vt_write(b"\x1b]8;;javascript:alert(1)\x1b\\nope\x1b]8;;\x1b\\");
        let rows = read_rows(&emu, &mut render, &mut rows_it, &mut cells_it);
        assert!(rows[0].1 && !rows[1].1, "row 0 soft-wraps");
        let (url, spans) = find_link(&emu, &rows, (3, 1)).expect("the wrapped part is part of the URL");
        assert_eq!(url, "https://example.com/abcdef");
        assert_eq!(spans, vec![(0, 4, 20), (1, 0, 10)]);
        assert!(find_link(&emu, &rows, (1, 0)).is_none(), "\"see\" is no link");
        let (url, spans) = find_link(&emu, &rows, (2, 2)).expect("an OSC 8 link");
        assert_eq!((url.as_str(), spans), ("https://osc.example/", vec![(2, 0, 5)]));
        assert!(find_link(&emu, &rows, (1, 3)).is_none(), "only web and mail links open");
    }

    #[test]
    fn keys_map_to_ghostty() {
        assert_eq!(map_key("a"), Some(Key::A));
        assert_eq!(map_key("Z"), Some(Key::Z));
        assert_eq!(map_key("7"), Some(Key::Digit7));
        assert_eq!(map_key("enter"), Some(Key::Enter));
        assert_eq!(map_key("up"), Some(Key::ArrowUp));
        assert_eq!(map_key("f5"), Some(Key::F5));
        assert_eq!(map_key("/"), Some(Key::Slash));
        assert_eq!(map_key("é"), Some(Key::Unidentified));
        assert_eq!(map_key("hyper"), None);
    }

    #[test]
    fn encoder_honours_cursor_key_mode() {
        let mut emu = Terminal::new(Options { cols: 10, rows: 2, max_scrollback: 0 }).unwrap();
        let mut enc = key::Encoder::new().unwrap();
        let mut ev = key::Event::new().unwrap();
        ev.set_action(key::Action::Press).set_key(Key::ArrowUp);
        let mut out = vec![];
        enc.set_options_from_terminal(&emu).encode_to_vec(&ev, &mut out).unwrap();
        assert_eq!(out, b"\x1b[A");
        emu.vt_write(b"\x1b[?1h"); // DECCKM: application cursor keys
        out.clear();
        enc.set_options_from_terminal(&emu).encode_to_vec(&ev, &mut out).unwrap();
        assert_eq!(out, b"\x1bOA");
        // Text keys produce their text; ctrl-c produces ETX.
        ev.set_key(Key::C).set_utf8(Some("c")).set_unshifted_codepoint('c');
        out.clear();
        enc.encode_to_vec(&ev, &mut out).unwrap();
        assert_eq!(out, b"c");
        ev.set_mods(Mods::CTRL).set_utf8(None::<String>);
        out.clear();
        enc.encode_to_vec(&ev, &mut out).unwrap();
        assert_eq!(out, b"\x03");
        // Tab is a key without text: the shell's completion needs its HT.
        let mut tab = key::Event::new().unwrap();
        tab.set_action(key::Action::Press).set_key(Key::Tab);
        out.clear();
        enc.encode_to_vec(&tab, &mut out).unwrap();
        assert_eq!(out, b"\t");
    }
}
