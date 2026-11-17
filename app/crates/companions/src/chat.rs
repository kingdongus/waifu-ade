//! One companion's chat: dialogue boxes with portraits, typewriter and text
//! effects, your prompts, permission asks, and the input field. A port of the
//! mod's mod/companion/main.js chat (layout and rules in `companion_chat`).

use crate::core::Core;
use crate::terminal::TerminalView;
use crate::ui::{Frame, hex, hsla, parse_hex, pixel_frame, portrait};
use companion_chat::extras::{Character, FileRef, Roster, file_references, slash_matches};
use companion_chat::layout::{self, ChatItem, Grid, Line, Row, Seg};
use companion_chat::portrait::{FaceInputs, Indicator, ReplyInputs, Waiting, face_word, portrait_state, reply_indicator};
use companion_chat::{colors, defaults, fx, text};
use companion_state::inbox::Which;
use companion_state::{Answer, AskRecord, Face, ImageAttachment, Item, ItemKind, Part, StateDir, Vitals};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClipboardEntry, ClipboardItem, Context, Entity, Font, Hsla, MouseButton, ScrollHandle, SharedString, Task, Window,
    div, font, img, px,
};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const UI_FONT: &str = "Helvetica Neue";
const INPUT_H: f32 = 60.0;
mod effects;
mod presentation;

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A prompt sent from here, shown until its line appears in the log.
struct Pending {
    text: String,
    attachments: Vec<ImageAttachment>,
    ts: u64,
    known: HashSet<String>,
}

struct HistoryBrowse {
    entries: Vec<String>,
    index: usize,
    edits: HashMap<usize, String>,
    shown: String,
}

/// Choices made in an AskUserQuestion panel.
#[derive(Default)]
struct Choice {
    id: String,
    page: usize,
    picked: Vec<usize>,
    answers: std::collections::BTreeMap<String, String>,
}

/// A line of chat text drawn in the last render, in reading order: it can be selected and its links
/// clicked. `bounds` is set when it is painted (only a painted line's layout may be asked anything).
#[derive(Clone)]
struct DrawnLine {
    key: String,
    text: SharedString,
    layout: gpui::TextLayout,
    bounds: Rc<Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    links: Vec<(Range<usize>, String)>,
}

/// A place in the chat's text: a drawn line's key and a byte offset in it.
type Spot = (String, usize);

/// One piece of a selectable line: its text, colour, underline, and the link it opens.
struct Piece {
    s: String,
    color: Hsla,
    underline: bool,
    link: Option<String>,
}

#[derive(Clone)]
pub enum ChatEvent {
    Rest,
    Uber,
    Jump,
    Detach,
    Minimize,
    Close,
    Drag(gpui::Point<gpui::Pixels>),
    Memories,
    KeyItems(Option<Box<Item>>),
}
impl gpui::EventEmitter<ChatEvent> for ChatView {}

/// The height of the strip under a minimized Ubermode chat's bar that its droplets fall through.
pub(crate) const MINIMIZED_DRIPS: f32 = 22.;
/// The red of an Ubermode chat's edge: its toggle, and its bar when it is minimized.
pub(crate) const UBER_EDGE: u32 = 0xc7687d;

pub struct ChatView {
    pub key_titles: Vec<String>,
    pub uber: bool,
    pub reduced_motion: bool,
    pub context: String,
    pub in_tab: bool,
    pins: HashSet<String>,
    pin_items: HashMap<String, Item>,
    pin_focus: gpui::FocusHandle,
    pins_close_focus: gpui::FocusHandle,
    action_focus: RefCell<HashMap<String, gpui::FocusHandle>>,
    jump_message: Option<String>,
    focus_message: Option<String>,
    image_preview: Option<String>,
    draft_scope: Option<(String, String)>,
    draft_saved: Option<String>,
    pin_scope: Option<(String, String)>,
    pins_open: bool,
    unseen: usize,
    drips: effects::Drips,
    pub terminal: String,
    /// The box this chat fills, set by whoever holds it (a floating window over the Hub).
    pub size: (f32, f32),
    core: Entity<Core>,
    state: StateDir,
    roster: Arc<Roster>,
    repo: PathBuf,
    utc_offset: i64,

    items: Vec<Item>,
    refs: HashMap<String, Vec<FileRef>>,
    /// Selectable text: the lines drawn (refilled each render), their order as of the last render (for
    /// drawing the selection), the selection (anchor, focus), and whether the pointer is dragging one.
    drawn: Rc<RefCell<Vec<DrawnLine>>>,
    sel_order: HashMap<String, usize>,
    sel: Option<(Spot, Spot)>,
    selecting: bool,
    /// A press landed on a line of text this event (the root's handler then leaves the selection be).
    pressed_text: bool,
    log_sig: Option<(u64, SystemTime)>,
    file_status: Option<Face>,
    vitals: Option<Vitals>,
    ask: Option<AskRecord>,
    answered: HashMap<String, String>,
    choice: Choice,
    pending: Vec<Pending>,
    waiting: Option<Waiting>,
    loaded: bool,

    latest_id: Option<String>,
    typing_id: Option<String>,
    revealed: usize,
    step: usize,
    done_until: u64,
    mouth_open: bool,
    blink_until: Option<Instant>,
    next_blink: Instant,
    talking_until: u64,
    tick_n: u64,

    input: Entity<TextareaState>,
    history: Option<HistoryBrowse>,
    sent_history: Vec<(String, u64)>,
    attachments: Vec<ImageAttachment>,
    slash_dismissed: Option<String>,
    slash_index: usize,
    sending: bool,
    interrupting: bool,
    error: Option<String>,
    focus_id: Option<String>,
    notice: Option<(String, Instant)>,

    scroll: ScrollHandle,
    /// The next render scrolls to the bottom (opened, a message sent, or new lines while at the bottom).
    stick: bool,
    /// Whether the reader has scrolled away from the bottom.
    reader: Reader,
    /// The size the list was last laid out at: a chat at the bottom stays there when it changes.
    seen_size: (f32, f32),
    rows: Option<(String, Rc<Vec<Row>>, Metrics)>,
    row_offsets: companion_chat::viewport::RowOffsets,
    list_height: Rc<Cell<f64>>,
    /// Selection includes unmounted rows, so scrolling never truncates a copy.
    selection_lines: Vec<(String, String)>,
    visible_rows: usize,
    /// Messages from other waifus laid out with their sender's face beside them, and all such messages (self-test).
    sender_faces: (usize, usize),
    watched: bool,
    /// Its window is minimized: this view draws only the droplets under the bar, and those only
    /// in Ubermode and while `dripping_minimized` (the Hub is in view).
    minimized: bool,
    dripping_minimized: bool,
    /// The last renders' durations (self-test).
    pub render_times: Vec<Duration>,
    /// The core's record of this terminal as of the last redraw it caused.
    last_terminal: Option<hc_client::Terminal>,
    glyphs: HashMap<(String, u32, char), f64>,
    /// The agent's terminal, under its header; created when first opened.
    term: Option<Entity<TerminalView>>,
    term_open: bool,
    /// Opened by "auto" (the agent waits there); folds again once it doesn't.
    auto_opened: bool,
    /// A slash command went to the terminal: it stays open until "Back to chat".
    slash_command: Option<String>,
    _tick: Task<()>,
}

/// Grid values a frame needs besides the rows.
#[derive(Clone)]
struct Metrics {
    size: f64,
    small: f64,
    side: f64,
    small_side: f64,
    small_box: f64,
    box_w: f64,
    column_w: f64,
    you_width: f64,
    cell_pad: f64,
    family: String,
}

impl ChatView {
    pub fn new(terminal: String, core: Entity<Core>, roster: Arc<Roster>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Enter submits (Shift+Enter breaks the line): the field says so itself, and tells us through PressEnter.
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 7).placeholder("Message…").submit_on_enter(true));
        cx.subscribe_in(&input, window, |v, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, secondary: false } = ev {
                v.on_enter(window, cx);
            }
        })
        .detach();
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(defaults::TICK_MS as u64)).await;
                if this.update(cx, |v, cx| v.tick(cx)).is_err() {
                    break;
                }
            }
        });
        // The core notifies on any terminal's event; this chat redraws only when its own record changed.
        cx.observe(&core, |v, core, cx| {
            let now = core.read(cx).terminal(&v.terminal);
            if now != v.last_terminal.as_ref() {
                v.last_terminal = now.cloned(); // cloned only when it changed
                cx.notify();
            }
        })
        .detach();
        ChatView {
            key_titles: vec![],
            uber: false,
            reduced_motion: false,
            context: String::new(),
            in_tab: false,
            pins: HashSet::new(),
            pin_items: HashMap::new(),
            pin_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            pins_close_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            action_focus: RefCell::new(HashMap::new()),
            jump_message: None,
            focus_message: None,
            image_preview: None,
            draft_scope: None,
            draft_saved: None,
            pin_scope: None,
            pins_open: false,
            unseen: 0,
            drips: effects::Drips::new(now_ms()),
            terminal,
            size: (900.0, 600.0),
            core,
            state: StateDir::discover(),
            roster,
            repo: crate::ui::repo(),
            utc_offset: companion_chat::time::local_utc_offset_min(),
            items: vec![],
            refs: HashMap::new(),
            drawn: Rc::new(RefCell::new(vec![])),
            sel_order: HashMap::new(),
            sel: None,
            selecting: false,
            pressed_text: false,
            log_sig: None,
            file_status: None,
            vitals: None,
            ask: None,
            answered: HashMap::new(),
            choice: Choice::default(),
            pending: vec![],
            waiting: None,
            loaded: false,
            latest_id: None,
            typing_id: None,
            revealed: 0,
            step: 1,
            done_until: 0,
            mouth_open: false,
            blink_until: None,
            next_blink: Instant::now() + Duration::from_secs(4),
            talking_until: 0,
            tick_n: 0,
            input,
            history: None,
            sent_history: vec![],
            attachments: vec![],
            slash_dismissed: None,
            slash_index: 0,
            sending: false,
            interrupting: false,
            error: None,
            focus_id: None,
            notice: None,
            scroll: ScrollHandle::new(),
            stick: true,
            reader: Reader::default(),
            seen_size: (0.0, 0.0),
            rows: None,
            glyphs: HashMap::new(),
            row_offsets: Default::default(),
            list_height: Default::default(),
            selection_lines: vec![],
            visible_rows: 0,
            sender_faces: (0, 0),
            watched: true,
            minimized: false,
            dripping_minimized: false,
            render_times: vec![],
            last_terminal: None,
            term: None,
            term_open: false,
            auto_opened: false,
            slash_command: None,
            _tick: tick,
        }
    }

    // ---- who and what

    pub fn rebind_terminal(&mut self, terminal: &str, cx: &mut Context<Self>) {
        self.terminal = terminal.into();
        self.term = None;
        self.term_open = false;
        self.auto_opened = false;
        self.slash_command = None;
        self.last_terminal = None;
        self.log_sig = None;
        self.loaded = false;
        self.vitals = None;
        self.ask = None;
        self.stop_typing();
        self.reload(cx);
        cx.notify();
    }

    pub fn set_vitals(&mut self, spawn: &str, record: Option<&Vitals>, cx: &mut Context<Self>) {
        let record = record.map(|v| Vitals { spawn: spawn.to_owned(), ..v.clone() });
        if record != self.vitals {
            self.vitals = record;
            cx.notify();
        }
    }

    fn term_info(&self, cx: &App) -> (Option<String>, Option<String>, Option<String>, bool) {
        let core = self.core.read(cx);
        match core.terminal(&self.terminal) {
            Some(t) => {
                let c = t.companion();
                (
                    c.as_ref().map(|c| c.character.clone()),
                    c.as_ref().and_then(|c| c.spawn.clone()),
                    c.as_ref().and_then(|c| c.agent.clone()),
                    t.is_live(),
                )
            }
            None => (None, None, None, false),
        }
    }

    fn status_word(&self, cx: &App) -> Option<String> {
        if self.term_info(cx).2.as_deref() == Some("opencode") {
            return self.file_status.map(|f| f.as_str().to_owned());
        }
        self.core.read(cx).terminal(&self.terminal).and_then(|t| t.status.as_ref()).map(|s| s.state.clone())
    }

    fn asking(&self) -> bool {
        self.ask.as_ref().is_some_and(|a| !self.answered.contains_key(&a.id))
    }

    /// The waifu who sent a message that arrived on your side of the chat, where the roster knows her.
    fn sender_character<'a>(&'a self, it: &Item) -> Option<&'a Character> {
        it.sender.as_ref().and_then(|s| s.character.as_deref()).and_then(|c| self.character(c))
    }
    fn character<'a>(&'a self, id: &str) -> Option<&'a Character> {
        self.roster.characters.get(id)
    }

    // ---- the clock: typing, effects, blinking, file reloads, heartbeat

    pub fn set_watched(&mut self, watched: bool, cx: &mut Context<Self>) {
        if self.watched != watched {
            self.watched = watched;
            if watched {
                cx.notify();
            }
        }
    }

    /// Whether the chat's window is minimized, and whether its droplets fall (the Hub is in view).
    pub fn set_minimized(&mut self, minimized: bool, dripping: bool, cx: &mut Context<Self>) {
        let dripping = minimized && dripping;
        if (self.minimized, self.dripping_minimized) != (minimized, dripping) {
            (self.minimized, self.dripping_minimized) = (minimized, dripping);
            cx.notify();
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.tick_n += 1;
        let dripping = self.uber && !self.reduced_motion && (self.watched || self.dripping_minimized) && !cx.reduce_motion();
        self.drips.step(dripping);
        if dripping && self.minimized {
            cx.notify(); // only the strip under the bar is drawn
        }
        self.follow_terminal(cx);
        let mut dirty = dripping;
        if self.tick_n % if self.watched { 6 } else { 25 } == 1 {
            dirty |= self.reload(cx); // every ~240 ms
            self.flush_draft(cx);
        }
        if self.tick_n % 50 == 1 && self.term_info(cx).3 && crate::HEARTBEAT.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = self.state.write_heartbeat(&self.terminal, now_ms()); // every 2 s: the hooks may ask here
        }
        if !self.watched {
            self.stop_typing();
            return;
        }
        if !self.reduced_motion && !cx.reduce_motion() {
            let now = Instant::now();
            if self.blink_until.is_some_and(|t| now >= t) {
                self.blink_until = None;
                dirty = true;
            }
            if now >= self.next_blink {
                self.blink_until = Some(now + Duration::from_millis(140));
                self.next_blink = now + Duration::from_millis(3000 + self.tick_n * 7919 % 4000);
                dirty = true;
            }
            if self.talking_until > now_ms() && self.tick_n.is_multiple_of(4) {
                self.mouth_open = !self.mouth_open;
                dirty = true;
            }
            dirty |= self.current_face(cx) == Face::Working;
        }
        if self.talking_until != 0 && self.talking_until <= now_ms() {
            self.talking_until = 0;
            self.mouth_open = false;
            dirty = true;
        }
        if self.notice.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(2)) {
            self.notice = None;
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    /// Opens or folds the agent's terminal (main.js `setTerminal`).
    pub fn set_terminal(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && self.term.is_none() {
            let (address, client) = (self.terminal.clone(), self.core.read(cx).client.clone());
            self.term = Some(cx.new(|cx| TerminalView::new(address, client, cx)));
        }
        self.term_open = open;
        cx.notify();
    }

    /// "auto": a prompt in the terminal itself (the agent reports blocked and no
    /// question waits here) opens it; once answered it folds back, but only if it
    /// was opened here (main.js `followTerminal`).
    fn follow_terminal(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = &self.term {
            let client = self.core.read(cx).client.clone();
            t.update(cx, |t, cx| t.set_client(client, cx));
        }
        if self.slash_command.is_some() {
            return;
        }
        let blocked_there = self.status_word(cx).as_deref() == Some("blocked") && !self.asking();
        if blocked_there && !self.term_open {
            self.auto_opened = true;
            self.set_terminal(true, cx);
        } else if !blocked_there && self.auto_opened && self.term_open {
            self.auto_opened = false;
            self.set_terminal(false, cx);
        }
    }

    fn back_to_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slash_command = None;
        self.auto_opened = false;
        self.set_terminal(false, cx);
        self.input.update(cx, |s, cx| s.focus(window, cx));
    }

    fn stop_typing(&mut self) {
        self.typing_id = None;
        self.revealed = usize::MAX;
        self.mouth_open = false;
    }

    /// Re-reads the chat log, status file and ask when they changed.
    fn reload(&mut self, cx: &mut Context<Self>) -> bool {
        let (_, spawn, _, _) = self.term_info(cx);
        let mut changed = false;
        let status = self.state.read_status(&self.terminal).filter(|s| Some(&s.spawn) == spawn.as_ref()).map(|s| s.status);
        if status != self.file_status {
            self.file_status = status;
            changed = true;
        }
        let ask = self.state.read_ask(&self.terminal).filter(|a| Some(&a.spawn) == spawn.as_ref());
        if ask.as_ref().map(|a| &a.id) != self.ask.as_ref().map(|a| &a.id) {
            self.ask = ask;
            changed = true;
        }
        let sig = self
            .state
            .messages_path(&self.terminal)
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| (m.len(), m.modified().unwrap_or(UNIX_EPOCH)));
        if sig == self.log_sig && self.loaded {
            return changed;
        }
        self.log_sig = sig;
        let mut items: Vec<Item> = self
            .state
            .read_items(&self.terminal)
            .into_iter()
            .filter(|i| spawn.is_none() || Some(&i.spawn) == spawn.as_ref())
            .map(text::display_item)
            .collect();
        self.refs = items
            .iter()
            .filter(|i| i.kind == ItemKind::Say)
            .map(|i| (i.id.clone(), file_references(i.raw.as_deref().unwrap_or(&i.text))))
            .collect();
        for old in &self.items {
            if Some(&old.spawn) == spawn.as_ref() && self.pins.contains(&old.id) && !items.iter().any(|i| i.id == old.id) {
                items.push(old.clone());
            }
        }
        items.sort_by_key(|i| i.ts);
        let before = self.items.len();
        // Each logged prompt acknowledges one pending send.
        let mut pool: Vec<&Item> = items.iter().filter(|m| m.kind == ItemKind::You && m.sender.is_none()).collect();
        let mut taken_ids = vec![];
        self.pending.retain(|p| {
            let found = pool.iter().position(|m| !p.known.contains(&m.id) && m.ts + 2000 >= p.ts && m.text == p.text);
            match found {
                Some(i) => {
                    taken_ids.push(pool.remove(i).id.clone());
                    false
                }
                None => true,
            }
        });
        for p in &mut self.pending {
            p.known.extend(taken_ids.iter().cloned());
        }
        let newest = items.iter().rev().find(|m| m.kind == ItemKind::Say).map(|m| m.id.clone());
        if std::env::var("COMPANION_TRACE").is_ok() {
            eprintln!(
                "trace reload: loaded={} items={} newest={newest:?} latest={:?} spawn={spawn:?}",
                self.loaded,
                items.len(),
                self.latest_id
            );
        }
        let reply_changed = items
            .iter()
            .rev()
            .find(|m| m.kind == ItemKind::Say)
            .is_some_and(|new| self.items.iter().find(|old| old.id == new.id).is_none_or(|old| old.text != new.text));
        if self.loaded && self.watched && reply_changed {
            let len = items.iter().rev().find(|m| m.kind == ItemKind::Say).map_or(0, |m| m.text.chars().count());
            self.talking_until = now_ms() + (len as u64 * 35).clamp(1200, 8000);
        }
        if newest != self.latest_id {
            if self.loaded && !self.following() {
                self.unseen += 1;
            }
            self.latest_id = newest;
            self.stop_typing();
        }
        // New lines follow the bottom only for a reader who is there; one reading back stays put.
        if items.len() != before && (before == 0 || (self.following() && self.sel.is_none())) {
            self.stick = true;
        }
        self.items = items;
        self.loaded = true;
        self.rows = None;
        true
    }

    // ---- metrics and layout

    fn measure_char(&mut self, cx: &App, family: &str, size: f64, c: char) -> f64 {
        let key = (family.to_string(), (size * 100.0) as u32, c);
        if let Some(w) = self.glyphs.get(&key) {
            return *w;
        }
        let ts = cx.text_system();
        let f: Font = font(SharedString::from(family.to_string()));
        let id = ts.resolve_font(&f);
        let w = ts.advance(id, px(size as f32), c).map_or(size * 0.6, |s| f64::from(s.width));
        let w = if c == layout::ZWNJ { 0.0 } else { w };
        self.glyphs.insert(key, w);
        w
    }

    /// Lays out the chat (main.js `grid()` + `rows()`), cached by what changes it.
    fn layout(&mut self, cx: &App, list_w: f64, indicator: Option<&Indicator>) -> (Rc<Vec<Row>>, Metrics) {
        let (character, ..) = self.term_info(cx);
        let _ = character;
        let (family, size, ligatures) = (UI_FONT.to_string(), 16.0_f64, true);
        let key = format!(
            "{}|{}|{}|{}|{list_w:.0}|{family}|{size}|{}|{:?}",
            self.items.len(),
            self.items.last().map_or("", |i| i.id.as_str()),
            self.pending.len(),
            self.latest_id.as_deref().unwrap_or(""),
            indicator.map_or("", |i| i.text),
            self.refs.len()
        );
        if let Some((k, rows, m)) = &self.rows
            && *k == key
        {
            return (rows.clone(), m.clone());
        }
        // Measure every character the layout will need, then wrap with a pure function.
        let mut needed: HashSet<char> = (' '..='~').collect();
        for it in &self.items {
            needed.extend(it.text.chars());
            for b in it.blocks.iter().flatten() {
                needed.extend(serde_json::to_string(b).unwrap_or_default().chars());
            }
        }
        for p in &self.pending {
            needed.extend(p.text.chars());
        }
        let small = size;
        // Your bubbles are drawn in the UI font at the small size, not the companion's box font: they are
        // measured in it too (scaling the box font's widths wrapped their lines too late for some fonts).
        let small_widths: HashMap<char, f64> = needed.iter().map(|&c| (c, self.measure_char(cx, UI_FONT, small, c))).collect();
        let widths: HashMap<char, f64> = needed.into_iter().map(|c| (c, self.measure_char(cx, &family, size, c))).collect();
        let avg = widths.values().sum::<f64>() / widths.len().max(1) as f64;
        let small_avg = small_widths.values().sum::<f64>() / small_widths.len().max(1) as f64;
        let measure = move |s: &str| s.chars().map(|c| widths.get(&c).copied().unwrap_or(avg)).sum::<f64>();
        let measure_small = move |s: &str| s.chars().map(|c| small_widths.get(&c).copied().unwrap_or(small_avg)).sum::<f64>();
        let line_h = 24.;
        let small_line_h = 24.;
        let wide = self.size.0 > 720.;
        let side = if wide { 132. } else { 36. };
        let portrait_box = side;
        let small_side = side;
        let small_box = side;
        let column_w = list_w.min(880.);
        let text_w = (column_w - side - if wide { 18. } else { 12. }).max(40.);
        let box_w = text_w;
        let you_width = (column_w * if wide { 0.82 } else { 0.90 } - 28.).max(40.);
        let g = Grid {
            size,
            small,
            line_h,
            small_line_h,
            portrait_box,
            small_box,
            small_side,
            text_width: text_w * 0.98,
            you_width,
            measure: &measure,
            measure_small: &measure_small,
            text_pad: defaults::FRAME + defaults::TEXT_PAD,
            plate_h: line_h + 6.0,
            block_gap: (line_h * 0.5).round(),
            head_gap: (line_h * 0.9).round(),
            indent_step: measure("    "),
            cell_pad: (size * 0.5).round(),
            you_pad: 12.0,
            sep_h: (small * 2.2).round(),
            gap: defaults::GAP,
            stage: true,
            shape: if ligatures { None } else { Some(layout::break_ligatures) },
            newest_id: if indicator.is_some() { "reply-indicator".into() } else { self.latest_id.clone().unwrap_or_default() },
            now_ms: now_ms(),
            utc_offset_min: self.utc_offset,
        };
        let mut items: Vec<ChatItem> = self
            .items
            .iter()
            .map(|it| {
                let mut ci = ChatItem::new(it.clone());
                ci.file_refs = self.refs.get(&it.id).map_or(0, Vec::len);
                ci
            })
            .collect();
        for (i, p) in self.pending.iter().enumerate() {
            let mut it = item_stub(ItemKind::You, &format!("{PENDING}{i}"), &p.text);
            it.attachments = (!p.attachments.is_empty()).then(|| p.attachments.clone());
            items.push(ChatItem { pending: true, ..ChatItem::new(it) });
        }
        if let Some(ind) = indicator {
            let mut it = item_stub(ItemKind::Say, "reply-indicator", "");
            it.parts = vec![Part::Stage { s: ind.text.to_string() }];
            items.push(ChatItem { temporary: true, ..ChatItem::new(it) });
        }
        let mut rows = layout::layout_rows(&items, &g);
        let mut last_day = String::new();
        rows.retain_mut(|r| {
            if !r.sep {
                return true;
            }
            let stamp = items.iter().find(|i| format!("sep-{}", i.item.id) == r.item).map_or(0, |i| i.item.ts);
            let day = companion_chat::time::full_local_label(stamp).chars().take(10).collect::<String>();
            if day == last_day {
                return false;
            }
            last_day = day.clone();
            r.label = Some(day);
            true
        });
        let (mut sender_faces, mut relayed) = (0, 0);
        for row in &mut rows {
            if row.sep {
                row.height = 36.;
                continue;
            }
            let item = items.iter().find(|i| i.item.id == row.item).map(|i| &i.item);
            let outgoing = item.is_some_and(|i| i.kind == ItemKind::You);
            for line in &mut row.lines {
                if let Some(companion_state::Block::Code { text, .. }) = &line.code {
                    line.h = 48. + (text.lines().count().max(1) as f64 * 22.).min(330.);
                }
            }
            let content = row.lines.iter().map(|l| l.h).sum::<f64>();
            let attachments = item.is_some_and(|i| i.attachments.as_ref().is_some_and(|a| !a.is_empty()));
            // A message another waifu sent has her face beside the bubble and its buttons, and is at least as tall.
            let from_waifu = outgoing && item.is_some_and(|i| self.sender_character(i).is_some());
            let face = if from_waifu { sender_face(side, column_w, you_width).unwrap_or(0.) } else { 0. };
            relayed += usize::from(from_waifu);
            sender_faces += usize::from(face > 0.);
            row.nameplate = Some(true);
            row.height = if outgoing {
                26. + (content + 20. + if attachments { 104. } else { 0. } + 36.).max(face)
            } else {
                (content + 26.).max(side) + 36.
            } + 22.;
        }
        self.sender_faces = (sender_faces, relayed);
        let m = Metrics { size, small, side, small_side, small_box, box_w, column_w, you_width, cell_pad: g.cell_pad, family };
        if let Some(id) = &self.typing_id
            && self.step == 0
        {
            let total = rows.iter().find(|r| &r.item == id).map_or(0, |r| layout::lines_length(&r.lines));
            self.step = layout::typewriter_step(total, defaults::CHARS_PER_SECOND, defaults::TICK_MS, defaults::MAX_TYPE_MS);
        }
        self.row_offsets = companion_chat::viewport::RowOffsets::new(rows.iter().map(|r| r.height));
        self.selection_lines.clear();
        for row in &rows {
            if row.sep {
                continue;
            }
            for (n, line) in row.lines.iter().enumerate() {
                let key = format!("{}#{n}", row.item);
                if let Some(companion_state::Block::Code { text, .. }) = &line.code {
                    self.selection_lines.extend(text.lines().enumerate().map(|(i, t)| (format!("{key}#code{i}"), t.to_string())));
                } else if line.cells.is_none() && line.files.is_none() && !line.segs.iter().any(|s| s.k.as_deref() == Some("fx")) {
                    self.selection_lines.push((key, line.segs.iter().map(|s| s.s.as_str()).collect()));
                }
            }
        }
        self.sel_order = self.selection_lines.iter().enumerate().map(|(i, (key, _))| (key.clone(), i)).collect();
        let rows = Rc::new(rows);
        self.rows = Some((key, rows.clone(), m.clone()));
        (rows, m)
    }

    // ---- actions

    fn draft(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn set_draft(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.set_value(value.to_string(), window, cx));
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.status_word(cx).as_deref() == Some("working") || self.waiting.is_some() || self.sending || self.interrupting {
            self.error = Some("Wait for the current response or stop it before sending.".into());
            return cx.notify();
        }
        let draft = self.draft(cx);
        let body = draft.trim().to_string();
        if self.sending || (body.is_empty() && self.attachments.is_empty()) {
            return;
        }
        let Some(client) = self.core.read(cx).client.clone() else {
            self.error = Some("Not connected to the core.".into());
            return cx.notify();
        };
        if !self.term_info(cx).3 {
            self.error = Some("This session has ended.".into());
            return cx.notify();
        }
        if self.term_info(cx).2.as_deref() == Some("opencode") && (self.asking() || self.status_word(cx).as_deref() == Some("blocked")) {
            self.error = Some("Answer the pending OpenCode request before sending another message.".into());
            return cx.notify();
        }
        let slash = body.starts_with('/');
        if slash && !self.attachments.is_empty() {
            self.error = Some("Send images with a message, or remove them before using a slash command.".into());
            return cx.notify();
        }
        if slash {
            // Local command output and menus show in the terminal.
            self.slash_command = body.split_whitespace().next().map(String::from);
            self.auto_opened = false;
            self.set_terminal(true, cx);
        }
        let attached = self.attachments.clone();
        let shown = if body.is_empty() { "What does this image show?".to_string() } else { body.clone() };
        let payload = text::image_prompt(&body, &attached);
        let sent_at = now_ms();
        let known: HashSet<String> = self.items.iter().map(|m| m.id.clone()).collect();
        self.sending = true;
        self.history = None;
        self.error = None;
        if !slash {
            self.waiting = Some(Waiting { sent_ms: sent_at, known_ids: known.iter().cloned().collect(), active: false });
            self.pending.push(Pending { text: shown.clone(), attachments: attached.clone(), ts: sent_at, known });
        }
        self.stick = true;
        self.rows = None;
        cx.notify();
        let terminal = self.terminal.clone();
        let spawn = self.term_info(cx).1;
        let sent_scope = (terminal.clone(), spawn.clone());
        let task = cx
            .background_executor()
            .spawn(async move { client.call::<Value>("terminal.send", json!({"terminal": terminal, "text": payload})) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |v, window, cx| {
                v.sending = false;
                if v.terminal != sent_scope.0 || v.term_info(cx).1 != sent_scope.1 {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(_) => {
                        // Keep the draft until delivery succeeds; never clobber newer edits.
                        if v.draft(cx) == draft {
                            v.set_draft("", window, cx);
                        }
                        v.attachments.retain(|a| !attached.iter().any(|sent| sent.path == a.path));
                        v.flush_draft(cx);
                        v.focus_input(window, cx);
                        v.sent_history.push((shown, sent_at));
                        // The user answered: what this companion said it needed from them is handled.
                        if let (false, Some(spawn)) = (slash, spawn.clone()) {
                            let (state, terminal) = (v.state.clone(), v.terminal.clone());
                            let which = Which::Session { terminal, spawn, kind: "needs-you".into() };
                            cx.background_executor().spawn(async move { state.mark_notices(&which, "dismissed") }).detach();
                        }
                    }
                    Err(e) => {
                        if v.slash_command.is_some() {
                            v.slash_command = None;
                            v.set_terminal(false, cx);
                        }
                        v.pending.retain(|p| p.ts != sent_at);
                        v.waiting = None;
                        // Draft and attachments remain available for retry.
                        v.error = Some(match e.kind() {
                            Some("blocked") => "They're waiting on you in their terminal.".into(),
                            _ => e.to_string(),
                        });
                    }
                }
                v.rows = None;
                cx.notify();
            });
        })
        .detach();
    }

    /// Esc: dismiss the slash list, stop the typewriter, interrupt a working agent. False when there was
    /// nothing to do, so the field's own Escape (extra cursors, IME) can have the key.
    fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.image_preview.take().is_some() {
            cx.notify();
            return true;
        }
        if self.pins_open {
            self.pins_open = false;
            cx.notify();
            return true;
        }
        if !self.slash_options(cx).is_empty() {
            self.slash_dismissed = Some(self.draft(cx));
            cx.notify();
            return true;
        }
        let had_focus = self.typing_id.is_some() || self.focus_id.is_some();
        self.stop_typing();
        self.focus_id = None;
        cx.notify();
        let working = self.status_word(cx).as_deref() == Some("working");
        if self.interrupting || (!working && self.waiting.is_none()) || !self.term_info(cx).3 {
            return had_focus;
        }
        let Some(client) = self.core.read(cx).client.clone() else { return had_focus };
        self.interrupting = true;
        self.error = None;
        let terminal = self.terminal.clone();
        // Core does not yet recognize OpenCode's status protocol and would send
        // Ctrl-C, which can exit its TUI. OpenCode confirms interruption with
        // two Escapes; one press in our chat performs that sequence.
        let opencode = self.term_info(cx).2.as_deref() == Some("opencode");
        let task = cx.background_executor().spawn(async move {
            if opencode {
                client.call::<Value>("terminal.keys", json!({"terminal": terminal, "keys": ["esc", "esc"]}))
            } else {
                client.call::<Value>("terminal.interrupt", json!({"terminal": terminal}))
            }
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |v, cx| {
                v.interrupting = false;
                match r {
                    Ok(_) => v.waiting = None,
                    Err(e) => v.error = Some(format!("Could not interrupt: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    fn answer(&mut self, kind: Answer, cx: &mut Context<Self>) {
        let Some(ask) = self.ask.clone() else { return };
        if self.answered.contains_key(&ask.id) {
            return;
        }
        let word = match &kind {
            Answer::Word(w) => w.clone(),
            Answer::Answers { .. } => "answers".into(),
        };
        self.answered.insert(ask.id.clone(), word);
        if let Err(e) = self.state.write_answer(&ask.id, &kind) {
            self.answered.remove(&ask.id);
            self.error = Some(format!("Could not answer here ({e}); answer in the terminal."));
        }
        cx.notify();
    }

    /// Your earlier prompts, oldest first, for ↑/↓ recall (main.js `historyEntries`).
    fn history_entries(&self) -> Vec<String> {
        let mut all: Vec<(String, u64)> = self
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::You && i.sender.is_none())
            .map(|i| {
                (
                    if i.attachments.as_ref().is_some_and(|a| !a.is_empty()) {
                        i.text.clone()
                    } else {
                        i.raw.clone().unwrap_or_else(|| i.text.clone())
                    },
                    i.ts,
                )
            })
            .collect();
        let logged = all.clone();
        all.extend(self.sent_history.iter().filter(|(t, ts)| !logged.iter().any(|(l, lts)| l == t && lts.abs_diff(*ts) < 5000)).cloned());
        all.sort_by_key(|(_, ts)| *ts);
        let mut out: Vec<String> = vec![];
        for (t, _) in all {
            if !t.is_empty() && out.last() != Some(&t) {
                out.push(t);
            }
        }
        out
    }

    fn browse_history(&mut self, dir: i64, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.draft(cx);
        if self.history.is_none() {
            if dir > 0 {
                return;
            }
            let entries = self.history_entries();
            if entries.is_empty() {
                return;
            }
            let index = entries.len();
            self.history = Some(HistoryBrowse { entries, index, edits: HashMap::new(), shown: current.clone() });
        }
        let h = self.history.as_mut().unwrap();
        h.edits.insert(h.index, current);
        let index = (h.index as i64 + dir).clamp(0, h.entries.len() as i64) as usize;
        h.index = index;
        let value = h.edits.get(&index).cloned().or_else(|| h.entries.get(index).cloned()).unwrap_or_default();
        h.shown = value.clone();
        if index == h.entries.len() {
            self.history = None;
        }
        self.set_draft(&value, window, cx);
        cx.notify();
    }

    fn can_recall(&self, cx: &App) -> bool {
        let d = self.draft(cx);
        d.is_empty() || self.history.as_ref().is_some_and(|h| h.shown == d)
    }

    fn slash_options(&self, cx: &App) -> Vec<companion_chat::extras::SlashCommand> {
        let d = self.draft(cx);
        if self.slash_dismissed.as_deref() == Some(d.as_str()) {
            return vec![];
        }
        let agent = self.term_info(cx).2.unwrap_or_default();
        slash_matches(&agent, &d)
    }

    /// Cmd+V with an image on the clipboard: save it as an attachment (replaces the Swift helper).
    fn paste_image(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(item) = cx.read_from_clipboard() else { return false };
        let Some(image) = item.entries().iter().find_map(|e| if let ClipboardEntry::Image(i) = e { Some(i.clone()) } else { None }) else {
            return false;
        };
        if self.attachments.len() >= 4 {
            self.error = Some("Up to four images per message.".into());
            cx.notify();
            return true;
        }
        let png = match image::load_from_memory(&image.bytes) {
            Ok(decoded) => {
                let mut out = std::io::Cursor::new(Vec::new());
                if decoded.write_to(&mut out, image::ImageFormat::Png).is_err() {
                    return false;
                }
                out.into_inner()
            }
            Err(e) => {
                self.error = Some(format!("Could not read the pasted image: {e}"));
                cx.notify();
                return true;
            }
        };
        let dir = companion_state::waifu_home().join("attachments/companion");
        let name = format!("{}.png", uuid_v4());
        let path = dir.join(&name);
        if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &png)).is_err() {
            self.error = Some("Could not save the pasted image.".into());
        } else {
            self.attachments.push(ImageAttachment {
                path: path.to_string_lossy().into(),
                preview: format!("attachments/companion/{name}"),
                width: None,
                height: None,
            });
        }
        cx.notify();
        true
    }

    // The field binds Enter, Tab, the arrows, Esc and ⌘V itself, and GPUI resolves key bindings before any
    // element's key listener runs. So the chat's keys are actions bound in main() on the same "Input"
    // context, registered later and therefore first; a handler that has nothing to do propagates, and
    // the field's own binding takes the key after all.

    /// Enter: the slash completion when one is offered and not yet taken, else send.
    fn composing(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.input.update(cx, |input, cx| gpui::EntityInputHandler::marked_text_range(input, window, cx).is_some())
    }
    fn on_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(window, cx) {
            return;
        }
        let slash = self.slash_options(cx);
        if !slash.is_empty() && self.draft(cx) != slash[self.slash_index.min(slash.len() - 1)].command {
            let cmd = slash[self.slash_index.min(slash.len() - 1)].command.clone();
            self.set_draft(&cmd, window, cx);
        } else {
            self.send(window, cx);
        }
        cx.notify();
    }

    /// ↑/↓ (and ⌥↑/⌥↓): the slash list, else the message history when the draft allows it.
    fn on_arrow(&mut self, dir: i64, alt: bool, window: &mut Window, cx: &mut Context<Self>) {
        let slash = self.slash_options(cx);
        if !slash.is_empty() {
            self.slash_index = if dir < 0 { self.slash_index.saturating_sub(1) } else { (self.slash_index + 1).min(slash.len() - 1) };
        } else if alt || self.can_recall(cx) {
            self.browse_history(dir, window, cx);
        } else {
            cx.propagate(); // the field moves its cursor
            return;
        }
        cx.notify();
    }

    fn on_complete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let slash = self.slash_options(cx);
        if slash.is_empty() {
            cx.propagate();
            return;
        }
        let cmd = slash[self.slash_index.min(slash.len() - 1)].command.clone();
        self.set_draft(&cmd, window, cx);
        cx.notify();
    }

    fn on_paste(&mut self, cx: &mut Context<Self>) {
        if !self.paste_image(cx) {
            cx.propagate(); // plain text: the field pastes it
            return;
        }
        cx.notify();
    }

    /// A file reference clicked (the mod's `FileReferences`): `companion-examine` opens it as text, or
    /// reveals it in Finder, after checking it belongs to this session; its answer shows as a notice.
    fn examine(&mut self, label: &str, mode: &str, cx: &mut Context<Self>) {
        let Some(spawn) = self.term_info(cx).1 else {
            self.notice = Some(("This waifu's session is gone.".into(), Instant::now()));
            cx.notify();
            return;
        };
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            println!("examine: {label} {mode}");
            return;
        }
        let args = vec![self.terminal.clone(), spawn, label.to_string(), mode.to_string()];
        let task = cx
            .background_executor()
            .spawn(async move { crate::helpers::run_helper(&companion_state::waifu_home(), "companion-examine", &args) });
        self.notice = Some(("Opening…".into(), Instant::now()));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                let text = match result {
                    Ok(v) => v.get("notice").and_then(Value::as_str).unwrap_or("Opened").to_string(),
                    Err(e) => e,
                };
                v.notice = Some((text, Instant::now()));
                cx.notify();
            });
        })
        .detach();
    }

    /// A line of selectable text: one laid-out run of `pieces` in `family` (wrapping in its box), recorded
    /// for hit-testing, with the selection's part of it shaded.
    fn text_line(&self, key: String, pieces: Vec<Piece>, family: &str, cx: &mut Context<Self>) -> AnyElement {
        let text: String = pieces.iter().map(|p| p.s.as_str()).collect();
        let sel = self.sel_range(&key, text.len());
        let f: gpui::Font = gpui::font(SharedString::from(family.to_string()));
        let shade: Hsla = gpui::rgba(0x7aa2f766).into();
        let mut runs: Vec<gpui::TextRun> = vec![];
        let mut links = vec![];
        let mut at = 0;
        for p in &pieces {
            let end = at + p.s.len();
            if let Some(url) = &p.link {
                links.push((at..end, url.clone()));
            }
            // Split the piece where the selection starts and ends inside it.
            let mut cuts = vec![at, end];
            if let Some(r) = &sel {
                cuts.extend([r.start, r.end].into_iter().filter(|c| *c > at && *c < end));
            }
            cuts.sort_unstable();
            cuts.dedup();
            for w in cuts.windows(2) {
                let selected = sel.as_ref().is_some_and(|r| w[0] >= r.start && w[1] <= r.end && r.start < r.end);
                runs.push(gpui::TextRun {
                    len: w[1] - w[0],
                    font: f.clone(),
                    color: p.color,
                    background_color: selected.then_some(shade),
                    underline: p.underline.then_some(gpui::UnderlineStyle { thickness: px(1.), color: Some(p.color), wavy: false }),
                    strikethrough: None,
                });
            }
            at = end;
        }
        let shown: SharedString = if text.is_empty() { " ".into() } else { text.clone().into() };
        let styled =
            if text.is_empty() { gpui::StyledText::new(shown.clone()) } else { gpui::StyledText::new(shown.clone()).with_runs(runs) };
        let bounds = Rc::new(Cell::new(None));
        let layout = styled.layout().clone();
        let link_starts: Vec<(usize, String)> = links.iter().map(|(r, url)| (r.start, url.clone())).collect();
        self.drawn.borrow_mut().push(DrawnLine { key, text: text.into(), layout: layout.clone(), bounds: bounds.clone(), links });
        div()
            .relative()
            .min_w_0()
            // A press on a link opens it (and nothing else); elsewhere it starts a selection.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, ev: &gpui::MouseDownEvent, window, cx| {
                    let Some(at) = v.spot_at(ev.position, false) else { return };
                    // Keys then reach this chat (⌘C copies the selection; typing goes to the message field).
                    v.focus_input(window, cx);
                    if let Some(url) = v.link_at(&at) {
                        cx.stop_propagation();
                        crate::open_link(&url, cx);
                        return;
                    }
                    v.pressed_text = true;
                    v.sel = Some((at.clone(), at));
                    v.selecting = true;
                    cx.notify();
                }),
            )
            .when(pieces.iter().any(|p| p.link.is_some()), |d| d.cursor_pointer())
            .child(styled)
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    // Measured while painting: only then do scrolling boxes clip (what is scrolled out of
                    // view, such as a code line out of its block, is not hit).
                    move |b: gpui::Bounds<gpui::Pixels>, _, window, _| {
                        let shown = b.intersect(&window.content_mask().bounds);
                        bounds.set((shown.size.width > px(0.) && shown.size.height > px(0.)).then_some(shown));
                        // The self-test clicks and drags here: where the lines and their links are.
                        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
                            if shown.contains(&b.center())
                                && let Ok(mut t) = crate::TEXT_SPOTS.lock()
                            {
                                t.push((f32::from(b.left()), f32::from(b.top()), f32::from(b.right()), f32::from(b.bottom())));
                            }
                            for (start, url) in &link_starts {
                                if let (Some(p), Ok(mut s)) = (layout.position_for_index(*start), crate::LINK_SPOTS.lock()) {
                                    let at = gpui::point(p.x + px(4.), p.y + layout.line_height() / 2.0);
                                    if shown.contains(&at) {
                                        s.push((f32::from(at.x), f32::from(at.y), url.clone()));
                                    }
                                }
                            }
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }

    /// The selected bytes of the line `key` (`len` bytes long), if the selection reaches it.
    fn sel_range(&self, key: &str, len: usize) -> Option<Range<usize>> {
        let ((ka, ia), (kb, ib)) = self.sel.as_ref()?;
        let order = |k: &str| self.sel_order.get(k).copied();
        let (oa, ob, here) = (order(ka)?, order(kb)?, order(key)?);
        let ((oa, ia), (ob, ib)) = if (oa, *ia) <= (ob, *ib) { ((oa, *ia), (ob, *ib)) } else { ((ob, *ib), (oa, *ia)) };
        if here < oa || here > ob {
            return None;
        }
        let start = if here == oa { ia.min(len) } else { 0 };
        let end = if here == ob { ib.min(len) } else { len };
        (start < end).then_some(start..end)
    }

    /// The place in the text under `p`: on a line, or (while dragging) the nearest line's start or end.
    fn spot_at(&self, p: gpui::Point<gpui::Pixels>, nearest: bool) -> Option<Spot> {
        let lines = self.drawn.borrow();
        let mut best: Option<(f32, Spot)> = None;
        for l in lines.iter() {
            let Some(b) = l.bounds.get() else { continue };
            if b.contains(&p) {
                let i = l.layout.index_for_position(p).unwrap_or_else(|i| i).min(l.text.len());
                return Some((l.key.clone(), i));
            }
            if nearest {
                let (top, bottom) = (f32::from(b.top()), f32::from(b.bottom()));
                let y = f32::from(p.y);
                let (d, i) = if y < top {
                    (top - y, 0)
                } else if y > bottom {
                    (y - bottom, l.text.len())
                } else {
                    (0.0, l.layout.index_for_position(p).unwrap_or_else(|i| i).min(l.text.len()))
                };
                if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, (l.key.clone(), i)));
                }
            }
        }
        best.map(|(_, s)| s)
    }

    /// Copies the chat's selected text, if any (the self-test prints it instead).
    fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.selected_text() else { return false };
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            println!("copied: {text:?}");
        } else {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
        self.notice = Some(("Copied".into(), Instant::now()));
        cx.notify();
        true
    }

    fn end_selecting(&mut self, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        self.selecting = false;
        if self.sel.as_ref().is_some_and(|(a, b)| a == b) {
            self.sel = None; // a click, not a drag
        }
        cx.notify();
    }

    /// The link at a place in the text, if any.
    fn link_at(&self, at: &Spot) -> Option<String> {
        let lines = self.drawn.borrow();
        let line = lines.iter().find(|l| l.key == at.0)?;
        line.links.iter().find(|(r, _)| r.contains(&at.1)).map(|(_, url)| url.clone())
    }

    /// The selected text, lines joined by newlines.
    fn selected_text(&self) -> Option<String> {
        let parts: Vec<String> = self
            .selection_lines
            .iter()
            .filter_map(|(key, text)| self.sel_range(key, text.len()).and_then(|r| text.get(r).map(str::to_string)))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }

    fn copy(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(it) = self.items.iter().find(|i| i.id == id) {
            cx.write_to_clipboard(ClipboardItem::new_string(it.raw.clone().unwrap_or_else(|| it.text.clone())));
            self.notice = Some(("Copied".into(), Instant::now()));
            cx.notify();
        }
    }
}

fn item_stub(kind: ItemKind, id: &str, text: &str) -> Item {
    serde_json::from_value(
        json!({"v":2,"kind": if kind == ItemKind::You {"you"} else {"say"},"id":id,"text":text,"parts":[{"t":"say","s":text}]}),
    )
    .unwrap()
}

fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = std::io::Read::read_exact(&mut f, &mut b);
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

// ---- rendering

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.minimized {
            // Minimized, the window is its bar, which is Main's. What is left of the chat is the
            // droplets of Ubermode, falling under it.
            let dripping = self.uber && self.dripping_minimized && !self.reduced_motion && !cx.reduce_motion();
            return div()
                .size_full()
                .relative()
                .children(dripping.then(|| self.drips.fringe(&self.repo, self.size.0 + 32.)))
                .into_any_element();
        }
        let started = std::time::Instant::now();
        let el = self.render_inner(window, cx).into_any_element();
        let el = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .px(px(16.))
            .pt(px(2.))
            .pb(px(20.))
            .child(el)
            .children(
                (self.uber && !self.reduced_motion && !cx.reduce_motion())
                    .then(|| self.drips.layer(&self.repo, self.size.0 + 32., self.size.1 + 22.)),
            )
            .into_any_element();
        if self.render_times.len() >= 256 {
            self.render_times.remove(0);
        }
        self.render_times.push(started.elapsed());
        el
    }
}

impl ChatView {
    fn render_inner(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_local_draft(window, cx);
        self.sync_pins(cx);
        let (character, spawn, agent, alive) = self.term_info(cx);
        let outside = hex(0x11111f); // a shade under the box fill
        // Hit testing only needs visible text. Selection order comes from the complete cached layout.
        self.drawn.borrow_mut().clear();
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            // The self-test's spots are this render's (a scroll since leaves older ones wrong).
            crate::LINK_SPOTS.lock().map(|mut s| s.clear()).ok();
            crate::TEXT_SPOTS.lock().map(|mut s| s.clear()).ok();
        }
        let owner = cx.weak_entity();
        let measure = gpui::canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let _ = owner.update(cx, |view, cx| {
                    if (view.size.0 - size.0).abs() > 0.5 || (view.size.1 - size.1).abs() > 0.5 {
                        view.size = size;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0();
        let root = div()
            .id("chat-root")
            .relative()
            .child(measure)
            // Selecting text: a press on a line starts it (`text_line`), a press anywhere else clears it,
            // a drag extends it to the nearest line, a click without a drag leaves nothing selected,
            // and ⌘C copies it (before the message field takes the key).
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _: &gpui::MouseDownEvent, _, cx| {
                    if !std::mem::take(&mut v.pressed_text) && v.sel.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|v, ev: &gpui::MouseMoveEvent, _, cx| {
                if v.selecting
                    && let Some(to) = v.spot_at(ev.position, true)
                    && let Some((from, _)) = v.sel.clone()
                {
                    v.sel = Some((from, to));
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _: &gpui::MouseUpEvent, _, cx| v.end_selecting(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|v, _: &gpui::MouseUpEvent, _, cx| v.end_selecting(cx)))
            // ⌘C is the message field's Copy action while it has the focus: a chat selection takes it first.
            .capture_action(cx.listener(|v, _: &gpui_component::input::Copy, _, cx| {
                if v.copy_selection(cx) {
                    cx.stop_propagation();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(outside)
            .p(px(14.))
            .gap(px(8.))
            .child(crate::rpg::RpgUi::shared().chrome(if self.uber {
                crate::rpg::Skin::ChatUberFrame
            } else {
                crate::rpg::Skin::ChatFrame
            }))
            .font_family(UI_FONT);
        let Some(cid) = character else {
            return root
                .child(div().size_full().flex().items_center().justify_center().text_color(hex(colors::DIM)).child("No waifu here."));
        };
        let Some(ch) = self.character(&cid).cloned() else {
            return root.child(div().text_color(hex(colors::DIM)).child(format!("Unknown waifu {cid}.")));
        };
        let status = self.status_word(cx).or_else(|| self.file_status.map(|f| face_word(f).to_string()));
        let last_is_prompt = self.items.last().is_some_and(|i| i.kind == ItemKind::You) || !self.pending.is_empty();
        let new_reply = {
            let items = &self.items;
            move |w: &Waiting| items.iter().any(|m| m.kind == ItemKind::Say && !w.known_ids.contains(&m.id) && m.ts + 2000 >= w.sent_ms)
        };
        let mut waiting = self.waiting.take();
        let indicator = reply_indicator(
            &mut waiting,
            ReplyInputs { status: status.as_deref(), alive, asking: self.asking(), last_is_prompt },
            new_reply,
        );
        self.waiting = waiting;

        let list_w = f64::from(self.size.0) - 44.0; // reserve a 40 px gutter for Pin; never cover message text
        self.reader.settle(self.at_bottom());
        let anchor = if self.size != self.seen_size && !self.following() {
            self.rows.as_ref().and_then(|(_, rows, _)| {
                let top = -f64::from(self.scroll.offset().y);
                let index = self.row_offsets.visible(top, 1., 0.).start;
                rows.get(index).map(|r| (r.item.clone(), top - self.row_offsets.offset(index)))
            })
        } else {
            None
        };
        let (rows, m) = self.layout(cx, list_w.max(120.0), indicator.as_ref());
        if let Some((id, offset)) = anchor
            && let Some(index) = rows.iter().position(|r| r.item == id)
        {
            self.scroll.set_offset(gpui::point(px(0.), px(-(self.row_offsets.offset(index) + offset) as f32)));
        }
        if let Some(id) = self.jump_message.take()
            && let Some(index) = rows.iter().position(|r| r.item == id)
        {
            self.scroll.set_offset(gpui::point(px(0.), px(-self.row_offsets.offset(index) as f32)));
            self.stick = false;
            self.reader.away = true;
        }
        // A resize reflows the lines; a chat at the bottom stays at the bottom.
        let at_end = self.following();
        if self.size != self.seen_size {
            self.seen_size = self.size;
            if at_end && self.sel.is_none() {
                self.stick = true;
            }
        }
        // At the bottom, the list follows what grows there (a reply typing itself out). Not for
        // a reader who has begun to scroll up, however little: putting the list back would
        // swallow the start of the scroll.
        let follow = self.stick || (at_end && self.sel.is_none());
        if follow {
            self.scroll.scroll_to_bottom();
            self.reader = Reader::default();
            self.unseen = 0;
            self.stick = self.stick && rows.is_empty();
        }
        let jump = (!rows.is_empty() && !follow).then(|| {
            div()
                .id("chat-jump-bottom")
                .absolute()
                .bottom(px(10.))
                .right(px(16.))
                .px(px(10.))
                .py(px(4.))
                .rounded(px(12.))
                .bg(hex(colors::FILL))
                .border_1()
                .border_color(hex(colors::LIGHT))
                .text_size(px(12.))
                .text_color(hex(colors::LIGHT))
                .cursor_pointer()
                .hover(|d| d.bg(hex(colors::DARK)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|v, _, _, cx| v.jump_to_bottom(cx)))
                .child(if self.unseen > 0 {
                    format!("↓ {} new message{}", self.unseen, if self.unseen == 1 { "" } else { "s" })
                } else {
                    "↓ Jump to latest".into()
                })
        });

        let frame = Frame { fill: hex(colors::FILL), light: hex(colors::LIGHT), dark: hex(colors::DARK), outside };
        let face = portrait_state(FaceInputs {
            word: self.status_word(cx).as_deref(),
            report: None,
            agent: None,
            file_status: self.file_status,
            typing: self.typing_id.is_some(),
            linger: self.done_until > now_ms(),
            asking: self.asking(),
        });
        let face = indicator.as_ref().map(|i| i.state).filter(|_| self.typing_id.is_none()).unwrap_or(face);

        let mut list = div()
            .id("chat-list")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            // Scrolling decides whether the list follows and "Jump to bottom" shows: draw again.
            .on_scroll(cx.listener(|v, ev: &gpui::ScrollEvent, _, cx| {
                if v.scroll.max_offset().y > px(0.) {
                    v.reader.scrolled(f32::from(ev.delta.pixel_delta(px(1.)).y));
                }
                cx.notify();
            }))
            .flex()
            .flex_col()
            .font_family(SharedString::from(m.family.clone()));
        if rows.is_empty() {
            list = list.justify_end().child(div().text_color(hex(colors::DIM)).child(if alive {
                format!("{} is ready.", ch.name)
            } else {
                format!("{} waves goodbye. The session has ended.", ch.name)
            }));
        } else {
            list = list.child(div().flex_1()); // bottom-anchored like a chat
            let height = self.list_height.get().max(1.0);
            let total = self.row_offsets.total();
            let top = if follow { (total - height).max(0.0) } else { -f64::from(self.scroll.offset().y) };
            let visible = self.row_offsets.visible(top, height, 400.0);
            self.visible_rows = visible.len();
            let spacer = |h: f64| div().flex_none().h(px(h as f32));
            list = list.child(spacer(self.row_offsets.offset(visible.start)));
            for index in visible.clone() {
                let bottom = top + height - (height - total).max(0.) - self.row_offsets.offset(index);
                list = list.child(self.row(&rows[index], &cid, &ch, &m, frame, face, bottom, cx));
            }
            list = list.child(spacer(total - self.row_offsets.offset(visible.end)));
        }
        let list_height = self.list_height.clone();
        let owner = cx.weak_entity();
        list = list.child(
            gpui::canvas(
                move |bounds, _, cx| {
                    let height = f64::from(bounds.size.height);
                    if (list_height.replace(height) - height).abs() > 0.5 {
                        let _ = owner.update(cx, |_, cx| cx.notify());
                    }
                },
                |_, _, _, _| (),
            )
            .absolute()
            .inset_0(),
        );

        if let Some(id) = self.focus_message.take() {
            if let Some(handle) = self.action_focus.borrow().get(&id) {
                window.focus(handle, cx);
            } else {
                self.focus_message = Some(id);
            }
        }
        let ask = self.ask_panel(&cid, &ch, &m, frame, cx);
        let pane = self.term.clone().filter(|_| self.term_open).map(|t| {
            let title = t.read(cx).title.clone();
            let h = self.size.1 * 0.45;
            div()
                .flex_none()
                .h(px(h))
                .flex()
                .flex_col()
                .border_2()
                .border_color(if self.status_word(cx).as_deref() == Some("blocked") { parse_hex(&ch.plate) } else { hex(colors::DARK) })
                .child(
                    div()
                        .flex_none()
                        .h(px(26.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .bg(hex(colors::FILL))
                        .text_size(px(12.))
                        .text_color(hex(colors::DIM))
                        .child(div().text_color(hex(colors::LIGHT)).child(format!("{}'s terminal", ch.name)))
                        .child(div().flex_1().overflow_hidden().whitespace_nowrap().child(title))
                        .child(
                            div()
                                .id("term-fold")
                                .cursor_pointer()
                                .hover(|d| d.text_color(hex(colors::LIGHT)))
                                .child("Fold ▾")
                                .on_click(cx.listener(|v, _, window, cx| v.back_to_chat(window, cx))),
                        ),
                )
                .child(div().flex_1().min_h_0().child(t))
        });
        let vitals = self.vitals.as_ref().filter(|v| Some(&v.spawn) == spawn.as_ref());
        let header = div()
            .id("chat-header-scroll")
            .flex_none()
            .max_h(px((self.size.1 * 0.4).max(100.)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(self.header(&cid, &ch, alive, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.))
                    .min_w_0()
                    .flex_none()
                    .child(
                        presentation::control("chat-rest", "☾ Rest")
                            .text_size(px(12.))
                            .font_family(UI_FONT)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Rest))),
                    )
                    .child(
                        presentation::control("chat-key-items", self.key_titles.len().to_string())
                            .role(gpui::Role::Button)
                            .aria_label(format!("{} Key Items", self.key_titles.len()))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .flex_none()
                            .text_size(px(12.))
                            .font_family(UI_FONT)
                            .child(img(self.repo.join("app/assets/ui/key_items/assets/ui/key_items.png")).size(px(20.)))
                            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Key Items").build(w, cx))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::KeyItems(None)))),
                    )
                    .child(
                        presentation::control("chat-memories", "")
                            .role(gpui::Role::Button)
                            .aria_label("Memories")
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_none()
                            .child(crate::memories::icon(&self.repo, 24))
                            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Memories").build(w, cx))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Memories))),
                    )
                    .child(
                        presentation::control("chat-pinned", format!("Pinned {}", self.pins.len())).track_focus(&self.pin_focus).on_click(
                            cx.listener(|v, _, window, cx| {
                                v.pins_open = !v.pins_open;
                                if v.pins_open {
                                    window.focus(&v.pins_close_focus, cx);
                                } else {
                                    window.focus(&v.pin_focus, cx);
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(div().flex_1())
                    .children(agent.as_deref().and_then(crate::ui::harness_badge)),
            )
            .children(self.pins_panel(cx))
            .child(crate::vitals::meters(&self.repo, vitals, self.size.0 <= 720., "chat-vitals").flex_row().flex_wrap().gap(px(12.)));
        root.child(header)
            .children(pane)
            .child(div().relative().flex_1().min_h_0().flex().flex_col().child(list).children(jump))
            .children(ask)
            .child(div().h(px(25.)).flex_none().text_size(px(12.)).text_color(hex(0xb4acc2)).child(
                if self.status_word(cx).as_deref() == Some("working") {
                    "Working…"
                } else if self.interrupting {
                    "Stopping…"
                } else {
                    ""
                },
            ))
            .child(self.input_row(&ch, alive, cx))
            .children(self.image_preview.clone().map(|path| {
                div()
                    .absolute()
                    .inset_0()
                    .p(px(16.))
                    .bg(hex(0x11111f))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(presentation::control("chat-image-close", "Close image").on_click(cx.listener(|v, _, w, cx| {
                        v.image_preview = None;
                        v.focus_input(w, cx);
                        cx.notify();
                    })))
                    .child(div().flex_1().min_h_0().child(img(PathBuf::from(path)).size_full().object_fit(gpui::ObjectFit::Contain)))
            }))
    }
}

/// Whether the reader has left the bottom of the list. Where the list is cannot say: it is near
/// the bottom both for a reader resting there and for one who has just begun to scroll up, and
/// following the bottom for the second undoes the scroll.
#[derive(Default)]
struct Reader {
    /// Scrolled towards older lines and not come back since.
    away: bool,
    /// Scrolled towards newer lines since the last draw: back, if that reached the bottom.
    came_down: bool,
}

impl Reader {
    /// The wheel moved the list by `dy` pixels (positive towards older lines).
    fn scrolled(&mut self, dy: f32) {
        if dy > 0. {
            *self = Reader { away: true, came_down: false };
        } else if dy < 0. {
            self.came_down = true;
        }
    }

    /// At a draw, with whether the list is near its last line: a reader who scrolled down to
    /// there is back.
    fn settle(&mut self, near_end: bool) {
        if std::mem::take(&mut self.came_down) && near_end {
            self.away = false;
        }
    }
}

impl ChatView {
    /// Self-test: scrolls to the oldest lines, as a reader going back would.
    pub fn scroll_to_top(&mut self, cx: &mut Context<Self>) {
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }

    /// Shows the newest lines (the chat was opened, or "Jump to bottom" was clicked).
    pub fn jump_to_bottom(&mut self, cx: &mut Context<Self>) {
        self.stick = true;
        self.unseen = 0;
        cx.notify();
    }

    /// The list is at or near its last line (as of the last layout; true while nothing scrolls).
    fn at_bottom(&self) -> bool {
        let (offset, max) = (f32::from(self.scroll.offset().y), f32::from(self.scroll.max_offset().y));
        -offset >= max - 48.0
    }

    /// The reader is at the bottom and has not begun to leave it: new lines are followed and
    /// none count as unseen.
    fn following(&self) -> bool {
        !self.reader.away && self.at_bottom()
    }

    /// One row of the chat: a day's separator, a message of yours, or a reply.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        r: &Row,
        cid: &str,
        ch: &Character,
        m: &Metrics,
        frame: Frame,
        face: Face,
        viewport_bottom: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if r.sep {
            return row_separator(r, m);
        }
        let item = self.items.iter().find(|i| i.id == r.item);
        if item.is_some_and(|i| i.kind == ItemKind::You) || is_pending(r) {
            return self.row_yours(r, item, ch, m, frame, cx);
        }
        self.row_reply(r, item, cid, ch, m, frame, face, viewport_bottom, cx)
    }

    /// A message of yours (or one still on its way, `pending`): a bubble on the right, with the
    /// sender's face when a companion sent it for you.
    fn row_yours(&self, r: &Row, item: Option<&Item>, _ch: &Character, m: &Metrics, _frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let pending = is_pending(r);
        let it = item.cloned().unwrap_or_else(|| item_stub(ItemKind::You, &r.item, ""));
        let attachments = if pending {
            pending_index(r).and_then(|i| self.pending.get(i)).map(|p| p.attachments.clone()).unwrap_or_default()
        } else {
            it.attachments.clone().unwrap_or_default()
        };
        let measured = r
            .lines
            .iter()
            .map(|l| {
                l.segs
                    .iter()
                    .map(|s| {
                        s.s.chars()
                            .map(|c| self.glyphs.get(&(UI_FONT.into(), (m.small * 100.) as u32, c)).copied().unwrap_or(9.))
                            .sum::<f64>()
                    })
                    .sum::<f64>()
                    + l.indent
            })
            .fold(0., f64::max);
        let bubble_width = (measured + 28.).max(if attachments.is_empty() { 100. } else { 180. }).min(m.you_width + 28.);
        let mut bubble = div()
            .w(px(bubble_width as f32))
            .flex_none()
            .flex()
            .flex_col()
            .px(px(14.))
            .py(px(10.))
            .rounded(px(5.))
            .bg(hex(0x30283f))
            .text_size(px(16.))
            .line_height(px(24.))
            .font_family(UI_FONT)
            .text_color(hex(0xe9e6f0));
        if !attachments.is_empty() {
            bubble = bubble.child(div().h(px(104.)).flex().gap(px(4.)).children(attachments.iter().map(|a| {
                div()
                    .id(SharedString::from(format!("image-{}-{}", r.item, a.path)))
                    .tab_index(0)
                    .role(gpui::Role::Button)
                    .aria_label("Open attached image")
                    .cursor_pointer()
                    .child(img(PathBuf::from(&a.path)).size(px((bubble_width as f32 / attachments.len() as f32 - 8.).min(96.))))
                    .on_click(cx.listener({
                        let path = a.path.clone();
                        move |v, _, _, cx| {
                            v.image_preview = Some(path.clone());
                            cx.notify();
                        }
                    }))
            })));
        }
        for (n, l) in r.lines.iter().enumerate() {
            bubble = bubble.child(div().h(px(l.h as f32)).pl(px(l.indent as f32)).whitespace_nowrap().child(self.text_line(
                format!("{}#{n}", r.item),
                vec![Piece { s: l.segs.iter().map(|g| g.s.as_str()).collect(), color: hex(0xe9e6f0).into(), underline: false, link: None }],
                UI_FONT,
                cx,
            )));
        }
        // Who it is from: the waifu who sent it, in her colour and with her face beside the bubble; another
        // session by its name or terminal; otherwise you.
        let sender = self.sender_character(&it);
        let label = match (&it.sender, sender) {
            (_, Some(ch)) => ch.name.clone(),
            (Some(s), None) => s.name.clone().unwrap_or_else(|| format!("From {}", s.terminal)),
            (None, None) => "You".into(),
        };
        let label_color = sender.map_or(hex(0xb4acc2), |ch| parse_hex(&ch.plate));
        let sender_id = it.sender.as_ref().and_then(|s| s.character.as_deref()).unwrap_or_default();
        let face = sender.zip(sender_face(m.side, m.column_w, m.you_width)).map(|(ch, side)| {
            div()
                .id(SharedString::from(format!("sender-face-{}", r.item)))
                .flex_none()
                .size(px(side as f32))
                .border_1()
                .border_color(parse_hex(&ch.plate))
                .bg(hex(colors::WELL))
                .overflow_hidden()
                .child(portrait(&self.repo, sender_id, "idle", side as f32 - 2., true))
        });
        div()
            .id(SharedString::from(format!("row-{}", r.item)))
            .h(px(r.height as f32))
            .flex_none()
            .w_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(m.column_w as f32))
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(0.))
                    .child(div().h(px(26.)).text_size(px(12.)).text_color(label_color).child(label))
                    // The buttons stay under the bubble they belong to, however tall the face beside it.
                    .child(div().flex().flex_none().items_start().gap(px(8.)).children(face).child(
                        div().flex().flex_col().items_end().child(bubble).children((!pending).then(|| self.message_actions(&it, cx))),
                    )),
            )
            .into_any_element()
    }

    /// A reply: her portrait, the text box with its effects and links, and what she is doing.
    #[allow(clippy::too_many_arguments)]
    fn row_reply(
        &self,
        r: &Row,
        item: Option<&Item>,
        cid: &str,
        ch: &Character,
        m: &Metrics,
        _frame: Frame,
        face: Face,
        _viewport_bottom: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Her reply.
        let temporary = r.item == "reply-indicator";
        let it = item.cloned().unwrap_or_else(|| item_stub(ItemKind::Say, &r.item, ""));
        let typing = self.typing_id.as_deref() == Some(&r.item);
        let lines = if typing { layout::visible_rich(&r.lines, self.revealed) } else { r.lines.clone() };
        let plate_light = fx::lighten(&ch.plate, 0.45);
        let fx_t = None;
        let mut letter = 0usize;
        let size = m.size;
        // Links open in the browser: their targets are found again in the message as written.
        let raw = it.raw.clone().unwrap_or_else(|| it.text.clone());
        let color_of = |sg: &Seg| -> Hsla {
            match sg.k.as_deref() {
                Some("code") => hex(colors::CODE).into(),
                Some("link") => hex(colors::LINK).into(),
                Some("bold" | "head") => hsla(&plate_light),
                Some("stage") => hex(colors::DIM).into(),
                Some("marker") => hsla(&ch.plate),
                _ => hex(colors::TEXT).into(),
            }
        };
        let seg = |sg: &Seg, letter: &mut usize| -> AnyElement {
            let color = color_of(sg);
            if sg.k.as_deref() == Some("fx") {
                let name = sg.fx.as_deref().unwrap_or("");
                if name == "pulse" {
                    return div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_color(hsla(&plate_light))
                        .opacity(fx::pulse_opacity(fx_t) as f32)
                        .child(sg.s.clone())
                        .into_any_element();
                }
                return div()
                    .flex()
                    .flex_none()
                    .children(sg.s.chars().map(|c| {
                        let l = fx::letter(name, *letter, fx_t, size);
                        *letter += 1;
                        let col = l.color.as_deref().map(hsla).unwrap_or(hsla(&plate_light));
                        div()
                            .flex_none()
                            .relative()
                            .top(px(l.dy as f32))
                            .left(px(l.dx as f32))
                            .text_color(col)
                            .whitespace_nowrap()
                            .child(c.to_string())
                    }))
                    .into_any_element();
            }
            let el = div().flex_none().whitespace_nowrap().text_color(color).child(sg.s.clone());
            if sg.k.as_deref() != Some("link") {
                return el.into_any_element();
            }
            let el = el.underline();
            match companion_chat::links::link_target(&sg.s, &raw).and_then(|t| companion_chat::links::resolve(&t)) {
                Some(url) => {
                    let spot = crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed).then(|| {
                        let url = url.clone();
                        gpui::canvas(
                            |_, _, _| (),
                            // While painting, when scrolling boxes clip: only a link in view is recorded.
                            move |b: gpui::Bounds<gpui::Pixels>, _, window, _| {
                                if window.content_mask().bounds.contains(&b.center())
                                    && let Ok(mut s) = crate::LINK_SPOTS.lock()
                                {
                                    s.push((f32::from(b.center().x), f32::from(b.center().y), url.clone()));
                                }
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                    });
                    el.relative()
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            crate::open_link(&url, cx);
                        })
                        .children(spot)
                        .into_any_element()
                }
                None => el.into_any_element(),
            }
        };
        let mut body = div().flex().flex_col().w_full();
        for (n, l) in lines.iter().enumerate() {
            body = body.child(self.line(l, n, &it, m, &seg, &color_of, &mut letter, cx));
        }
        let live = temporary || self.latest_id.as_deref() == Some(&r.item);
        let portrait = self.bordered_portrait(
            if it.character.is_empty() { cid } else { &it.character },
            ch,
            if live { face } else { Face::Idle },
            m.side as f32,
            live && !cx.reduce_motion(),
        );
        let text = div()
            .flex_none()
            .w(px(m.box_w as f32))
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(16.))
            .line_height(px(24.))
            .font_family(UI_FONT)
            .child(div().h(px(26.)).text_size(px(13.)).text_color(parse_hex(&ch.plate)).child(ch.name.clone()))
            .child(body)
            .children((!temporary).then(|| self.message_actions(&it, cx)));
        div()
            .id(SharedString::from(format!("row-{}", r.item)))
            .flex_none()
            .w_full()
            .h(px(r.height as f32))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(m.column_w as f32))
                    .flex()
                    .items_start()
                    .gap(px(if self.size.0 > 720. { 18. } else { 12. }))
                    .child(div().flex_none().size(px(m.side as f32)).child(portrait))
                    .child(text),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        l: &Line,
        n: usize,
        it: &Item,
        m: &Metrics,
        seg: &dyn Fn(&Seg, &mut usize) -> AnyElement,
        color_of: &dyn Fn(&Seg) -> Hsla,
        letter: &mut usize,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(companion_state::Block::Code { language, text }) = &l.code {
            // Lines wrap (and the block scrolls when they need more room than it has); each is selectable,
            // and Copy takes the whole block.
            let copy_text = text.clone();
            let key = format!("{}#{n}", it.id);
            return div()
                .h(px(l.h as f32))
                .w_full()
                .py(px(4.))
                .child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .bg(hex(colors::WELL))
                        .border_1()
                        .border_color(hex(colors::DARK))
                        .p(px(8.))
                        .overflow_hidden()
                        .font_family("Menlo")
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .text_color(hex(colors::CODE))
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .justify_between()
                                .text_color(hex(colors::DIM))
                                .child(if language.is_empty() { "code".to_string() } else { language.clone() })
                                .child(
                                    div()
                                        .id(SharedString::from(format!("code-copy-{key}")))
                                        .tab_index(0)
                                        .role(gpui::Role::Button)
                                        .aria_label("Copy code")
                                        .px(px(6.))
                                        .cursor_pointer()
                                        .hover(|d| d.text_color(hex(colors::LIGHT)))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(_cx.listener(move |v, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                                            v.notice = Some(("Copied".into(), Instant::now()));
                                            cx.notify();
                                        }))
                                        .child("Copy"),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("code-body-{key}")))
                                .tab_index(0)
                                .overflow_x_scroll()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .children(text.lines().enumerate().map(|(k, t)| {
                                    let piece = Piece { s: t.to_string(), color: hex(colors::CODE).into(), underline: false, link: None };
                                    div().whitespace_nowrap().child(self.text_line(format!("{key}#code{k}"), vec![piece], "Menlo", _cx))
                                })),
                        ),
                )
                .into_any_element();
        }
        if l.files.is_some() {
            let refs = self.refs.get(&it.id).cloned().unwrap_or_default();
            let cwd = self.core.read(_cx).terminal(&self.terminal).map(|t| t.cwd.clone()).unwrap_or_default();
            let more = refs.len().saturating_sub(3);
            return div()
                .h(px(l.h as f32))
                .flex()
                .flex_col()
                .font_family(UI_FONT)
                .text_size(px(12.))
                // The layout gives the list 24 px a line, the heading included (not the reply's line height).
                .line_height(px(24.))
                .text_color(hex(colors::LINK))
                .child(div().h(px(24.)).text_color(hex(colors::DIM)).child("Files"))
                .children(refs.iter().take(3).enumerate().map(|(i, r)| {
                    let (open, reveal) = (r.label.clone(), r.label.clone());
                    // Resolved as `companion-examine` does: `~/`, absolute, or against the session's folder.
                    let path = if let Some(rest) = r.path.strip_prefix("~/") {
                        std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest)
                    } else {
                        std::path::Path::new(&cwd).join(&r.path)
                    };
                    let row = div().h(px(24.)).flex().items_center().gap(px(10.));
                    // Only a path known in full is checked here; otherwise the helper, which knows the
                    // session's folder, decides when it is clicked.
                    if path.is_absolute() && !path.exists() {
                        // Not written yet (an agent often names a file it is waiting for): no opening, but its
                        // folder, or the nearest one there is, opens in Finder.
                        let folder = path.ancestors().skip(1).find(|d| d.is_dir()).map(|d| d.to_string_lossy().to_string());
                        return row
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(hex(colors::DIM))
                                    // A bare name is only looked for in the session's folder: it may well be elsewhere.
                                    .child(format!(
                                        "↗ {} · {}",
                                        r.label,
                                        if r.path.contains('/') { "not there yet" } else { "not found here" }
                                    )),
                            )
                            .children(folder.map(|f| {
                                div()
                                    .id(SharedString::from(format!("file-folder-{}-{i}", it.id)))
                                    .flex_none()
                                    .text_color(hex(colors::DIM))
                                    .cursor_pointer()
                                    .hover(|d| d.text_color(hex(colors::LINK)))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(move |_, _, cx| {
                                        if let Some(url) = companion_chat::links::resolve(&f) {
                                            crate::open_link(&url, cx);
                                        }
                                    })
                                    .child("Open folder")
                            }));
                    }
                    row.child(
                        div()
                            .id(SharedString::from(format!("file-open-{}-{i}", it.id)))
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(|d| d.underline())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(_cx.listener(move |v, _, _, cx| v.examine(&open, "open", cx)))
                            .child(format!("↗ {}", r.label)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("file-reveal-{}-{i}", it.id)))
                            .flex_none()
                            .text_color(hex(colors::DIM))
                            .cursor_pointer()
                            .hover(|d| d.text_color(hex(colors::LINK)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(_cx.listener(move |v, _, _, cx| v.examine(&reveal, "reveal", cx)))
                            .child("Finder"),
                    )
                }))
                .children((more > 0).then(|| div().text_color(hex(colors::DIM)).child(format!("+{more} more"))))
                .into_any_element();
        }
        if let Some(cells) = &l.cells {
            let mut row = div().h(px(l.h as f32)).flex().items_center();
            if l.header == Some(true) {
                row = row.border_b_1().border_color(hex(colors::DARK));
            }
            for c in cells {
                row = row.child(
                    div().flex().flex_none().w(px(c.w as f32)).px(px(m.cell_pad as f32)).children(c.segs.iter().map(|g| seg(g, letter))),
                );
            }
            return row.into_any_element();
        }
        // Lines with effects keep their letters apart (they move); every other line is one run of text,
        // selectable, its links found again in the message as written.
        if l.segs.iter().any(|g| g.k.as_deref() == Some("fx")) {
            return div()
                .h(px(l.h as f32))
                .pl(px(l.indent as f32))
                .flex()
                .children(l.segs.iter().map(|g| seg(g, letter)).collect::<Vec<_>>())
                .into_any_element();
        }
        let raw = it.raw.clone().unwrap_or_else(|| it.text.clone());
        let pieces = l
            .segs
            .iter()
            .map(|g| {
                let link = (g.k.as_deref() == Some("link"))
                    .then(|| companion_chat::links::link_target(&g.s, &raw).and_then(|t| companion_chat::links::resolve(&t)))
                    .flatten();
                Piece { s: g.s.clone(), color: color_of(g), underline: g.k.as_deref() == Some("link"), link }
            })
            .collect();
        let family = m.family.clone();
        div()
            .h(px(l.h as f32))
            .pl(px(l.indent as f32))
            .flex()
            .whitespace_nowrap() // already wrapped by the layout
            .child(self.text_line(format!("{}#{n}", it.id), pieces, &family, _cx))
            .into_any_element()
    }

    fn live_portrait(&self, cid: &str, ch: &Character, face: Face, side: f32, animate: bool) -> AnyElement {
        let state = face_word(face);
        let overlay = if animate && self.talking_until > now_ms() && ch.has_frame("talk") {
            Some(if self.mouth_open { "talk" } else { "idle" })
        } else if animate && face == Face::Idle && self.blink_until.is_some() && ch.has_frame("blink") {
            Some("blink")
        } else {
            None
        };
        let mut el = div().relative().w(px(side)).h(px(side)).child(portrait(&self.repo, cid, state, side, false));
        if let Some(o) = overlay {
            el = el.child(div().absolute().top_0().left_0().child(portrait(&self.repo, cid, o, side, false)));
        }
        if animate && face == Face::Working {
            let size = (side * 0.12).clamp(12.0, 22.0);
            let t = (self.tick_n as f32) * defaults::TICK_MS as f32;
            el = el.child(div().absolute().left(px(3.)).top(px(3.)).children((0..3).map(|i| {
                let period = 850.0 + i as f32 * 180.0;
                let phase = (t % period) / period;
                let bob = (phase * std::f32::consts::TAU).sin() * 2.5;
                div().absolute().left_0().top(px(i as f32 * size + bob)).text_size(px(size)).text_color(parse_hex(&ch.plate)).child("♥")
            })));
        }
        el.into_any_element()
    }

    fn current_face(&self, cx: &App) -> Face {
        portrait_state(FaceInputs {
            word: self.status_word(cx).as_deref(),
            report: None,
            agent: None,
            file_status: self.file_status,
            typing: false,
            linger: self.done_until > now_ms(),
            asking: self.asking(),
        })
    }

    fn bordered_portrait(&self, cid: &str, ch: &Character, face: Face, side: f32, live: bool) -> AnyElement {
        div()
            .flex_none()
            .size(px(side))
            .border_1()
            .border_color(hex(0x675e75))
            .overflow_hidden()
            .child(self.live_portrait(cid, ch, face, side - 2., live && self.watched && !self.reduced_motion))
            .into_any_element()
    }

    fn ask_panel(&self, cid: &str, ch: &Character, m: &Metrics, frame: Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ask = self.ask.as_ref().filter(|a| !self.answered.contains_key(&a.id))?.clone();
        let plate = parse_hex(&ch.plate);
        let btn = |id: &str, label: &str, strong: bool| {
            div()
                .id(SharedString::from(id.to_string()))
                .px(px(12.))
                .py(px(4.))
                .border_2()
                .border_color(if strong { plate } else { hex(colors::DARK) })
                .bg(if strong { plate } else { hex(colors::FILL) })
                .text_color(hex(if strong { 0xffffff } else { colors::LIGHT }))
                .hover(|s| s.border_color(hex(colors::LIGHT)))
                .cursor_pointer()
                .child(label.to_string())
        };
        let mut body = div().flex().flex_col().gap(px(6.)).p(px(10.)).text_size(px(16.)).line_height(px(24.));
        if let Some(questions) = ask.questions.clone().filter(|q| !q.is_empty()) {
            let page = if self.choice.id == ask.id { self.choice.page.min(questions.len() - 1) } else { 0 };
            let picked = if self.choice.id == ask.id { self.choice.picked.clone() } else { vec![] };
            let q = &questions[page];
            body = body
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .items_center()
                        .child(div().px(px(8.)).py(px(1.)).bg(plate).text_color(hex(0xffffff)).child(ch.name.clone()))
                        .child(div().text_color(hex(colors::TEXT)).child(if questions.len() > 1 {
                            format!("asks ({}/{}):", page + 1, questions.len())
                        } else {
                            "asks:".into()
                        })),
                )
                .child(div().text_color(hex(colors::CODE)).child(q.question.clone()));
            for (i, o) in q.options.iter().enumerate() {
                let on = picked.contains(&i);
                let multi = q.multi_select == Some(true);
                let id = ask.id.clone();
                body = body.child(
                    btn(
                        &format!("opt-{i}"),
                        &format!(
                            "{} {}{}",
                            if on { "◆" } else { "◇" },
                            o.label,
                            o.description.as_ref().map(|d| format!(" — {d}")).unwrap_or_default()
                        ),
                        on,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if v.choice.id != id {
                            v.choice = Choice { id: id.clone(), ..Default::default() };
                        }
                        if multi {
                            if let Some(p) = v.choice.picked.iter().position(|x| *x == i) {
                                v.choice.picked.remove(p);
                            } else {
                                v.choice.picked.push(i);
                            }
                        } else {
                            v.choice.picked = vec![i];
                        }
                        cx.notify();
                    })),
                );
            }
            let id = ask.id.clone();
            let qs = questions.clone();
            body = body.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .pt(px(4.))
                    .child(btn("ask-confirm", if page + 1 == questions.len() { "Answer" } else { "Next" }, true).on_click(cx.listener(
                        move |v, _, _, cx| {
                            if v.choice.id != id || v.choice.picked.is_empty() {
                                return;
                            }
                            let q = &qs[v.choice.page.min(qs.len() - 1)];
                            let value = v.choice.picked.iter().map(|&i| q.options[i].label.clone()).collect::<Vec<_>>().join(", ");
                            v.choice.answers.insert(q.question.clone(), value);
                            if v.choice.page + 1 >= qs.len() {
                                let answers = std::mem::take(&mut v.choice.answers);
                                v.answer(Answer::Answers { answers }, cx);
                            } else {
                                v.choice.page += 1;
                                v.choice.picked.clear();
                                cx.notify();
                            }
                        },
                    )))
                    .child(
                        btn("ask-terminal", "Answer in terminal", false)
                            .on_click(cx.listener(|v, _, _, cx| v.answer(Answer::terminal(), cx))),
                    ),
            );
        } else {
            let verb = match ask.tool.as_str() {
                "Bash" => "run".to_string(),
                "Edit" | "MultiEdit" => "edit".into(),
                "Write" => "write".into(),
                "Read" => "read".into(),
                "WebFetch" => "fetch".into(),
                "WebSearch" => "search for".into(),
                t => format!("use {t} on"),
            };
            body = body
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .items_center()
                        .child(div().px(px(8.)).py(px(1.)).bg(plate).text_color(hex(0xffffff)).child(ch.name.clone()))
                        .child(div().text_color(hex(colors::TEXT)).child(format!("needs your OK to {verb}:"))),
                )
                .child(div().text_color(hex(colors::CODE)).child(if ask.summary.is_empty() {
                    ask.tool.clone()
                } else {
                    ask.summary.clone()
                }))
                .children(ask.detail.clone().map(|d| {
                    div()
                        .max_h(px(24. * 6.))
                        .overflow_hidden()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(hex(colors::DIM))
                        .child(d)
                }))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .pt(px(4.))
                        .child(btn("ask-allow", "Allow", true).on_click(cx.listener(|v, _, _, cx| v.answer(Answer::allow(), cx))))
                        .children(ask.can_always.then(|| {
                            btn("ask-always", "Always allow", false).on_click(cx.listener(|v, _, _, cx| v.answer(Answer::always(), cx)))
                        }))
                        .child(btn("ask-deny", "Deny", false).on_click(cx.listener(|v, _, _, cx| v.answer(Answer::deny(), cx))))
                        .child(
                            btn("ask-terminal", "Answer in terminal", false)
                                .on_click(cx.listener(|v, _, _, cx| v.answer(Answer::terminal(), cx))),
                        ),
                );
        }
        let face = portrait(&self.repo, cid, "blocked", m.small_side as f32, true);
        Some(
            div()
                .id("ask")
                .flex_none()
                .w_full()
                .flex()
                .justify_center()
                .font_family(UI_FONT)
                .child(
                    div()
                        .w(px(m.column_w as f32))
                        .flex()
                        .gap(px(8.))
                        .items_start()
                        .child(div().flex_1().child(pixel_frame(body, Frame { light: plate, ..frame })))
                        .child(div().flex_none().w(px(m.small_box as f32)).h(px(m.small_box as f32)).child(pixel_frame(
                            div().flex().size_full().items_center().justify_center().bg(hex(colors::WELL)).child(face),
                            frame,
                        ))),
                )
                .into_any_element(),
        )
    }

    fn input_row(&self, ch: &Character, alive: bool, cx: &mut Context<Self>) -> AnyElement {
        let blocked = alive && self.status_word(cx).as_deref() == Some("blocked") && !self.asking();
        let note = if !alive {
            Some("The session has ended.".to_string())
        } else if blocked {
            Some(format!("{} needs you in their terminal.", ch.name))
        } else {
            self.error.clone()
        };
        let slash = self.slash_options(cx);
        let small = |t: String| div().text_size(px(12.)).text_color(hex(colors::DIM)).child(t);
        let mut col = div().w_full().min_w_0().flex_none().flex().flex_col().gap(px(4.)).font_family(UI_FONT);
        if !self.attachments.is_empty() {
            col = col.child(div().flex().flex_wrap().gap(px(8.)).children(self.attachments.iter().enumerate().map(|(i, a)| {
                div().flex().flex_col().gap(px(2.)).child(img(PathBuf::from(&a.path)).size(px(96.))).child(
                    div()
                        .id(SharedString::from(format!("rm-img-{i}")))
                        .text_size(px(12.))
                        .text_color(hex(colors::LIGHT))
                        .cursor_pointer()
                        .child(format!("Image {} · Remove", i + 1))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if !v.sending && i < v.attachments.len() {
                                let removed = v.attachments.remove(i);
                                let path = PathBuf::from(removed.path);
                                let cache = companion_state::waifu_home().join("attachments/companion");
                                if path.parent() == Some(cache.as_path()) {
                                    let _ = std::fs::remove_file(path);
                                }
                            }
                            cx.notify();
                        })),
                )
            })));
        }
        if !slash.is_empty() {
            let sel = self.slash_index.min(slash.len() - 1);
            col = col.child(div().flex().flex_col().border_1().border_color(parse_hex(&ch.plate)).bg(hex(colors::FILL)).children(
                slash.iter().take(8).enumerate().map(|(i, s)| {
                    div()
                        .flex()
                        .gap(px(10.))
                        .px(px(8.))
                        .py(px(2.))
                        .text_size(px(13.))
                        .when(i == sel, |d| d.bg(hex(colors::DARK)))
                        .child(div().text_color(hex(colors::TEXT)).child(s.command.clone()))
                        .child(div().text_color(hex(colors::DIM)).child(s.description.clone()))
                }),
            ));
        }
        if let Some(cmd) = self.slash_command.clone().filter(|_| alive) {
            col = col.child(
                div().flex().gap(px(8.)).items_center().child(small(format!("{cmd} sent to the waifu's terminal above."))).child(
                    div()
                        .id("back-to-chat")
                        .px(px(8.))
                        .py(px(3.))
                        .border_1()
                        .border_color(parse_hex(&ch.plate))
                        .text_size(px(12.))
                        .text_color(hex(colors::LIGHT))
                        .cursor_pointer()
                        .child("Back to chat")
                        .on_click(cx.listener(|v, _, window, cx| v.back_to_chat(window, cx))),
                ),
            );
        }
        if self.interrupting {
            col = col.child(small("Interrupting…".into()));
        }
        if let Some((n, _)) = &self.notice {
            col = col.child(small(n.clone()));
        }
        if let Some(n) = note {
            col = col.child(small(n));
        }
        col.child(
            div()
                .w_full()
                .min_w_0()
                .min_h(px(INPUT_H))
                .max_h(px(180.))
                .border_2()
                .border_color(if blocked { parse_hex(&ch.plate) } else { hex(colors::DARK) })
                .bg(hex(colors::FILL))
                .text_color(hex(colors::TEXT))
                .text_size(px(16.))
                .on_action(cx.listener(|v, _: &crate::ChatHistoryUp, window, cx| v.on_arrow(-1, false, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatHistoryDown, window, cx| v.on_arrow(1, false, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatRecallUp, window, cx| v.on_arrow(-1, true, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatRecallDown, window, cx| v.on_arrow(1, true, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatComplete, window, cx| v.on_complete(window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatStop, window, cx| {
                    if v.composing(window, cx) || !v.escape(cx) {
                        cx.propagate();
                    }
                }))
                .on_action(cx.listener(|v, _: &crate::ChatPaste, _, cx| v.on_paste(cx)))
                .child(Textarea::new(&self.input).appearance(false)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .items_center()
                .child(presentation::control("chat-attach", "Attach").on_click(cx.listener(|v, _, _, cx| v.pick_images(cx))))
                .child(presentation::control("term-toggle", "Terminal").on_click(cx.listener(|v, _, _, cx| {
                    v.auto_opened = false;
                    v.set_terminal(!v.term_open, cx);
                })))
                .child(div().flex_1())
                .child(
                    if self.status_word(cx).as_deref() == Some("working") || (self.waiting.is_some() && !self.sending) || self.interrupting
                    {
                        presentation::control("chat-stop", if self.interrupting { "Stopping…" } else { "Stop" })
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.escape(cx);
                            }))
                            .into_any_element()
                    } else {
                        presentation::control("chat-send", if self.sending { "Sending…" } else { "Send" })
                            .when(!alive || self.sending, |d| d.opacity(0.5))
                            .on_click(cx.listener(|v, _, w, cx| v.on_enter(w, cx)))
                            .into_any_element()
                    },
                ),
        )
        .into_any_element()
    }
}

impl ChatView {
    pub(crate) fn saved_session(&self, spawn: &str, cx: &App) -> companion_state::workspace_view::SavedSession {
        let input = self.input.read(cx);
        let selection = input.selected_range();
        companion_state::workspace_view::SavedSession {
            terminal: self.terminal.clone(),
            spawn: spawn.into(),
            draft: self.draft(cx),
            selection: Some(companion_state::workspace_view::SavedSelection {
                start: selection.start,
                end: selection.end,
                reversed: input.is_selection_reversed(),
            }),
            attachments: self.attachments.clone(),
            terminal_open: self.term_open,
        }
    }
    pub(crate) fn restore_session(
        &mut self,
        saved: &companion_state::workspace_view::SavedSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_draft(&saved.draft, window, cx);
        self.input.update(cx, |s, cx| {
            if let Some(selection) = &saved.selection {
                s.set_selected_range_with_direction(selection.start..selection.end, selection.reversed, cx);
            } else {
                let end = saved.draft.len();
                s.set_selected_range(end..end, cx);
            }
        });
        self.attachments = saved.attachments.iter().filter(|a| std::path::Path::new(&a.path).is_file()).take(4).cloned().collect();
        self.set_terminal(saved.terminal_open, cx);
        cx.notify();
    }

    /// For the self-test: type into the field.
    pub fn set_draft_for_test(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_draft(text, window, cx);
    }
    /// Puts the keyboard focus in the message field, as a click there would (the field's handle is the one
    /// its "Input" key context hangs on; `focus` is not tracked by any element).
    pub fn focus_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.focus(window, cx));
    }
    pub fn send_for_test(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send(window, cx);
    }
    pub fn open_terminal_for_test(&mut self, cx: &mut Context<Self>) {
        self.set_terminal(true, cx);
    }
    pub fn terminal_view(&self) -> Option<Entity<TerminalView>> {
        self.term.clone()
    }
    pub fn answer_for_test(&mut self, kind: Answer, cx: &mut Context<Self>) {
        self.answer(kind, cx);
    }
    pub fn debug_state(&self) -> String {
        let n = self.render_times.len().max(1) as f64;
        let avg = self.render_times.iter().map(|d| d.as_secs_f64() * 1000.0).sum::<f64>() / n;
        let max = self.render_times.iter().map(|d| d.as_secs_f64() * 1000.0).fold(0.0, f64::max);
        format!(
            "key_titles={:?} width={:.0} at_bottom={} renders={} avg_render_ms={avg:.2} max_render_ms={max:.2} term_open={} auto_opened={} items={} pending={} typing={:?} revealed={} face_inputs=(file={:?} linger={}) ask={:?} error={:?} rows={} visible_rows={} sender_faces={}/{} vitals={:?}",
            self.key_titles,
            self.size.0,
            self.at_bottom(),
            self.render_times.len(),
            self.term_open,
            self.auto_opened,
            self.items.len(),
            self.pending.len(),
            self.typing_id,
            if self.revealed == usize::MAX { 0 } else { self.revealed },
            self.file_status,
            self.done_until > now_ms(),
            self.ask.as_ref().map(|a| &a.id),
            self.error,
            self.rows.as_ref().map_or(0, |r| r.1.len()),
            self.visible_rows,
            self.sender_faces.0,
            self.sender_faces.1,
            companion_state::vitals::Resources::read(self.vitals.as_ref(), now_ms())
        )
    }

    /// Verify copying still reaches the unmounted history; restore the user's selection afterwards.
    pub fn check_history_selection_for_test(&mut self) -> bool {
        let (Some((first, _)), Some((last, text))) = (self.selection_lines.first(), self.selection_lines.last()) else { return true };
        let previous = self.sel.replace(((first.clone(), 0), (last.clone(), text.len())));
        let copied = self.selected_text().unwrap_or_default();
        self.sel = previous;
        copied
            == self
                .selection_lines
                .iter()
                .filter(|(_, text)| !text.is_empty())
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
    }
}

/// The id of a message of yours that is still on its way: this and its place in the queue.
const PENDING: &str = "pending-";

/// Whether the row is a message of yours that is still on its way.
fn is_pending(r: &Row) -> bool {
    r.item.starts_with(PENDING)
}

/// Such a row's place in the queue of unsent messages, if its id says one.
fn pending_index(r: &Row) -> Option<usize> {
    r.item.strip_prefix(PENDING)?.parse().ok()
}

/// A row's box: as wide as the chat, as tall as the row was laid out.
fn column(r: &Row, inner: gpui::Div) -> gpui::Div {
    div().w_full().flex_none().flex().justify_start().h(px(r.height as f32)).child(inner)
}

/// How large the sender's face beside a relayed message is: the bubble may be as wide as `you_width`
/// allows (plus its padding), and the face goes beside it only where the column has room for both.
fn sender_face(side: f64, column_w: f64, you_width: f64) -> Option<f64> {
    let face = if side > 100. { 96. } else { 36. };
    (column_w >= you_width + 28. + 8. + face).then_some(face)
}

#[cfg(test)]
mod sender_face_tests {
    use super::sender_face;

    #[test]
    fn a_senders_face_goes_beside_the_bubble_only_where_both_fit() {
        // A wide chat: the column is 880 at most and the bubble 82 % of it.
        assert_eq!(sender_face(132., 880., 880. * 0.82 - 28.), Some(96.));
        assert_eq!(sender_face(132., 700., 700. * 0.82 - 28.), Some(96.));
        // A narrow one has a small face, and none once the bubble takes the column.
        assert_eq!(sender_face(36., 560., 560. * 0.90 - 28.), Some(36.));
        assert_eq!(sender_face(36., 300., 300. * 0.90 - 28.), None);
    }
}

/// A separator between days: its label between two rules.
fn row_separator(r: &Row, m: &Metrics) -> AnyElement {
    column(
        r,
        div()
            .w(px(m.column_w as f32))
            .flex()
            .items_center()
            .gap(px(10.))
            .justify_center()
            .text_size(px(12.))
            .text_color(hex(colors::OFF))
            .font_family(UI_FONT)
            .child(r.label.clone().unwrap_or_default()),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bug: the list was put back on its last line while within 48 px of it, so the first
    /// 48 px of a scroll up did nothing and the list then jumped.
    #[test]
    fn a_reader_who_starts_to_scroll_up_has_left_the_bottom() {
        let mut reader = Reader::default();
        reader.settle(true);
        assert!(!reader.away, "resting at the bottom");
        // The smallest step of a trackpad, the list still near its last line.
        reader.scrolled(0.5);
        reader.settle(true);
        assert!(reader.away);
        // Drawing again near the bottom does not bring the reader back.
        reader.settle(true);
        assert!(reader.away);
    }

    #[test]
    fn a_reader_is_back_only_after_scrolling_down_to_the_bottom() {
        let mut reader = Reader::default();
        reader.scrolled(200.);
        // Down a little, far from the end: still reading back.
        reader.scrolled(-20.);
        reader.settle(false);
        assert!(reader.away);
        // The list coming near the end by itself (nothing scrolled) changes nothing.
        reader.settle(true);
        assert!(reader.away);
        reader.scrolled(-180.);
        reader.settle(true);
        assert!(!reader.away);
        // Down and then up again before a draw: the last movement decides.
        reader.scrolled(-5.);
        reader.scrolled(5.);
        reader.settle(true);
        assert!(reader.away);
    }
}
