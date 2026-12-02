//! The Party panel: waifus by project and worktree, a message to several at once, adding one and dismissing one.
use super::{button, small, text_box};
use crate::ui::hex;
use crate::{Content, DIM, GOLD, Main, Tab, WorktreeMode, helpers};
use companion_chat::colors;
use companion_hub::world::{Member, basename, worktree_label};
use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, SharedString, Stateful, div, px};
use serde_json::{Value, json};

/// What the last broadcast did, per recipient.
pub struct BroadcastReport {
    pub text: String,
    pub results: Vec<(String, String, bool, String)>, // terminal, character, ok, note
}

/// Top-level companions, those nobody on the field spawned, unless `everyone`.
pub fn broadcast_receivers(members: &[Member], everyone: bool) -> Vec<Member> {
    if everyone {
        return members.to_vec();
    }
    let on_field: std::collections::HashSet<String> = members.iter().map(Member::key).collect();
    members.iter().filter(|m| m.parent.is_empty() || m.parent == m.key() || !on_field.contains(&m.parent)).cloned().collect()
}

impl Main {
    pub(super) fn party_panel(&mut self, list_w: f64, cx: &mut Context<Self>) -> AnyElement {
        let members = self.hub_members.clone();
        // Memories are in the toolbar, and each card opens its waifu's: the Party has no button of its own for them.
        let mut root = div().id("party-hud").w_full().min_w_0().flex().flex_col().gap(px(crate::tokens::space::S));
        if members.is_empty() {
            return root.child(small("No waifus".into(), DIM)).into_any_element();
        }
        // The projects, as the Quest Board and the Dispatch Hall have them: a rail on the left, each with how many
        // waifus it has; the cards of the chosen one (or of all) on the right. A narrow window has no room for both.
        let mut projects: Vec<String> = vec![];
        for m in &members {
            if !projects.contains(&m.project) {
                projects.push(m.project.clone());
            }
        }
        if !self.party_project.is_empty() && !projects.contains(&self.party_project) {
            self.party_project.clear();
        }
        let rail_w = 220.;
        let with_rail = list_w >= 640.;
        let rail = with_rail.then(|| {
            let mut rail = div()
                .id("party-rail")
                .w(px(rail_w as f32))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::S))
                .child(div().text_color(hex(crate::GOLD)).child("Projects"));
            for project in std::iter::once(String::new()).chain(projects.iter().cloned()) {
                let n = members.iter().filter(|m| project.is_empty() || m.project == project).count();
                let name = if project.is_empty() { "All projects".to_string() } else { basename(&project).to_string() };
                let chosen = self.party_project == project;
                let p = project.clone();
                let id = format!("party-filter-{project}");
                rail = rail.child(
                    self.reach(&id, button(id.clone(), format!("{name} · {n}")), cx)
                        .w_full()
                        .when(chosen, |d| d.border_2().border_color(hex(crate::GOLD)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.party_project = p.clone();
                            cx.notify();
                        })),
                );
            }
            rail
        });
        let list_w = if with_rail { list_w - rail_w - f64::from(crate::tokens::space::L) } else { list_w };
        let members: Vec<Member> =
            members.into_iter().filter(|m| !with_rail || self.party_project.is_empty() || m.project == self.party_project).collect();
        // Locked and Ubermode narrow the cards further, each on its own or both together; each says how many it would show.
        let uber = |m: &Member| self.settings.uber.contains(&m.key());
        let (locked_n, uber_n) = (members.iter().filter(|m| self.is_locked(m)).count(), members.iter().filter(|m| uber(m)).count());
        let mut filters = div().flex().flex_wrap().gap(px(crate::tokens::space::S)).items_center();
        for (id, label, n, on, icon) in [
            ("party-only-locked", "Locked", locked_n, self.party_locked, crate::ui::action_icon(crate::ui::ActionIcon::Lock)),
            (
                "party-only-uber",
                "Ubermode",
                uber_n,
                self.party_uber,
                div().children(crate::ui::uber_rune(&self.repo, 16., true)).into_any_element(),
            ),
        ] {
            filters = filters.child(
                self.reach(id, button(id.into(), format!("{label} · {n}")), cx)
                    .gap(px(crate::tokens::space::XS))
                    .child(icon)
                    .when(on, |d| d.border_2().border_color(hex(crate::GOLD)))
                    .aria_label(format!("Show only {} waifus ({n})", label.to_lowercase()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if id == "party-only-locked" {
                            this.party_locked = !this.party_locked;
                        } else {
                            this.party_uber = !this.party_uber;
                        }
                        cx.notify();
                    })),
            );
        }
        root = root.child(filters);
        let members: Vec<Member> =
            members.into_iter().filter(|m| (!self.party_locked || self.is_locked(m)) && (!self.party_uber || uber(m))).collect();
        if members.is_empty() {
            let which = match (self.party_locked, self.party_uber) {
                (true, true) => "No waifu here is both locked and in Ubermode.",
                (true, false) => "No waifu here is locked.",
                _ => "No waifu here is in Ubermode.",
            };
            root = root.child(small(which.into(), DIM));
        }
        if let Some(n) = self.notices.get("dismiss") {
            root = root.child(small(n.clone(), 0xeee5d3));
        }
        let summary = |group: &[Member]| {
            let working = group.iter().filter(|m| m.state.as_deref() == Some("working")).count();
            let blocked = group.iter().filter(|m| m.state.as_deref() == Some("blocked")).count();
            {
                use companion_hub::world::Status;
                if blocked > 0 {
                    format!("{} · {}", Status::Working.count(working), Status::NeedsYou.count(blocked))
                } else {
                    Status::Working.count(working)
                }
            }
        };
        // The keyboard comes into the Party on the first waifu's card.
        if let (Some(nav), Some(first)) = (&self.building_nav, members.first()) {
            nav.home(crate::keynav::FREE, &format!("party-{}-open", first.key()));
        }
        let group_width = f64::max(1.0, list_w - 12.0);
        let card_w = crate::party_cards::width(group_width - 10.);
        let show_children = members.iter().any(|m| self.child_row(m).is_some_and(|r| !r.children.is_empty()));
        let card_h = if show_children { 176.0 } else { 156.0 };
        let mut by_project: Vec<(String, Vec<Member>)> = vec![];
        for m in &members {
            match by_project.iter_mut().find(|(p, _)| *p == m.project) {
                Some((_, l)) => l.push(m.clone()),
                None => by_project.push((m.project.clone(), vec![m.clone()])),
            }
        }
        for (project, group) in by_project {
            let pkey = format!("project:{project}");
            let shut = self.party_collapsed.contains(&pkey);
            let eligible = group.iter().find(|m| m.can_launch()).cloned();
            let mut header = div()
                .w_full()
                .min_w_0()
                .min_h(px(crate::controls::DEFAULT))
                .flex()
                .gap(px(crate::tokens::space::M))
                .items_center()
                .child(self.group_toggle(&pkey, basename(&project).to_string(), &summary(&group), shut, true, cx));
            if let Some(source) = eligible {
                let busy = self.is_busy(&format!("project-add:{project}"));
                let (p, t, s) = (project.clone(), source.terminal.clone(), source.spawn.clone());
                let id = format!("party-project-add-{project}");
                header =
                    header.child(square(self.reach(&id, button(id.clone(), if busy { "…".into() } else { "+".into() }), cx)).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.project_add(&p, &t, &s, false, cx);
                        }),
                    ));
            }
            if let Some(n) = self.notices.get(&format!("project-add:{project}")) {
                header = header.child(small(n.clone(), 0xeee5d3));
            }
            let mut block = div()
                .id(SharedString::from(format!("party-project-{project}")))
                .w_full()
                .min_w_0()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::S))
                .child(header);
            if !shut {
                let mut worktrees: Vec<String> = vec![];
                for m in &group {
                    if !worktrees.contains(&m.worktree) {
                        worktrees.push(m.worktree.clone());
                    }
                }
                for path in worktrees {
                    let wt: Vec<Member> = group.iter().filter(|m| m.worktree == path).cloned().collect();
                    block =
                        block.child(self.worktree_group(&path, &wt, &project, (group_width, card_w, card_h), show_children, &summary, cx));
                }
            }
            root = root.child(block);
        }
        match rail {
            Some(rail) => div()
                .w_full()
                .min_w_0()
                .flex()
                .items_start()
                .gap(px(crate::tokens::space::L))
                .child(rail)
                .child(root.flex_1())
                .into_any_element(),
            None => root.into_any_element(),
        }
    }

    /// A project's or a worktree's heading, which folds its group: the chevron, the name in the panels'
    /// heading face (a project's larger), and how many work there.
    pub(super) fn group_toggle(
        &self,
        key: &str,
        name: String,
        summary: &str,
        shut: bool,
        project: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let k = key.to_string();
        let id = format!("party-toggle-{key}");
        self.reach(&id, div().id(SharedString::from(id.clone())), cx)
            .focus_visible(|d| d.text_color(hex(crate::GOLD)))
            // A click leaves the keyboard where it was (a text field), as a button's does.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .gap(px(crate::tokens::space::S))
            .items_center()
            .text_color(hex(colors::LIGHT))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.party_collapsed.remove(&k) {
                    this.party_collapsed.insert(k.clone());
                }
                cx.notify();
            }))
            .child(crate::ui::action_icon(if shut { crate::ui::ActionIcon::Folded } else { crate::ui::ActionIcon::Unfolded }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_family(crate::tokens::HEADING_FONT)
                    .text_size(px(if project { crate::tokens::text::SECTION } else { crate::tokens::text::EMPHASIS }))
                    .child(name),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_size(px(crate::tokens::text::BODY))
                    .text_color(hex(DIM))
                    .child(summary.to_string()),
            )
    }

    /// One worktree's block in the Party HUD: `name · branch`, `+`, rename, ☢, and its companions' cards.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn worktree_group(
        &self,
        path: &str,
        group: &[Member],
        project: &str,
        (group_width, card_w, card_h): (f64, f64, f64),
        show_children: bool,
        summary: &dyn Fn(&[Member]) -> String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = self.workspace_row(path);
        let name = Some(group[0].name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| row.map(|r| r.name.clone()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| worktree_label(basename(path)));
        let branch = row.map(|r| r.branch.clone()).unwrap_or_default();
        let heading = if branch.is_empty() { name.clone() } else { format!("{name} · {branch}") };
        let source = group.iter().find(|m| m.can_launch()).cloned();
        let wkey = format!("worktree:{path}");
        let shut = self.party_collapsed.contains(&wkey);
        let mut controls = div().flex_none().flex().gap(px(crate::tokens::space::S)).items_center();
        if let Some(src) = &source {
            let add_key = format!("add:{path}");
            let busy = self.is_busy(&add_key);
            let (p, t) = (path.to_string(), src.terminal.clone());
            let id = format!("party-add-{path}");
            controls = controls.child(
                square(self.reach(&id, button(id.clone(), if busy { "…".into() } else { "+".into() }), cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.add_companion(&p, &t, false, cx))),
            );
            let (m1, m2) = (src.clone(), src.clone());
            let id = format!("party-rename-{path}");
            controls = controls.child(square(self.reach(&id, button(id.clone(), "✎".into()), cx)).on_click(cx.listener(
                move |this, ev: &gpui::ClickEvent, _, cx| {
                    let (ox, oy, _, _) = this.page_box.get();
                    this.rename_at = Some((f64::from(ev.position().x) - ox, f64::from(ev.position().y) - oy));
                    this.edit_worktree(&m1, WorktreeMode::Rename, cx);
                },
            )));
            let main = path == project;
            let id = format!("party-nuke-{path}");
            controls = controls.child(
                square(self.reach(&id, button(id.clone(), "☢".into()), cx))
                    .text_color(hex(if main { 0xf0bc75 } else { crate::tokens::ERROR }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_worktree(&m2, if main { WorktreeMode::RemoveProject } else { WorktreeMode::Delete }, cx);
                    })),
            );
        }
        let mut block = div()
            .id(SharedString::from(format!("party-worktree-{path}")))
            .flex_none()
            .w(px(group_width as f32))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .p(px(crate::tokens::space::M))
            .rounded(px(4.))
            .border_1()
            .border_color(hex(colors::DARK))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .min_h(px(crate::controls::DEFAULT))
                    .flex()
                    .gap(px(crate::tokens::space::M))
                    .items_center()
                    .child(self.group_toggle(&wkey, heading, &summary(group), shut, false, cx))
                    .child(controls),
            );
        if let Some(n) = self.notices.get(&format!("add:{path}")) {
            block = block.child(div().w_full().text_size(px(crate::tokens::text::CAPTION)).text_color(hex(colors::LIGHT)).child(n.clone()));
        }
        if !shut {
            let mut cards = div().w_full().min_w_0().flex().flex_wrap().items_start().gap(px(crate::tokens::space::L));
            for m in group {
                cards = cards.child(self.party_card(m, card_w, card_h, show_children, cx));
            }
            block = block.child(cards);
        }
        block
    }

    pub(super) fn broadcast_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let members = self.hub_members.clone();
        let everyone = self.broadcast_everyone;
        let top = broadcast_receivers(&members, false);
        let receivers = if everyone { members.clone() } else { top.clone() };
        let (n, children) = (receivers.len(), members.len() - top.len());
        let busy = self.broadcast_busy;
        let mut panel = div()
            .id("broadcast-panel")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .child(text_box(&self.broadcast_text, false).w_full().relative().children(crate::probe::mark("broadcast-text")))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .items_center()
                    .child(div().id("broadcast-count").text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(if n > 0 {
                        format!("Reaches {n} waifu{}", if n == 1 { "" } else { "s" })
                    } else {
                        "No waifus to reach".to_string()
                    }))
                    .children((n > 0).then(|| {
                        self.reach("broadcast-show", div().id("broadcast-show"), cx)
                            .focus_visible(|d| d.underline())
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(GOLD))
                            .cursor_pointer()
                            .child(if self.broadcast_show { "▾ Hide recipients" } else { "▸ Show recipients" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.broadcast_show = !this.broadcast_show;
                                cx.notify();
                            }))
                    }))
                    .child(div().flex_1())
                    .child(
                        self.reach(
                            "broadcast-send",
                            button("broadcast-send".into(), if busy { "Sending…".into() } else { "Send".into() }),
                            cx,
                        )
                        .when(n == 0 || busy, |d| d.text_color(hex(DIM)))
                        .on_click(cx.listener(|this, _, _, cx| this.send_broadcast(cx))),
                    ),
            );
        if self.broadcast_show {
            let mut list =
                div().id("broadcast-receivers").w_full().min_w_0().flex().flex_col().gap(px(crate::tokens::space::XS)).pl(px(4.));
            for m in &receivers {
                let (name, plate) = self.name_of(&m.character);
                let worktree = if m.name.is_empty() { worktree_label(basename(&m.worktree)) } else { m.name.clone() };
                list = list.child(
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .items_center()
                        .text_size(px(crate::tokens::text::BODY))
                        .child(div().text_color(plate).child(name))
                        .child(div().text_color(hex(DIM)).whitespace_nowrap().overflow_hidden().child(format!(
                            "{} · {worktree} · {}",
                            basename(&m.project),
                            m.terminal
                        ))),
                );
            }
            panel = panel.child(list);
        }
        panel = panel.child(
            self.reach("broadcast-everyone", div().id("broadcast-everyone"), cx)
                .focus_visible(|d| d.text_color(hex(GOLD)))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .flex()
                .gap(px(crate::tokens::space::S))
                .items_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.broadcast_everyone = !this.broadcast_everyone;
                    cx.notify();
                }))
                .child(
                    div()
                        .text_size(px(crate::tokens::text::EMPHASIS))
                        .text_color(hex(if everyone { GOLD } else { DIM }))
                        .child(if everyone { "☑" } else { "☐" }),
                )
                .child(
                    div()
                        .text_size(px(crate::tokens::text::BODY))
                        .child(format!("Everyone, including the {children} spawned by other waifus")),
                ),
        );
        if let Some(report) = &self.broadcast_report {
            let shown = if report.text.chars().count() > 60 {
                format!("{}…", report.text.chars().take(59).collect::<String>())
            } else {
                report.text.clone()
            };
            let mut list = div()
                .id("broadcast-results")
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::XS))
                .pt(px(4.))
                .child(small(format!("Last broadcast · “{shown}”"), DIM));
            for (terminal, character, ok, note) in &report.results {
                let (name, plate) = self.name_of(character);
                list = list.child(
                    div()
                        .id(SharedString::from(format!("broadcast-result-{terminal}")))
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .items_center()
                        .text_size(px(crate::tokens::text::BODY))
                        .child(div().text_color(hex(if *ok { 0x5fcf85 } else { crate::tokens::ERROR })).child(if *ok {
                            "✓"
                        } else {
                            "✗"
                        }))
                        .child(div().text_color(plate).child(name))
                        .child(div().text_color(hex(DIM)).child(format!("{terminal} · {note}"))),
                );
            }
            panel = panel.child(list);
        }
        panel.into_any_element()
    }

    /// One `terminal.send` per receiver, all at once; the field as it is now decides who.
    pub(crate) fn send_broadcast(&mut self, cx: &mut Context<Self>) {
        let text = self.broadcast_text.read(cx).value().trim().to_string();
        let receivers = broadcast_receivers(&self.hub_members, self.broadcast_everyone);
        if text.is_empty() || self.broadcast_busy || receivers.is_empty() {
            return;
        }
        let Some(client) = self.core.read(cx).client.clone() else {
            self.broadcast_report = Some(BroadcastReport {
                text,
                results: vec![("—".into(), String::new(), false, companion_hub::copy::NOT_CONNECTED.into())],
            });
            cx.notify();
            return;
        };
        self.broadcast_busy = true;
        self.broadcast_report = None;
        self.broadcast_show = false; // the outcome list takes the room
        cx.notify();
        let sends: Vec<(String, String)> = receivers.iter().map(|m| (m.terminal.clone(), m.character.clone())).collect();
        let message = text.clone();
        let task = cx.background_executor().spawn(async move {
            sends
                .into_iter()
                .map(|(terminal, character)| {
                    let r = client.call::<Value>("terminal.send", json!({"terminal": terminal, "text": message}));
                    match r {
                        Ok(_) => (terminal, character, true, "sent".to_string()),
                        Err(e) => (
                            terminal,
                            character,
                            false,
                            if e.kind() == Some("blocked") { "waiting on you in their terminal".to_string() } else { e.to_string() },
                        ),
                    }
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            let _ = this.update(cx, |m, cx| {
                m.broadcast_busy = false;
                let all_ok = results.iter().all(|r| r.2);
                // What was delivered is shown on its way: a letter from the Signal Bell to each receiver.
                let reached: Vec<String> = results.iter().filter(|r| r.2).map(|r| r.0.clone()).collect();
                m.hub.update(cx, |h, cx| h.bell_mail(&reached, cx));
                m.broadcast_report = Some(BroadcastReport { text: text.clone(), results });
                // The field clears only when it still holds the message that went out, never a newer draft.
                if all_ok && m.broadcast_text.read(cx).value().trim() == text {
                    m.clear_broadcast_text = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A random companion in the worktree of this companion. `follow`: asked for away from where she will show
    /// (the Wayfinder): say so, and open her chat on the Hub when she arrives.
    pub(crate) fn add_companion(&mut self, worktree: &str, terminal: &str, follow: bool, cx: &mut Context<Self>) {
        let key = format!("add:{worktree}");
        let k = key.clone();
        if follow {
            self.toasts.push(("New waifu".into(), format!("A waifu is on the way to {}…", basename(worktree))));
        }
        self.run_action(
            key,
            "companion-add",
            vec![terminal.to_string()],
            true,
            move |this, result, cx| {
                if let Ok(v) = &result {
                    let w = helpers::warnings(v);
                    if !w.is_empty() {
                        this.notices.insert(k, w);
                    }
                }
                if follow {
                    this.follow_arrival(&result);
                }
                cx.notify();
            },
            cx,
        );
    }

    /// After a waifu was asked for from the Wayfinder: her chat opens when she is on the field, or it says why not.
    fn follow_arrival(&mut self, result: &Result<serde_json::Value, String>) {
        match result {
            Ok(v) => match v.get("terminal").and_then(|t| t.as_str()) {
                Some(t) => self.arriving = Some((t.to_string(), std::time::Instant::now())),
                None => self.toasts.push(("New waifu".into(), "The waifu was started, but the helper did not say where.".into())),
            },
            Err(e) => self.toasts.push(("New waifu".into(), format!("No waifu could be started: {e}"))),
        }
    }

    /// A new worktree off the main checkout with a random companion. `follow`: as for `add_companion`.
    pub(crate) fn project_add(&mut self, project: &str, terminal: &str, spawn: &str, follow: bool, cx: &mut Context<Self>) {
        let key = format!("project-add:{project}");
        let (k, pkey) = (key.clone(), format!("project:{project}"));
        if follow {
            self.toasts.push(("New worktree".into(), format!("A waifu is on the way to a new worktree in {}…", basename(project))));
        }
        self.run_action(
            key,
            "companion-project-add",
            vec![terminal.to_string(), spawn.to_string()],
            true,
            move |this, result, cx| {
                if let Ok(v) = &result {
                    this.party_collapsed.remove(&pkey);
                    let w = helpers::warnings(v);
                    if !w.is_empty() {
                        this.notices.insert(k, w);
                    }
                }
                if follow {
                    this.follow_arrival(&result);
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Companions gone (dismissed, or removed with their worktree): each waves goodbye in a toast, and its
    /// chats close, floating or in a tab.
    pub(crate) fn farewell(&mut self, leaving: &[(String, String)], cx: &mut Context<Self>) {
        for (terminal, name) in leaving {
            self.toasts.push((String::new(), format!("{name} waves goodbye…")));
            self.close_chats_of(terminal);
        }
        cx.notify();
    }

    fn close_chats_of(&mut self, terminal: &str) {
        self.wins.retain(|w| !matches!(&w.content, Content::Chat { member, .. } if member.terminal == terminal));
        while let Some(i) = self.tab_of(terminal) {
            if self.remove_tab(i).is_none() {
                break;
            }
        }
    }

    /// Companions dismissed outside this window (from the command line, or by an agent that started
    /// them): a chat whose terminal no longer carries a waifu closes, as the app's own Dismiss closes
    /// it. A session that only ended keeps its labels and its chat; a remote one may just be out of
    /// reach; and without the core nothing is known.
    pub(crate) fn farewell_departed(&mut self, cx: &mut Context<Self>) {
        let core = self.core.read(cx);
        if core.down.is_some() {
            return;
        }
        let gone = |terminal: &str| !terminal.contains('/') && core.terminal(terminal).and_then(|t| t.companion()).is_none();
        let mut leaving: Vec<(String, String)> = self
            .wins
            .iter()
            .filter_map(|w| match &w.content {
                Content::Chat { member, .. } => Some(member),
                _ => None,
            })
            .chain(self.tabs.iter().filter_map(|t| match t {
                Tab::Chat { member, .. } => Some(member),
                _ => None,
            }))
            .filter(|m| gone(&m.terminal))
            .map(|m| (m.terminal.clone(), m.character.clone()))
            .collect();
        if leaving.is_empty() {
            return;
        }
        leaving.sort();
        leaving.dedup();
        // A Dismiss or a worktree removal under way here says goodbye itself once it is done.
        let ours = self.worktree_edit.as_ref().is_some_and(|e| e.busy) || self.busy.iter().any(|k| k.starts_with("dismiss:"));
        if ours {
            for (terminal, _) in &leaving {
                self.close_chats_of(terminal);
            }
            cx.notify();
        } else {
            let leaving: Vec<_> = leaving.into_iter().map(|(t, c)| (t, self.name_of(&c).0)).collect();
            self.farewell(&leaving, cx);
        }
    }

    /// The locked waifus, as the core's labels say: called whenever the core changes, it redraws only when they did.
    pub(crate) fn sync_locks(&mut self, cx: &mut Context<Self>) {
        let core = self.core.read(cx);
        if core.down.is_some() {
            return;
        }
        let now: std::collections::BTreeSet<String> =
            core.companions().into_iter().filter(|t| t.companion().is_some_and(|c| c.locked)).map(|t| t.address).collect();
        if now != self.locked {
            self.locked = now;
            cx.notify();
        }
    }

    /// Whether a waifu is locked: nothing dismisses it until it is unlocked.
    pub(crate) fn is_locked(&self, member: &Member) -> bool {
        self.locked.contains(&member.terminal)
    }

    /// Locks or unlocks one local waifu (`waifu lock|unlock`). A failure shows in the Party and in its chat.
    pub(crate) fn set_locked(&mut self, member: &Member, on: bool, cx: &mut Context<Self>) {
        if member.terminal.contains('/') {
            return;
        }
        let terminal = member.terminal.clone();
        self.run_action(
            format!("lock:{}", member.key()),
            if on { "lock" } else { "unlock" },
            vec![member.terminal.clone(), member.spawn.clone()],
            false,
            move |this, result, cx| {
                match result {
                    Ok(_) => {
                        // The label's event follows; the set changes now, so no frame shows the old state.
                        if on {
                            this.locked.insert(terminal.clone());
                        } else {
                            this.locked.remove(&terminal);
                        }
                    }
                    Err(e) => this.chat_error(&terminal, e, cx),
                }
            },
            cx,
        );
    }

    /// Shows an action's failure in a waifu's chat, if one is open: the chat's buttons have no notice of their own.
    pub(crate) fn chat_error(&mut self, terminal: &str, error: String, cx: &mut Context<Self>) {
        if let Some(chat) = self.chat(terminal) {
            chat.update(cx, |v, cx| {
                v.error = Some(error);
                cx.notify();
            });
        }
    }

    /// Stop one companion, keep its worktree, archive its chat.
    pub(crate) fn dismiss(&mut self, member: &Member, cx: &mut Context<Self>) {
        if member.terminal.contains('/') {
            return;
        }
        if self.is_locked(member) {
            let (name, _) = self.name_of(&member.character);
            let said = format!("{name} is locked: unlock {name} to dismiss.");
            // A removal waiting on this dismissal stops waiting, and says why.
            if let Some(e) = self.worktree_edit.as_mut().filter(|e| e.busy) {
                e.busy = false;
                e.error = Some(said.clone());
            }
            self.notices.insert("dismiss".into(), said);
            cx.notify();
            return;
        }
        let key = format!("dismiss:{}", member.key());
        let (name, _) = self.name_of(&member.character);
        let terminal = member.terminal.clone();
        let gone = member.clone();
        self.run_action(
            key,
            "companion-dismiss",
            vec![member.terminal.clone(), member.spawn.clone()],
            true,
            move |this, result, cx| {
                match result {
                    Ok(v) => {
                        let w = helpers::warnings(&v);
                        if w.is_empty() {
                            this.notices.remove("dismiss");
                        } else {
                            this.notices.insert("dismiss".into(), w);
                        }
                        this.farewell(&[(terminal.clone(), name.clone())], cx);
                    }
                    Err(e) => {
                        let e = format!("Dismiss {name}: {e}");
                        this.chat_error(&terminal, e.clone(), cx);
                        this.notices.insert("dismiss".into(), e);
                    }
                }
                this.project_dismissed(&gone, cx);
                cx.notify();
            },
            cx,
        );
    }
}

/// A panel button with a sign for a label (+, ✎, ☢): square, at a panel button's height, the sign in its middle.
fn square(button: Stateful<Div>) -> Stateful<Div> {
    button.w(px(crate::controls::DEFAULT)).h(px(crate::controls::DEFAULT)).px_0().py_0().justify_center().items_center()
}
