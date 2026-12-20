//! What Main does when a menu page asks for something, and how it hands a page its data.
use super::{Action, Data, DebugAction, Page, workshop};
use companion_hub::world::{Member, basename};
use gpui::{AnyElement, Context, Window, prelude::*};
use std::collections::HashSet;
use std::rc::Rc;
use workshop::{apply_additive_toggle, set_worktree_base};

impl crate::Main {
    pub(crate) fn completion_panel(&mut self, kind: crate::panels::PanelKind, width: f64, cx: &mut Context<Self>) -> AnyElement {
        let page = kind.menu().expect("completion route");
        let mut warnings = Vec::new();
        if let Some(why) = &self.core.read(cx).down {
            warnings.push(companion_hub::copy::reconnecting(why));
        }
        if page == Page::Dispatch {
            warnings
                .extend(self.inbox.error.as_ref().map(|e| format!("Could not refresh signals; showing the last available entries. {e}")));
        }
        if page == Page::Board {
            warnings.extend([self.board_error.clone(), self.observe_error.clone()].into_iter().flatten());
        }
        if page == Page::Workshop {
            warnings.extend(self.settings_error.as_ref().map(|e| format!("Settings could not be read; changes will not be saved: {e}")));
        }
        if page == Page::Workshop {
            warnings.extend(self.notices.get("settings-save").cloned());
            warnings.extend(self.notices.get("worktree-base").cloned());
        }
        let data = Data {
            quests: self.quests(),
            members: Rc::new(self.hub_members.clone()),
            notices: self.inbox.notices.clone(),
            reviews: self.inbox.reviews.clone(),
            settings: self.settings.clone(),
            busy: self.busy.clone(),
            locked: self.locked.iter().cloned().collect(),
            // Only the Dispatch Hall shows requests; their text can be long.
            requests: if page == Page::Dispatch { self.hub.read(cx).pending_requests().clone() } else { Default::default() },
            answered: self.dispatch_answers.clone(),
            biomes: self.hub.read(cx).catalogue().biomes.iter().map(|b| (b.id.clone(), b.name.clone())).collect(),
            debug_islands: if page == Page::Workshop { self.hub.read(cx).debug_islands().to_vec() } else { vec![] },
            warnings,
            ready: self.core.read(cx).down.is_none() && (page != Page::Board || self.board.is_some() || self.snapshot.is_some()),
            signal: if page == Page::Workshop { self.signal.status.clone() } else { Default::default() },
            telegram: if page == Page::Workshop { self.telegram.status.clone() } else { Default::default() },
        };
        let view = self.menus[&page].clone();
        view.update(cx, |v, cx| v.set_data(data, width as f32, cx));
        view.cached(gpui::StyleRefinement::default().size_full()).into_any_element()
    }
    pub(crate) fn menu_action(&mut self, page: Page, action: &Action, window: &mut Window, cx: &mut Context<Self>) {
        use crate::panels::PanelKind;
        let kind = match page {
            Page::Board => PanelKind::QuestBoard,
            Page::Dispatch => PanelKind::NeedsYou,
            Page::Library => PanelKind::Library,
            Page::Workshop => PanelKind::Settings,
            Page::Routines => PanelKind::Routines,
        };
        let valid = |m: &Member, this: &Self, cx: &Context<Self>| {
            this.hub.read(cx).member_by_terminal(&m.terminal).is_some_and(|live| live.spawn == m.spawn)
        };
        match action {
            // In a tab there is no window to close: Escape leaves the Hall where it is, with the keyboard still in it.
            Action::Close if self.panel_tab(kind).is_some() => {
                if let Some(page) = kind.menu() {
                    self.menus[&page].update(cx, |v, cx| v.open(cx));
                }
            }
            Action::Close => self.close(&format!("panel-{}", kind.id()), cx),
            Action::Quest(id) => self.open_quest(id, window, cx),
            Action::Journal | Action::Projects => {
                let target = if matches!(action, Action::Journal) { PanelKind::Quests } else { PanelKind::Projects };
                if self.panel_open(target) {
                    self.leave_panel_tab();
                    self.raise(&format!("panel-{}", target.id()));
                } else {
                    self.toggle_panel(target, cx);
                }
            }
            Action::Chat(member, terminal) => {
                if valid(member, self, cx) && self.hall_tab_shown() {
                    self.open_beside_hall(member.clone(), *terminal, true, window, cx);
                } else if valid(member, self, cx) {
                    self.open_member(member.clone(), window, cx);
                    if *terminal && let Some(chat) = self.chat(&member.terminal) {
                        chat.update(cx, |v, cx| v.show_terminal(cx));
                    }
                } else {
                    self.toasts.push((
                        "Session ended".into(),
                        "This waifu is no longer running. Refresh the inbox to choose another session.".into(),
                    ));
                }
            }
            Action::DismissMember(member) => {
                if valid(member, self, cx) {
                    self.dismiss(member, cx);
                }
            }
            Action::Notice(n) => self.open_notice(n, window, cx),
            Action::DismissSeen(seen) => self.mark_notices(companion_state::inbox::Which::Seen(seen.clone()), "dismissed", cx),
            Action::Dismiss(id) => self.mark_notices(companion_state::inbox::Which::Id(id.clone()), "dismissed", cx),
            Action::Answer(member, id, word) => {
                // Only a request that still waits, of the session it was shown for.
                let waits =
                    self.hub.read(cx).pending_requests().get(&member.terminal).is_some_and(|a| &a.id == id && a.spawn == member.spawn);
                if !waits {
                    self.toasts.push(("No longer waiting".into(), "That request was answered elsewhere or withdrawn.".into()));
                } else if self.dispatch_answers.contains_key(id) {
                    // Answered a moment ago: the hook has not taken it yet.
                } else {
                    match self.state.write_answer(id, &companion_state::Answer::Word((*word).into())) {
                        Ok(true) => {
                            self.dispatch_answers.insert(id.clone(), (*word).into());
                        }
                        // Another view answered first, and that answer stands.
                        Ok(false) => {
                            self.toasts.push(("Already answered".into(), "That request was answered a moment ago elsewhere.".into()))
                        }
                        Err(e) => self.toasts.push(("Could not answer".into(), format!("{e}. Answer in the session's terminal."))),
                    }
                }
                // What is no longer waiting needs no record of its answer.
                let pending: HashSet<String> = self.hub.read(cx).pending_requests().values().map(|a| a.id.clone()).collect();
                self.dispatch_answers.retain(|id, _| pending.contains(id));
            }
            Action::Review(notice, approve) => {
                match companion_state::reviews::decide(&self.app_home, notice, *approve) {
                    Ok(done) => {
                        self.toasts.push((if *approve { "Approved" } else { "Rejected" }.into(), done));
                        // Decided: every notice about it goes, and the panels that show it read again.
                        self.mark_notices(companion_state::inbox::Which::Key(notice.key.clone()), "dismissed", cx);
                        self.memories.update(cx, |v, cx| v.reload(cx));
                    }
                    Err(why) => {
                        self.toasts.push(("Could not decide".into(), why));
                        self.refresh_inbox(true, cx);
                    }
                }
                cx.notify();
            }
            Action::Link(url) => crate::open_link(url, cx),
            Action::Locate(member) => {
                if valid(member, self, cx) {
                    if self.panel_tab(kind).is_none() {
                        self.close(&format!("panel-{}", kind.id()), cx);
                    }
                    self.jump_to_member(&member.terminal, window, cx);
                }
            }
            // In the Hall's tab, a chosen row shows its waifu's chat beside the Hall at once, ready to be written
            // in when the row was clicked. A row whose waifu is gone leaves that place empty.
            Action::Select(member, clicked) => {
                if self.hall_tab_shown() {
                    match member.as_ref().filter(|m| valid(m, self, cx)) {
                        Some(m) => self.open_beside_hall(m.clone(), false, *clicked, window, cx),
                        None => self.hall_chat = None,
                    }
                    cx.notify();
                }
            }
            Action::Highlight(member) => {
                let key = member.as_ref().filter(|m| valid(m, self, cx)).map(Member::key);
                self.hub.update(cx, |h, cx| h.highlight_member(key, cx));
            }
            Action::Toggle(key, on) => {
                if apply_additive_toggle(&mut self.settings, key, *on) {
                    self.apply_settings(cx);
                    return;
                }
                match *key {
                    "lighting" => self.settings.lighting.enabled = *on,
                    "ambient-only" => self.settings.lighting.ambient_only = *on,
                    "lighting-frozen" => self.settings.lighting.frozen = *on,
                    "lighting-debug" => self.settings.lighting.debug = *on,
                    "lighting-test" => self.settings.lighting.test_light = *on,
                    "reduced-motion" => self.settings.reduced_motion = *on,
                    "particles" => self.settings.particles = *on,
                    "pause-unfocused" => self.settings.pause_unfocused = *on,
                    "ambient-life" => self.settings.ambient_life = *on,
                    "idle-illumination" => self.settings.idle_illumination = *on,
                    "resonance-flow" => self.settings.resonance_flow = *on,
                    "sky-cycles" => self.settings.sky_cycles = *on,
                    "weather" => self.settings.weather = *on,
                    "lifecycle-effects" => self.settings.lifecycle_effects = *on,
                    "background-depth" => self.settings.background_depth = *on,
                    "atmospheric-veils" => self.settings.atmospheric_veils = *on,
                    "static-background" => self.settings.static_background = *on,
                    "combat-visuals" => self.settings.combat_visuals = *on,
                    "auto-verify-memories" => self.settings.auto_verify_memories = *on,
                    "away-digest" => self.settings.away_digest = *on,
                    _ => return,
                }
                self.apply_settings(cx);
            }
            Action::RosterEnabled(id, enabled) => {
                if !self.roster.characters.contains_key(id) {
                    return;
                }
                if *enabled {
                    self.settings.disabled_characters.remove(id);
                } else {
                    self.settings.disabled_characters.insert(id.clone());
                }
                self.apply_settings(cx);
            }
            Action::CharacterHarness(id, key, value) => {
                if !self.roster.characters.contains_key(id) {
                    return;
                }
                if key == "harness" {
                    if value.is_empty() {
                        self.settings.character_harnesses.remove(id);
                    } else if ["claude", "codex", "opencode"].contains(&value.as_str()) {
                        let pref = self.settings.character_harnesses.entry(id.clone()).or_default();
                        if pref.harness != *value {
                            pref.harness = value.clone();
                            pref.model.clear();
                            pref.efforts.clear();
                        }
                    } else {
                        return;
                    }
                } else if let Some(pref) = self.settings.character_harnesses.get_mut(id) {
                    if key == "model" {
                        pref.model = value.clone();
                        pref.efforts.entry(value.clone()).or_default();
                    } else if let Some(model) = key.strip_prefix("effort:") {
                        pref.efforts.insert(model.into(), value.clone());
                    }
                }
                self.apply_settings(cx);
            }
            Action::Harness(id, key, value) => {
                if !["claude", "codex", "opencode"].contains(&id.as_str()) {
                    return;
                }
                let pref = self.settings.harnesses.entry(id.clone()).or_default();
                if key == "enabled" {
                    pref.enabled = value == "true";
                } else if key == "model" {
                    pref.model = value.clone();
                    pref.efforts.entry(value.clone()).or_default();
                } else if let Some(model) = key.strip_prefix("effort:") {
                    pref.efforts.insert(model.into(), value.clone());
                }
                self.apply_settings(cx);
            }
            Action::IslandGrowth(value) => {
                self.settings.island_growth = (*value).clamp(50, 300);
                self.apply_settings(cx);
            }
            Action::WeatherDuration(value) => {
                self.settings.weather_cycle_minutes = (*value).clamp(3, 60);
                self.apply_settings(cx);
            }
            Action::SkyDuration(value) => {
                self.settings.sky_cycle_minutes = (*value).clamp(3, 60);
                self.apply_settings(cx);
            }
            Action::SkyVisits(value) => {
                self.settings.sky_visits_per_hour = (*value).min(6);
                self.apply_settings(cx);
            }
            Action::WeatherFrequency(value) => {
                self.settings.weather_frequency = (*value).min(100);
                self.apply_settings(cx);
            }
            Action::ResetProgress => {
                match companion_state::metaprogression::reset(&self.app_home, crate::chat::now_ms()) {
                    Ok(()) => self.toasts.push(("Back to zero".into(), "Bestiary defeat counts have been reset.".into())),
                    Err(e) => self.toasts.push(("Could not reset metaprogression".into(), e)),
                }
                cx.notify();
            }
            Action::Reseed(project) => {
                let result = self.hub.update(cx, |hub, cx| hub.reseed_island(project, cx));
                match result {
                    Ok(()) => self.toasts.push((
                        "Island re-seeded".into(),
                        format!("{} has a new landscape. Waifus and sessions are unchanged.", basename(project)),
                    )),
                    Err(e) => self.toasts.push(("Could not re-seed island".into(), e.to_string())),
                }
            }
            Action::WeatherIntensity(value) => {
                self.settings.weather_intensity = (*value).min(100);
                self.apply_settings(cx);
            }
            Action::MemoryPercent(percent) => {
                let bounds = companion_state::settings::MEMORY_PERCENT;
                self.settings.memory_percent = (*percent).clamp(*bounds.start(), *bounds.end());
                self.apply_settings(cx);
            }
            Action::MemoryGb(gb) => {
                let installed = companion_state::allocation::installed_bytes() / companion_state::allocation::GB;
                self.settings.memory_gb = if installed > 0 { (*gb).min(installed as u32) } else { *gb };
                self.apply_settings(cx);
            }
            Action::CpuPercent(percent) => {
                let bounds = companion_state::settings::CPU_PERCENT;
                self.settings.cpu_percent = (*percent).clamp(*bounds.start(), *bounds.end());
                self.apply_settings(cx);
            }
            Action::CpuCores(cores) => {
                self.settings.cpu_cores = (*cores).min(companion_state::allocation::installed_cores());
                self.apply_settings(cx);
            }
            Action::RoutinesChanged => self.routines_changed(cx),
            Action::Density(density) => {
                self.settings.particle_density = (*density).clamp(10, 400);
                self.apply_settings(cx);
            }
            Action::LightingPreset(preset) => {
                self.settings.lighting.preset = preset.clone();
                self.settings.lighting.system_clock = false;
                self.settings.lighting.normalize();
                self.apply_settings(cx);
            }
            Action::LightingValue(key, value) => {
                let light = &mut self.settings.lighting;
                match *key {
                    "brightness" => light.brightness = *value,
                    "resolution" => light.resolution = *value,
                    "max_lights" => light.max_lights = *value,
                    "test_intensity" => light.test_intensity = *value,
                    "test_radius" => light.test_radius = *value,
                    _ => {}
                }
                light.normalize();
                self.apply_settings(cx);
            }
            Action::Debug(action) => {
                let action = action.clone();
                self.hub.update(cx, |hub, cx| match action {
                    DebugAction::Add => {
                        hub.add_debug_island(cx);
                    }
                    DebugAction::Clear => hub.clear_debug_islands(cx),
                    DebugAction::Remove(id) => hub.remove_debug_island(id, cx),
                    DebugAction::Locate(id) => hub.locate_debug_island(id, cx),
                    DebugAction::Change(id, change) => hub.change_debug_island(id, change, cx),
                });
                cx.notify();
            }
            Action::WorktreeBase(project, base) => match set_worktree_base(&mut self.settings, project.as_deref(), base) {
                Ok(()) => {
                    self.notices.remove("worktree-base");
                    self.apply_settings(cx);
                }
                Err(e) => {
                    self.notices.insert("worktree-base".into(), e);
                }
            },
            Action::Telegram(action) => self.mobile_action(companion_state::telegram::Channel::Telegram, action.clone(), cx),
            Action::Signal(action) => self.mobile_action(companion_state::telegram::Channel::Signal, action.clone(), cx),
            Action::Biome(project, biome) => {
                if self.hub.read(cx).catalogue().biomes.iter().any(|b| &b.id == biome) {
                    self.settings.biomes.insert(project.clone(), biome.clone());
                    self.apply_settings(cx);
                }
            }
        }
        cx.notify();
    }
}
