//! The tab bar and the bottom bar's buttons, retained between frames. The Hub redraws the window at
//! the display's rate while anything walks; these two look the same until a tab, a count or an open
//! panel changes. Each is a view of its own: Main works out what it shows (a key) every frame, and
//! while the key stands still GPUI replays the view's last drawing instead of building, laying out
//! and painting its elements again. The frame a key changes in, the view is drawn in the flow as
//! before, so nothing is ever shown late.
//!
//! The tab bar is built from its key alone: `Main::tab_bar` has no access to the window's state,
//! only a `Wire` to attach listeners with, so whatever it shows has to be in `TabsKey`.
use crate::{Main, PanelKind, TAB_H, Tab};
use companion_hub::world::{self, Member, basename};
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, StyleRefinement, WeakEntity, Window, div, px};

/// What a retained piece's builder may do with the window: attach listeners, which run later, on
/// an input event. It cannot read the window's state while drawing.
pub(crate) struct Wire<'a, 'b>(&'a Context<'b, Main>);

impl Wire<'_, '_> {
    pub fn listener<E: ?Sized>(
        &self,
        f: impl Fn(&mut Main, &E, &mut Window, &mut Context<Main>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        self.0.listener(f)
    }
}

#[derive(Clone, Copy)]
enum Piece {
    Tabs,
    Bar,
}

pub(crate) struct ChromeView {
    main: WeakEntity<Main>,
    piece: Piece,
}

impl Render for ChromeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let piece = self.piece;
        self.main
            .update(cx, |m, cx| match piece {
                Piece::Tabs => match &m.chrome.tabs_key {
                    Some(key) => Main::tab_bar(key, &m.repo, &Wire(cx)),
                    None => div().into_any_element(),
                },
                Piece::Bar => m.bar_buttons(window, cx),
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// What a tab's chip shows.
#[derive(Clone, PartialEq)]
pub(crate) enum Chip {
    Hub,
    Archive,
    Panel(crate::PanelKind),
    Terminal {
        address: String,
        title: String,
    },
    Chat {
        character: String,
        /// The character's name and plate colour from the roster (the id and no colour if unknown).
        name: String,
        plate: Option<String>,
        /// The colour of the companion's state dot.
        status: u32,
        /// The waifu waits for the user: it asks, or has a reply not yet read. The tab shows a dot.
        waiting: bool,
        /// The project's folder name.
        project: String,
        /// The worktree's name as the user knows it; empty in the project's own folder.
        worktree: String,
        agent: String,
        /// Shown as a terminal, not as a chat.
        terminal: bool,
    },
}

/// Everything the tab bar is drawn from.
#[derive(Clone, PartialEq)]
pub(crate) struct TabsKey {
    pub chips: Vec<Chip>,
    pub active: usize,
    /// How many chips after the Hub's are pinned.
    pub pinned: usize,
    /// Notifications that came since the inbox was last opened, and whether it is open.
    pub unseen: usize,
    pub bell_open: bool,
    /// A new terminal tab is being started.
    pub launching: bool,
    /// `waifu install` has put the helpers in place.
    pub installed: bool,
    /// The connected herdr-core's version when it is too old to save terminals reliably.
    pub old_core: Option<String>,
    /// The active chat's session and whether it is in Ubermode, where it has a live companion.
    pub uber: Option<(String, bool)>,
}

/// Everything the bottom bar is drawn from. Width selects the centered or scrollable
/// layout; counts and open destinations invalidate the retained drawing.
#[derive(Clone, PartialEq)]
pub(crate) struct BarKey {
    buttons: Vec<(Option<usize>, bool)>,
    hidden: bool,
    width: u32,
}

pub(crate) struct Chrome {
    tabs: Entity<ChromeView>,
    bar: Entity<ChromeView>,
    tabs_key: Option<TabsKey>,
    bar_key: Option<BarKey>,
}

impl Chrome {
    pub(crate) fn invalidate_bar(&mut self, cx: &mut Context<Main>) {
        self.bar_key = None;
        self.bar.update(cx, |_, cx| cx.notify());
    }
    pub fn new(cx: &mut Context<Main>) -> Self {
        let main = cx.weak_entity();
        Self {
            tabs: cx.new(|_| ChromeView { main: main.clone(), piece: Piece::Tabs }),
            bar: cx.new(|_| ChromeView { main, piece: Piece::Bar }),
            tabs_key: None,
            bar_key: None,
        }
    }
}

impl Main {
    fn tabs_key(&self, cx: &Context<Self>) -> TabsKey {
        let hub = self.hub.read(cx);
        let live = |member: &Member| hub.member_by_terminal(&member.terminal).cloned();
        TabsKey {
            chips: self
                .tabs
                .iter()
                .map(|t| match t {
                    Tab::Hub => Chip::Hub,
                    Tab::Terminal { address, cwd, view, .. } => {
                        let title = &view.read(cx).title;
                        Chip::Terminal {
                            address: address.clone(),
                            title: if title.is_empty() { format!("Terminal · {}", basename(cwd)) } else { title.clone() },
                        }
                    }
                    Tab::Archive { .. } => Chip::Archive,
                    Tab::Panel { kind } => Chip::Panel(*kind),
                    Tab::Chat { member, terminal, .. } => {
                        let live = live(member).unwrap_or_else(|| member.clone());
                        let ch = self.roster.characters.get(&live.character);
                        Chip::Chat {
                            name: ch.map_or_else(|| live.character.clone(), |c| c.name.clone()),
                            plate: ch.map(|c| c.plate.clone()),
                            status: world::Status::of(live.state.as_deref(), live.news).color(),
                            waiting: matches!(
                                world::Status::of(live.state.as_deref(), live.news),
                                world::Status::NeedsYou | world::Status::NewReply
                            ),
                            project: basename(&live.project).to_string(),
                            worktree: if live.worktree == live.project {
                                String::new()
                            } else if live.name.is_empty() {
                                world::worktree_label(basename(&live.worktree))
                            } else {
                                live.name.clone()
                            },
                            agent: live.agent,
                            character: live.character,
                            terminal: *terminal,
                        }
                    }
                })
                .collect(),
            active: self.active_tab,
            pinned: self.pinned_tabs,
            unseen: self.notifications.unseen(),
            bell_open: self.bell_open,
            launching: self.terminal_launch_pending,
            installed: crate::helpers::helper_path(&self.app_home, "companion-observe").exists(),
            old_core: self.core.read(cx).outdated(),
            uber: match self.tabs.get(self.active_tab) {
                Some(Tab::Chat { member, .. }) => live(member).map(|m| (m.key(), self.settings.uber.contains(&m.key()))),
                _ => None,
            },
        }
    }

    /// The tab bar: replayed while it shows the same thing as in the last frame.
    pub(crate) fn retained_tab_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let key = self.tabs_key(cx);
        let steady = self.chrome.tabs_key.as_ref() == Some(&key);
        self.chrome.tabs_key = Some(key);
        let view = self.chrome.tabs.clone();
        if steady {
            // The bar's own box, as `tab_bar` gives it.
            view.cached(StyleRefinement::default().flex_none().h(px(TAB_H)).w_full().min_w_0()).into_any_element()
        } else {
            view.into_any_element()
        }
    }

    /// The bottom bar's buttons: replayed while they show the same thing as in the last frame, at
    /// the height that frame measured.
    pub(crate) fn retained_bar_buttons(&mut self, hidden: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let key = BarKey {
            buttons: PanelKind::ALL.into_iter().map(|kind| (self.panel_count(kind, cx), self.panel_open(kind))).collect(),
            hidden,
            // The window's width now: the page's own is measured a frame late.
            width: f32::from(window.viewport_size().width).to_bits(),
        };
        let steady = self.chrome.bar_key.as_ref() == Some(&key);
        self.chrome.bar_key = Some(key);
        self.bar_hidden = hidden;
        let view = self.chrome.bar.clone();
        if steady {
            let height = self.menu_dock.height.get();
            view.cached(StyleRefinement::default().relative().w_full().flex_none().h(px(height))).into_any_element()
        } else {
            view.into_any_element()
        }
    }
}
