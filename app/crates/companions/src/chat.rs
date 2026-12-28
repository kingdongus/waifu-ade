//! One companion's chat: dialogue boxes with portraits, typewriter and text
//! effects, your prompts, permission asks, and the input field. Layout and rules are
//! in `companion_chat`; `chat/` has the rows, the composer and the rest of the view.

use crate::core::Core;
use crate::terminal::TerminalView;
use crate::ui::hex;
use companion_chat::extras::{Character, FileRef, Roster, file_references};
use companion_chat::layout::{self, ChatItem, Grid, Row};
use companion_chat::links::ChatLink;
use companion_chat::portrait::{Indicator, Waiting};
use companion_chat::{defaults, text};
use companion_state::{AskRecord, Face, ImageAttachment, Item, ItemKind, Part, StateDir, Vitals};
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, Font, Hsla, MouseButton, ScrollHandle, SharedString, Task, Window, div, font, img, px};
use gpui_component::input::{InputEvent, TextareaState};
use rows::{PENDING, sender_face};
use scroll::Reader;
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(crate) use crate::tokens::UI_FONT;
const INPUT_H: f32 = 60.0;
mod ask;
mod composer;
mod effects;
mod frame;
mod persistent;
mod presentation;
mod rows;
mod scroll;
mod selection;
mod session;
pub(crate) mod telegram;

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

/// How soon after a send a prompt in other words must be recorded to stand for it: a harness records what it is
/// given at once.
const REWORDED_WITHIN_MS: u64 = 10_000;

/// Each transcript prompt acknowledges at most one send. After an interrupt Claude can leave
/// the previous prompt in its input, so the next paste is recorded with that exact prefix.
fn acknowledge_prompts(pending: &mut Vec<Pending>, items: &[Item]) {
    if pending.is_empty() {
        return;
    }
    let mut previous: Option<&Item> = None;
    for (at, item) in items.iter().enumerate().filter(|(_, item)| item.kind == ItemKind::You) {
        if item.sender.is_none() {
            let restored = previous
                .filter(|prev| item.agent == "claude" && prev.spawn == item.spawn && prev.sender.is_none())
                .and_then(|prev| item.text.strip_prefix(prev.text.as_str()));
            let eligible = |p: &Pending| !p.known.contains(&item.id) && item.ts.saturating_add(2000) >= p.ts;
            // Last, a prompt that ends with the message on lines of its own: a harness can submit it together
            // with text that was still in its input. "please move on" does not end with the line "move on".
            let holds = |p: &Pending| {
                let text = p.text.trim();
                !text.is_empty()
                    && item.text.trim_end().strip_suffix(text).is_some_and(|before| before.is_empty() || before.ends_with('\n'))
            };
            let index = pending
                .iter()
                .position(|p| eligible(p) && p.text == item.text)
                .or_else(|| pending.iter().position(|p| eligible(p) && Some(p.text.as_str()) == restored))
                .or_else(|| pending.iter().position(|p| eligible(p) && holds(p)))
                // Last, a prompt in other words than were sent (a harness that wraps an answer to its question,
                // keys typed into its input as well), recorded as the send went out and answered since: it stands
                // for the oldest send waiting whose own words do not come later. Without this a bubble whose words
                // never come back stays for good. Something typed in the terminal a while later does not stand in.
                .or_else(|| {
                    let later = &items[at + 1..];
                    let answered = later.iter().any(|i| i.kind == ItemKind::Say);
                    let comes_later = |p: &Pending| later.iter().any(|i| i.kind == ItemKind::You && i.sender.is_none() && i.text == p.text);
                    let at_send = |p: &Pending| item.ts <= p.ts.saturating_add(REWORDED_WITHIN_MS);
                    answered.then(|| pending.iter().position(|p| eligible(p) && at_send(p) && !comes_later(p))).flatten()
                });
            if let Some(i) = index {
                pending.remove(i);
                if pending.is_empty() {
                    return;
                }
                for p in &mut *pending {
                    p.known.insert(item.id.clone());
                }
            }
        }
        previous = Some(item);
    }
}

/// A message that waits for its turn.
/// A queued message, as it is saved with the chat's draft.
type Queued = companion_state::workspace_view::QueuedMessage;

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
    links: Vec<(Range<usize>, ChatLink)>,
}

/// A place in the chat's text: a drawn line's key and a byte offset in it.
type Spot = (String, usize);

/// One piece of a selectable line: its text, colour, underline, and the link it opens.
struct Piece {
    s: String,
    color: Hsla,
    underline: bool,
    link: Option<ChatLink>,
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
    /// Lock (true) or unlock her against dismissal.
    Lock(bool),
    /// Save this text of the user's as a snippet: the Workshop's form opens with it.
    SaveSnippet(String),
    /// The queue has messages waiting (true), or none (false): while it has some, the app keeps this chat,
    /// also when it is closed, so that they are sent.
    Queue(bool),
    Dismiss,
    /// "Pause until tomorrow" for this waifu's routines (true), or its undoing (false).
    PauseRoutines(bool),
}

/// What a chat's header says of its waifu's routines: the next run, and whether they are paused.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RoutineLine {
    pub text: String,
    pub paused: bool,
}
impl gpui::EventEmitter<ChatEvent> for ChatView {}

/// The height of the strip under a minimized Ubermode chat's bar that its droplets fall through.
pub(crate) const MINIMIZED_DRIPS: f32 = 22.;
/// The red of an Ubermode chat's edge: its toggle, and its bar when it is minimized.
pub(crate) const UBER_EDGE: u32 = 0xc7687d;

/// How long after "Answer in terminal" the terminal is kept open without her state saying that she waits there.
const TERMINAL_ASKED_MS: u64 = 10_000;

/// Where a chat wants the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WantFocus {
    /// In her terminal, which the user opened to type in.
    Terminal,
    /// Back in the message field, when the terminal that just folded had it.
    InputAfterTerminal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatPlacement {
    Floating,
    Tab,
    SpawnedBesideParent,
}

pub struct ChatView {
    pub key_titles: Vec<String>,
    pub uber: bool,
    pub reduced_motion: bool,
    pub context: String,
    placement: ChatPlacement,
    action_focus: RefCell<HashMap<String, gpui::FocusHandle>>,
    jump_message: Option<String>,
    focus_message: Option<String>,
    image_preview: Option<String>,
    draft_scope: Option<(String, String)>,
    draft_saved: Option<String>,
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
    /// What went wrong, with a status file that says `error`.
    file_failure: Option<companion_state::Failure>,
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
    /// A snippet was just written into the field: Tab goes from blank to blank, and the first Enter with a
    /// blank left says so (the second sends it as it is).
    snippet_open: bool,
    snippet_warned: bool,
    sending: bool,
    persistent: persistent::Persistent,
    interrupting: bool,
    /// Messages written while she works, oldest first: each is sent when she is at rest again.
    queue: Vec<Queued>,
    /// The queue's length and whether it is paused as last saved: any change to the queue changes one of
    /// them, and is saved on the next tick.
    queue_saved: (usize, bool),
    /// What the app was last told: this chat has messages waiting or one on its way, so keep it.
    queue_held: bool,
    /// The session the queued messages were written for: they are not sent to another one by themselves.
    queue_spawn: Option<String>,
    /// The user stopped her: what is queued waits for the user to send something or to resume it.
    queue_paused: bool,
    /// The waifu's routines, as the header says them.
    routine_line: Option<RoutineLine>,
    /// Telegram prompts sent to the terminal, each until its turn ends; kept in memory only.
    pub(crate) mobile_mail: telegram::Mailboxes,
    telegram_watches: Vec<telegram::Watch>,
    /// The prompt last sent to her, by hand or from the queue: when, and whether her turn for it was
    /// seen to start. The queue's own record: `waiting` is the row's, and a reply of the turn before
    /// can clear that one early.
    last_sent: Option<(u64, bool)>,
    pub(crate) error: Option<String>,
    focus_id: Option<String>,
    notice: Option<(String, Instant)>,
    /// The code block whose Copy was last pressed, and when: its button says "Copied" for a moment.
    copied_code: Option<(String, Instant)>,

    scroll: ScrollHandle,
    /// The axis of the scroll gesture over a code block: a sideways one stays in the block instead of also moving
    /// the chat up or down.
    code_gesture: std::rc::Rc<std::cell::RefCell<gpui::OngoingScroll>>,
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
    /// The frame last drawn showed something that moves by itself (the emitter round a working waifu's
    /// portrait): the clock then asks for the next frame.
    moving: std::cell::Cell<bool>,
    /// The busy row's emitter: the tick time last drawn, and how far round it has gone. Its pace changes
    /// with the row's stage, so it moves on by the time since, and does not jump when a stage begins.
    emitter: std::cell::Cell<(f64, f64)>,
    /// The row that says a reply is due is in the list: it is the newest row then.
    indicator_shown: bool,
    /// How far the busy row under the chat has escalated, while it shows ([`companion_chat::busy`]).
    indicator_step: Option<usize>,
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
    /// Where the keyboard should go at the next drawing: asked for where there is no window at hand.
    want_focus: Option<WantFocus>,
    /// "Answer in terminal" was chosen at this time: for a little while the terminal stays open whatever her
    /// reported state, which takes a moment to say that she waits there.
    terminal_asked_ms: u64,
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
            placement: ChatPlacement::Floating,
            action_focus: RefCell::new(HashMap::new()),
            jump_message: None,
            focus_message: None,
            image_preview: None,
            draft_scope: None,
            draft_saved: None,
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
            file_failure: None,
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
            snippet_open: false,
            snippet_warned: false,
            slash_index: 0,
            sending: false,
            persistent: Default::default(),
            interrupting: false,
            queue: vec![],
            queue_saved: (0, false),
            queue_held: false,
            queue_spawn: None,
            queue_paused: false,
            routine_line: None,
            mobile_mail: Default::default(),
            telegram_watches: vec![],
            last_sent: None,
            error: None,
            focus_id: None,
            notice: None,
            copied_code: None,
            scroll: ScrollHandle::new(),
            code_gesture: Default::default(),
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
            moving: std::cell::Cell::new(false),
            emitter: std::cell::Cell::new((0., 0.)),
            indicator_shown: false,
            indicator_step: None,
            watched: true,
            minimized: false,
            dripping_minimized: false,
            render_times: vec![],
            last_terminal: None,
            term: None,
            term_open: false,
            auto_opened: false,
            want_focus: None,
            terminal_asked_ms: 0,
            slash_command: None,
            _tick: tick,
        }
    }

    // ---- who and what

    pub fn rebind_terminal(&mut self, terminal: &str, cx: &mut Context<Self>) {
        self.terminal = terminal.into();
        self.persistent = Default::default();
        self.term = None;
        self.term_open = false;
        self.auto_opened = false;
        self.slash_command = None;
        self.last_terminal = None;
        self.log_sig = None;
        self.loaded = false;
        self.vitals = None;
        self.ask = None;
        // What was queued was meant for the session before, and so were the turns followed for Telegram.
        for q in self.queue.drain(..) {
            if let Some(t) = q.telegram {
                self.mobile_mail.post(t.route, telegram::REPLACED);
            }
        }
        for w in self.telegram_watches.drain(..) {
            self.mobile_mail.post(w.route, telegram::ENDED);
        }
        self.queue_paused = false;
        self.last_sent = None;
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

    /// Locked against dismissal, as her terminal's labels say.
    pub(crate) fn locked(&self, cx: &App) -> bool {
        self.core.read(cx).terminal(&self.terminal).and_then(|t| t.companion()).is_some_and(|c| c.locked)
    }

    fn status_word(&self, cx: &App) -> Option<String> {
        if matches!(self.term_info(cx).2.as_deref(), Some("opencode" | "antigravity")) {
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
            self.refresh_persistent(cx);
            dirty |= self.reload(cx); // every ~240 ms
            self.flush_draft(cx);
        }
        // Queued messages go one at a time, also while the chat is out of view. That her turn began is
        // noted on every tick, with or without a queue: a later message is then not held for a turn long over.
        self.follow_queue_session(cx);
        self.follow_telegram(cx);
        self.advance_queue(cx);
        self.save_queue(cx);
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
            dirty |= self.moving.get();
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
        if self.copied_code.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(2)) {
            self.copied_code = None;
            dirty = true;
        }
        if self.watched {
            // Rows and text that change with time alone, also when nothing moves: the busy row once the waifu
            // has been quiet a while and each time it escalates, and the queue's "working for 4 min".
            let working = self.rest_word(cx).as_deref() == Some("working");
            let quiet = self.items.last().is_some_and(|i| now_ms().saturating_sub(i.ts) >= companion_chat::portrait::STILL_WORKING_MS);
            dirty |= working && quiet && !self.indicator_shown && self.tick_n.is_multiple_of(6);
            dirty |= working && !self.queue.is_empty() && self.tick_n.is_multiple_of(250);
            dirty |= self.indicator_step.is_some() && self.tick_n.is_multiple_of(125);
        }
        if dirty {
            cx.notify();
        }
    }

    /// Opens or folds the agent's terminal.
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
    /// was opened here.
    fn follow_terminal(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = &self.term {
            let client = self.core.read(cx).client.clone();
            t.update(cx, |t, cx| t.set_client(client, cx));
        }
        if self.slash_command.is_some() {
            return;
        }
        let blocked_there = self.status_word(cx).as_deref() == Some("blocked") && !self.asking();
        let just_asked = now_ms().saturating_sub(self.terminal_asked_ms) < TERMINAL_ASKED_MS;
        if blocked_there && !self.term_open {
            self.auto_opened = true;
            self.set_terminal(true, cx);
            // Opened by itself, it does not take the keyboard from what the user is doing, unless they asked for it.
            if just_asked {
                self.want_focus = Some(WantFocus::Terminal);
            }
        } else if !blocked_there && self.auto_opened && self.term_open && !just_asked {
            self.auto_opened = false;
            self.set_terminal(false, cx);
            // Answered there: the keyboard comes back to the message field, if the terminal had it.
            self.want_focus = Some(WantFocus::InputAfterTerminal);
        }
    }

    /// Opens her terminal for the user to type in: the keyboard goes there.
    pub fn show_terminal(&mut self, cx: &mut Context<Self>) {
        self.set_terminal(true, cx);
        self.want_focus = Some(WantFocus::Terminal);
    }

    /// Moves the keyboard where it was asked to go; called while drawing, with the window at hand.
    pub(crate) fn settle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(want) = self.want_focus.take() else { return };
        let terminal = self.term.as_ref().map(|t| t.read(cx).focus.clone());
        match want {
            WantFocus::Terminal => {
                if let Some(f) = terminal.filter(|_| self.term_open) {
                    window.focus(&f, cx);
                }
            }
            WantFocus::InputAfterTerminal => {
                if terminal.is_some_and(|f| f.is_focused(window)) {
                    self.input.update(cx, |s, cx| s.focus(window, cx));
                }
            }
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
        let record = self.state.read_status(&self.terminal).filter(|s| Some(&s.spawn) == spawn.as_ref());
        let (status, failure) = (record.as_ref().map(|s| s.status), record.and_then(|s| s.failure));
        if status != self.file_status || failure != self.file_failure {
            self.file_status = status;
            self.file_failure = failure;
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
        items.sort_by_key(|i| i.ts);
        let before = self.items.len();
        acknowledge_prompts(&mut self.pending, &items);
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

    /// Lays out the chat, cached by what changes it.
    fn layout(&mut self, cx: &App, list_w: f64, indicator: Option<&Indicator>) -> (Rc<Vec<Row>>, Metrics) {
        let (character, ..) = self.term_info(cx);
        let _ = character;
        let (family, size, ligatures) = (UI_FONT.to_string(), crate::tokens::text::READING as f64, true);
        let key = format!(
            "{}|{}|{}|{}|{list_w:.0}|{family}|{size}|{}|{:?}",
            self.items.len(),
            self.items.last().map_or("", |i| i.id.as_str()),
            self.pending.len(),
            self.latest_id.as_deref().unwrap_or(""),
            indicator.map_or("", |i| &*i.text),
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
        // The failure row carries the harness's own words, in any script.
        if let Some(ind) = indicator {
            needed.extend(ind.text.chars());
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
            let images = item.and_then(|i| i.attachments.as_ref()).map_or(0, Vec::len);
            // A message another waifu sent has her face beside the bubble and its buttons, and is at least as tall.
            let from_waifu = outgoing && item.is_some_and(|i| self.sender_character(i).is_some());
            let face = if from_waifu { sender_face(side, column_w, you_width).unwrap_or(0.) } else { 0. };
            relayed += usize::from(from_waifu);
            sender_faces += usize::from(face > 0.);
            row.nameplate = Some(true);
            row.height = if outgoing {
                26. + (content + 20. + companion_chat::text::image_rows_height(images) + 36.).max(face)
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

    // The field binds Enter, Tab, the arrows, Esc and ⌘V itself, and GPUI resolves key bindings before any
    // element's key listener runs. So the chat's keys are actions bound in main() on the same "Input"
    // context, registered later and therefore first; a handler that has nothing to do propagates, and
    // the field's own binding takes the key after all.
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

impl ChatView {}

impl ChatView {}

impl ChatView {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corrected_send_is_acknowledged_when_claude_restores_the_interrupted_prompt() {
        let prompt = |id: &str, text: &str| -> Item {
            serde_json::from_value(serde_json::json!({
                "v": 2, "kind": "you", "id": id, "text": text, "agent": "claude", "ts": 1000
            }))
            .unwrap()
        };
        let mut pending = vec![Pending { text: "move on".into(), attachments: vec![], ts: 1000, known: HashSet::from(["first".into()]) }];
        let mut items = vec![prompt("first", "push one"), prompt("other", "please move on")];
        acknowledge_prompts(&mut pending, &items);
        assert_eq!(pending.len(), 1);
        items[1] = prompt("corrected", "push onemove on");
        acknowledge_prompts(&mut pending, &items);
        assert!(pending.is_empty());
    }

    /// A prompt recorded in other words than were sent (Codex wraps an answer to its question, keys typed in its
    /// terminal join the paste) stands for the send once the waifu has answered it; before that it may be someone else's.
    #[test]
    fn a_send_recorded_in_other_words_is_acknowledged_once_answered() {
        let item = |kind: &str, id: &str, text: &str, ts: u64| -> Item {
            serde_json::from_value(serde_json::json!({ "v": 2, "kind": kind, "id": id, "text": text, "agent": "codex", "ts": ts })).unwrap()
        };
        let pending =
            || vec![Pending { text: "I am talking mcp role".into(), attachments: vec![], ts: 5000, known: HashSet::from(["old".into()]) }];
        let prompt = item("you", "reply", "I am tI am talking mcp role", 5100);
        let mut waiting = pending();
        acknowledge_prompts(&mut waiting, &[item("you", "old", "build it", 1000), prompt.clone()]);
        assert_eq!(waiting.len(), 1, "not answered yet");
        acknowledge_prompts(&mut waiting, &[prompt.clone(), item("say", "s", "Understood.", 5200)]);
        assert!(waiting.is_empty());
        // A prompt older than the send, or one that was there when it was sent, is not its record.
        let mut waiting = pending();
        acknowledge_prompts(&mut waiting, &[item("you", "old", "build it", 1000), item("say", "s", "On it.", 1100)]);
        assert_eq!(waiting.len(), 1);
        let mut waiting = pending();
        acknowledge_prompts(&mut waiting, &[item("you", "early", "other", 2000), item("say", "s", "Yes.", 6000)]);
        assert_eq!(waiting.len(), 1);
        // Typed in the terminal a while after the send, which still sits in the harness's input: not its record.
        let mut waiting = pending();
        acknowledge_prompts(&mut waiting, &[item("you", "typed", "z", 5000 + REWORDED_WITHIN_MS + 1), item("say", "s", "Yes.", 30_000)]);
        assert_eq!(waiting.len(), 1);
        // A send whose own words come later is left for them; the other one waiting is not taken by them either.
        let two = || {
            vec![
                Pending { text: "a".into(), attachments: vec![], ts: 5000, known: HashSet::new() },
                Pending { text: "b".into(), attachments: vec![], ts: 5001, known: HashSet::new() },
            ]
        };
        let mut waiting = two();
        let log =
            [item("you", "z", "z", 5100), item("say", "s1", "Hm.", 5200), item("you", "a", "a", 5300), item("say", "s2", "Ok.", 5400)];
        acknowledge_prompts(&mut waiting, &log);
        assert_eq!(waiting.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), Vec::<&str>::new(), "z stands for b, a is a");
        let mut waiting = two();
        acknowledge_prompts(&mut waiting, &log[2..]);
        assert_eq!(waiting.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), vec!["b"], "b never arrived");
    }

    /// Claude Code can submit a message together with text still in its input: the stored prompt ends
    /// with the message, which then is no longer waiting.
    #[test]
    fn a_send_merged_with_earlier_input_is_acknowledged() {
        let prompt = |id: &str, raw: &str| -> Item {
            let item: Item = serde_json::from_value(serde_json::json!({
                "v": 2, "kind": "you", "id": id, "text": raw, "raw": raw, "agent": "claude", "ts": 1000
            }))
            .unwrap();
            companion_chat::text::display_item(item)
        };
        let link = "![Attached image](</u/.config/waifu/attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png>)";
        let note = companion_chat::text::IMAGE_NOTE;
        let message = "I can see it now.\n\nTwo files attached.";
        let pending = || vec![Pending { text: message.into(), attachments: vec![], ts: 1000, known: HashSet::new() }];
        let merged = format!(
            "\n\n<pasted_content id=\"408e\">\nleft in the input\n</pasted_content id=\"408e\">\n\n\n<pasted_content id=\"408e\">\n{message}\n\n{note}\n{link}\n</pasted_content id=\"408e\">\n"
        );
        let item = prompt("merged", &merged);
        assert_eq!(item.attachments.as_ref().map(Vec::len), Some(1), "the image is still a card");
        let mut waiting = pending();
        acknowledge_prompts(&mut waiting, &[item]);
        assert!(waiting.is_empty());
        let mut waiting = pending();
        acknowledge_prompts(&mut waiting, &[prompt("quoted", &format!("Did you mean: {message}"))]);
        assert_eq!(waiting.len(), 1, "a message quoted inside a line is someone else's");
    }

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
