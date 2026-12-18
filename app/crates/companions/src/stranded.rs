//! Waifus a restart stopped: the Mac or herdr-core went down under them, nobody dismissed them. The Hub
//! offers to resume them all at once, each on its own conversation (what the Hub's picked waifus' Rest
//! does); nothing restarts until the user says so.
use crate::Main;
use crate::helpers;
use crate::rpg::color;
use companion_hub::world::Member;
use companion_state::SpawnRecord;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px};
use hc_client::Terminal;
use hc_client::types::label;

/// `rest settle`'s answer when no live waifu holds the conversation (src/rest.ts `settleTakenOver`).
const NOBODY_HOLDS: &str = "No live waifu holds this conversation";

/// Why a program ended that was nobody's choice (herdr-core's `reason`): a restart of the Mac or the core,
/// a holder that died, the core stopped under it.
const STOPPED_UNDER_IT: [&str; 4] = ["stopped_by_restart", "holder_lost", "server_stop", "host_shutdown"];

/// The finished terminals that are still a waifu (labelled, with her own spawn record) and stopped under her,
/// newest first. Not one a Rest replaced (it names who took over). One whose conversation a live waifu already
/// holds is listed too: its Resume settles it with that waifu (`rest settle`) instead of starting a second
/// harness on the conversation.
pub(crate) fn stranded<'a>(
    terminals: impl IntoIterator<Item = &'a Terminal>,
    spawn_of: impl Fn(&str) -> Option<SpawnRecord>,
) -> Vec<Member> {
    let terminals: Vec<&Terminal> = terminals.into_iter().filter(|t| !t.address.contains('/')).collect();
    let mut gone: Vec<&Terminal> = terminals.into_iter().filter(|t| stopped_under_it(t)).collect();
    gone.sort_by_key(|t| std::cmp::Reverse(t.created_ms));
    gone.into_iter()
        .filter_map(|t| {
            let c = t.companion()?;
            let spawn = c.spawn.clone().filter(|s| !s.is_empty())?;
            let record = spawn_of(&t.address).filter(|r| r.spawn == spawn)?;
            let worktree = c.worktree.clone().unwrap_or_else(|| t.cwd.clone());
            Some(Member {
                terminal: t.address.clone(),
                spawn,
                character: c.character.clone(),
                state: None,
                news: false,
                project: c.project.clone().unwrap_or_else(|| worktree.clone()),
                worktree,
                name: String::new(),
                parent: c.parent.as_ref().map(|p| format!("{}:{}", p.terminal, p.spawn)).unwrap_or_default(),
                agent: c.agent.clone().unwrap_or(record.agent),
            })
        })
        .collect()
}

/// Finished under her, still labelled as a waifu, and not replaced: a Rest, or a `rest preview` that found her
/// conversation taken up elsewhere, marks the terminal with who took over.
fn stopped_under_it(t: &Terminal) -> bool {
    !t.is_live()
        && t.companion().is_some()
        && t.reason.as_deref().is_some_and(|r| STOPPED_UNDER_IT.contains(&r))
        && t.labels.get(label::RESTED).is_none_or(|v| v.is_empty())
}

impl Main {
    /// Looks again when the core's terminals changed. Spawn records are read only when the stopped terminals or
    /// the live waifus changed: one resumed or dismissed leaves the offer.
    pub(crate) fn find_stranded(&mut self, cx: &mut Context<Self>) {
        let core = self.core.read(cx);
        if core.down.is_some() {
            return;
        }
        let candidates: Vec<String> = core
            .table
            .iter()
            .filter(|t| stopped_under_it(t) || (t.is_live() && t.companion().is_some()))
            .map(|t| format!("{}:{}:{}", t.address, t.state, t.companion().and_then(|c| c.spawn).unwrap_or_default()))
            .collect();
        if candidates == self.stranded_seen {
            return;
        }
        self.stranded_seen = candidates;
        let found: Vec<Member> = stranded(core.table.iter(), |t| self.state.read_spawn(t))
            .into_iter()
            .filter(|m| self.roster.characters.contains_key(&m.character) && !self.stranded_declined.contains(&m.key()))
            .collect();
        if found != self.stranded {
            self.stranded = found;
            cx.notify();
        }
    }

    /// Ends the stopped sessions the user chose to dismiss. One whose conversation a live waifu already holds is
    /// settled with that waifu instead (`rest settle`): dismissing would fail the quests that waifu is doing.
    /// Each leaves the offer once her terminal changes; one the CLI refuses stays, with its notice.
    fn stranded_dismiss(&mut self, going: Vec<Member>, cx: &mut Context<Self>) {
        if self.bulk_busy {
            return;
        }
        // Nothing else is done to the offer's waifus until this is through.
        self.bulk_busy = true;
        let (repo, home) = (self.repo.clone(), self.app_home.clone());
        let task = cx.background_executor().spawn(async move {
            going
                .into_iter()
                .map(|m| {
                    let settled = helpers::run_cli(&repo, &home, "rest", &["settle".into(), m.terminal.clone(), m.spawn.clone()]);
                    (m, settled)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            let _ = this.update(cx, |this, cx| {
                this.bulk_busy = false;
                let mut kept = vec![];
                for (m, settled) in results {
                    match settled {
                        Ok(r) => this.settled(&m, &r, cx),
                        // Nobody took her conversation up: a dismissal fails only her own quests.
                        Err(e) if e.contains(NOBODY_HOLDS) => this.dismiss(&m, cx),
                        // Anything else (a Rest under way, her conversation in another folder): not dismissed.
                        Err(e) => kept.push(format!("{}: {e}", this.picked_name(&m))),
                    }
                }
                if !kept.is_empty() {
                    this.sticky_toasts.push(("Not dismissed".into(), kept.join("\n")));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Locked on her own terminal: dismissal leaves her.
    fn stranded_locked(&self, m: &Member, cx: &gpui::App) -> bool {
        self.core.read(cx).terminal(&m.terminal).and_then(|t| t.companion()).is_some_and(|c| c.locked)
    }

    /// The offer over the Hub while waifus a restart stopped are waiting. The picked waifus' bar wins.
    pub(crate) fn stranded_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.active_tab != 0 || self.stranded.is_empty() || !self.hub.read(cx).picked_members().is_empty() {
            return None;
        }
        let n = self.stranded.len();
        let button = |id: &str, label: String| crate::panels::button(id.to_string(), label).children(crate::probe::mark(id));
        let text = |s: String| div().flex_1().min_w_0().text_color(color("text")).child(s);
        let (fresh, resumable): (Vec<Member>, Vec<Member>) =
            self.stranded.iter().cloned().partition(|m| self.stranded_no_conversation.contains(&m.key()));
        let them = |v: &[Member]| if v.len() == 1 { "her" } else { "them" };
        let row = || div().flex().items_center().gap(px(crate::tokens::space::S));
        let mut rows = vec![];
        if self.stranded_dismissing {
            let (locked, going): (Vec<Member>, Vec<Member>) = self.stranded.iter().cloned().partition(|m| self.stranded_locked(m, cx));
            let mut question = if going.is_empty() {
                "Nobody here can be dismissed.".to_string()
            } else {
                format!("End {} for good? Their worktrees and archived chats are kept.", self.names(&going))
            };
            if !locked.is_empty() {
                question.push_str(&format!(" Locked, so kept: {}.", self.names(&locked)));
            }
            let count = going.len();
            rows.push(
                row()
                    .child(text(question))
                    .children((count > 0).then(|| {
                        button("stranded-dismiss-yes", format!("Dismiss {count}")).on_click(cx.listener(move |this, _, _, cx| {
                            this.stranded_dismissing = false;
                            this.stranded_dismiss(going.clone(), cx);
                            cx.notify();
                        }))
                    }))
                    .child(button("stranded-dismiss-no", "Cancel".into()).on_click(cx.listener(|this, _, _, cx| {
                        this.stranded_dismissing = false;
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        } else {
            if !resumable.is_empty() {
                let count = resumable.len();
                rows.push(
                    row()
                        .child(text(format!(
                            "{} stopped when the Mac or herdr-core restarted. Resume {}? Each starts again in its worktree and \
                             goes on with its conversation.",
                            self.names(&resumable),
                            them(&resumable)
                        )))
                        .child(
                            button("stranded-resume", if self.bulk_busy { "Resuming…".into() } else { format!("Resume {count}") })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if !this.bulk_busy {
                                        this.bulk_rest(resumable.clone(), window, cx);
                                    }
                                })),
                        )
                        .into_any_element(),
                );
            }
            if !fresh.is_empty() {
                // Never took a turn: nothing to resume, but the Inn can start her afresh from a handoff.
                let mut r = row().child(text(format!(
                    "{} had no conversation yet. Hand {} off at the Inn to start afresh, or dismiss {}.",
                    self.names(&fresh),
                    them(&fresh),
                    them(&fresh)
                )));
                for m in fresh.into_iter().take(3) {
                    let name = self.picked_name(&m);
                    r = r.child(
                        button(&format!("stranded-handoff-{}", m.terminal), format!("Hand off {name}"))
                            .on_click(cx.listener(move |this, _, window, cx| this.open_inn(m.clone(), window, cx))),
                    );
                }
                rows.push(r.into_any_element());
            }
            rows.push(
                row()
                    .child(div().flex_1())
                    .child(button("stranded-dismiss", "Dismiss…".into()).on_click(cx.listener(|this, _, _, cx| {
                        if !this.bulk_busy {
                            this.stranded_dismissing = true;
                            cx.notify();
                        }
                    })))
                    .child(button("stranded-later", "Not now".into()).on_click(cx.listener(|this, _, _, cx| {
                        this.stranded_declined.extend(this.stranded.drain(..).map(|m| m.key()));
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(110.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("stranded-bar")
                        .occlude()
                        .w(px(760.))
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .p(px(crate::tokens::space::M))
                        .bg(color("panel"))
                        .border_1()
                        .border_color(color("gold"))
                        .rounded(px(6.))
                        .child(
                            div()
                                .text_color(color("gold"))
                                .child(format!("{n} waifu{} stopped by a restart", if n == 1 { "" } else { "s" })),
                        )
                        .children(rows),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn terminal(address: &str, state: &str, reason: Option<&str>, character: &str, spawn: &str, worktree: &str, created: u64) -> Terminal {
        serde_json::from_value(json!({
            "address": address,
            "state": state,
            "reason": reason,
            "cwd": worktree,
            "created_ms": created,
            "labels": {
                "companion.character": character,
                "companion.spawn": spawn,
                "companion.agent": "claude",
                "companion.worktree": worktree,
                "companion.project": "/p",
                "companion.parent": "t0:root",
            },
        }))
        .unwrap()
    }

    fn record(terminal: &str, spawn: &str) -> SpawnRecord {
        serde_json::from_value(json!({"terminal": terminal, "character": "c", "agent": "codex", "spawn": spawn, "ts": 1})).unwrap()
    }

    fn records(have: &[(&str, &str)]) -> impl Fn(&str) -> Option<SpawnRecord> {
        let have: Vec<(String, String)> = have.iter().map(|(t, s)| (t.to_string(), s.to_string())).collect();
        move |t| have.iter().find(|(a, _)| a == t).map(|(a, s)| record(a, s))
    }

    #[test]
    fn a_restart_strands_the_waifus_still_labelled_with_their_own_record() {
        let ts = [
            terminal("t1", "finished", Some("stopped_by_restart"), "ann", "s1", "/w/a", 1),
            terminal("t2", "finished", Some("holder_lost"), "bea", "s2", "/w/b", 2),
            // Dismissed or quit: their own choice.
            terminal("t3", "finished", Some("killed"), "cay", "s3", "/w/c", 3),
            terminal("t4", "finished", Some("exited"), "dee", "s4", "/w/d", 4),
            // Live.
            terminal("t6", "live", None, "eve", "s6", "/w/e", 6),
            // No record of hers any more, or the record is another session's.
            terminal("t7", "finished", Some("stopped_by_restart"), "fay", "s7", "/w/f", 7),
            terminal("t8", "finished", Some("stopped_by_restart"), "gil", "s8", "/w/g", 8),
            // Another machine's.
            terminal("m/t9", "finished", Some("stopped_by_restart"), "hal", "s9", "/w/h", 9),
        ];
        let found = stranded(&ts, records(&[("t1", "s1"), ("t2", "s2"), ("t6", "s6"), ("t8", "older")]));
        let got: Vec<(&str, &str)> = found.iter().map(|m| (m.terminal.as_str(), m.spawn.as_str())).collect();
        assert_eq!(got, [("t2", "s2"), ("t1", "s1")]);
        assert_eq!(found[1].worktree, "/w/a");
        assert_eq!(found[1].project, "/p");
        assert_eq!(found[1].parent, "t0:root");
        assert_eq!(found[1].agent, "claude");
    }

    #[test]
    fn a_replaced_terminal_is_not_offered() {
        let mut rested = terminal("t1", "finished", Some("stopped_by_restart"), "ann", "s1", "/w/a", 1);
        rested.labels.insert(label::RESTED.into(), "t9:s9".into());
        let ts = [rested, terminal("t2", "finished", Some("stopped_by_restart"), "bea", "s2", "/w/b", 2)];
        let got: Vec<String> = stranded(&ts, records(&[("t1", "s1"), ("t2", "s2")])).into_iter().map(|m| m.terminal).collect();
        assert_eq!(got, ["t2"]);
    }

    #[test]
    fn two_sessions_of_one_waifu_in_one_folder_are_both_offered() {
        let ts = [
            terminal("t1", "finished", Some("stopped_by_restart"), "ann", "old", "/w/a", 1),
            terminal("t2", "finished", Some("stopped_by_restart"), "ann", "new", "/w/a", 2),
            // A live session of hers there does not hide them: a Rest marks the terminal it replaced.
            terminal("t3", "live", None, "ann", "other", "/w/a", 3),
        ];
        let found = stranded(&ts, records(&[("t1", "old"), ("t2", "new"), ("t3", "other")]));
        let got: Vec<&str> = found.iter().map(|m| m.terminal.as_str()).collect();
        assert_eq!(got, ["t2", "t1"]);
    }
}
