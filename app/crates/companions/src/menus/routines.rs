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
    pub who: Option<(String, String)>,
    pub days: u8,
    pub editing: Option<Routine>,
    pub error: Option<String>,
    select: Option<(String, Entity<SelectState<SearchableVec<Choice>>>)>,
}

impl MenuView {
    /// The waifus a routine can be for: the local ones on the field, once each by character and project.
    fn routine_waifus(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = self
            .data
            .members
            .iter()
            .filter(|m| !m.terminal.contains('/') && !crate::hub::debug_islands::is_debug(&m.project))
            .map(|m| (m.character.clone(), m.project.clone()))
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
                    "A message a waifu is given at a time of day, on the days you choose: it waits in that waifu's chat queue \
                 and is sent when the waifu is at rest. The app runs them while it is open; a run missed while it was \
                 closed is given once when it starts again. A waifu with routines has a clock by its name.",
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
                r.next_scheduled(now, offset).map_or("—".into(), |t| format!("next {}", crate::routines::when(t, now)))
            };
            let whose = format!("{} · {}", self.name(&r.character), basename(&r.project));
            let detail = format!(
                "{whose} · {} {}{}{}",
                r.at,
                r.days_label(),
                format_args!(" · {next}"),
                if paused { " · paused until tomorrow" } else { "" }
            );
            let (edit, id_on, id_pause, id_gone) = (r.clone(), r.id.clone(), r.id.clone(), r.id.clone());
            let enabled = r.enabled;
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
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(color("textSecondary"))
                                    .child(detail),
                            )
                            .child(crate::panels::button(format!("routine-edit-{i}"), "Edit".into()).on_click(cx.listener(
                                move |v, _, window, cx| {
                                    if let Some(f) = v.routine_form.as_mut() {
                                        f.name.update(cx, |s, cx| s.set_value(edit.name.clone(), window, cx));
                                        f.text.update(cx, |s, cx| s.set_value(edit.text.clone(), window, cx));
                                        f.at.update(cx, |s, cx| s.set_value(edit.at.clone(), window, cx));
                                        f.who = Some((edit.character.clone(), edit.project.clone()));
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
                    .children(r.note.clone().map(|n| {
                        div().text_size(px(crate::tokens::text::BODY)).text_color(color("gold")).child(format!("⚑ Last run: {n}"))
                    })),
            );
        }

        // The form.
        let waifus = self.routine_waifus();
        let names: Vec<(String, String)> =
            waifus.iter().map(|(c, p)| (format!("{c}\n{p}"), format!("{} · {}", self.name(c), basename(p)))).collect();
        let Some(form) = self.routine_form.as_mut() else { return body.child(card) };
        let chosen = form.who.clone().map(|(c, p)| format!("{c}\n{p}")).unwrap_or_default();
        let signature = format!("{names:?}:{chosen}");
        if form.select.as_ref().is_none_or(|(sig, _)| *sig != signature) {
            let index = names.iter().position(|(id, _)| *id == chosen).map(IndexPath::new);
            let choices: Vec<Choice> = names.iter().map(|(id, title)| Choice { id: id.clone(), title: title.clone() }).collect();
            let state = cx.new(|cx| SelectState::new(SearchableVec::new(choices), index, window, cx).searchable(true));
            cx.subscribe(&state, |v: &mut MenuView, _, event: &SelectEvent<SearchableVec<Choice>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event
                    && let Some(f) = v.routine_form.as_mut()
                {
                    f.who = value.split_once('\n').map(|(c, p)| (c.to_string(), p.to_string()));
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
            .child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .child(div().w(px(220.)).flex_none().relative().children(crate::probe::mark("routine-name")).child(Input::new(&name)))
                    .child(div().w(px(90.)).flex_none().child(Input::new(&at)))
                    .child(div().flex_1().min_w_0().relative().children(crate::probe::mark("routine-who")).children(select.map(|s| {
                        Select::new(&s).placeholder(if names.is_empty() { "No waifu on the field" } else { "For which waifu" }).w_full()
                    }))),
            )
            .child(day_row)
            .child(div().id("routine-text").relative().children(crate::probe::mark("routine-text")).child(Textarea::new(&text)))
            .children(error.map(|e| div().text_color(color("gold")).child(format!("⚑ {e}"))));
        let mut buttons = div().flex().gap(px(crate::tokens::space::S)).child(
            crate::panels::button("routine-save".into(), if editing.is_some() { "Save changes".into() } else { "Add routine".into() })
                .children(crate::probe::mark("routine-save"))
                .on_click(cx.listener(move |v, _, window, cx| {
                    let Some(f) = v.routine_form.as_ref() else { return };
                    let now = now_ms();
                    let (character, project) = f.who.clone().unwrap_or_default();
                    // The routine as it is now, not as it was when Edit was clicked: a pause or Turn off since stays.
                    let was = f
                        .editing
                        .as_ref()
                        .and_then(|e| routines::read(&companion_state::waifu_home()).ok()?.into_iter().find(|r| r.id == e.id));
                    let mut routine = Routine {
                        id: f.editing.as_ref().map_or_else(|| format!("r{now:x}"), |r| r.id.clone()),
                        name: f.name.read(cx).value().trim().to_string(),
                        character,
                        project,
                        text: f.text.read(cx).value().trim_end().to_string(),
                        at: f.at.read(cx).value().trim().to_string(),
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
