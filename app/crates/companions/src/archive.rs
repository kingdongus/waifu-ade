//! The Archive: every agent session on this machine (Claude Code's transcripts and Codex's
//! rollouts), read in full. Sessions on the left, newest first, with the companion's portrait when
//! one ran it; the open session fills the rest. Typing filters the list, Enter searches inside every
//! log, and the log has its own find with next/previous.

use crate::ui::{hex, parse_hex};
use crate::{DIM, EDGE, GOLD, PANEL, TEXT};
use companion_chat::extras::Roster;
use companion_chat::time::{local_utc_offset_min, turn_label};
use companion_state::StateDir;
use companion_state::transcripts::{self, Agent, Entry, Roots, Session};
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, FocusHandle, Focusable, FollowMode, FontWeight, HighlightStyle, Hsla, ListAlignment, ListOffset,
    ListState, MouseButton, ScrollHandle, SharedString, StyledText, WeakEntity, Window, div, list, px,
};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use crate::tokens::MONO;
const SIDEBAR_W: f32 = 320.0;
const BG: u32 = 0x101415;
const SIDE_BG: u32 = 0x0d1010;
const PROMPT_BG: u32 = 0x1f2526;
const CODE_BG: u32 = 0x0b0e0e;

pub(crate) struct ArchiveView {
    roots: Roots,
    state: StateDir,
    roster: Arc<Roster>,
    repo: PathBuf,
    sessions: Vec<Session>,
    indexing: bool,
    /// Every session, or only companions'.
    all: bool,
    filter: Entity<TextareaState>,
    /// The text searched inside the logs, and the sessions holding it (None: searching).
    found: Option<(String, Option<HashSet<PathBuf>>)>,
    /// Counts searches, so only the latest one's result lands.
    searches: u64,
    open: Option<PathBuf>,
    entries: Rc<Vec<Entry>>,
    reading: bool,
    log: ListState,
    /// The log shows its last entry (kept from the list's scroll events).
    at_end: bool,
    find: Entity<TextareaState>,
    matches: Vec<usize>,
    current: usize,
    /// Tool runs shown call by call.
    expanded: Rc<HashSet<usize>>,
    /// A companion session to open once the sessions are listed (a notice from a companion no longer running).
    wanted: Option<String>,
    /// The session wanted had no log here (said in the status line until another is opened).
    missing: bool,
    /// Text marked with the mouse in the log, copied when the button comes up.
    select: crate::text_select::TextSelect,
    /// The entries and open tool groups the selection's lines were taken from.
    /// Held, so that a change to either is a new value (`make_mut` copies a shared one) and is seen.
    #[allow(clippy::type_complexity)]
    lines_for: Option<(Rc<Vec<Entry>>, Rc<HashSet<usize>>)>,
    /// When marked text was last copied: a word says so for a moment.
    copied_at: Option<std::time::Instant>,
    /// The page itself, which keeps the keyboard when none of its controls has it.
    focus: FocusHandle,
    /// The arrow keys' map: the sidebar (its two lists' buttons, then the sessions) and the log.
    nav: crate::keynav::KeyNav,
    /// The entry the keyboard is on in the log.
    cursor: Option<usize>,
    /// The tab was just brought to the front: the keyboard goes to the open session once it is listed.
    entering: bool,
    /// A control the keyboard was sent to while drawing: scrolled into view once it is drawn.
    reveal_next: Option<crate::keynav::Place>,
    sessions_scroll: ScrollHandle,
}

/// The arrow keys' columns, and the one control of the log's.
const NAV: [&str; 2] = ["side", "log"];
const LOG: &str = "log";

impl ArchiveView {
    pub(crate) fn new(state: StateDir, roster: Arc<Roster>, repo: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> ArchiveView {
        let filter = cx.new(|cx| {
            TextareaState::new(window, cx).auto_grow(1, 1).placeholder("Search sessions · ⏎ searches the logs").submit_on_enter(true)
        });
        cx.subscribe(&filter, |v, _, ev: &InputEvent, cx| match ev {
            InputEvent::PressEnter { .. } => v.search_logs(cx),
            InputEvent::Change => {
                // A changed query is not what was searched for.
                if v.found.as_ref().is_some_and(|(q, _)| *q != v.filter_text(cx)) {
                    v.found = None;
                }
                cx.notify();
            }
            _ => {}
        })
        .detach();
        let find = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 1).placeholder("Find · ⏎ next, ⇧⏎ back").submit_on_enter(true));
        cx.subscribe(&find, |v, _, ev: &InputEvent, cx| match ev {
            InputEvent::PressEnter { shift, .. } => v.step(if *shift { -1 } else { 1 }, cx),
            InputEvent::Change => v.refind(cx),
            _ => {}
        })
        .detach();
        let mut view = ArchiveView {
            roots: Roots::discover(),
            state,
            roster,
            repo,
            sessions: Vec::new(),
            indexing: true,
            all: false,
            filter,
            found: None,
            searches: 0,
            open: None,
            entries: Rc::new(Vec::new()),
            reading: false,
            log: ListState::new(0, ListAlignment::Top, px(600.)),
            at_end: true,
            find,
            matches: Vec::new(),
            current: 0,
            expanded: Rc::new(HashSet::new()),
            wanted: None,
            missing: false,
            select: Default::default(),
            lines_for: None,
            copied_at: None,
            focus: cx.focus_handle(),
            nav: Default::default(),
            cursor: None,
            entering: false,
            reveal_next: None,
            sessions_scroll: ScrollHandle::new(),
        };
        // Scrolling decides whether "Jump to bottom" shows.
        let weak = cx.entity().downgrade();
        view.log.set_scroll_handler(move |ev, _, cx| {
            let end = ev.is_following_tail || ev.visible_range.end >= ev.count;
            let _ = weak.update(cx, |v, cx| {
                if v.at_end != end {
                    v.at_end = end;
                    cx.notify();
                }
            });
        });
        view.reindex(cx);
        view
    }

    /// The log's newest entries, followed as long as the reader stays there.
    fn jump_to_end(&mut self, cx: &mut Context<Self>) {
        self.log.set_follow_mode(FollowMode::Tail);
        self.at_end = true;
        cx.notify();
    }

    /// Lists the sessions again (in the background: the first time reads whole files once).
    pub(crate) fn reindex(&mut self, cx: &mut Context<Self>) {
        self.indexing = true;
        let (roots, state) = (self.roots.clone(), self.state.clone());
        let characters: HashSet<String> = self.roster.characters.keys().cloned().collect();
        let cache = self.state.path().join("archive-index.json");
        let task = cx.background_executor().spawn(async move { transcripts::index(&roots, &state, &characters, &cache) });
        cx.spawn(async move |this, cx| {
            let sessions = task.await;
            let _ = this.update(cx, |v, cx| {
                v.sessions = sessions;
                v.indexing = false;
                let found = v.wanted.take().map(|spawn| v.show_spawn(spawn, cx));
                if v.open.is_none()
                    && let Some(first) = v.visible().first().map(|s| s.path.clone())
                {
                    v.select(first, cx);
                }
                v.missing = found == Some(false);
                cx.notify();
            });
        })
        .detach();
    }

    fn filter_text(&self, cx: &gpui::App) -> String {
        self.filter.read(cx).value().trim().to_owned()
    }

    fn name_of(&self, character: &str) -> String {
        self.roster.characters.get(character).map_or_else(|| character.to_owned(), |c| c.name.clone())
    }

    /// The sessions the list shows: the mode, then the filter (or, after Enter, what holds the text).
    fn visible(&self) -> Vec<&Session> {
        self.sessions.iter().filter(|s| self.all || s.companion.is_some()).collect()
    }

    fn shown<'a>(&'a self, cx: &gpui::App) -> Vec<&'a Session> {
        let q = self.filter_text(cx).to_lowercase();
        let hits = self.found.as_ref().and_then(|(_, hits)| hits.as_ref());
        self.visible()
            .into_iter()
            .filter(|s| {
                if let Some(hits) = hits {
                    return hits.contains(&s.path);
                }
                q.is_empty()
                    || s.title.to_lowercase().contains(&q)
                    || s.cwd.to_lowercase().contains(&q)
                    || s.companion.as_ref().is_some_and(|c| self.name_of(&c.character).to_lowercase().contains(&q))
            })
            .collect()
    }

    /// Enter in the filter: which logs hold the text, read in the background.
    fn search_logs(&mut self, cx: &mut Context<Self>) {
        let q = self.filter_text(cx);
        if q.is_empty() {
            self.found = None;
            cx.notify();
            return;
        }
        let paths: Vec<PathBuf> = self.visible().iter().map(|s| s.path.clone()).collect();
        self.found = Some((q.clone(), None));
        self.searches += 1;
        let search = self.searches;
        let query = q.clone();
        let task = cx.background_executor().spawn(async move { transcripts::files_containing(&paths, &query) });
        cx.spawn(async move |this, cx| {
            let hits = task.await;
            let _ = this.update(cx, |v, cx| {
                if v.searches == search && v.found.as_ref().is_some_and(|(searched, _)| *searched == q) {
                    v.found = Some((q, Some(hits)));
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn select(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.missing = false;
        let Some(agent) = self.sessions.iter().find(|s| s.path == path).map(|s| s.agent) else { return };
        self.open = Some(path.clone());
        self.reading = true;
        self.entries = Rc::new(Vec::new());
        self.expanded = Rc::new(HashSet::new());
        // Marked text belongs to the session it was marked in.
        self.select = Default::default();
        self.lines_for = None;
        self.cursor = None;
        self.log.reset(0);
        let task = cx.background_executor().spawn({
            let path = path.clone();
            async move { transcripts::read_session(&path, agent).unwrap_or_default() }
        });
        cx.spawn(async move |this, cx| {
            let entries = task.await;
            let _ = this.update(cx, |v, cx| {
                if v.open.as_ref() != Some(&path) {
                    return; // another session was picked meanwhile
                }
                v.reading = false;
                v.log.reset(entries.len());
                v.entries = Rc::new(entries);
                v.jump_to_end(cx); // a log opens at its end
                v.refind(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn find_text(&self, cx: &gpui::App) -> String {
        self.find.read(cx).value().trim().to_owned()
    }

    /// The entries holding the find text; the first one comes into view.
    fn refind(&mut self, cx: &mut Context<Self>) {
        // Folded as the highlight folds it (ASCII), so a counted match is a highlighted one.
        let q = self.find_text(cx).to_ascii_lowercase();
        self.matches = if q.is_empty() {
            Vec::new()
        } else {
            self.entries.iter().enumerate().filter(|(_, e)| e.haystack().to_ascii_lowercase().contains(&q)).map(|(i, _)| i).collect()
        };
        self.current = 0;
        self.reveal(cx);
        cx.notify();
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.matches.is_empty() {
            return;
        }
        let n = self.matches.len() as isize;
        self.current = (self.current as isize + delta).rem_euclid(n) as usize;
        self.reveal(cx);
        cx.notify();
    }

    /// Shows the current match, opening its tool run when the text is inside one.
    fn reveal(&mut self, _cx: &mut Context<Self>) {
        let Some(&ix) = self.matches.get(self.current) else { return };
        self.cursor = Some(ix);
        if matches!(self.entries.get(ix), Some(Entry::Tools(_))) && !self.expanded.contains(&ix) {
            Rc::make_mut(&mut self.expanded).insert(ix);
            self.log.splice(ix..ix + 1, 1);
        }
        // Following the end would pull the list straight back there.
        self.log.pause_following_tail();
        self.log.scroll_to_reveal_item(ix);
        self.at_end = ix + 1 >= self.entries.len();
    }

    fn toggle_tools(&mut self, ix: usize, cx: &mut Context<Self>) {
        let set = Rc::make_mut(&mut self.expanded);
        if !set.remove(&ix) {
            set.insert(ix);
        }
        self.log.splice(ix..ix + 1, 1);
        cx.notify();
    }

    fn set_all(&mut self, all: bool, cx: &mut Context<Self>) {
        self.all = all;
        if self.found.is_some() {
            // Found (or being found) in the other list: search this one.
            self.search_logs(cx);
        }
        cx.notify();
    }

    /// Opens the newest session of the companion session `spawn` (now, or once the sessions are listed).
    /// False when it is listed and none matches.
    pub(crate) fn show_spawn(&mut self, spawn: String, cx: &mut Context<Self>) -> bool {
        if self.indexing {
            self.wanted = Some(spawn);
            return true;
        }
        let found = self.sessions.iter().filter(|s| s.companion.as_ref().is_some_and(|c| c.spawn == spawn)).max_by_key(|s| s.updated);
        let Some(path) = found.map(|s| s.path.clone()) else { return false };
        self.select(path, cx);
        true
    }

    /// Self-test: types `q` in the filter and searches the logs for it.
    pub(crate) fn demo_search(&mut self, q: String, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.update(cx, |s, cx| s.set_value(q, window, cx));
        self.search_logs(cx);
    }

    /// Self-test: opens the n-th session listed and finds `find` in it.
    pub(crate) fn demo_pick(&mut self, pick: usize, find: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown(cx).is_empty() {
            self.all = true;
        }
        if let Some(path) = self.shown(cx).get(pick).map(|s| s.path.clone()) {
            self.select(path, cx);
        }
        if let Some(q) = find {
            self.find.update(cx, |s, cx| s.set_value(q, window, cx));
        }
    }

    pub(crate) fn debug(&self, cx: &gpui::App) -> String {
        format!(
            "archive: sessions={} companions={} shown={} open={:?} entries={} matches={} found={:?} at_end={} following={} marked={} keyboard={:?} cursor={:?}",
            self.sessions.len(),
            self.sessions.iter().filter(|s| s.companion.is_some()).count(),
            self.shown(cx).len(),
            self.open.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()),
            self.entries.len(),
            self.matches.len(),
            self.found.as_ref().map(|(q, h)| (q.clone(), h.as_ref().map(HashSet::len))),
            self.at_end,
            self.log.is_following_tail(),
            self.select.active(),
            self.nav.held(),
            self.cursor,
        )
    }

    /// The tab came to the front: the keyboard goes to the open session in the list.
    pub(crate) fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.entering = true;
        cx.notify();
    }

    /// The keyboard stops at every entry of the log but the context lines a prompt carries.
    fn stop(&self, ix: usize) -> bool {
        self.entries.get(ix).is_some_and(|e| !matches!(e, Entry::Prompt { context: true, .. }))
    }

    /// The entries that show in the log, top to bottom.
    fn on_screen(&self) -> Vec<usize> {
        let view = self.log.viewport_bounds();
        (self.log.logical_scroll_top().item_ix..self.entries.len())
            .map_while(|ix| self.log.bounds_for_item(ix).filter(|b| b.top() < view.bottom()).map(|b| (ix, b)))
            .filter(|(ix, b)| b.bottom() > view.top() && self.stop(*ix))
            .map(|(ix, _)| ix)
            .collect()
    }

    /// Up or Down in the log: an entry taller than the log is read through first, then the next one is
    /// taken. Where the keyboard's entry was scrolled out of view, it starts again from what shows.
    fn log_step(&mut self, down: bool) {
        let shown = self.on_screen();
        let Some(at) = self.cursor.filter(|ix| shown.contains(ix)) else {
            self.cursor = if down { shown.first() } else { shown.last() }.copied();
            return;
        };
        let view = self.log.viewport_bounds();
        let step = view.size.height / 3.;
        if let Some(b) = self.log.bounds_for_item(at) {
            if down && b.bottom() > view.bottom() + px(1.) {
                self.scroll_log((b.bottom() - view.bottom()).min(step));
                return;
            }
            if !down && b.top() < view.top() - px(1.) {
                self.scroll_log(-(view.top() - b.top()).min(step));
                return;
            }
        }
        let next = if down { (at + 1..self.entries.len()).find(|&ix| self.stop(ix)) } else { (0..at).rev().find(|&ix| self.stop(ix)) };
        if let Some(next) = next {
            self.cursor = Some(next);
            self.reveal_entry(next, down);
        }
    }

    /// Scrolls the log so that an entry the keyboard went to shows: all of it, or, for one taller than the log,
    /// its start going down and its end going up (Up then reads on through it).
    fn reveal_entry(&mut self, ix: usize, down: bool) {
        let view = self.log.viewport_bounds();
        let by = match self.log.bounds_for_item(ix) {
            Some(b) if b.size.height > view.size.height && down => b.top() - view.top(),
            Some(b) if b.size.height > view.size.height => (b.bottom() - view.bottom()).max(px(0.)),
            Some(b) if b.top() < view.top() => b.top() - view.top(),
            Some(b) => (b.bottom() - view.bottom()).max(px(0.)),
            // Wholly above the log, where the list keeps no place for it: a step up shows its end.
            None if !down => -(view.size.height / 3.),
            None => {
                self.log.pause_following_tail();
                self.log.scroll_to(ListOffset { item_ix: ix, offset_in_item: px(0.) });
                self.at_end = false;
                return;
            }
        };
        self.scroll_log(by);
    }

    /// Scrolls the log by `by` (down when positive); "Jump to latest" then says whether it reached the end.
    fn scroll_log(&mut self, by: gpui::Pixels) {
        if by == px(0.) {
            return;
        }
        let (from, max) = (-self.log.scroll_px_offset_for_scrollbar().y, self.log.max_offset_for_scrollbar().y);
        self.log.pause_following_tail();
        self.log.scroll_by(by);
        self.at_end = from + by >= max - px(1.);
    }

    /// The log is longer than its place: it scrolls.
    fn scrolls(&self) -> bool {
        self.log.max_offset_for_scrollbar().y > px(0.)
    }

    /// Page Up and Page Down (and Space): most of the log's height, with the keyboard's entry left where it was.
    fn log_page(&mut self, down: bool) {
        if !self.scrolls() {
            return;
        }
        let by = self.log.viewport_bounds().size.height * 0.85;
        self.scroll_log(if down { by } else { -by });
    }

    /// Home and End: the log's first entry or its newest.
    fn log_edge(&mut self, end: bool) {
        if end {
            self.cursor = (0..self.entries.len()).rev().find(|&ix| self.stop(ix));
            self.log.set_follow_mode(FollowMode::Tail);
            self.at_end = true;
        } else {
            self.cursor = (0..self.entries.len()).find(|&ix| self.stop(ix));
            if self.scrolls() {
                self.log.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) });
                self.at_end = false;
            }
        }
    }

    /// The text of the log's entry the keyboard is on, as it was written: ⌘C copies it.
    fn entry_text(&self, ix: usize) -> Option<String> {
        Some(match self.entries.get(ix)? {
            Entry::Prompt { text, .. } | Entry::Reply { text, .. } => text.clone(),
            Entry::Tools(calls) if self.expanded.contains(&ix) => calls
                .iter()
                .flat_map(|c| [format!("{} {}", c.name, c.detail), c.output.trim_end().to_string()])
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            Entry::Tools(calls) => transcripts::tools_summary(calls),
        })
    }

    /// Copies text, saying so for a moment over the log's corner (the self-test prints it instead).
    fn copy_text(&mut self, text: String, cx: &mut Context<Self>) {
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            println!("copied: {text:?}");
        } else {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
        self.copied_at = Some(std::time::Instant::now());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = this.update(cx, |v, cx| {
                if v.copied_at.is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(2)) {
                    v.copied_at = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The keys of a text field the page reads first: Down and Escape leave the field.
    fn field_key(&mut self, ev: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if ev.keystroke.modifiers.modified() || !matches!(key, "down" | "escape") {
            return;
        }
        let to = if self.filter.read(cx).focus_handle(cx).is_focused(window) {
            "side"
        } else if self.find.read(cx).focus_handle(cx).is_focused(window) {
            LOG
        } else {
            return;
        };
        if let Some(place) = self.nav.go(to, window, cx).or_else(|| self.nav.go("side", window, cx)) {
            self.reveal_place(&place);
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Enter or Space on a control of the sidebar: a session opens and the keyboard goes on into its log.
    fn activate(&mut self, id: &str, cx: &mut Context<Self>) {
        match id {
            "archive-companions" => self.set_all(false, cx),
            "archive-all" => self.set_all(true, cx),
            _ => {
                if let Some(path) = self.shown(cx).iter().find(|s| session_nav_id(&s.path) == id).map(|s| s.path.clone()) {
                    self.nav.want(&[LOG]);
                    self.select(path, cx);
                }
            }
        }
    }

    fn reveal_place(&self, (tag, id): &crate::keynav::Place) {
        if *tag == "side" {
            self.nav.reveal(id, &self.sessions_scroll);
        }
    }

    fn key(&mut self, ev: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, m) = (ev.keystroke.key.as_str(), &ev.keystroke.modifiers);
        let in_log = self.nav.focused(window).is_some_and(|(tag, _)| tag == LOG);
        let done = |cx: &mut Context<Self>| {
            cx.stop_propagation();
            cx.notify();
        };
        if m.platform && !m.shift && !m.alt && !m.control {
            match key {
                // The find field is drawn over an open session only.
                "f" if self.open.is_some() => {
                    self.find.update(cx, |s, cx| s.focus(window, cx));
                    done(cx);
                }
                "c" if in_log => {
                    if let Some(text) = self.select.text().or_else(|| self.cursor.and_then(|ix| self.entry_text(ix))) {
                        self.copy_text(text, cx);
                    }
                    done(cx);
                }
                _ => {}
            }
            return;
        }
        // A text field keeps its keys (the page reads the few that leave it first, in `field_key`).
        if m.platform
            || m.alt
            || m.control
            || self.filter.read(cx).focus_handle(cx).is_focused(window)
            || self.find.read(cx).focus_handle(cx).is_focused(window)
        {
            return;
        }
        if in_log {
            // Text marked with the mouse is let go once the keyboard moves on: ⌘C then copies the entry.
            if matches!(key, "up" | "down" | "home" | "end") && self.select.active() {
                self.select = Default::default();
                self.lines_for = None;
            }
            match key {
                "up" | "down" => self.log_step(key == "down"),
                "pageup" | "pagedown" => self.log_page(key == "pagedown"),
                "space" => self.log_page(!m.shift),
                "home" | "end" => self.log_edge(key == "end"),
                "enter" => {
                    if let Some(ix) = self.cursor.filter(|ix| matches!(self.entries.get(*ix), Some(Entry::Tools(_)))) {
                        self.toggle_tools(ix, cx);
                    }
                }
                "escape" => {
                    if let Some(place) = self.nav.go("side", window, cx) {
                        self.reveal_place(&place);
                    }
                }
                _ => {
                    if key == "left"
                        && let Some(place) = self.nav.key(crate::keynav::Dir::Left, window, cx)
                    {
                        self.reveal_place(&place);
                        done(cx);
                    }
                    if key == "/" {
                        self.filter.update(cx, |s, cx| s.focus(window, cx));
                        done(cx);
                    }
                    return;
                }
            }
            done(cx);
            return;
        }
        if matches!(key, "enter" | "space")
            && let Some((_, id)) = self.nav.focused(window)
        {
            self.activate(&id, cx);
            done(cx);
            return;
        }
        if let Some(dir) = crate::keynav::Dir::of(key) {
            let from = self.nav.focused(window);
            let to = self.nav.key(dir, window, cx).or_else(|| {
                // The page itself has the keyboard: into the list.
                (from.is_none() && self.focus.is_focused(window)).then(|| self.nav.go("side", window, cx)).flatten()
            });
            if let Some(place) = to {
                self.reveal_place(&place);
                done(cx);
            } else if dir == crate::keynav::Dir::Up && from.is_some_and(|(tag, _)| tag == "side") {
                // Up from the top of the sidebar: its search.
                self.filter.update(cx, |s, cx| s.focus(window, cx));
                done(cx);
            }
            return;
        }
        if key == "/" {
            self.filter.update(cx, |s, cx| s.focus(window, cx));
            done(cx);
        }
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.shown(cx);
        let now = epoch_ms();
        let offset = local_utc_offset_min();
        let seg = |id: &'static str, label: &'static str, on: bool| {
            use crate::controls::{Tone, flat_toned};
            // The Archive is set in the fixed-width font throughout, its buttons too.
            flat_toned(id, label, if on { Tone::Chosen } else { Tone::Plain }).flex_1().font_family(MONO)
        };
        let status = if self.indexing && self.sessions.is_empty() {
            "Loading sessions…".to_owned()
        } else if self.missing {
            "No log found for that waifu's session.".to_owned()
        } else {
            match &self.found {
                Some((q, None)) => format!("Searching the logs for “{q}”…"),
                Some((q, Some(h))) => format!("{} {} mention “{q}”", h.len(), if h.len() == 1 { "log" } else { "logs" }),
                None => format!("{} {}", shown.len(), if shown.len() == 1 { "session" } else { "sessions" }),
            }
        };
        // The two lists' buttons come first in the arrow keys' map, as they are drawn above the sessions.
        let lists = {
            self.nav.row("side");
            let waifus = seg("archive-companions", "Waifus", !self.all).relative();
            let all = seg("archive-all", "All sessions", self.all).relative();
            div()
                .flex()
                .gap(px(crate::tokens::space::S))
                .child(self.nav.attach("side", "archive-companions", waifus, cx).on_click(cx.listener(
                    |v, ev: &gpui::ClickEvent, _, cx| {
                        if !ev.is_keyboard() {
                            v.set_all(false, cx)
                        }
                    },
                )))
                .child(self.nav.attach("side", "archive-all", all, cx).on_click(cx.listener(|v, ev: &gpui::ClickEvent, _, cx| {
                    if !ev.is_keyboard() {
                        v.set_all(true, cx)
                    }
                })))
        };
        let mut rows =
            div().id("archive-sessions").track_scroll(&self.sessions_scroll).flex_1().min_h_0().overflow_y_scroll().flex().flex_col();
        for (i, s) in shown.iter().enumerate() {
            let on = self.open.as_ref() == Some(&s.path);
            let (who, plate) = match &s.companion {
                Some(c) => {
                    (self.name_of(&c.character), self.roster.characters.get(&c.character).map_or(hex(TEXT), |ch| parse_hex(&ch.plate)))
                }
                None => (s.agent.name().to_owned(), hex(DIM)),
            };
            let when = relative(s.updated, now, offset);
            let project = Path::new(&s.cwd).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let path = s.path.clone();
            let nav_id = session_nav_id(&s.path);
            self.nav.row("side");
            if on {
                self.nav.home("side", &nav_id);
            }
            let row = div().id(SharedString::from(format!("archive-row-{i}"))).relative();
            rows = rows.child(
                self.nav
                    .attach("side", &nav_id, row, cx)
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .px(px(10.))
                    .py(px(7.))
                    .border_l_2()
                    .border_color(hex(if on { GOLD } else { SIDE_BG }))
                    .bg(hex(if on { 0x1e2322 } else { SIDE_BG }))
                    .hover(|d| d.bg(hex(0x181d1d)))
                    .focus_visible(|d| d.bg(hex(0x2e3534)).border_color(hex(0xfff4d5)))
                    .cursor_pointer()
                    // Enter and Space are read as they go down, in `key`.
                    .on_click(cx.listener(move |v, ev: &gpui::ClickEvent, _, cx| {
                        if !ev.is_keyboard() {
                            v.select(path.clone(), cx)
                        }
                    }))
                    .child(avatar(&self.repo, s))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::XS))
                            .child(
                                div()
                                    .text_size(px(crate::tokens::text::BODY))
                                    .text_color(hex(if on { TEXT } else { 0xd8d0bf }))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(s.title.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(crate::tokens::space::S))
                                    .text_size(px(crate::tokens::text::CAPTION))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(div().flex_none().text_color(plate).child(who))
                                    .child(div().flex_none().text_color(hex(DIM)).child("·"))
                                    .child(div().min_w_0().overflow_hidden().text_ellipsis().text_color(hex(DIM)).child(project))
                                    .child(div().flex_1())
                                    .child(div().flex_none().text_color(hex(DIM)).child(when)),
                            ),
                    ),
            );
        }
        div()
            .flex_none()
            .w(px(SIDEBAR_W))
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(hex(SIDE_BG))
            .border_r_1()
            .border_color(hex(EDGE))
            .child(
                div()
                    .flex_none()
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .bg(hex(PANEL))
                            .border_1()
                            .border_color(hex(EDGE))
                            .text_size(px(crate::tokens::text::BODY))
                            .child(Textarea::new(&self.filter).appearance(false).text_size(px(crate::tokens::text::BODY))),
                    )
                    .child(lists)
                    .child(div().text_size(px(crate::tokens::text::CAPTION)).text_color(hex(DIM)).child(status)),
            )
            .child(rows)
            .into_any_element()
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let session = self.open.as_ref().and_then(|p| self.sessions.iter().find(|s| &s.path == p));
        let Some(s) = session else {
            return div().into_any_element();
        };
        let offset = local_utc_offset_min();
        let who = match &s.companion {
            Some(c) => format!("{} · {}", self.name_of(&c.character), s.agent.name()),
            None => s.agent.name().to_owned(),
        };
        let started = if s.started > 0 { format!("started {}", turn_label(s.started, epoch_ms(), offset)) } else { String::new() };
        let meta = [who, s.cwd.clone(), started, size(s.bytes)].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ·  ");
        let count = if self.find_text(cx).is_empty() {
            String::new()
        } else if self.matches.is_empty() {
            "no match".to_owned()
        } else {
            format!("{}/{}", self.current + 1, self.matches.len())
        };
        let button = |id: &'static str, label: &'static str| crate::controls::flat(id, label).font_family(MONO);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::M))
            .px(px(18.))
            .py(px(10.))
            .border_b_1()
            .border_color(hex(EDGE))
            .bg(hex(PANEL))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::XS))
                    .child(
                        div()
                            .text_size(px(crate::tokens::text::EMPHASIS))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(s.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(crate::tokens::text::CAPTION))
                            .text_color(hex(DIM))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(meta),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .text_size(px(crate::tokens::text::BODY))
                    .child(
                        div()
                            .w(px(280.))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .bg(hex(BG))
                            .border_1()
                            .border_color(hex(EDGE))
                            .child(Textarea::new(&self.find).appearance(false).text_size(px(crate::tokens::text::BODY))),
                    )
                    .child(div().w(px(56.)).text_color(hex(DIM)).child(count))
                    .child(button("archive-prev", "↑").on_click(cx.listener(|v, _, _, cx| v.step(-1, cx))))
                    .child(button("archive-next", "↓").on_click(cx.listener(|v, _, _, cx| v.step(1, cx)))),
            )
            .into_any_element()
    }

    /// The log's selectable lines in reading order, as they are drawn: prompts, replies (their markdown
    /// shown, not printed), and the details and output of open tool groups.
    fn sync_lines(&mut self) {
        if self.lines_for.as_ref().is_some_and(|(e, x)| Rc::ptr_eq(e, &self.entries) && Rc::ptr_eq(x, &self.expanded)) {
            return;
        }
        self.lines_for = Some((self.entries.clone(), self.expanded.clone()));
        let mut lines = vec![];
        for (ix, e) in self.entries.iter().enumerate() {
            match e {
                Entry::Prompt { text, context: false, .. } => lines.push((format!("p{ix}"), text.clone())),
                Entry::Prompt { .. } => {}
                Entry::Reply { text, .. } => lines.push((format!("r{ix}"), light_markdown(text).0)),
                Entry::Tools(calls) if self.expanded.contains(&ix) => {
                    for (j, c) in calls.iter().enumerate() {
                        lines.push((format!("d{ix}.{j}"), c.detail.clone()));
                        if !c.output.trim().is_empty() {
                            lines.push((format!("o{ix}.{j}"), c.output.trim_end().to_string()));
                        }
                    }
                }
                Entry::Tools(_) => {}
            }
        }
        self.select.set_lines(lines);
    }

    /// The button came up: what was marked is copied at once, as in a chat.
    fn end_marking(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.select.release() {
            self.copy_text(text, cx);
        }
    }

    /// The log, with the entry the keyboard is on marked when `cursor` says so.
    fn body(&self, cursor: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        if self.open.is_none() {
            let text = if self.indexing { "Loading sessions…" } else { "No sessions here yet." };
            return div().flex_1().flex().items_center().justify_center().text_color(hex(DIM)).child(text).into_any_element();
        }
        self.nav.row(LOG);
        if self.reading || self.entries.is_empty() {
            // Still the log's place in the arrow keys' map: the keyboard can go there before it is read.
            let text = if self.reading { "Loading the log…" } else { "Nothing was said in this session." };
            let note = div().id("archive-log").relative().flex_1().flex().items_center().justify_center().text_color(hex(DIM)).child(text);
            return self.nav.attach(LOG, LOG, note, cx).into_any_element();
        }
        let entries = self.entries.clone();
        let expanded = self.expanded.clone();
        let query = self.find_text(cx);
        let matched: Rc<HashSet<usize>> = Rc::new(self.matches.iter().copied().collect());
        let current = self.matches.get(self.current).copied();
        let plate = self
            .open
            .as_ref()
            .and_then(|p| self.sessions.iter().find(|s| &s.path == p))
            .and_then(|s| s.companion.as_ref())
            .and_then(|c| self.roster.characters.get(&c.character))
            .map_or(hex(GOLD), |c| parse_hex(&c.plate));
        let weak = cx.entity().downgrade();
        let frame = self.select.frame();
        let offset = local_utc_offset_min();
        let now = epoch_ms();
        let jump = (!self.at_end && !self.log.is_following_tail()).then(|| {
            div()
                .id("archive-jump-bottom")
                .absolute()
                .bottom(px(14.))
                .right(px(22.))
                .px(px(12.))
                .py(px(5.))
                .rounded(px(14.))
                .bg(hex(PANEL))
                .border_1()
                .border_color(hex(EDGE))
                .text_size(px(crate::tokens::text::BODY))
                .text_color(hex(TEXT))
                .cursor_pointer()
                .hover(|d| d.border_color(hex(GOLD)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|v, _, _, cx| v.jump_to_end(cx)))
                .child("↓ Jump to latest")
        });
        let log = list(self.log.clone(), move |ix, _window, _cx| {
            let Some(entry) = entries.get(ix) else { return div().into_any_element() };
            let keyboard = Some(ix) == cursor;
            let mark = if keyboard {
                Some(hex(0xeee0ad))
            } else if Some(ix) == current {
                Some(hex(GOLD))
            } else if matched.contains(&ix) {
                Some(hex(EDGE))
            } else {
                None
            };
            let row = div()
                .w_full()
                .px(px(24.))
                .pt(px(10.))
                .border_l_2()
                .border_color(mark.unwrap_or(hex(BG)))
                .when(keyboard, |d| d.bg(hex(0x161c1c)));
            let el = match entry {
                Entry::Prompt { text, ts, context: false } => row.child(
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(4.))
                        .bg(hex(PROMPT_BG))
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .child(div().flex_none().text_color(hex(DIM)).child("❯"))
                        .child(div().flex_1().min_w_0().text_color(hex(TEXT)).child(marked(&frame, format!("p{ix}"), text, &query, false)))
                        .children(ts.map(|t| {
                            div()
                                .flex_none()
                                .text_size(px(crate::tokens::text::CAPTION))
                                .text_color(hex(DIM))
                                .child(turn_label(t, now, offset))
                        })),
                ),
                Entry::Prompt { text, context: true, .. } => row.child(
                    div()
                        .text_size(px(crate::tokens::text::CAPTION))
                        .text_color(hex(0x6f6e66))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(format!("· {}", first_line(text, 200))),
                ),
                Entry::Reply { text, .. } => {
                    row.child(
                        div().flex().gap(px(crate::tokens::space::S)).child(div().flex_none().text_color(plate).child("●")).child(
                            div().flex_1().min_w_0().text_color(hex(TEXT)).child(marked(&frame, format!("r{ix}"), text, &query, true)),
                        ),
                    )
                }
                Entry::Tools(calls) => {
                    let open = expanded.contains(&ix);
                    let failed = calls.iter().filter(|c| c.failed).count();
                    let weak: WeakEntity<ArchiveView> = weak.clone();
                    let mut group = div().flex().flex_col().gap(px(crate::tokens::space::XS)).child(
                        div()
                            .id(SharedString::from(format!("archive-tools-{ix}")))
                            .flex()
                            .gap(px(crate::tokens::space::S))
                            .text_color(hex(DIM))
                            .cursor_pointer()
                            .hover(|d| d.text_color(hex(TEXT)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |_, _, cx| {
                                let _ = weak.update(cx, |v, cx| v.toggle_tools(ix, cx));
                            })
                            .child(div().flex_none().child(if open { "▾" } else { "▸" }))
                            .child(transcripts::tools_summary(calls))
                            .children(
                                (failed > 0).then(|| div().text_color(hex(crate::tokens::ERROR)).child(format!("· {failed} failed"))),
                            ),
                    );
                    if open {
                        for (j, c) in calls.iter().enumerate() {
                            group = group.child(
                                div()
                                    .ml(px(18.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(crate::tokens::space::XS))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(crate::tokens::space::S))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_color(hex(if c.failed { crate::tokens::ERROR } else { GOLD }))
                                                    .child(c.name.clone()),
                                            )
                                            .child(div().flex_1().min_w_0().text_color(hex(0xc9c2b2)).child(marked(
                                                &frame,
                                                format!("d{ix}.{j}"),
                                                &c.detail,
                                                &query,
                                                false,
                                            ))),
                                    )
                                    .children((!c.output.trim().is_empty()).then(|| {
                                        div()
                                            .px(px(10.))
                                            .py(px(6.))
                                            .rounded(px(4.))
                                            .bg(hex(CODE_BG))
                                            .text_size(px(crate::tokens::text::BODY))
                                            .text_color(hex(0x9f9e90))
                                            .child(marked(&frame, format!("o{ix}.{j}"), c.output.trim_end(), &query, false))
                                    })),
                            );
                        }
                    }
                    row.child(group)
                }
            };
            el.into_any_element()
        })
        .size_full()
        .pb(px(24.));
        // Copied floats over the log's corner, so that nothing in it moves.
        let copied = self.copied_at.is_some().then(|| {
            div()
                .absolute()
                .bottom(px(14.))
                .left(px(22.))
                .px(px(10.))
                .py(px(4.))
                .rounded(px(12.))
                .bg(hex(PANEL))
                .border_1()
                .border_color(hex(EDGE))
                .text_size(px(crate::tokens::text::BODY))
                .text_color(hex(TEXT))
                .child("Copied")
        });
        // While marking, the pointer is followed past the log's edges too (into the header or the sidebar):
        // the marking then reaches the nearest line's end.
        let follow = self.select.selecting().then(|| {
            let weak = cx.entity().downgrade();
            gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let weak = weak.clone();
                    window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Capture && ev.pressed_button == Some(MouseButton::Left) {
                            let _ = weak.update(cx, |v, cx| {
                                if v.select.drag(ev.position) {
                                    cx.notify();
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });
        let holder = div().id("archive-log").relative().flex_1().min_h_0();
        self.nav
            .attach(LOG, LOG, holder, cx)
            // Marking text: a press on it starts, a drag extends, the button coming up copies. The keys then
            // reach the log too (⌘C, the arrows).
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, ev: &gpui::MouseDownEvent, window, cx| {
                    v.nav.focus(LOG, window, cx);
                    v.select.press(ev.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|v, ev: &gpui::MouseMoveEvent, _, cx| {
                if ev.pressed_button == Some(MouseButton::Left) && v.select.drag(ev.position) {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _: &gpui::MouseUpEvent, _, cx| v.end_marking(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|v, _: &gpui::MouseUpEvent, _, cx| v.end_marking(cx)))
            .child(log)
            .children(jump)
            .children(copied)
            .children(follow)
            .into_any_element()
    }
}

impl Render for ArchiveView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_lines();
        // The entry the keyboard is on shows while the log has the keyboard and the keyboard was last used.
        let cursor = self.cursor.filter(|_| window.last_input_was_keyboard() && self.nav.focused(window).is_some_and(|(t, _)| t == LOG));
        self.nav.begin(&NAV);
        // Drawn last time: now it can be scrolled to.
        if let Some(to) = self.reveal_next.take() {
            self.reveal_place(&to);
        }
        // The tab came to the front: the keyboard goes to the open session once the list holds one (or to
        // the list's buttons when there is none), unless it went elsewhere meanwhile.
        if self.entering && (!self.focus.is_focused(window) || self.open.is_some() || !self.indexing) {
            if self.focus.is_focused(window) {
                self.nav.want(&["side"]);
            }
            self.entering = false;
        }
        let sidebar = self.sidebar(cx);
        let page = div().flex_1().min_w_0().h_full().min_h_0().flex().flex_col().child(self.header(cx)).child(self.body(cursor, cx));
        let ended = self.nav.end(window, cx);
        if let Some(to) = ended.moved {
            self.reveal_next = Some(to);
            cx.notify();
        }
        if ended.lost {
            // Nothing is left where the keyboard was: the page keeps it, so that the arrows still work.
            window.focus(&self.focus, cx);
        }
        div()
            .id("archive")
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .bg(hex(BG))
            .font_family(MONO)
            .text_size(px(crate::tokens::text::BODY))
            .capture_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| v.field_key(ev, window, cx)))
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| v.key(ev, window, cx)))
            .child(sidebar)
            .child(page)
    }
}

/// A session's place in the arrow keys' map: its log's path, which stays while the list is filtered.
fn session_nav_id(path: &Path) -> String {
    format!("session:{}", path.display())
}

/// The companion's portrait, or the agent's initial in a ring.
fn avatar(repo: &Path, s: &Session) -> AnyElement {
    match &s.companion {
        Some(c) => div().flex_none().size(px(30.)).child(crate::ui::portrait(repo, &c.character, "idle", 30., true)).into_any_element(),
        None => div()
            .flex_none()
            .size(px(30.))
            .rounded_full()
            .border_1()
            .border_color(hex(EDGE))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(crate::tokens::text::BODY))
            .text_color(hex(DIM))
            .child(match s.agent {
                Agent::Claude => "C",
                Agent::Codex => "X",
                Agent::OpenCode => "O",
                Agent::Antigravity => "A",
            })
            .into_any_element(),
    }
}

fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    if line.chars().count() <= max { line.to_owned() } else { line.chars().take(max - 1).collect::<String>() + "…" }
}

fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} B"),
    }
}

fn epoch_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// "5m ago", "3h ago", else the date.
fn relative(ts: u64, now: u64, offset: i64) -> String {
    let ago = now.saturating_sub(ts) / 60_000;
    match ago {
        0 => "now".into(),
        m if m < 60 => format!("{m}m ago"),
        m if m < 24 * 60 => format!("{}h ago", m / 60),
        _ => turn_label(ts, now, offset),
    }
}

/// Markdown's emphasis made visible (`**bold**`, `` `code` ``, `# headings` when `markdown`), and
/// the find text highlighted wherever it is.
/// A line of the log, drawn so that it can be marked with the mouse: its key in the selection's lines.
fn marked(frame: &crate::text_select::Frame, key: String, text: &str, query: &str, markdown: bool) -> gpui::Div {
    let (plain, bold, code) = if markdown { light_markdown(text) } else { (text.to_owned(), Vec::new(), Vec::new()) };
    let len = plain.len();
    // Ends on characters, never inside one: a highlight cut mid-character cannot be laid out.
    let sel = frame.range(&key, len).map(|r| {
        let down = |mut i: usize| {
            while !plain.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        down(r.start)..down(r.end)
    });
    frame.record(key, rich(plain, bold, code, query, sel), len)
}

fn rich(plain: String, bold: Vec<Range<usize>>, code: Vec<Range<usize>>, query: &str, sel: Option<Range<usize>>) -> StyledText {
    let found = find_ranges(&plain, query);
    let sel: Vec<Range<usize>> = sel.into_iter().collect();
    let mut cuts: Vec<usize> =
        [0, plain.len()].into_iter().chain(bold.iter().chain(&code).chain(&found).chain(&sel).flat_map(|r| [r.start, r.end])).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let within = |rs: &[Range<usize>], a: usize| rs.iter().any(|r| r.start <= a && a < r.end);
    let mut runs: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a == b {
            continue;
        }
        let mut style = HighlightStyle::default();
        if within(&bold, a) {
            style.font_weight = Some(FontWeight::BOLD);
        }
        if within(&code, a) {
            style.color = Some(Hsla::from(hex(0xe6c98a)));
        }
        if within(&found, a) {
            style.background_color = Some(Hsla::from(gpui::rgba(0xd9bd7a66)));
            style.color = Some(Hsla::from(hex(0xffffff)));
        }
        if within(&sel, a) {
            style.background_color = Some(crate::text_select::shade());
        }
        if style != HighlightStyle::default() {
            runs.push((a..b, style));
        }
    }
    StyledText::new(plain).with_highlights(runs)
}

/// Where `query` occurs (ASCII case folded, so byte positions hold).
fn find_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let (hay, needle) = (text.to_ascii_lowercase(), query.to_ascii_lowercase());
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = hay[from..].find(&needle) {
        let start = from + at;
        let end = start + needle.len();
        if text.is_char_boundary(start) && text.is_char_boundary(end) {
            out.push(start..end);
        }
        from = end.max(start + 1);
        while from < hay.len() && !hay.is_char_boundary(from) {
            from += 1;
        }
    }
    out
}

/// The text with `**`, backticks and leading `#`s taken out, and where bold and code were.
fn light_markdown(text: &str) -> (String, Vec<Range<usize>>, Vec<Range<usize>>) {
    let mut out = String::with_capacity(text.len());
    let (mut bold, mut code) = (Vec::new(), Vec::new());
    let mut fence = false;
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        if line.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            let at = out.len();
            out.push_str(line);
            code.push(at..out.len());
            continue;
        }
        let heading = line.trim_start().starts_with('#');
        let line = if heading { line.trim_start().trim_start_matches('#').trim_start() } else { line };
        let start_line = out.len();
        let (mut b, mut c): (Option<usize>, Option<usize>) = (None, None);
        let mut rest = line;
        while !rest.is_empty() {
            if c.is_none() && rest.starts_with("**") {
                match b.take() {
                    Some(s) => bold.push(s..out.len()),
                    None => b = Some(out.len()),
                }
                rest = &rest[2..];
            } else if rest.starts_with('`') {
                match c.take() {
                    Some(s) => code.push(s..out.len()),
                    None => c = Some(out.len()),
                }
                rest = &rest[1..];
            } else {
                let ch = rest.chars().next().unwrap();
                out.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
        if heading {
            bold.push(start_line..out.len());
        }
    }
    (out, bold, code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_emphasis_is_shown_not_printed() {
        let (text, bold, code) = light_markdown("## Plan\nRun **cargo test** in `app/`.\n```\nlet x = 1;\n```");
        assert_eq!(text, "Plan\nRun cargo test in app/.\n\nlet x = 1;\n");
        assert_eq!(&text[bold[0].clone()], "Plan", "a heading is bold");
        assert_eq!(&text[bold[1].clone()], "cargo test");
        assert_eq!(&text[code[0].clone()], "app/");
        assert_eq!(&text[code[1].clone()], "let x = 1;");
        let (text, bold, _) = light_markdown("an **unclosed bold");
        assert_eq!((text.as_str(), bold.len()), ("an unclosed bold", 0));
    }

    #[test]
    fn find_ranges_fold_case_and_skip_split_characters() {
        assert_eq!(find_ranges("Cargo cargo CARGO", "cargo"), vec![0..5, 6..11, 12..17]);
        assert_eq!(find_ranges("Grüße, grüße", "GRüße"), vec![0..7, 9..16], "multi-byte text keeps its places");
        assert!(find_ranges("anything", "").is_empty());
    }

    #[test]
    fn times_and_sizes_read_naturally() {
        let now = 1_794_400_000_000;
        assert_eq!(relative(now - 30_000, now, 0), "now");
        assert_eq!(relative(now - 5 * 60_000, now, 0), "5m ago");
        assert_eq!(relative(now - 3 * 3_600_000, now, 0), "3h ago");
        assert!(relative(now - 3 * 86_400_000, now, 0).contains(", "), "older: the date");
        assert_eq!(size(2048), "2 KB");
        assert_eq!(size(136_501_943), "130.2 MB");
    }
}
