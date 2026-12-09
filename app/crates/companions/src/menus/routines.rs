//! The Routines panel: messages a waifu is given on a schedule (`companion_state::routines`). The app runs
//! them (`crate::routines`); here they are listed, made, changed, paused and removed.
use super::{Action, Choice, MenuView};
use crate::rpg::color;
use companion_hub::world::basename;
use companion_state::routines::{self, DAY_NAMES, Routine, WEEKDAYS};
use gpui::{Context, Div, Entity, Window, div, prelude::*, px};
use gpui_component::{
    IndexPath,
    input::{Input, InputState, Textarea, TextareaState},
    select::{SearchableVec, Select, SelectEvent, SelectState},
};

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The form: name, message, time; whose it is, on which days; the routine being changed; what went wrong.
pub(super) struct Form {
    name: Entity<InputState>,
    text: Entity<TextareaState>,
    at: Entity<InputState>,
    pub who: Option<(String, String, String, String)>,
    spawn_new: bool,
    project_path: Entity<InputState>,
    character: Entity<InputState>,
    history: Option<String>,
    pub days: u8,
    pub editing: Option<Routine>,
    pub error: Option<String>,
    select: Option<(String, Entity<SelectState<SearchableVec<Choice>>>)>,
}

impl MenuView {
    /// The waifus a routine can be for: the local ones on the field, once each by character and project.
    fn routine_waifus(&self) -> Vec<(String, String, String, String)> {
        let mut all: Vec<(String, String, String, String)> = self
            .data
            .members
            .iter()
            .filter(|m| !m.terminal.contains('/') && !crate::hub::debug_islands::is_debug(&m.project))
            .map(|m| (m.character.clone(), m.project.clone(), m.terminal.clone(), m.spawn.clone()))
            .collect();
        all.sort();
        all.dedup();
        all
    }

    fn clear_routine_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.routine_form.as_mut() {
            f.name.update(cx, |s, cx| s.set_value("", window, cx));
            f.text.update(cx, |s, cx| s.set_value("", window, cx));
            f.at.update(cx, |s, cx| s.set_value("09:00", window, cx));
            f.editing = None;
            f.error = None;
            f.days = WEEKDAYS;
            f.spawn_new = false;
            f.who = None;
            f.project_path.update(cx, |state, cx| state.set_value("", window, cx));
            f.character.update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    /// Changes the routines file, then tells the app (clocks, chat lines).
    fn change_routines(&mut self, f: impl FnOnce(&mut Vec<Routine>), cx: &mut Context<Self>) {
        if let Err(e) = routines::update(&companion_state::waifu_home(), f)
            && let Some(form) = self.routine_form.as_mut()
        {
            form.error = Some(e);
        }
        cx.emit(Action::RoutinesChanged);
        cx.notify();
    }

    pub(super) fn workshop_routines(&mut self, mut body: Div, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.routine_form.is_none() {
            let form = Form {
                name: cx.new(|cx| InputState::new(window, cx).placeholder("CI on main")),
                text: cx.new(|cx| {
                    TextareaState::new(window, cx).auto_grow(2, 8).placeholder("Check CI on main and tell me what is red, and why.")
                }),
                at: cx.new(|cx| InputState::new(window, cx).placeholder("09:00").default_value("09:00")),
                who: None,
                spawn_new: false,
                project_path: cx.new(|cx| InputState::new(window, cx).placeholder("Absolute project folder")),
                character: cx.new(|cx| InputState::new(window, cx).placeholder("Character ID · blank for random")),
                history: None,
                days: WEEKDAYS,
                editing: None,
                error: None,
                select: None,
            };
            self.routine_form = Some(form);
        }
        let home = companion_state::waifu_home();
        let (all, broken) = match routines::read(&home) {
            Ok(all) => (all, None),
            Err(e) => (vec![], Some(e)),
        };
        let (now, offset) = (now_ms(), companion_chat::time::local_utc_offset_min() as i32);
        let mut card =
            self.card().flex().flex_col().gap(px(crate::tokens::space::S)).child(div().text_color(color("gold")).child("Routines")).child(
                self.label(
                    "Queue a message for an existing waifu, or start a new one in a fresh worktree each run. The app must be open; after reopening only the latest missed occurrence is considered. New-waifu runs skip while a previous run is active. Results remain in History and `waifu routine history`.",
                ),
            );
        if let Some(e) = broken {
            card = card.child(div().text_color(color("gold")).child(format!("⚑ The routines file cannot be read: {e}")));
        }
        // The search finds a routine by its name, its waifu or its message.
        let query = self.query.trim().to_lowercase();
        for (i, r) in all.iter().enumerate() {
            if !query.is_empty()
                && ![r.name.as_str(), r.text.as_str(), self.name(&r.character).as_str(), basename(&r.project)]
                    .iter()
                    .any(|field| field.to_lowercase().contains(&query))
            {
                continue;
            }
            let paused = r.paused_until.is_some_and(|u| u > now);
            let next = if !r.enabled {
                "off".to_string()
            } else {
                r.next_local(now, offset)
                    .map_or("No occurrence in eight years".into(), |t| format!("next {}", crate::routines::when(t, now)))
            };
            let whose = format!("{} · {}", self.name(&r.character), basename(&r.project));
            let detail = format!(
                "{whose} · {} {}{}{}",
                if r.cron.is_empty() { r.at.clone() } else { r.cron.clone() },
                if r.cron.is_empty() { r.days_label() } else { "cron · local time".into() },
                format_args!(" · {next}"),
                if paused { " · paused until tomorrow" } else { "" }
            );
            let (edit, id_on, id_pause, id_gone) = (r.clone(), r.id.clone(), r.id.clone(), r.id.clone());
            let enabled = r.enabled;
            let history_id = r.id.clone();
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                div().flex_none().text_color(color(if enabled { "gold" } else { "textSecondary" })).child(r.name.clone()),
                            )
                            .child(self.label(if r.spawn_new { "New waifu" } else { "Existing waifu" }))
                            .child(crate::panels::button(format!("routine-history-{i}"), "History".into()).on_click(cx.listener(
                                move |view, _, _, cx| {
                                    if let Some(form) = view.routine_form.as_mut() {
                                        form.history =
                                            if form.history.as_ref() == Some(&history_id) { None } else { Some(history_id.clone()) };
                                    }
                                    cx.notify();
                                },
                            )))
                            .child(div().flex_1())
                            .child(crate::panels::button(format!("routine-edit-{i}"), "Edit".into()).on_click(cx.listener(
                                move |v, _, window, cx| {
                                    if let Some(f) = v.routine_form.as_mut() {
                                        f.name.update(cx, |s, cx| s.set_value(edit.name.clone(), window, cx));
                                        f.text.update(cx, |s, cx| s.set_value(edit.text.clone(), window, cx));
                                        f.at.update(cx, |s, cx| {
                                            s.set_value(if edit.cron.is_empty() { edit.at.clone() } else { edit.cron.clone() }, window, cx)
                                        });
                                        f.who =
                                            Some((edit.character.clone(), edit.project.clone(), edit.terminal.clone(), edit.spawn.clone()));
                                        f.spawn_new = edit.spawn_new;
                                        f.project_path.update(cx, |state, cx| state.set_value(edit.project.clone(), window, cx));
                                        f.character.update(cx, |state, cx| state.set_value(edit.character.clone(), window, cx));
                                        f.days = edit.days;
                                        f.editing = Some(edit.clone());
                                        f.error = None;
                                    }
                                    cx.notify();
                                },
                            )))
                            .child(
                                crate::panels::button(
                                    format!("routine-pause-{i}"),
                                    if paused { "Resume".into() } else { "Pause today".into() },
                                )
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    let now = now_ms();
                                    let until =
                                        (!paused).then(|| routines::tomorrow(now, companion_chat::time::local_utc_offset_min() as i32));
                                    let id = id_pause.clone();
                                    v.change_routines(
                                        move |list| {
                                            if let Some(r) = list.iter_mut().find(|r| r.id == id) {
                                                r.paused_until = until;
                                                // Resumed, it goes on from now: the run the pause skipped is not given late.
                                                if until.is_none() {
                                                    r.created = r.created.max(now);
                                                }
                                            }
                                        },
                                        cx,
                                    );
                                })),
                            )
                            .child(
                                crate::panels::button(
                                    format!("routine-toggle-{i}"),
                                    if enabled { "Turn off".into() } else { "Turn on".into() },
                                )
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    let id = id_on.clone();
                                    // Turned on again, it starts from now: what it missed while off is not given.
                                    let now = now_ms();
                                    v.change_routines(
                                        move |list| {
                                            if let Some(r) = list.iter_mut().find(|r| r.id == id) {
                                                r.enabled = !enabled;
                                                if r.enabled {
                                                    r.created = now;
                                                }
                                            }
                                        },
                                        cx,
                                    );
                                })),
                            )
                            .child(crate::panels::button(format!("routine-delete-{i}"), "Delete".into()).on_click(cx.listener(
                                move |v, _, window, cx| {
                                    let id = id_gone.clone();
                                    if v.routine_form.as_ref().and_then(|f| f.editing.as_ref()).is_some_and(|r| r.id == id) {
                                        v.clear_routine_form(window, cx);
                                    }
                                    v.change_routines(move |list| list.retain(|r| r.id != id), cx);
                                },
                            ))),
                    )
                    .child(self.label(&detail))
                    .children(r.note.clone().map(|n| {
                        div().text_size(px(crate::tokens::text::BODY)).text_color(color("gold")).child(format!("⚑ Last run: {n}"))
                    })),
            );
        }

        if let Some(id) = self.routine_form.as_ref().and_then(|form| form.history.as_ref()) {
            card = card.child(self.label("Run history · newest 50 · full history: waifu routine history"));
            match routines::history::list(&home, id) {
                Ok(runs) if runs.is_empty() => card = card.child(self.label("No runs yet.")),
                Ok(runs) => {
                    for run in runs {
                        card = card.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(format!(
                                    "{} · {} · {} · {}",
                                    run.id,
                                    run.status,
                                    run.terminal,
                                    companion_chat::time::turn_label(run.scheduled, now, i64::from(offset))
                                ))
                                .child(self.label(&run.note)),
                        );
                    }
                }
                Err(error) => card = card.child(self.label(&error)),
            }
        }
        let waifus = self.routine_waifus();
        let names: Vec<(String, String)> = waifus
            .iter()
            .map(|target| {
                (
                    serde_json::to_string(target).unwrap_or_default(),
                    format!("{} · {} · {}", self.name(&target.0), basename(&target.1), target.2),
                )
            })
            .collect();
        let Some(form) = self.routine_form.as_mut() else { return body.child(card) };
        let chosen = form.who.as_ref().and_then(|target| serde_json::to_string(target).ok()).unwrap_or_default();
        let signature = format!("{names:?}:{chosen}");
        if form.select.as_ref().is_none_or(|(sig, _)| *sig != signature) {
            let index = names.iter().position(|(id, _)| *id == chosen).map(IndexPath::new);
            let choices: Vec<Choice> = names.iter().map(|(id, title)| Choice { id: id.clone(), title: title.clone() }).collect();
            let state = cx.new(|cx| SelectState::new(SearchableVec::new(choices), index, window, cx).searchable(true));
            cx.subscribe(&state, |v: &mut MenuView, _, event: &SelectEvent<SearchableVec<Choice>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event
                    && let Some(f) = v.routine_form.as_mut()
                {
                    f.who = serde_json::from_str(value).ok();
                    cx.notify();
                }
            })
            .detach();
            form.select = Some((signature, state));
        }
        let editing = form.editing.clone();
        let days = form.days;
        let (name, text, at) = (form.name.clone(), form.text.clone(), form.at.clone());
        let select = form.select.as_ref().map(|(_, s)| s.clone());
        let error = form.error.clone();
        let spawn_new = form.spawn_new;
        let project_path = form.project_path.clone();
        let character = form.character.clone();
        let mut day_row = div().flex().gap(px(crate::tokens::space::XS));
        for (d, label) in DAY_NAMES.iter().enumerate() {
            let on = days & (1 << d) != 0;
            day_row = day_row.child(
                crate::panels::button(format!("routine-day-{d}"), (*label).into())
                    .children(crate::probe::mark(&format!("routine-day-{d}")))
                    .when(!on, |b| b.opacity(0.45))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(f) = v.routine_form.as_mut() {
                            f.days ^= 1 << d;
                        }
                        cx.notify();
                    })),
            );
        }
        card = card
            .child(div().mt(px(crate::tokens::space::S)).text_color(color("gold")).child(match &editing {
                Some(r) => format!("Change {}", r.name),
                None => "New routine".into(),
            }))
            .child(div().flex().gap(px(crate::tokens::space::S)).children([(false, "Existing waifu"), (true, "New waifu each run")].into_iter().map(|(mode, label)| {
                crate::panels::button(format!("routine-mode-{mode}"), format!("{} {label}", if spawn_new == mode { "●" } else { "○" }))
                    .children(crate::probe::mark(&format!("routine-mode-{mode}")))
                    .on_click(cx.listener(move |view, _, _, cx| { if let Some(form) = view.routine_form.as_mut() { form.spawn_new = mode; } cx.notify(); }))
            })))
            .when(spawn_new, |card| card.child(div().flex().gap(px(8.)).child(Input::new(&project_path)).child(Input::new(&character))))
            .child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .child(div().w(px(220.)).flex_none().relative().children(crate::probe::mark("routine-name")).child(Input::new(&name)))
                    .child(div().w(px(220.)).flex_none().relative().children(crate::probe::mark("routine-schedule")).child(Input::new(&at)))
                    .when(!spawn_new, |row| row.child(div().flex_1().min_w_0().relative().children(crate::probe::mark("routine-who")).children(select.map(|s| {
                        Select::new(&s).placeholder(if names.is_empty() { "No waifu on the field" } else { "For which waifu" }).w_full()
                    })))),
            )
            .child(self.label("Schedule: HH:MM with weekdays below, or minute hour day month weekday (e.g. */15 9-17 * * MON-FRI). Cron ignores the weekday buttons. Local time; supports lists, ranges, steps and @daily/@weekly/@monthly/@yearly/@hourly."))
            .child(day_row)
            .child(div().id("routine-text").relative().children(crate::probe::mark("routine-text")).child(Textarea::new(&text)))
            .children(error.map(|e| div().text_color(color("gold")).child(format!("⚑ {e}"))));
        let mut buttons = div().flex().gap(px(crate::tokens::space::S)).child(
            crate::panels::button("routine-save".into(), if editing.is_some() { "Save changes".into() } else { "Add routine".into() })
                .children(crate::probe::mark("routine-save"))
                .on_click(cx.listener(move |v, _, window, cx| {
                    let Some(f) = v.routine_form.as_ref() else { return };
                    let now = now_ms();
                    let (mut character, mut project, mut terminal, mut spawn) = f.who.clone().unwrap_or_default();
                    if f.spawn_new {
                        project = f.project_path.read(cx).value().trim().to_string();
                        character = f.character.read(cx).value().trim().to_string();
                        terminal.clear();
                        spawn.clear();
                    }
                    let schedule = f.at.read(cx).value().trim().to_string();
                    if f.spawn_new && !character.is_empty() && !v.roster.characters.contains_key(&character) {
                        if let Some(form) = v.routine_form.as_mut() {
                            form.error = Some("Unknown character ID. Choose one from the Waifudex, or leave it blank for random.".into());
                        }
                        return cx.notify();
                    }
                    // The routine as it is now, not as it was when Edit was clicked: a pause or Turn off since stays.
                    let was = f
                        .editing
                        .as_ref()
                        .and_then(|e| routines::read(&companion_state::waifu_home()).ok()?.into_iter().find(|r| r.id == e.id));
                    let mut routine = Routine {
                        cron: if schedule.contains(':') { String::new() } else { schedule.clone() },
                        spawn_new: f.spawn_new,
                        terminal,
                        spawn,
                        id: f.editing.as_ref().map_or_else(|| format!("r{now:x}"), |r| r.id.clone()),
                        name: f.name.read(cx).value().trim().to_string(),
                        character,
                        project,
                        text: f.text.read(cx).value().trim_end().to_string(),
                        at: if schedule.contains(':') { schedule } else { "09:00".into() },
                        days: f.days,
                        enabled: was.as_ref().is_none_or(|r| r.enabled),
                        // A new routine, a new time, new days or another waifu start from now: a run it would have
                        // had earlier is not given. A new name or message keeps it as it was.
                        created: now,
                        last_run: was.as_ref().and_then(|r| r.last_run),
                        last_day: was.as_ref().and_then(|r| r.last_day),
                        paused_until: was.as_ref().and_then(|r| r.paused_until),
                        note: None,
                    };
                    if let Some(w) = &was
                        && w.cron == routine.cron
                        && w.spawn_new == routine.spawn_new
                        && w.terminal == routine.terminal
                        && w.spawn == routine.spawn
                        && (w.at.trim(), w.days, w.character.as_str(), w.project.as_str())
                            == (routine.at.as_str(), routine.days, routine.character.as_str(), routine.project.as_str())
                    {
                        routine.created = w.created;
                        routine.note = w.note.clone();
                    }
                    match routines::save(&companion_state::waifu_home(), routine) {
                        Ok(()) => {
                            v.clear_routine_form(window, cx);
                            cx.emit(Action::RoutinesChanged);
                        }
                        Err(e) => {
                            if let Some(f) = v.routine_form.as_mut() {
                                f.error = Some(e);
                            }
                        }
                    }
                    cx.notify();
                })),
        );
        if editing.is_some() {
            buttons =
                buttons.child(crate::panels::button("routine-cancel".into(), "Cancel".into()).on_click(cx.listener(|v, _, window, cx| {
                    v.clear_routine_form(window, cx);
                    cx.notify();
                })));
        }
        body = body.child(card.child(buttons));
        body
    }
}
