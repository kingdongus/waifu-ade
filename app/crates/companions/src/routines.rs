//! Running the user's routines (`companion_state::routines`): every half minute the app looks for runs due,
//! and puts each one's message in its waifu's chat queue, which sends it when the waifu is at rest. A chat
//! that is not open is made out of view for it, as for a queue left from the last run of the app. A waifu
//! with routines shows a clock on the Hub and, in its chat, the next run with "Pause until tomorrow".
use crate::Main;
use crate::chat::RoutineLine;
use companion_hub::world::{Member, basename};
use companion_state::routines::{self, Routine};
use gpui::{Context, Window};
use std::collections::HashSet;
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(30);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn offset() -> i32 {
    companion_chat::time::local_utc_offset_min() as i32
}

/// When a run is, as the user reads it: "09:00" today, "Tue 09:00" later.
pub(crate) fn when(at: u64, now: u64) -> String {
    let local = |ms: u64| (ms as i64 + i64::from(offset()) * 60_000).div_euclid(routines::DAY_MS as i64);
    let minutes = (at as i64 + i64::from(offset()) * 60_000).rem_euclid(routines::DAY_MS as i64) / 60_000;
    let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    match local(at) - local(now) {
        0 => time,
        1 => format!("tomorrow {time}"),
        _ => format!("{} {time}", routines::DAY_NAMES[(local(at) + 3).rem_euclid(7) as usize]),
    }
}

/// What a waifu's chat says of its routines: the next run, or how many; paused when all of them are.
fn routine_line(all: &[Routine], m: &Member, now: u64, offset: i32) -> Option<RoutineLine> {
    let mine: Vec<&Routine> = all.iter().filter(|r| r.enabled && r.character == m.character && r.project == m.project).collect();
    if mine.is_empty() {
        return None;
    }
    let paused = mine.iter().all(|r| r.paused_until.is_some_and(|u| u > now));
    let next = mine.iter().filter_map(|r| r.next_scheduled(now, offset).map(|t| (t, r.name.clone()))).min();
    let text = match next {
        Some((t, name)) if mine.len() == 1 => format!("{name} · next {}", when(t, now)),
        Some((t, name)) => format!("{} routines · next {name}, {}", mine.len(), when(t, now)),
        None => format!("{} routine{}", mine.len(), if mine.len() == 1 { "" } else { "s" }),
    };
    Some(RoutineLine { text, paused })
}

impl Main {
    /// Looks for routines due every half minute, from a moment after the start: the field's waifus first.
    pub(crate) fn watch_routines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(12)).await;
            loop {
                if this.update_in(cx, |m, window, cx| m.run_routines(window, cx)).is_err() {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// The live local waifu a routine is for: its character, in its project.
    fn routine_member(&self, r: &Routine) -> Option<Member> {
        self.hub_members.iter().find(|m| !m.terminal.contains('/') && m.character == r.character && m.project == r.project).cloned()
    }

    /// Gives each routine due now to its waifu, and says what became of it.
    pub(crate) fn run_routines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let home = companion_state::waifu_home();
        let Ok(all) = routines::read(&home) else { return };
        // Before the field has its waifus (just started, herdr-core not answering), nothing is given or missed.
        if self.hub_members.is_empty() || self.core.read(cx).client.is_none() {
            return self.show_routines(&all, cx);
        }
        let (now, offset) = (now_ms(), offset());
        let mut done: Vec<(String, u64, i64, Option<String>)> = vec![];
        for r in &all {
            let Some((at, day)) = r.due(now, offset) else { continue };
            // Given already in this run of the app (its record may not have been written): not again.
            if !self.routines_given.insert((r.id.clone(), day)) {
                continue;
            }
            let note = match self.routine_member(r) {
                None => Some(format!("{} was not on the field in {}.", self.name_of(&r.character).0, basename(&r.project))),
                Some(member) => {
                    let view = self.chat(&member.terminal).unwrap_or_else(|| {
                        let view = self.make_chat(&member, window, cx);
                        view.update(cx, |v, cx| v.sync_local_draft(window, cx));
                        view
                    });
                    if view.update(cx, |v, cx| v.queue_routine(r.text.clone(), cx)) {
                        let paused = view.read(cx).queue_is_paused();
                        if self.chat(&member.terminal).is_none() && !self.queued_chats.iter().any(|(t, _)| *t == member.terminal) {
                            self.queued_chats.push((member.terminal.clone(), view));
                        }
                        let who = self.name_of(&r.character).0;
                        if paused {
                            // A queue paused (the waifu rested since it was written): it waits for the user.
                            self.sticky_toasts.push((
                                format!("Routine · {}", r.name),
                                format!("Queued for {who}, whose queue is paused: open the chat to send it."),
                            ));
                        } else {
                            self.toasts.push((format!("Routine · {}", r.name), format!("Queued for {who}: sent when they are at rest.")));
                        }
                        None
                    } else {
                        Some("Its message could not be queued: the chat's queue could not be saved.".into())
                    }
                }
            };
            if let Some(n) = &note {
                self.sticky_toasts.push((format!("Routine · {}", r.name), n.clone()));
            }
            done.push((r.id.clone(), at, day, note));
        }
        let all = if done.is_empty() {
            all
        } else {
            // Written as given (or missed): the next run of the app does not give it again.
            match routines::update(&home, |list| {
                for (id, at, day, note) in &done {
                    if let Some(r) = list.iter_mut().find(|r| &r.id == id) {
                        r.last_run = Some(*at);
                        r.last_day = Some(*day);
                        r.note = note.clone();
                    }
                }
            }) {
                Ok(all) => all,
                Err(e) => {
                    self.sticky_toasts.push(("Routines".into(), format!("Could not record the runs: {e}")));
                    all
                }
            }
        };
        self.show_routines(&all, cx);
        cx.notify();
    }

    /// The Hub's clocks and each open chat's routine line, as the routines are now.
    pub(crate) fn show_routines(&mut self, all: &[Routine], cx: &mut Context<Self>) {
        let (now, offset) = (now_ms(), offset());
        let with: HashSet<(String, String)> = all.iter().filter(|r| r.enabled).map(|r| (r.character.clone(), r.project.clone())).collect();
        self.hub.update(cx, |h, cx| h.set_routined(with, cx));
        let chats: Vec<(Member, gpui::Entity<crate::chat::ChatView>)> = self
            .hub_members
            .iter()
            .filter_map(|m| {
                self.chat(&m.terminal)
                    .or_else(|| self.queued_chats.iter().find(|(t, _)| *t == m.terminal).map(|(_, v)| v.clone()))
                    .map(|v| (m.clone(), v))
            })
            .collect();
        for (m, view) in chats {
            let line = routine_line(all, &m, now, offset);
            view.update(cx, |v, cx| v.set_routine_line(line, cx));
        }
    }

    /// A chat just made: its routine line from the start.
    pub(crate) fn routine_line_for(&self, member: &Member) -> Option<RoutineLine> {
        let all = routines::read(&companion_state::waifu_home()).ok()?;
        routine_line(&all, member, now_ms(), offset())
    }

    /// "Pause until tomorrow" (or its undoing) for every routine of a waifu: no run before the next local day.
    /// Resuming goes on from now: the run the pause skipped is not given late.
    pub(crate) fn pause_routines(&mut self, member: &Member, pause: bool, cx: &mut Context<Self>) {
        let now = now_ms();
        let until = routines::tomorrow(now, offset());
        let result = routines::update(&companion_state::waifu_home(), |list| {
            for r in list.iter_mut().filter(|r| r.character == member.character && r.project == member.project) {
                r.paused_until = pause.then_some(until);
                if !pause {
                    r.created = r.created.max(now);
                }
            }
        });
        match result {
            Ok(all) => self.show_routines(&all, cx),
            Err(e) => self.sticky_toasts.push(("Routines".into(), format!("Could not pause them: {e}"))),
        }
        cx.notify();
    }

    /// The routines changed in the Workshop: clocks and lines follow at once.
    pub(crate) fn routines_changed(&mut self, cx: &mut Context<Self>) {
        if let Ok(all) = routines::read(&companion_state::waifu_home()) {
            self.show_routines(&all, cx);
        }
    }
}
