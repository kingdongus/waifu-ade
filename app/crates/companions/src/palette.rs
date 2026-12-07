//! Wayfinder: a familiar keyboard command palette, dressed for the Hearth.
use crate::{
    DIM, EDGE, GOLD, Main, PANEL, TEXT,
    panels::{PanelKind, text_box},
    ui::hex,
};
use companion_hub::{
    palette::{Entry, search},
    world::{Member, basename, worktree_label},
};
use gpui::{AnyElement, Context, Entity, MouseButton, ScrollHandle, SharedString, Window, div, prelude::*, px};
use gpui_component::input::{InputEvent, TextareaState};
use std::{collections::HashSet, path::PathBuf};

#[derive(Clone)]
enum Target {
    Hearth,
    Panel(PanelKind),
    PanelTab(PanelKind),
    Archive,
    Menu,
    Chat(Member),
    Focus(Member),
    Quest(String),
    Rest(Member),
    AddCompanion(Member),
    AddWorktree(Member),
    /// ⌘J: the chat of the waifu waiting longest.
    NextWaiting,
    /// The Party with only the locked (true) or only the Ubermode (false) waifus, every other filter off.
    PartyOnly {
        locked: bool,
    },
}
struct Row {
    entry: Entry,
    target: Target,
    portrait: Option<String>,
    icon: &'static str,
}
pub struct PaletteView {
    input: Entity<TextareaState>,
    rows: Vec<Row>,
    entries: Vec<Entry>,
    matches: Vec<usize>,
    selected: usize,
    scroll: ScrollHandle,
    repo: PathBuf,
}
enum PaletteEvent {
    Close,
    Run(Box<Target>),
}
impl gpui::EventEmitter<PaletteEvent> for PaletteView {}

impl PaletteView {
    fn new(rows: Vec<Row>, repo: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx).auto_grow(1, 1).placeholder("Search waifus, projects, quests, or actions…").submit_on_enter(true)
        });
        cx.subscribe(&input, |v, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                v.matches = search(&v.entries, &v.input.read(cx).value());
                v.selected = 0;
                v.scroll.scroll_to_item(0);
                cx.notify();
            }
        })
        .detach();
        input.update(cx, |v, cx| v.focus(window, cx));
        let entries = rows.iter().map(|r| r.entry.clone()).collect::<Vec<_>>();
        let matches = search(&entries, "");
        Self { input, rows, entries, matches, selected: 0, scroll: ScrollHandle::new(), repo }
    }
    pub fn debug(&self, cx: &gpui::App) -> String {
        format!(
            "query={:?} matches={} selected={:?}",
            self.input.read(cx).value(),
            self.matches.len(),
            self.matches.get(self.selected).map(|i| self.rows[*i].entry.title.as_str())
        )
    }
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        // Input change notifications may still be queued when a fast typist hits Enter.
        // Read the actual field now so navigation never acts on yesterday's results.
        if matches!(key, "enter" | "up" | "down") {
            let matches = search(&self.entries, &self.input.read(cx).value());
            if matches != self.matches {
                self.matches = matches;
                self.selected = 0;
            }
        }
        match key {
            "escape" => cx.emit(PaletteEvent::Close),
            "enter" => {
                if let Some(i) = self.matches.get(self.selected) {
                    cx.emit(PaletteEvent::Run(Box::new(self.rows[*i].target.clone())));
                }
            }
            "up" | "down" => {
                if !self.matches.is_empty() {
                    self.selected = if key == "down" {
                        (self.selected + 1) % self.matches.len()
                    } else {
                        (self.selected + self.matches.len() - 1) % self.matches.len()
                    };
                    self.scroll.scroll_to_item(self.selected);
                    cx.notify();
                }
            }
            _ => return false,
        }
        true
    }
}

impl Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = (f32::from(viewport.width) - 32.).clamp(240., 700.);
        let height = (f32::from(viewport.height) - 80.).clamp(200., 600.);
        let mut list = div().id("wayfinder-results").min_h_0().flex_1().overflow_y_scroll().track_scroll(&self.scroll);
        if self.matches.is_empty() {
            list = list.child(div().p(px(24.)).text_color(hex(DIM)).child("No matches. Try a waifu, project, quest title, or action."));
        }
        for (index, i) in self.matches.iter().enumerate() {
            let row = &self.rows[*i];
            let target = row.target.clone();
            let selected = index == self.selected;
            let icon: AnyElement = if let Some(character) = &row.portrait {
                crate::ui::portrait(&self.repo, character, "idle", 32., true)
            } else {
                div().text_size(px(crate::tokens::text::PANEL)).text_color(hex(GOLD)).child(row.icon).into_any_element()
            };
            list = list.child(
                div()
                    .id(SharedString::from(format!("wayfinder-{i}")))
                    .h(px(62.))
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::M))
                    .px(px(14.))
                    .border_l_2()
                    .border_color(hex(if selected { GOLD } else { PANEL }))
                    .bg(hex(if selected { 0x343125 } else { PANEL }))
                    .cursor_pointer()
                    .hover(|d| d.bg(hex(0x2c302b)))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(PaletteEvent::Run(Box::new(target.clone())))))
                    .child(div().size(px(32.)).flex_none().flex().items_center().justify_center().child(icon))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::XS))
                            .child(
                                div()
                                    .text_size(px(crate::tokens::text::EMPHASIS))
                                    .text_color(hex(TEXT))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(row.entry.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::tokens::text::CAPTION))
                                    .text_color(hex(DIM))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(row.entry.detail.clone()),
                            ),
                    )
                    .children(selected.then(|| div().text_color(hex(GOLD)).child("↵"))),
            );
        }
        div()
            .id("wayfinder-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x05080bb8))
            .occlude()
            .flex()
            .items_start()
            .justify_center()
            .pt(px(40.))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Close)))
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("wayfinder")
                    .w(px(width))
                    .h(px(height))
                    .min_h_0()
                    .border_2()
                    .border_color(hex(GOLD))
                    .bg(hex(PANEL))
                    .font_family(crate::tokens::UI_FONT)
                    .flex()
                    .flex_col()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex_none()
                            .p(px(14.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(crate::tokens::text::PANEL)).text_color(hex(GOLD)).child("✧  Wayfinder"))
                            .child(
                                div()
                                    .id("wayfinder-close")
                                    .h(px(32.))
                                    .px(px(12.))
                                    .flex()
                                    .items_center()
                                    .text_color(hex(DIM))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Close)))
                                    .child("Esc"),
                            ),
                    )
                    .child(div().flex_none().px(px(14.)).pb(px(12.)).child(text_box(&self.input, false)))
                    .child(list)
                    .child(
                        div()
                            .flex_none()
                            .p(px(12.))
                            .border_t_1()
                            .border_color(hex(EDGE))
                            .text_size(px(crate::tokens::text::CAPTION))
                            .text_color(hex(DIM))
                            .child(format!("{} matches  ·  ↑↓ Select   ↵ Run   Esc Close", self.matches.len())),
                    ),
            )
    }
}

fn row(title: impl Into<String>, detail: impl Into<String>, keywords: &str, icon: &'static str, target: Target) -> Row {
    Row { entry: Entry { title: title.into(), detail: detail.into(), keywords: keywords.into() }, target, portrait: None, icon }
}

impl Main {
    pub(crate) fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            self.close_palette(window, cx);
            return;
        }
        self.palette_focus = window.focused(cx);
        let mut rows = vec![
            row("Return to The Hearth", "Navigation", "home hub beacon", "⌂", Target::Hearth),
            row("Next waiting waifu", "Navigation · ⌘J", "jump waiting needs you unread reply next attention", "!", Target::NextWaiting),
        ];
        for p in [
            PanelKind::NeedsYou,
            PanelKind::Quests,
            PanelKind::Party,
            PanelKind::KeyItems,
            PanelKind::Memories,
            PanelKind::Machine,
            PanelKind::Routines,
            PanelKind::Settings,
            PanelKind::Broadcast,
            PanelKind::Leaderboard,
            PanelKind::QuestBoard,
            PanelKind::Waifudex,
            PanelKind::Bestiary,
            PanelKind::Library,
        ] {
            let keywords = match p {
                PanelKind::Settings => "settings workshop graphics accessibility add new project",
                PanelKind::Party => "tavern companions waifus",
                PanelKind::NeedsYou => "needs you dispatch attention input approvals notices",
                PanelKind::QuestBoard => "available contracts quests assignments",
                PanelKind::Bestiary => "enemies monsters kills defeats collection biomes",
                PanelKind::Waifudex => "roster characters sizes collection companions waifus",
                PanelKind::Library => "help manual shortcuts documentation",
                PanelKind::KeyItems => "memory pins inventory",
                PanelKind::Quests => "journal board quests",
                PanelKind::Machine => "load cpu processor ram memory tokens cost usage processes analytics",
                PanelKind::Routines => "schedule daily every morning time clock recurring messages pause",
                _ => "menu panel",
            };
            rows.push(row(
                p.title(),
                "Action",
                keywords,
                match p {
                    PanelKind::KeyItems => "⚿",
                    PanelKind::Quests => "▤",
                    _ => "✧",
                },
                Target::Panel(p),
            ));
        }
        rows.push(row(
            "Find all locked",
            "Action · the Party, locked waifus only",
            "lock locked party filter waifus",
            "✧",
            Target::PartyOnly { locked: true },
        ));
        rows.push(row(
            "Find all uber mode",
            "Action · the Party, waifus in Ubermode only",
            "ubermode uber awake party filter waifus",
            "✧",
            Target::PartyOnly { locked: false },
        ));
        rows.push(row("The Archive", "Action · full conversation history", "sessions transcripts search logs", "▤", Target::Archive));
        for p in [PanelKind::QuestBoard, PanelKind::NeedsYou, PanelKind::Machine] {
            rows.push(row(
                format!("{} in a tab", p.title()),
                "Action · fills a tab of its own",
                "tab dedicated full page pin keep open",
                "⧉",
                Target::PanelTab(p),
            ));
        }
        rows.push(row(
            if self.settings.menu_collapsed { "Expand menu" } else { "Collapse menu" },
            "Action",
            "toolbar collapse expand",
            "≡",
            Target::Menu,
        ));
        let mut projects = HashSet::new();
        let mut worktrees = HashSet::new();
        for m in self.hub_members.clone() {
            let name = self.roster.characters.get(&m.character).map_or(m.character.clone(), |c| c.name.clone());
            let workspace = if m.name.is_empty() { worktree_label(basename(&m.worktree)) } else { m.name.clone() };
            let mut r = row(
                &name,
                format!("Waifu · {} · {workspace} · {} · {}", basename(&m.project), m.agent, m.state.as_deref().unwrap_or("ready")),
                "chat open talk",
                "",
                Target::Chat(m.clone()),
            );
            r.portrait = Some(m.character.clone());
            rows.push(r);
            if projects.insert(m.project.clone()) {
                rows.push(row(
                    basename(&m.project),
                    format!("Project · {}", m.project),
                    "island focus jump",
                    "◇",
                    Target::Focus(m.clone()),
                ));
                if m.can_launch() {
                    rows.push(row(
                        format!("New worktree in {}", basename(&m.project)),
                        "Action · random waifu and harness",
                        "add create workspace",
                        "+",
                        Target::AddWorktree(m.clone()),
                    ));
                }
            }
            if worktrees.insert(m.worktree.clone()) {
                rows.push(row(&workspace, format!("Worktree · {}", m.project), "workspace focus jump", "◇", Target::Focus(m.clone())));
                if m.can_launch() {
                    rows.push(row(
                        format!("Add waifu to {workspace}"),
                        format!("Action · {} · random waifu and harness", basename(&m.project)),
                        "spawn new terminal",
                        "+",
                        Target::AddCompanion(m.clone()),
                    ));
                }
            }
            if m.can_launch() {
                rows.push(row(
                    format!("Rest {name} at the inn"),
                    format!("Action · {} · {workspace}", basename(&m.project)),
                    "restart resume handoff harness",
                    "☾",
                    Target::Rest(m.clone()),
                ));
            }
        }
        for q in self.quests().iter() {
            rows.push(row(
                &q.title,
                format!("Quest · {} · {}", basename(&q.project), q.state),
                &q.summary,
                "▤",
                Target::Quest(q.id.clone()),
            ));
        }
        let view = cx.new(|cx| PaletteView::new(rows, self.repo.clone(), window, cx));
        cx.subscribe_in(&view, window, |this, _, ev: &PaletteEvent, window, cx| {
            this.close_palette(window, cx);
            if let PaletteEvent::Run(target) = ev {
                this.run_palette(target.as_ref().clone(), window, cx);
            }
        })
        .detach();
        self.palette = Some(view);
        cx.notify();
    }
    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        if let Some(f) = self.palette_focus.take() {
            window.focus(&f, cx);
        }
        cx.notify();
    }
    fn run_palette(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        // A result may have gone away while the palette was open. Never operate on a recycled terminal.
        let member = match &target {
            Target::Chat(m) | Target::Focus(m) | Target::Rest(m) | Target::AddCompanion(m) | Target::AddWorktree(m) => Some(m),
            _ => None,
        };
        if let Some(m) = member
            && !self.hub.read(cx).members().iter().any(|n| n.key() == m.key())
        {
            self.toasts.push((String::new(), "That waifu is no longer available. Open Wayfinder again to refresh.".into()));
            cx.notify();
            return;
        }
        match target {
            Target::Hearth => self.return_to_hearth(cx),
            Target::NextWaiting => self.next_waiting(window, cx),
            // The filters are replaced, not added to: the project rail goes back to all, the other filter off.
            Target::PartyOnly { locked } => {
                self.party_project.clear();
                self.party_locked = locked;
                self.party_uber = !locked;
                self.run_palette(Target::Panel(PanelKind::Party), window, cx);
            }
            // A panel that fills a tab is shown there.
            Target::Panel(p) if self.panel_tab(p).is_some() => self.panel_to_tab(p, window, cx),
            Target::Panel(p) => {
                self.active_tab = 0;
                if !self.panel_open(p) {
                    self.toggle_panel(p, cx);
                }
                self.raise(&format!("panel-{}", p.id()));
                if let Some(w) = self.wins.iter_mut().find(|w| matches!(w.content,crate::Content::Panel(k) if k==p)) {
                    w.folded = false;
                }
                cx.notify();
            }
            Target::Archive => self.open_archive(window, cx),
            Target::PanelTab(p) => self.panel_to_tab(p, window, cx),
            Target::Menu => self.toggle_menu(cx),
            Target::Chat(m) => {
                self.active_tab = 0;
                self.open_member(m, window, cx);
            }
            Target::Focus(m) => {
                self.active_tab = 0;
                self.hub.update(cx, |h, cx| {
                    h.focus_member(&m.terminal, cx);
                });
                cx.notify();
            }
            Target::Quest(id) => {
                self.active_tab = 0;
                self.open_quest(&id, window, cx);
            }
            Target::Rest(m) => self.open_inn(m, window, cx),
            // The Hub comes to the front at the project, where she will show; her chat opens when she does.
            Target::AddCompanion(m) => {
                self.show_where_she_goes(&m.terminal, window, cx);
                self.add_companion(&m.worktree, &m.terminal, true, cx)
            }
            Target::AddWorktree(m) => {
                self.show_where_she_goes(&m.terminal, window, cx);
                self.project_add(&m.project, &m.terminal, &m.spawn, true, cx)
            }
        }
    }
}

impl Main {
    /// The Hub, at the island of the waifu a new one is asked for beside.
    fn show_where_she_goes(&mut self, terminal: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_tab != 0 {
            self.activate_tab(0, window, cx);
        }
        self.hub.update(cx, |h, cx| {
            h.focus_member(terminal, cx);
        });
    }
}
