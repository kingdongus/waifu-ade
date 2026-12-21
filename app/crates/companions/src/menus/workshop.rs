//! The Workshop page: every setting, grouped by what it changes, with the projects, harnesses, roster and debug islands.
use super::{Action, Choice, DebugAction, MenuView, searching};
use crate::hub::debug_islands;
use crate::rpg::color;
use companion_hub::world::basename;
use companion_state::settings::{AppSettings, BASE_DEFAULT, BASE_HEAD, valid_base};
use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use gpui_component::{
    IndexPath,
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectEvent, SelectState},
    slider::{Slider, SliderEvent, SliderState},
    switch::Switch,
};

/// Whether every word of the search is somewhere in `value`, whatever the case. No search finds
/// everything.
/// The two rules a worktree base can follow, as the selectors offer them.
/// What moving the slider `key` to `value` asks for.
fn slider_action(key: &str, value: u32) -> Action {
    match key {
        "Particle density" => Action::Density(value),
        "Island growth" => Action::IslandGrowth(value),
        "Weather cycle duration" => Action::WeatherDuration(value),
        "Sky cycle duration" => Action::SkyDuration(value),
        "Weather frequency" => Action::WeatherFrequency(value),
        "Sky visitors" => Action::SkyVisits(value),
        "Weather intensity" => Action::WeatherIntensity(value),
        "Memory allocation" => Action::MemoryPercent(value),
        "Fixed memory size" => Action::MemoryGb(value),
        "Processor allocation" => Action::CpuPercent(value),
        "Fixed number of cores" => Action::CpuCores(value),
        _ => Action::LightingValue("brightness", value),
    }
}

pub(super) fn base_rules() -> Vec<(String, String)> {
    vec![(BASE_DEFAULT.into(), "Remote default branch".into()), (BASE_HEAD.into(), "Current checkout".into())]
}

/// What a base choice does to the settings: `Err` names a branch git could misread.
pub(super) fn set_worktree_base(settings: &mut AppSettings, project: Option<&str>, base: &str) -> Result<(), String> {
    match project {
        None => settings.worktree_base = if base == BASE_HEAD { BASE_HEAD } else { BASE_DEFAULT }.into(),
        Some(project) if base.is_empty() => {
            settings.worktree_bases.remove(project);
        }
        Some(project) if valid_base(base) => {
            settings.worktree_bases.insert(project.into(), base.into());
        }
        Some(_) => return Err(format!("\"{base}\" is not a branch name new worktrees can start from.")),
    }
    Ok(())
}

/// Whether a block that belongs to `section` and answers to `words` is shown while `open` is the
/// open section: without a search, the open section's blocks; with one, the blocks it finds, in
/// whatever section.
// UI polarity changes only: preserve existing settings files and renderer semantics.
pub(super) fn apply_additive_toggle(settings: &mut AppSettings, key: &str, on: bool) -> bool {
    match key {
        "background-motion" => settings.static_background = !on,
        "local-lights" => settings.lighting.ambient_only = !on,
        "animated-lighting" => settings.lighting.frozen = !on,
        "system-clock" => settings.lighting.system_clock = on,
        _ => return false,
    }
    true
}

pub(super) fn accessibility_effect(key: &str, settings: &AppSettings, system_reduced: bool) -> String {
    let effect = match key {
        "particles" | "Particle density" | "resonance-flow" => "effect paused",
        "background-motion" | "background-depth" | "atmospheric-veils" => "background held still",
        "animated-lighting" | "lighting" | "local-lights" => "lights held steady",
        "time-of-day" => "instant transitions",
        "sky-cycles" | "Sky cycle duration" | "Weather cycle duration" | "weather" | "Weather intensity" | "Weather frequency" => {
            "static weather; cycle paused"
        }
        "ambient-life" => "wildlife held still",
        "Sky visitors" => "visitors hidden",
        "combat-visuals" => "simplified combat motion",
        "lifecycle-effects" => "edge effects hidden",
        "Island growth" => "plant transitions simplified",
        _ => return String::new(),
    };
    // These renderer paths also honor the system Reduce Motion preference.
    let system_applies = system_reduced
        && matches!(
            key,
            "sky-cycles"
                | "Sky cycle duration"
                | "Weather cycle duration"
                | "weather"
                | "Weather intensity"
                | "Weather frequency"
                | "Sky visitors"
                | "combat-visuals"
                | "lifecycle-effects"
        );
    let mut reasons = Vec::new();
    if settings.reduced_motion {
        reasons.push(format!("Reduced motion: {effect}"));
    } else if system_applies {
        reasons.push(format!("System reduced motion: {effect}"));
    }
    if settings.pause_unfocused && key != "time-of-day" {
        reasons.push("Pauses when app is unfocused".into());
    }
    reasons.join(" · ")
}

impl MenuView {
    pub(super) fn accessibility_card(&self, key: &str, settings: &AppSettings, system_reduced: bool) -> Div {
        let card = self.card();
        if accessibility_effect(key, settings, system_reduced).is_empty() { card } else { card.border_1().border_color(color("gold")) }
    }

    pub(super) fn accessibility_notice(&self, key: &str, settings: &AppSettings, system_reduced: bool) -> Div {
        let notice = accessibility_effect(key, settings, system_reduced);
        if notice.is_empty() {
            div()
        } else {
            div().relative().text_size(px(crate::tokens::text::BODY)).text_color(color("gold")).child(format!("⚑ {notice}"))
        }
    }

    pub(super) fn selector(
        &mut self,
        key: String,
        items: Vec<(String, String)>,
        selected: String,
        action: impl Fn(String) -> Action + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let signature = format!("{items:?}:{selected}");
        if !self.selectors.get(&key).is_some_and(|(sig, _)| sig == &signature) {
            let index = items.iter().position(|(id, _)| id == &selected).map(IndexPath::new);
            let choices = items.into_iter().map(|(id, title)| Choice { id, title }).collect::<Vec<_>>();
            let state = cx.new(|cx| SelectState::new(SearchableVec::new(choices), index, window, cx).searchable(true));
            cx.subscribe(&state, move |_, _, event: &SelectEvent<SearchableVec<Choice>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    cx.emit(action(value.clone()));
                }
            })
            .detach();
            self.selectors.insert(key.clone(), (signature, state));
        }
        // A check opens a selector by what it chooses (its accessibility label).
        let mark = crate::probe::mark(&format!("select:{key}"));
        div()
            .relative()
            .w_full()
            .children(mark)
            .child(Select::new(&self.selectors[&key].1).accessibility_label(key).w_full())
            .child(div().absolute().right(px(10.)).top(px(5.)).text_color(color("gold")).child("▾"))
            .into_any_element()
    }

    pub(super) fn slider(
        &mut self,
        key: &'static str,
        value: u32,
        min: f32,
        max: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.stepped_slider(key, value, min, max, 5., window, cx)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn stepped_slider(
        &mut self,
        key: &'static str,
        value: u32,
        min: f32,
        max: f32,
        step: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.sliders.entry(key.into()).or_insert_with(|| {
            let state = cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(value as f32));
            cx.subscribe(&state, move |_, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    cx.emit(slider_action(key, value.start().round() as u32));
                }
            })
            .detach();
            state
        });
        if state.read(cx).value().start() != value as f32 {
            state.update(cx, |s, cx| s.set_value(value as f32, window, cx));
        }
        // Reached by the arrow keys too: Left and Right then move it a step, Up and Down go on.
        let id = format!("slider-{key}");
        let holder = div()
            .id(SharedString::from(id.clone()))
            .w_full()
            .py(px(8.))
            .px(px(4.))
            .rounded(px(4.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(color("goldHighlight")))
            .on_key_down(cx.listener(move |_, e: &gpui::KeyDownEvent, _, cx| {
                let step = match e.keystroke.key.as_str() {
                    "left" => -step,
                    "right" => step,
                    _ => return,
                };
                if !e.keystroke.modifiers.modified() {
                    cx.emit(slider_action(key, (value as f32 + step).clamp(min, max).round() as u32));
                    cx.stop_propagation();
                }
            }))
            .child(Slider::new(state).accessibility_label(key));
        self.spot(&id, holder, cx).into_any_element()
    }

    /// A switch the arrow keys reach: Enter or Space turns it over, as a click does. `emit` says what turning it
    /// to a state asks for.
    pub(super) fn keyed_switch(
        &self,
        id: &str,
        switch: Switch,
        on: bool,
        emit: impl Fn(bool) -> Action + 'static,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let emit = std::rc::Rc::new(emit);
        let click = emit.clone();
        // The holder is the switch's one place for the keyboard: a switch that took it itself would turn over
        // once more as Enter or Space came up.
        let switch = switch.tab_stop(false).on_click(cx.listener(move |_, on: &bool, _, cx| cx.emit(click(*on))));
        let key = format!("{id}-key");
        let (mine, pressed) = (key.clone(), key.clone());
        let holder = div()
            .id(SharedString::from(key.clone()))
            .rounded(px(4.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(color("goldHighlight")))
            // A click leaves the keyboard here too (after the switch took it), so that the arrows go on from it.
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |v, _, window, cx| {
                    v.nav.focus(&pressed, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |v, e: &gpui::KeyDownEvent, window, cx| {
                if matches!(e.keystroke.key.as_str(), "enter" | "space")
                    && !e.keystroke.modifiers.modified()
                    && v.nav.focused(window).is_some_and(|(_, id)| id == mine)
                {
                    cx.emit(emit(!on));
                    cx.stop_propagation();
                }
            }))
            .child(switch);
        self.spot(&key, holder, cx)
    }

    pub(super) fn workshop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let s = self.data.settings.clone();
        let mut body = div().flex().flex_col().gap(px(crate::tokens::space::M));
        // Keep each feature's switches and values together, rather than grouping by widget type.
        let groups: &[(&str, &str, &[&str])] = &[
            ("graphics", "Weather", &["weather", "weather intensity", "weather cycle duration", "weather frequency"]),
            ("graphics", "Clouds and shadows", &["sky-cycles", "sky cycle duration"]),
            ("graphics", "Island appearance", &["lifecycle-effects", "island growth", "particles", "particle density"]),
            ("graphics", "Distant scenery", &["background-depth", "atmospheric-veils", "background-motion", "sky visitors"]),
            ("graphics", "Life and activity", &["ambient-life", "combat-visuals", "resonance-flow"]),
            ("lighting", "World lighting", &["lighting", "local-lights", "idle-illumination", "animated-lighting"]),
            ("memories", "Personal memories", &["auto-verify-memories"]),
            ("companions", "Coming back", &["away-digest"]),
            ("accessibility", "Motion and power", &["reduced-motion", "pause-unfocused"]),
        ];
        for &(section, title, keys) in groups {
            if !searching(&self.query) && self.section != section {
                continue;
            }
            if !searching(&self.query) {
                body = body.child(div().mt(px(12.)).text_size(px(crate::tokens::text::SECTION)).text_color(color("gold")).child(title));
            }
            for key in keys {
                body = self.workshop_toggles(body, &s, key, cx);
                body = self.workshop_graphics(body, &s, key, window, cx);
            }
            if section == "lighting" {
                body = self.workshop_lighting(body, &s, window, cx);
            }
        }
        let body = self.workshop_allocation(body, &s, window, cx);
        let body = self.workshop_snippets(body, window, cx);
        let body = self.workshop_projects(body, &s, window, cx);
        let body = self.workshop_telegram(body, window, cx);
        let body = self.workshop_signal(body, cx);
        let body = self.workshop_harnesses(body, &s, window, cx);
        let body = self.workshop_roster(body, &s, window, cx);
        let body = self.workshop_debug(body, window, cx);
        let mut body = body;
        if self.shows("metaprogression", "Back to zero reset bestiary kills defeats metaprogression") {
            let mut card = self
                .card()
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::M))
                .child(div().text_color(color("gold")).child("Metaprogression"))
                .child(self.label("Back to zero clears all bestiary defeat counts. Waifus, quests, Key Items and settings are kept."));
            if self.reset_armed {
                card = card
                    .child(self.label("Reset all defeat counts? This cannot be undone."))
                    .child(self.button("progress-reset-confirm", "Reset counts to zero", Action::ResetProgress, cx).on_click(cx.listener(
                        |v, _, _, cx| {
                            v.reset_armed = false;
                            cx.notify();
                        },
                    )))
                    .child(crate::panels::button("progress-reset-cancel".into(), "Cancel".into()).on_click(cx.listener(|v, _, _, cx| {
                        v.reset_armed = false;
                        cx.notify();
                    })));
            } else {
                card = card.child(crate::panels::button("progress-reset".into(), "Back to zero".into()).on_click(cx.listener(
                    |v, _, _, cx| {
                        v.reset_armed = true;
                        cx.notify();
                    },
                )));
            }
            body = body.child(card);
        }
        // A page says what is not obvious about its settings. That a setting is kept is expected, and not said.
        // A search shows settings of every page: no page's note is about them.
        let note = match self.section.as_str() {
            _ if super::searching(&self.query) => None,
            "debug" => Some("Debug islands are simulations: no sessions behind their waifus, nothing saved, gone when the app restarts."),
            "memories" => Some("New proposals use this setting immediately. Existing memories keep their verification state."),
            _ => None,
        };
        body.children(note.map(|words| self.label(words))).into_any_element()
    }

    /// Render a switch at its position within a feature group.
    pub(super) fn workshop_toggles(&mut self, mut body: Div, s: &AppSettings, selected: &str, cx: &mut Context<Self>) -> Div {
        let settings = [
            (
                "graphics",
                "lifecycle-effects",
                "Island materialization",
                "Subtle edge traces while islands appear, grow or retire.",
                s.lifecycle_effects,
            ),
            (
                "graphics",
                "sky-cycles",
                "Sky cycles",
                "Cloud banks, distant discoveries, passing shadows and occasional exceptional skies.",
                s.sky_cycles,
            ),
            ("graphics", "weather", "Weather systems", "Island-local weather, independent of waifu activity.", s.weather),
            (
                "graphics",
                "resonance-flow",
                "Resonance flow",
                "Small contributions travel from working islands to the Beacon.",
                s.resonance_flow,
            ),
            (
                "graphics",
                "background-depth",
                "Distant scenery",
                "Ruins, floating fragments and rear mist. Off restores the original background.",
                s.background_depth,
            ),
            (
                "graphics",
                "atmospheric-veils",
                "Atmospheric veils",
                "Soft haze and crossing fog between the distant layers.",
                s.atmospheric_veils,
            ),
            (
                "lighting",
                "idle-illumination",
                "Idle illumination",
                "Additional steady glows on spires, windows and nearby ground.",
                s.idle_illumination,
            ),
            ("graphics", "background-motion", "Background motion", "Animate background drift and camera parallax.", !s.static_background),
            (
                "lighting",
                "lighting",
                "World lighting",
                "Local lights illuminate terrain, scenery and waifus. Turn off to compare the original art.",
                s.lighting.enabled,
            ),
            ("lighting", "local-lights", "Local lights", "Add local light sources to the selected atmosphere.", !s.lighting.ambient_only),
            (
                "lighting",
                "animated-lighting",
                "Animated lighting",
                "Add ambient flicker and smooth transitions between lighting presets.",
                !s.lighting.frozen,
            ),
            (
                "graphics",
                "ambient-life",
                "Ambient wildlife",
                "Decorative critters across all biomes. Waifu activity is unchanged.",
                s.ambient_life,
            ),
            (
                "graphics",
                "combat-visuals",
                "Combat visuals",
                "Illustrate harness activity with encounters. This never starts or stops real work.",
                s.combat_visuals,
            ),
            (
                "memories",
                "auto-verify-memories",
                "Auto-verify new memories",
                "Automatically approve new waifu proposals for future sessions. Existing unverified memories still need review. Waifus can read this setting.",
                s.auto_verify_memories,
            ),
            (
                "companions",
                "away-digest",
                "While you were away",
                "Coming back to the app after half an hour or more shows what each waifu did meanwhile: who asks for you, who finished, what they opened and spent. A line opens that waifu's chat.",
                s.away_digest,
            ),
            ("graphics", "particles", "Island particles", "Glowing motes falling from island edges.", s.particles),
            (
                "accessibility",
                "reduced-motion",
                "Reduced motion",
                "Keep scenery, wildlife and combat effects still; show letters at their endpoints.",
                s.reduced_motion,
            ),
            (
                "accessibility",
                "pause-unfocused",
                "Pause the Hub in the background",
                "Save power while another app is focused. Your waifus keep working.",
                s.pause_unfocused,
            ),
        ];
        for (section, key, title, help, on) in settings {
            if key != selected || !self.shows(section, &format!("{title} {help}")) {
                continue;
            }
            let toggle = self.keyed_switch(
                &format!("setting-{key}"),
                Switch::new(SharedString::from(format!("setting-{key}"))).label(title).checked(on),
                on,
                move |on| Action::Toggle(key, on),
                cx,
            );
            body =
                body.child(
                    self.accessibility_card(key, s, cx.reduce_motion()).child(
                        div()
                            .id(SharedString::from(format!("setting-help-{key}")))
                            .relative()
                            .w_full()
                            .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(help).build(window, cx))
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::M))
                            // The switch and its label, marked for a check to click by the setting's key.
                            .child(
                                div().flex_1().min_w_0().flex().child(
                                    div().relative().flex_none().child(toggle).children(crate::probe::mark(&format!("setting-{key}"))),
                                ),
                            )
                            .child(self.accessibility_notice(key, s, cx.reduce_motion())),
                    ),
                );
        }
        body
    }

    /// The lighting presets and values.
    pub(super) fn workshop_lighting(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.shows("lighting", "lighting atmosphere day night ambient brightness system clock local time sync") {
            let light = &s.lighting;
            let mut presets = div().flex().flex_wrap().gap(px(crate::tokens::space::S));
            for (id, title) in [("morning", "Morning"), ("day", "Day"), ("dusk", "Dusk"), ("night", "Night")] {
                presets = presets.child(self.button(
                    format!("lighting-{id}"),
                    format!("{}{}", if !light.system_clock && light.preset == id { "✓ " } else { "" }, title),
                    Action::LightingPreset(id.into()),
                    cx,
                ));
            }
            body = body.child(
                self.accessibility_card("time-of-day", s, cx.reduce_motion()).child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::M))
                        .child(div().text_color(color("gold")).child("Time of day"))
                        .child(self.accessibility_notice("time-of-day", s, cx.reduce_motion()))
                        .child(self.keyed_switch(
                            "system-clock",
                            Switch::new("system-clock").label("Sync time to system clock").checked(light.system_clock),
                            light.system_clock,
                            |on| Action::Toggle("system-clock", on),
                            cx,
                        ))
                        .child(self.label(if light.system_clock {
                            "Following local time. Dawn and dusk blend smoothly; choosing a preset returns to manual time."
                        } else {
                            "Choose a preset, or follow your computer’s local time."
                        }))
                        .child(presets)
                        .child(self.label(format!("Ambient · {}%", light.brightness)))
                        .child(self.slider("Ambient brightness", light.brightness, 40., 160., window, cx)),
                ),
            );
            if crate::hub::lighting_lab() {
                let mut lab = div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(div().text_color(color("gold")).child("Lighting lab · developer tools"));
                for (key, title, on) in
                    [("lighting-debug", "Show light bounds", light.debug), ("lighting-test", "Test light by the Tavern", light.test_light)]
                {
                    lab = lab.child(self.keyed_switch(
                        key,
                        Switch::new(key).label(title).checked(on),
                        on,
                        move |on| Action::Toggle(key, on),
                        cx,
                    ));
                }
                for (key, title, value, step) in [
                    ("resolution", "Lightmap resolution %", light.resolution, 25),
                    ("max_lights", "Visible light budget", light.max_lights, 16),
                    ("test_intensity", "Test intensity %", light.test_intensity, 25),
                    ("test_radius", "Test radius", light.test_radius, 20),
                ] {
                    lab = lab.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(crate::tokens::space::S))
                            .child(self.label(format!("{title} · {value}")))
                            .child(self.button(format!("{key}-less"), "−", Action::LightingValue(key, value.saturating_sub(step)), cx))
                            .child(self.button(format!("{key}-more"), "+", Action::LightingValue(key, value + step), cx)),
                    );
                }
                body = body.child(self.card().child(lab));
            }
        }
        body
    }

    /// The user's prompt snippets: offered in every chat's `/` list, whatever the harness.
    pub(super) fn workshop_snippets(&mut self, mut body: Div, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if !self.shows("snippets", "snippets prompts templates blanks slash commands saved messages") {
            return body;
        }
        use companion_state::snippets::{self, Snippet};
        let home = companion_state::waifu_home();
        let (name, description, text) = self
            .snippet_form
            .get_or_insert_with(|| {
                (
                    cx.new(|cx| InputState::new(window, cx).placeholder("review-pr")),
                    cx.new(|cx| InputState::new(window, cx).placeholder("What it is for (optional)")),
                    cx.new(|cx| {
                        gpui_component::input::TextareaState::new(window, cx)
                            .auto_grow(3, 10)
                            .placeholder("Review PR {pr}: read the diff, run the tests, and say what you would change.")
                    }),
                )
            })
            .clone();
        if let Some(prefill) = self.snippet_prefill.take() {
            name.update(cx, |s, cx| {
                s.set_value("", window, cx);
                s.focus(window, cx);
            });
            description.update(cx, |s, cx| s.set_value("", window, cx));
            text.update(cx, |s, cx| s.set_value(prefill, window, cx));
        }
        let (all, broken) = match snippets::read(&home) {
            Ok(all) => (all, None),
            Err(e) => (vec![], Some(e)),
        };
        let mut card =
            self.card().flex().flex_col().gap(px(crate::tokens::space::S)).child(div().text_color(color("gold")).child("Snippets")).child(
                self.label(
                    "Type / in any chat, whatever its harness, to use one. Blanks in braces, like {pr}, are filled in the \
                 field: Tab goes from one to the next. /review-pr 3214 fills them in order and sends it at once.",
                ),
            );
        if let Some(e) = broken {
            card = card.child(div().text_color(color("gold")).child(format!("⚑ The snippets file cannot be read: {e}")));
        }
        for (i, sn) in all.iter().enumerate() {
            let first = sn.text.lines().next().unwrap_or("").to_string();
            let (edit, gone) = (sn.clone(), sn.name.clone());
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(div().flex_none().w(px(150.)).text_color(color("gold")).child(format!("/{}", sn.name)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_color(color("textSecondary"))
                            .child(if sn.description.is_empty() { first } else { format!("{} · {first}", sn.description) }),
                    )
                    .child(crate::panels::button(format!("snippet-edit-{i}"), "Edit".into()).on_click(cx.listener(
                        move |v, _, window, cx| {
                            if let Some((n, d, t)) = v.snippet_form.clone() {
                                n.update(cx, |s, cx| s.set_value(edit.name.clone(), window, cx));
                                d.update(cx, |s, cx| s.set_value(edit.description.clone(), window, cx));
                                t.update(cx, |s, cx| s.set_value(edit.text.clone(), window, cx));
                            }
                            v.snippet_was = Some(edit.name.clone());
                            v.snippet_error = None;
                            cx.notify();
                        },
                    )))
                    .child(crate::panels::button(format!("snippet-delete-{i}"), "Delete".into()).on_click(cx.listener(
                        move |v, _, window, cx| {
                            v.snippet_error = snippets::remove(&companion_state::waifu_home(), &gone).err();
                            // The one being edited: its form empties too, so that Save does not bring it back.
                            if v.snippet_was.as_deref() == Some(gone.as_str()) {
                                v.snippet_was = None;
                                if let Some((n, d, t)) = v.snippet_form.clone() {
                                    n.update(cx, |s, cx| s.set_value("", window, cx));
                                    d.update(cx, |s, cx| s.set_value("", window, cx));
                                    t.update(cx, |s, cx| s.set_value("", window, cx));
                                }
                            }
                            cx.notify();
                        },
                    ))),
            );
        }
        let editing = self.snippet_was.clone();
        card = card
            .child(div().mt(px(crate::tokens::space::S)).text_color(color("gold")).child(match &editing {
                Some(n) => format!("Edit /{n}"),
                None => "New snippet".into(),
            }))
            .child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .child(div().w(px(200.)).flex_none().child(Input::new(&name)))
                    .child(div().flex_1().min_w_0().child(Input::new(&description))),
            )
            .child(div().id("snippet-text").child(gpui_component::input::Textarea::new(&text)))
            .children(self.snippet_error.clone().map(|e| div().text_color(color("gold")).child(format!("⚑ {e}"))));
        let (n, d, t) = (name.clone(), description.clone(), text.clone());
        let mut buttons = div().flex().gap(px(crate::tokens::space::S)).child(
            crate::panels::button("snippet-save".into(), if editing.is_some() { "Save changes".into() } else { "Add snippet".into() })
                .children(crate::probe::mark("snippet-save"))
                .on_click(cx.listener(move |v, _, window, cx| {
                    let snippet = Snippet {
                        name: n.read(cx).value().trim().to_string(),
                        description: d.read(cx).value().trim().to_string(),
                        text: t.read(cx).value().trim_end().to_string(),
                    };
                    let taken = companion_chat::extras::is_harness_command(&snippet.name);
                    let saved = if taken {
                        Err(format!("/{} is a command of a harness: choose another name.", snippet.name))
                    } else {
                        snippets::save(&companion_state::waifu_home(), v.snippet_was.as_deref(), snippet)
                    };
                    match saved {
                        Ok(()) => {
                            for input in [&n, &d] {
                                input.update(cx, |s, cx| s.set_value("", window, cx));
                            }
                            t.update(cx, |s, cx| s.set_value("", window, cx));
                            v.snippet_was = None;
                            v.snippet_error = None;
                        }
                        Err(e) => v.snippet_error = Some(e),
                    }
                    cx.notify();
                })),
        );
        if editing.is_some() {
            let (n, d, t) = (name, description, text);
            buttons = buttons.child(crate::panels::button("snippet-cancel".into(), "Cancel".into()).on_click(cx.listener(
                move |v, _, window, cx| {
                    for input in [&n, &d] {
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    t.update(cx, |s, cx| s.set_value("", window, cx));
                    v.snippet_was = None;
                    v.snippet_error = None;
                    cx.notify();
                },
            )));
        }
        body = body.child(card.child(buttons));
        body
    }

    /// The memory and processor allocations: the shares of the Mac's memory and cores everything the waifus run
    /// may use, or fixed sizes.
    pub(super) fn workshop_allocation(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if !self.shows(
            "allocation",
            "memory processor cpu cores allocation ram limit share size fixed gb heavy type-check tests builds waifus wait pause priority",
        ) {
            return body;
        }
        let installed = companion_state::allocation::installed_bytes();
        let gb = |bytes: u64| format!("{:.0} GB", bytes as f64 / companion_state::allocation::GB as f64);
        let allocation = companion_state::allocation::allocation_bytes(s, installed);
        let fixed = s.memory_gb > 0;
        let headline = if fixed {
            format!("Memory allocation · {} of {}", gb(allocation), gb(installed))
        } else {
            format!("Memory allocation · {}% · {} of {}", s.memory_percent, gb(allocation), gb(installed))
        };
        let mut card =
            self.card().flex().flex_col().gap(px(crate::tokens::space::S)).child(div().text_color(color("gold")).child(headline)).child(
                self.label(
                    "Everything the waifus run shares this allocation. A type-check, a test run or a build waits until it has room \
                 for what it needs at its peak; when the allocation is exceeded, the newest of them pauses until the others are \
                 done; a new waifu waits for room too. Nothing is ended. It applies at once, also to running work, and holds \
                 while the app is closed. The Machine shows what is in use and what waits.",
                ),
            );
        if !fixed {
            let (min, max) = (*companion_state::settings::MEMORY_PERCENT.start(), *companion_state::settings::MEMORY_PERCENT.end());
            card = card.child(self.slider("Memory allocation", s.memory_percent, min as f32, max as f32, window, cx));
        }
        let rounded = ((allocation as f64 / companion_state::allocation::GB as f64).round() as u32).max(1);
        card = card.child(self.keyed_switch(
            "memory-fixed",
            Switch::new("memory-fixed-switch").label("Use a fixed size instead").checked(fixed),
            fixed,
            // A fixed size starts where the share stood, so turning it on changes nothing until it is moved.
            move |on| Action::MemoryGb(if on { rounded } else { 0 }),
            cx,
        ));
        if fixed {
            let most = ((installed / companion_state::allocation::GB) as u32).max(s.memory_gb);
            card = card.child(self.stepped_slider("Fixed memory size", s.memory_gb, 1., most as f32, 1., window, cx));
        }
        body = body.child(card);
        body.child(self.processor_allocation(s, window, cx))
    }

    /// The processor allocation: the share of the Mac's cores, or a number of them.
    fn processor_allocation(&mut self, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let installed = companion_state::allocation::installed_cores();
        let cores = companion_state::allocation::allocation_cores(s, installed);
        let fixed = s.cpu_cores > 0;
        let headline = if fixed {
            format!("Processor allocation · {cores} of {installed} cores")
        } else {
            format!("Processor allocation · {}% · {cores} of {installed} cores", s.cpu_percent)
        };
        let mut card =
            self.card().flex().flex_col().gap(px(crate::tokens::space::S)).child(div().text_color(color("gold")).child(headline)).child(
                self.label(
                    "A type-check, a test run or a build waits until the cores it is expected to keep busy fit in this allocation, next to what the waifus already run; how many a command keeps busy is learned from its last runs. Once it runs it has a lower priority than your own apps, so the Mac stays responsive. Nothing is paused or ended for the processor. The Machine shows what is in use.",
                ),
            );
        if !fixed {
            let (min, max) = (*companion_state::settings::CPU_PERCENT.start(), *companion_state::settings::CPU_PERCENT.end());
            card = card.child(self.slider("Processor allocation", s.cpu_percent, min as f32, max as f32, window, cx));
        }
        card = card.child(self.keyed_switch(
            "cpu-fixed",
            Switch::new("cpu-fixed-switch").label("Use a fixed number of cores instead").checked(fixed),
            fixed,
            // A fixed number starts where the share stood, so turning it on changes nothing until it is moved.
            move |on| Action::CpuCores(if on { cores } else { 0 }),
            cx,
        ));
        if fixed {
            card = card.child(self.stepped_slider(
                "Fixed number of cores",
                s.cpu_cores,
                1.,
                installed.max(s.cpu_cores) as f32,
                1.,
                window,
                cx,
            ));
        }
        card
    }

    /// Particle density, island growth and the weather sliders.
    pub(super) fn workshop_graphics(
        &mut self,
        mut body: Div,
        s: &AppSettings,
        selected: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if selected == "particle density" && self.shows("graphics", "particle density") {
            body = body.child(
                self.accessibility_card("Particle density", s, cx.reduce_motion()).child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .child(div().text_color(color("gold")).child(format!("Particle density · {}%", s.particle_density)))
                        .child(self.accessibility_notice("Particle density", s, cx.reduce_motion()))
                        .child(self.slider("Particle density", s.particle_density, 10., 400., window, cx)),
                ),
            );
        }
        if selected == "island growth" && self.shows("graphics", "island growth") {
            body = body.child(
                self.accessibility_card("Island growth", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .child(div().text_color(color("gold")).child(format!("Island growth · {}%", s.island_growth.clamp(50, 300))))
                        .child(self.accessibility_notice("Island growth", s, cx.reduce_motion()))
                        .child(self.slider("Island growth", s.island_growth.clamp(50, 300), 50., 300., window, cx))
                        .child(
                            div()
                                .text_sm()
                                .text_color(color("muted"))
                                .child("Space for worktrees and waifus. Default: 150%. Existing islands adjust gradually."),
                        ),
                ),
            );
        }
        if selected == "weather intensity" && self.shows("graphics", "weather intensity") {
            body = body.child(
                self.accessibility_card("Weather intensity", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .child(div().text_color(color("gold")).child(format!("Weather intensity · {}%", s.weather_intensity.min(100))))
                        .child(self.accessibility_notice("Weather intensity", s, cx.reduce_motion()))
                        .child(self.slider("Weather intensity", s.weather_intensity.min(100), 0., 100., window, cx)),
                ),
            );
        }
        if selected == "sky visitors" && self.shows("graphics", "sky visitors encounter frequency visits per hour") {
            let rate = s.sky_visits_per_hour;
            let frequency = match rate {
                0 => "Off".to_string(),
                n => format!("About {n} per hour"),
            };
            let hint = if !s.background_depth || s.static_background {
                "Turn on Distant scenery and Background motion to see visitors."
            } else {
                "An occasional crossing while you watch the Hub. Move the slider to zero to turn visits off."
            };
            body = body.child(
                self.accessibility_card("Sky visitors", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .child(div().text_color(color("gold")).child(format!("Sky visitors · {frequency}")))
                        .child(self.accessibility_notice("Sky visitors", s, cx.reduce_motion()))
                        .child(self.stepped_slider("Sky visitors", rate, 0., 6., 1., window, cx))
                        .child(div().text_sm().text_color(color("muted")).child(hint)),
                ),
            );
        }
        if selected == "sky cycle duration" && self.shows("graphics", "sky cycle duration") {
            body = body.child(
                self.accessibility_card("Sky cycle duration", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .child(
                            div()
                                .text_color(color("gold"))
                                .child(format!("Sky cycle duration · {} minutes", s.sky_cycle_minutes.clamp(3, 60))),
                        )
                        .child(self.slider("Sky cycle duration", s.sky_cycle_minutes.clamp(3, 60), 3., 60., window, cx))
                        .child(
                            div()
                                .text_sm()
                                .text_color(color("muted"))
                                .child("Clouds and light share this cycle. Local weather keeps its own schedule."),
                        ),
                ),
            );
        }
        if selected == "weather cycle duration" && self.shows("graphics", "weather cycle duration") {
            body =
                body.child(
                    self.accessibility_card("Weather cycle duration", s, cx.reduce_motion()).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                div()
                                    .text_color(color("gold"))
                                    .child(format!("Weather cycle duration · {} minutes", s.weather_cycle_minutes.clamp(3, 60))),
                            )
                            .child(self.slider("Weather cycle duration", s.weather_cycle_minutes.clamp(3, 60), 3., 60., window, cx))
                            .child(div().text_sm().text_color(color("muted")).child(
                                "Time between weather selections. Each island keeps its own phase; particle speed stays unchanged.",
                            )),
                    ),
                );
        }
        if selected == "weather frequency" && self.shows("graphics", "weather frequency") {
            body = body.child(
                self.accessibility_card("Weather frequency", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .child(div().text_color(color("gold")).child(format!("Weather frequency · {}%", s.weather_frequency.min(100))))
                        .child(self.accessibility_notice("Weather frequency", s, cx.reduce_motion()))
                        .child(self.slider("Weather frequency", s.weather_frequency.min(100), 0., 100., window, cx))
                        .child(
                            div()
                                .text_sm()
                                .text_color(color("muted"))
                                .child("Chance of mist or a weather event each cycle. 0% stays calm; 100% always selects weather."),
                        ),
                ),
            );
        }
        body
    }

    /// The debug islands: islands that stand for no project, each with how many waifus it has,
    /// how many of them fight, the clearings they are spread over, its weather and its biome.
    /// Shown in its section only: no search finds it.
    pub(super) fn workshop_debug(&mut self, mut body: Div, window: &mut Window, cx: &mut Context<Self>) -> Div {
        use debug_islands::{Change, Weather};
        if self.section != "debug" || searching(&self.query) {
            return body;
        }
        let islands = self.data.debug_islands.clone();
        let mut bar = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::M))
            .child(self.button("debug-island-add", "Add debug island", Action::Debug(DebugAction::Add), cx).flex_none());
        if !islands.is_empty() {
            bar = bar.child(self.button("debug-island-clear", "Remove all", Action::Debug(DebugAction::Clear), cx).flex_none());
        }
        body = body.child(self.label(
            "Islands that stand for no project, to see how the Hub looks and performs. Their waifus are not sessions: they cannot be opened, and nothing about them is saved.",
        ));
        body = body.child(bar);
        for island in islands {
            let id = island.id;
            let head = div()
                .relative()
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::M))
                .child(div().flex_1().min_w_0().text_color(color("gold")).child(island.title()))
                .child(self.button(format!("debug-island-locate-{id}"), "Locate", Action::Debug(DebugAction::Locate(id)), cx).flex_none())
                .child(self.button(format!("debug-island-remove-{id}"), "Remove", Action::Debug(DebugAction::Remove(id)), cx).flex_none());
            let mut card = self.card().flex().flex_col().gap(px(crate::tokens::space::M)).child(head);
            for (key, title, value, min, max, change) in island.counts() {
                let step = |label: &'static str, to: u32, this: &Self, cx: &Context<Self>| {
                    this.button(format!("debug-island-{key}-{label}-{id}"), label, Action::Debug(DebugAction::Change(id, change(to))), cx)
                        .flex_none()
                        .w(px(44.))
                };
                let mut row = div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(div().flex_1().min_w_0().child(self.label(title)));
                if key == "waifus" {
                    row = row.child(step("−5", value.saturating_sub(5).max(min), self, cx));
                }
                row = row
                    .child(step("−", value.saturating_sub(1).max(min), self, cx))
                    .child(div().relative().w(px(36.)).flex_none().text_center().text_color(color("textPrimary")).child(value.to_string()))
                    .child(step("+", (value + 1).min(max), self, cx));
                if key == "waifus" {
                    row = row.child(step("+5", (value + 5).min(max), self, cx));
                }
                card = card.child(row);
            }
            let weather = self.selector(
                format!("Weather for debug island {id}"),
                Weather::ALL.iter().map(|w| (w.id().to_string(), w.title().to_string())).collect(),
                island.weather.id().to_string(),
                move |chosen| Action::Debug(DebugAction::Change(id, Change::Weather(Weather::from_id(&chosen)))),
                window,
                cx,
            );
            card = card.child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::M))
                    .child(div().w(px(112.)).flex_none().child(self.label("Weather")))
                    .child(div().flex_1().min_w_0().child(weather)),
            );
            let mut biomes = vec![(String::new(), "By its name".to_string())];
            biomes.extend(self.data.biomes.clone());
            if biomes.len() > 1 {
                let biome = self.selector(
                    format!("Biome for debug island {id}"),
                    biomes,
                    island.biome.clone().unwrap_or_default(),
                    move |chosen| Action::Debug(DebugAction::Change(id, Change::Biome(Some(chosen).filter(|b| !b.is_empty())))),
                    window,
                    cx,
                );
                card = card.child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(crate::tokens::space::M))
                        .child(div().w(px(112.)).flex_none().child(self.label("Biome")))
                        .child(div().flex_1().min_w_0().child(biome)),
                );
            }
            body = body.child(card);
        }
        body
    }

    /// The projects, each with its biome and a re-seed button. Shown in its section only: no
    /// search finds it.
    pub(super) fn workshop_projects(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.section == "projects" && !searching(&self.query) {
            body = body.child(self.button("workshop-projects", "Manage projects…", Action::Projects, cx));
            let general = self.selector(
                "New worktrees start from".into(),
                base_rules(),
                s.worktree_base.clone(),
                |base| Action::WorktreeBase(None, base),
                window,
                cx,
            );
            body = body.child(
                self.card()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::M))
                            .child(div().flex_1().min_w_0().child(self.label("New worktrees start from")))
                            .child(div().flex_1().min_w_0().child(general)),
                    )
                    .child(self.label(
                        "Remote default branch: fetched when the worktree is made; the local main where a project has no remote. \
                         Current checkout: the commit checked out in the project's folder. A project can choose its own below.",
                    )),
            );
            for project in self.projects() {
                let base = self.base_row(&project, s, window, cx);
                let mut row = div().relative().flex().items_center().w_full().gap(px(crate::tokens::space::M)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(color("gold"))
                        .child(basename(&project).to_string()),
                );
                let choices = self.data.biomes.clone();
                if !choices.is_empty() {
                    let fallback = choices[companion_hub::js::hash_seed(&project) as usize % choices.len()].0.clone();
                    let selected = s.biomes.get(&project).filter(|id| choices.iter().any(|(b, _)| b == *id)).cloned().unwrap_or(fallback);
                    let path = project.clone();
                    row = row.child(div().flex_1().min_w_0().child(self.selector(
                        format!("Biome for {project}"),
                        choices,
                        selected,
                        move |id| Action::Biome(path.clone(), id),
                        window,
                        cx,
                    )));
                }
                row =
                    row.child(self.button(format!("reseed-{project}"), "Re-seed island", Action::Reseed(project.clone()), cx).flex_none());
                body = body.child(self.card().flex().flex_col().gap(px(crate::tokens::space::S)).child(row).child(base));
            }
        }
        body
    }

    /// One project's worktree base: the general choice, one of the two rules, or a branch typed beside it.
    pub(super) fn base_row(&mut self, project: &str, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let own = s.worktree_bases.get(project).cloned().unwrap_or_default();
        let general = base_rules().into_iter().find(|(id, _)| *id == s.worktree_base).map(|(_, title)| title).unwrap_or_default();
        let mut choices = vec![(String::new(), format!("General ({general})"))];
        choices.extend(base_rules());
        if !choices.iter().any(|(id, _)| *id == own) {
            choices.push((own.clone(), format!("Branch {own}")));
        }
        let path = project.to_string();
        let selector = self.selector(
            format!("New worktrees of {project} start from"),
            choices,
            own,
            move |base| Action::WorktreeBase(Some(path.clone()), base),
            window,
            cx,
        );
        let input = self
            .base_inputs
            .entry(project.to_string())
            .or_insert_with(|| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Branch name"));
                let path = project.to_string();
                cx.subscribe(&input, move |_, state, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        let value = state.read(cx).value().trim().to_string();
                        if !value.is_empty() {
                            cx.emit(Action::WorktreeBase(Some(path.clone()), value));
                        }
                    }
                })
                .detach();
                input
            })
            .clone();
        div()
            .relative()
            .flex()
            .items_center()
            .w_full()
            .gap(px(crate::tokens::space::M))
            .child(div().w(px(190.)).flex_none().child(self.label("New worktrees start from")))
            .child(div().flex_1().min_w_0().child(selector))
            .child(div().flex_1().min_w_0().child(
                div().id(SharedString::from(format!("worktree-base-{project}"))).child(Input::new(&input)).tooltip(|w, cx| {
                    gpui_component::tooltip::Tooltip::new("A branch such as release or origin/release · press Enter to set").build(w, cx)
                }),
            ))
    }

    /// Which harnesses, models and efforts new companions get.
    pub(super) fn workshop_harnesses(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.shows("companions", "harness model effort companions waifus antigravity agy") {
            body = body.child(self.label("Choose harnesses for random waifus. Model and effort choices apply to new sessions."));
            for crate::AgentChoice { id, title } in crate::AgentChoice::ALL {
                let title = if id == "claude" { "Claude Code" } else { title };
                let pref = s.harnesses.get(id).cloned().unwrap_or_default();
                let info = self.harness_catalog.iter().find(|h| h.id == id).cloned();
                let mut models = vec![(String::new(), "Harness default".into())];
                if let Some(info) = &info {
                    models.extend(info.models.iter().map(|m| (m.id.clone(), m.id.clone())));
                }
                for model in pref.efforts.keys().chain(std::iter::once(&pref.model)).filter(|m| !m.is_empty()) {
                    if !models.iter().any(|(id, _)| id == model) {
                        models.push((model.clone(), model.clone()));
                    }
                }
                let model = self.selector(
                    format!("{title} model"),
                    models,
                    pref.model.clone(),
                    move |v| Action::Harness(id.into(), "model".into(), v),
                    window,
                    cx,
                );
                let mut efforts = vec![(String::new(), "Model default".into())];
                if let Some(m) = info.as_ref().and_then(|i| i.models.iter().find(|m| m.id == pref.model)) {
                    efforts.extend(m.efforts.iter().map(|e| (e.clone(), e.clone())));
                }
                let selected = pref.efforts.get(&pref.model).cloned().unwrap_or_default();
                if !selected.is_empty() && !efforts.iter().any(|(id, _)| id == &selected) {
                    efforts.push((selected.clone(), selected.clone()));
                }
                let model_id = pref.model.clone();
                let effort = self.selector(
                    format!("{title} effort"),
                    efforts,
                    selected,
                    move |v| Action::Harness(id.into(), format!("effort:{model_id}"), v),
                    window,
                    cx,
                );
                let custom = self
                    .custom_models
                    .entry(id.into())
                    .or_insert_with(|| {
                        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Custom model ID"));
                        cx.subscribe(&input, move |_, state, event: &InputEvent, cx| {
                            if matches!(event, InputEvent::PressEnter { .. }) {
                                let value = state.read(cx).value().trim().to_string();
                                if !value.is_empty() {
                                    cx.emit(Action::Harness(id.into(), "model".into(), value));
                                }
                            }
                        })
                        .detach();
                        input
                    })
                    .clone();
                let switch = self.keyed_switch(
                    &format!("harness-{id}"),
                    Switch::new(SharedString::from(format!("harness-{id}"))).label(title).checked(pref.enabled),
                    pref.enabled,
                    move |on| Action::Harness(id.into(), "enabled".into(), on.to_string()),
                    cx,
                );
                let line =
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(crate::tokens::space::M))
                        .w_full()
                        .child(div().w(px(150.)).flex_none().child(switch))
                        .child(div().flex_1().min_w_0().child(model))
                        .child(div().flex_1().min_w_0().child(
                            div().id(SharedString::from(format!("custom-model-{id}"))).child(Input::new(&custom)).tooltip(|w, cx| {
                                gpui_component::tooltip::Tooltip::new("Custom model ID · press Enter to add").build(w, cx)
                            }),
                        ))
                        .child(div().w(px(140.)).flex_none().child(effort));
                let mut row = div().flex().flex_col().gap(px(crate::tokens::space::S)).child(line);
                if info.as_ref().is_some_and(|i| !i.installed && i.error.is_none()) {
                    row = row.child(self.label("Not installed"));
                }
                if let Some(error) = info.and_then(|i| i.error) {
                    row = row.child(self.label(error));
                }
                body = body.child(self.card().child(row));
            }
        }
        body
    }

    /// Which characters random companions are drawn from.
    pub(super) fn workshop_roster(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        // A search finds the roster by its words, or one character by name.
        let searching = searching(&self.query);
        let heading = self.shows("companions", "roster characters random companions waifus customization");
        if heading || (searching && self.roster.characters.values().any(|c| self.matches(&c.name))) {
            body = body.child(self.label("Roster"));
            body = body.child(
                self.label("Choose who can spawn randomly, and optionally pin their launch settings. Only new sessions use these choices."),
            );
            let mut characters: Vec<_> = self.roster.characters.iter().map(|(id, c)| (id.clone(), c.name.clone())).collect();
            characters.sort_by_key(|(_, name)| name.to_lowercase());
            for (id, name) in characters {
                if searching && !heading && !self.matches(&name) {
                    continue;
                }
                let pref = s.character_harnesses.get(&id).cloned().unwrap_or_default();
                let toggle_id = id.clone();
                let enabled = !s.disabled_characters.contains(&id);
                let toggle = self.keyed_switch(
                    &format!("roster-{id}"),
                    Switch::new(SharedString::from(format!("roster-{id}"))).label(name.clone()).checked(enabled),
                    enabled,
                    move |on| Action::RosterEnabled(toggle_id.clone(), on),
                    cx,
                );
                let edit_id = id.clone();
                let harness = self.selector(
                    format!("{name} launch harness"),
                    vec![
                        (String::new(), "Random · global settings".into()),
                        ("claude".into(), "Claude Code".into()),
                        ("codex".into(), "Codex".into()),
                        ("opencode".into(), "OpenCode".into()),
                        ("antigravity".into(), "Antigravity".into()),
                    ],
                    pref.harness.clone(),
                    move |value| Action::CharacterHarness(edit_id.clone(), "harness".into(), value),
                    window,
                    cx,
                );
                let mut row = div().flex().flex_col().gap(px(crate::tokens::space::S)).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(crate::tokens::space::M))
                        .child(div().flex_1().min_w(px(180.)).child(toggle))
                        .child(div().flex_1().min_w(px(200.)).child(harness)),
                );
                if !pref.harness.is_empty() {
                    let info = self.harness_catalog.iter().find(|h| h.id == pref.harness).cloned();
                    if s.harnesses.get(&pref.harness).is_some_and(|h| !h.enabled) {
                        row = row.child(
                            div().text_color(color("gold")).child("⚠ Harness disabled · using normal selection until it is re-enabled."),
                        );
                    } else if info.as_ref().is_some_and(|h| !h.installed) {
                        row = row.child(
                            div()
                                .text_color(color("gold"))
                                .child("⚠ Harness not installed · using normal selection until it is available."),
                        );
                    }
                    let mut models = vec![(String::new(), "Harness default".into())];
                    if let Some(info) = &info {
                        models.extend(info.models.iter().map(|m| (m.id.clone(), m.id.clone())));
                    }
                    for model in pref.efforts.keys().chain(std::iter::once(&pref.model)).filter(|m| !m.is_empty()) {
                        if !models.iter().any(|(id, _)| id == model) {
                            models.push((model.clone(), model.clone()));
                        }
                    }
                    let edit_id = id.clone();
                    let model = self.selector(
                        format!("{name} model"),
                        models,
                        pref.model.clone(),
                        move |v| Action::CharacterHarness(edit_id.clone(), "model".into(), v),
                        window,
                        cx,
                    );
                    let mut efforts = vec![(String::new(), "Model default".into())];
                    if let Some(model) = info.as_ref().and_then(|h| h.models.iter().find(|m| m.id == pref.model)) {
                        efforts.extend(model.efforts.iter().map(|e| (e.clone(), e.clone())));
                    } else if !pref.model.is_empty() {
                        // Custom IDs may not be in a local catalog yet; retain the harness's supported vocabulary.
                        let mut known: Vec<_> =
                            info.as_ref().into_iter().flat_map(|h| h.models.iter()).flat_map(|m| m.efforts.clone()).collect();
                        known.sort();
                        known.dedup();
                        efforts.extend(known.into_iter().map(|e| (e.clone(), e)));
                    }
                    let selected = pref.efforts.get(&pref.model).cloned().unwrap_or_default();
                    if !selected.is_empty() && !efforts.iter().any(|(id, _)| id == &selected) {
                        efforts.push((selected.clone(), selected.clone()));
                    }
                    let edit_id = id.clone();
                    let model_id = pref.model.clone();
                    let effort = self.selector(
                        format!("{name} effort"),
                        efforts,
                        selected,
                        move |v| Action::CharacterHarness(edit_id.clone(), format!("effort:{model_id}"), v),
                        window,
                        cx,
                    );
                    let edit_id = id.clone();
                    let custom = self
                        .custom_models
                        .entry(format!("character:{id}:{}", pref.harness))
                        .or_insert_with(|| {
                            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Custom model ID"));
                            cx.subscribe(&input, move |_, state, event: &InputEvent, cx| {
                                if matches!(event, InputEvent::PressEnter { .. }) {
                                    let value = state.read(cx).value().trim().to_string();
                                    if !value.is_empty() {
                                        cx.emit(Action::CharacterHarness(edit_id.clone(), "model".into(), value));
                                    }
                                }
                            })
                            .detach();
                            input
                        })
                        .clone();
                    row = row
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(crate::tokens::space::S))
                                .child(div().flex_1().min_w(px(180.)).child(model))
                                .child(div().w(px(150.)).child(effort)),
                        )
                        .child(
                            div().id(format!("character-custom-{id}")).child(Input::new(&custom)).tooltip(|w, cx| {
                                gpui_component::tooltip::Tooltip::new("Custom model ID · press Enter to add").build(w, cx)
                            }),
                        );
                }
                body = body.child(self.card().child(row));
            }
        }
        body
    }
}
