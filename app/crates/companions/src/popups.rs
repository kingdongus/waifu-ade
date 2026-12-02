//! Small menus anchored to something on the field: a worktree, a debug island, a waifu.
use super::{DIM, EDGE, GOLD, Main, PANEL, UBER, panels, ui};
use companion_hub::world::{Member, basename};
use gpui::prelude::*;
use gpui::{AnyElement, Context, MouseButton, div, px};
use ui::hex;

impl Main {
    pub(crate) fn worktree_popup(&self, path: String, x: f64, y: f64, cx: &mut Context<Self>) -> AnyElement {
        let members: Vec<_> = self.hub.read(cx).members().iter().filter(|m| m.worktree == path).cloned().collect();
        let (vw, vh) = self.viewport;
        let width = (if members.len() > 1 { 506f64 } else { 258f64 }).min((vw - 16.).max(100.));
        let height = (vh - 32.).clamp(100., 800.);
        let card_w = crate::party_cards::width(width - 26.);
        let mut portraits = div()
            .id("worktree-portraits")
            .w_full()
            .min_h_0()
            .flex_1()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(crate::tokens::space::L))
            .overflow_y_scroll();
        if members.is_empty() {
            portraits = portraits.child("No waifus in this worktree.");
        }
        for member in members {
            portraits = portraits.child(self.companion_card(&member, card_w, "worktree", true, cx));
        }
        div()
            .id("worktree-popup-layer")
            .track_focus(&self.worktree_popup_focus)
            .role(gpui::Role::Dialog)
            .aria_label("Worktree waifus")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.worktree_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.worktree_menu = None;
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    this.worktree_menu = None;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                div()
                    .id("worktree-popup")
                    .absolute()
                    .left(px(x.min(vw - width - 8.).max(8.) as f32))
                    .top(px(y.min(vh - height - 8.).max(8.) as f32))
                    .w(px(width as f32))
                    .h(px(height as f32))
                    .min_h_0()
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::M))
                    .bg(hex(PANEL))
                    .border_1()
                    .border_color(hex(EDGE))
                    .rounded(px(8.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().flex().justify_between().child(basename(&path).to_string()).child(
                        panels::button("worktree-popup-close".into(), "×".into()).on_click(cx.listener(|this, _, _, cx| {
                            this.worktree_menu = None;
                            cx.notify();
                        })),
                    ))
                    .child(portraits),
            )
            .into_any_element()
    }

    /// A debug island's settings, opened from its name on the field: how many waifus it has, how
    /// many of them work, the worktrees they are spread over, its weather and biome, and its
    /// removal. Clicking elsewhere or Escape closes it. None when the island is gone.
    pub(crate) fn debug_popup(&self, id: u32, x: f64, y: f64, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::hub::debug_islands::{Change, Weather};
        let island = self.hub.read(cx).debug_islands().iter().find(|i| i.id == id).cloned()?;
        let biomes: Vec<(String, String)> = std::iter::once((String::new(), "By its name".to_string()))
            .chain(self.hub.read(cx).catalogue().biomes.iter().map(|b| (b.id.clone(), b.name.clone())))
            .collect();
        let (vw, vh) = self.viewport;
        let (width, height) = (320f64.min((vw - 16.).max(100.)), 400f64.min((vh - 16.).max(100.)));
        let set = |id_: String, title: &str, change: Change, on: bool, cx: &mut Context<Self>| {
            // The chosen one of a set is marked in its label: the skin draws the button's face.
            panels::button(id_, if on { format!("● {title}") } else { title.to_string() }).flex_none().on_click(cx.listener(
                move |this, _, _, cx| {
                    this.hub.update(cx, |hub, cx| hub.change_debug_island(id, change.clone(), cx));
                    cx.notify();
                },
            ))
        };
        let row = |title: &str| {
            div()
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .child(div().flex_1().min_w_0().text_color(hex(DIM)).child(title.to_string()))
        };
        let mut body =
            div().id("debug-popup-body").min_h_0().flex_1().overflow_y_scroll().flex().flex_col().gap(px(crate::tokens::space::S));
        for (key, title, value, min, max, change) in island.counts() {
            let mut line = row(title);
            if key == "waifus" {
                line = line.child(set(format!("debug-popup-{key}-less5"), "−5", change(value.saturating_sub(5).max(min)), false, cx));
            }
            line = line
                .child(set(format!("debug-popup-{key}-less"), "−", change(value.saturating_sub(1).max(min)), false, cx))
                .child(div().w(px(30.)).flex_none().text_center().child(value.to_string()))
                .child(set(format!("debug-popup-{key}-more"), "+", change((value + 1).min(max)), false, cx));
            if key == "waifus" {
                line = line.child(set(format!("debug-popup-{key}-more5"), "+5", change((value + 5).min(max)), false, cx));
            }
            body = body.child(line);
        }
        let mut weather = div().flex().flex_wrap().gap(px(crate::tokens::space::S));
        for kind in Weather::ALL {
            weather = weather.child(set(
                format!("debug-popup-weather-{}", kind.id()),
                kind.short(),
                Change::Weather(kind),
                island.weather == kind,
                cx,
            ));
        }
        body = body.child(
            div().flex().flex_col().gap(px(crate::tokens::space::XS)).child(div().text_color(hex(DIM)).child("Weather")).child(weather),
        );
        // The biomes are many: step through them.
        let at = biomes.iter().position(|(biome, _)| *biome == island.biome.clone().unwrap_or_default()).unwrap_or(0);
        let step = |to: usize| Change::Biome(Some(biomes[to % biomes.len()].0.clone()).filter(|b| !b.is_empty()));
        body = body.child(
            row("Biome")
                .child(set("debug-popup-biome-back".into(), "‹", step(at + biomes.len() - 1), false, cx))
                .child(div().w(px(120.)).flex_none().text_center().overflow_hidden().whitespace_nowrap().child(biomes[at].1.clone()))
                .child(set("debug-popup-biome-next".into(), "›", step(at + 1), false, cx)),
        );
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.debug_menu = None;
            cx.notify();
        };
        Some(
            div()
                .id("debug-popup-layer")
                .track_focus(&self.worktree_popup_focus)
                .role(gpui::Role::Dialog)
                .aria_label("Debug island settings")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| close(this, cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| close(this, cx)))
                .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        close(this, cx);
                    }
                }))
                .child(
                    div()
                        .id("debug-popup")
                        .absolute()
                        .left(px(x.min(vw - width - 8.).max(8.) as f32))
                        .top(px(y.min(vh - height - 8.).max(8.) as f32))
                        .w(px(width as f32))
                        .max_h(px(height as f32))
                        .p(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::M))
                        .bg(hex(PANEL))
                        .border_1()
                        .border_color(hex(EDGE))
                        .rounded(px(8.))
                        .text_size(px(crate::tokens::text::BODY))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div().flex().items_center().justify_between().child(div().text_color(hex(GOLD)).child(island.title())).child(
                                panels::button("debug-popup-close".into(), "×".into())
                                    .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                            ),
                        )
                        .child(body)
                        .child(div().flex().justify_end().child(
                            panels::button("debug-popup-remove".into(), "Remove island".into()).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.hub.update(cx, |hub, cx| hub.remove_debug_island(id, cx));
                                    close(this, cx);
                                },
                            )),
                        )),
                )
                .into_any_element(),
        )
    }

    /// Open chat, and ☢ to remove this companion (its worktree stays). Clicking elsewhere closes it.
    pub(crate) fn sprite_menu(&self, m: Member, x: f64, y: f64, cx: &mut Context<Self>) -> AnyElement {
        let (vw, vh) = self.viewport;
        // Padding, the buttons (Lock only for a waifu of this Mac) and their gaps, and the rule above Dismiss with its margins.
        let remote = m.terminal.contains('/');
        let buttons = if remote { 4.0 } else { 5.0 };
        let (w, h) = (200.0, 6.0 * 2.0 + buttons * 38.0 + buttons * 4.0 + 1.0 + 2.0 * 4.0);
        let (uber_key, uber_on) = (m.key(), self.settings.uber.contains(&m.key()));
        let (x, y) = (x.min(vw - w - 8.0).max(0.0), y.min(vh - h - 8.0).max(0.0));
        let busy = self.busy.contains(&format!("dismiss:{}", m.key()));
        let locked = self.is_locked(&m);
        let name = self.roster.characters.get(&m.character).map_or(m.character.clone(), |c| c.name.clone());
        let (open, open_tab, lock, remove) = (m.clone(), m.clone(), m.clone(), m);
        div()
            .id("sprite-menu-layer")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("sprite-menu")
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .w(px(w as f32))
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::XS))
                    .bg(hex(PANEL))
                    .border_1()
                    .border_color(hex(EDGE))
                    .rounded(px(8.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(panels::button("sprite-menu-chat".into(), "Open chat".into()).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.menu = None;
                            this.open_member(open.clone(), window, cx);
                        },
                    )))
                    .child(panels::button("sprite-menu-tab".into(), "Open in a tab".into()).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.menu = None;
                            this.open_tab(open_tab.clone(), window, cx);
                        },
                    )))
                    .child(
                        panels::button("sprite-menu-uber".into(), if uber_on { "Ubermode on".into() } else { "Ubermode off".into() })
                            .gap(px(crate::tokens::space::XS))
                            .children(crate::ui::uber_rune(&self.repo, 14., uber_on))
                            .text_color(hex(if uber_on { UBER } else { GOLD }))
                            .tooltip(|window, cx| {
                                gpui_component::tooltip::Tooltip::new("While on, this Mac does not go to sleep").build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = None;
                                this.toggle_uber(&uber_key, cx);
                            })),
                    )
                    .when(!remote, |menu| {
                        menu.child(
                            panels::button("sprite-menu-lock".into(), if locked { "Unlock".into() } else { "Lock".into() })
                                .gap(px(crate::tokens::space::XS))
                                .child(crate::ui::action_icon(if locked {
                                    crate::ui::ActionIcon::Lock
                                } else {
                                    crate::ui::ActionIcon::Unlock
                                }))
                                .tooltip(move |window, cx| {
                                    gpui_component::tooltip::Tooltip::new(if locked {
                                        "Locked: nothing dismisses her until she is unlocked"
                                    } else {
                                        "Lock against dismissal"
                                    })
                                    .build(window, cx)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.menu = None;
                                    this.set_locked(&lock, !locked, cx);
                                })),
                        )
                    })
                    // Dismissing ends the session: a rule sets it apart from what comes before.
                    .child(div().h(px(1.)).my(px(crate::tokens::space::XS)).bg(hex(EDGE)))
                    .child(
                        panels::button("sprite-menu-remove".into(), if busy { "Dismissing…".into() } else { format!("☢ Dismiss {name}") })
                            .text_color(hex(if remote || busy || locked { DIM } else { crate::tokens::ERROR }))
                            .tooltip(move |window, cx| {
                                gpui_component::tooltip::Tooltip::new(if remote {
                                    "Remote waifus cannot be dismissed here"
                                } else if locked {
                                    "Locked: unlock her to dismiss"
                                } else {
                                    "Dismiss only this waifu; keep the worktree"
                                })
                                .build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = None;
                                if !remote && !locked {
                                    this.dismiss(&remove, cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}
