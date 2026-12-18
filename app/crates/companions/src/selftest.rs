//! The self-test: drives the window like a person would, prints what it sees and exits. The native
//! smoke suite (scripts/smoke-hearth.py) starts the app with `--selftest` and reads those lines.
use crate::panels::PanelKind;
use crate::tabs::Tab;
use crate::{Args, Content, LINK_SPOTS, Main, TEXT_SPOTS, WorktreeMode, menus};
use companion_hub::world::{Member, WindowBox};
use gpui::prelude::*;
use gpui::{App, MouseButton, Window, px};
use std::time::{Duration, Instant};

/// Simulate the paused Hub clock while the test window still renders for screen captures.
#[cfg(feature = "selftest")]
pub(crate) static PAUSE_HUB: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) && std::env::var_os("WAIFU_TEST_PAUSE_HUB").is_some()
});

/// Drives the window like a person would, then exits: for checks without a human.
pub(crate) fn run(window: gpui::WindowHandle<gpui_component::Root>, a: Args, cx: &mut App) {
    let t0 = Instant::now();
    cx.spawn(async move |cx| {
        let mut clicked_at = false;
        let mut clicked_later = false;
        let mut clicked_final = false;
        let mut clicked_tail = false;
        let mut stepped = vec![false; a.steps.len()];
        let mut typed = false;
        let mut answered = false;
        let mut opened = false;
        let mut term_typed = false;
        let mut drag_stage = 0;
        let mut mailed = false;
        let mut zoomed = false;
        let mut hearth_clicked = false;
        let mut settled = Settled::default();
        let mut waited_ticks = 0u32;
        let mut hover_step = 0;
        let mut hover_reported = 0;
        let mut menu_toggles = 0;
        let mut menu_camera = None;
        let mut toasted = false;
        let mut rewarded = false;
        let mut renaming = false;
        let mut clicked_link = false;
        let mut removing = false;
        let mut selected = false;
        let (mut archive_opened, mut archive_searched, mut archive_picked) = (false, false, false);
        let mut scrolled_up = false;
        let mut came_back = false;
        let mut picked = false;
        let mut cleared = false;
        let mut scrolled_at = false;
        let mut scroll_camera = None;
        let mut jumped = false;
        let mut notice_jumped = false;
        let mut uber_step = 0;
        let mut uber_toggle_step = 0;
        let mut nuking = false;
        let mut panel_opened = false;
        let mut quest_opened = false;
        let mut menu_shown = false;
        let mut tabbed = false;
        let mut pressed = false;
        let mut pressed_later = false;
        let mut press_now: Vec<gpui::Keystroke> = vec![];
        // Mouse and key events for the demos, dispatched (like `press_now`) outside the root's update.
        let mut events_now: Vec<gpui::PlatformInput> = vec![];
        let mut saves = 0;
        let mut lighting_demo = false;
        let mut lighting_frames = 0;
        let mut world_frames = 0;
        let mut world_last = 0.;
        loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            let elapsed = t0.elapsed().as_secs_f32();
            // macOS may suspend display callbacks for an occluded test window.
            // Draw outside Root's update so captures and hit tests use current
            // model state, without depending on which application has focus.
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
            });
            let done = window
                .update(cx, |root, window, cx| {
                    let main = root.view().clone().downcast::<Main>().ok()?;
                    let chat = a.terminal.as_ref().and_then(|t| main.read(cx).chat(t));
                    if a.lighting_scene && !lighting_demo && elapsed > 1.0 {
                        let hub = main.read(cx).hub.clone();
                        hub.update(cx, |h, cx| {
                            h.enable_lighting_scene(cx);
                        });
                        lighting_demo = true;
                    }
                    if let Some(dir) = &a.record_world
                        && elapsed >= 1.5
                        && elapsed - world_last
                            >= std::env::var("WAIFU_WORLD_RECORD_INTERVAL")
                                .ok()
                                .and_then(|s| s.parse::<f32>().ok())
                                .unwrap_or(0.2)
                                .clamp(0.2, 10.)
                        && world_frames < 300
                    {
                        let _ = std::fs::create_dir_all(dir);
                        shot(window, &format!("{dir}/{world_frames:03}.png"));
                        let h = main.read(cx).hub.read(cx);
                        let data = h.satellite_diagnostic();
                        let _ = std::fs::write(format!("{dir}/{world_frames:03}.json"), data.to_string());
                        world_frames += 1;
                        world_last = elapsed;
                    }
                    if let Some(dir) = &a.record_lighting {
                        if elapsed >= 3.0 && lighting_frames == 0 {
                            let _ = std::fs::create_dir_all(dir);
                            let hub = main.read(cx).hub.clone();
                            hub.update(cx, |h, _| {
                                h.demo_lighting_wisp();
                            });
                        }
                        if (3.0..6.0).contains(&elapsed) {
                            shot(window, &format!("{dir}/{lighting_frames:03}.png"));
                            lighting_frames += 1;
                        }
                    }
                    if !mailed && a.mail_demo && elapsed > 1.0 {
                        let hub = main.read(cx).hub.clone();
                        mailed = hub.update(cx, |h, _| h.demo_mail());
                    }
                    if a.toast_demo && !toasted && elapsed > 1.0 {
                        toasted = true;
                        main.update(cx, |m, cx| {
                            m.toasts.push(("Worktree deleted".into(), "demo worktree: Worktree, branch and companions removed.".into()));
                            m.farewell(&[("no-such-terminal".into(), "Mimi".into())], cx);
                        });
                    }
                    if let Some(file) = a.clearings.as_ref().filter(|_| !cleared && elapsed > 1.5) {
                        cleared = true;
                        let reports: Vec<companion_state::clearings::Report> =
                            std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                        main.update(cx, |m, cx| {
                            m.clearings_fixed = true;
                            let all = reports.into_iter().map(|r| (r.project.clone(), r)).collect();
                            m.set_clearings(std::rc::Rc::new(all), cx);
                        });
                    }
                    if !a.pick.is_empty() && !picked && elapsed > 2.5 {
                        picked = true;
                        let hub = main.read(cx).hub.clone();
                        hub.update(cx, |h, cx| {
                            for m in h.members().to_vec().iter().filter(|m| a.pick.contains(&m.terminal)) {
                                h.toggle_pick(&m.key(), cx);
                            }
                        });
                    }
                    if let Some(minutes) = a.away_minutes
                        && !came_back
                        && elapsed > 3.0
                    {
                        came_back = true;
                        main.update(cx, |m, cx| {
                            let now =
                                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                            m.unfocused_since = Some(now.saturating_sub(minutes * 60_000));
                            m.came_back(window, cx);
                        });
                    }
                    if a.chat_scroll_top
                        && !scrolled_up
                        && elapsed > 5.0
                        && let Some(chat) = &chat
                    {
                        scrolled_up = true;
                        chat.update(cx, |c, cx| c.scroll_to_top(cx));
                    }
                    if a.jump_to
                        && !jumped
                        && elapsed > 6.0
                        && let Some(t) = a.terminal.clone()
                    {
                        jumped = true;
                        main.update(cx, |m, cx| m.jump_to_member(&t, window, cx));
                        let hub = main.read(cx).hub.read(cx);
                        println!("jump-to: {t} {}", hub.jump_debug(&t));
                    }
                    if uber_toggle_step < a.uber_toggle_at.len()
                        && elapsed > a.uber_toggle_at[uber_toggle_step]
                        && let Some(t) = &a.terminal
                        && let Some(key) = main.read(cx).hub.read(cx).member_by_terminal(t).map(Member::key)
                    {
                        main.update(cx, |m, cx| m.toggle_uber(&key, cx));
                        uber_toggle_step += 1;
                    }
                    if a.uber_demo
                        && let Some(t) = a.terminal.clone()
                    {
                        let key = main.read(cx).hub.read(cx).member_by_terminal(&t).map(Member::key);
                        let at = [4.0, 6.0, 8.0, 9.5];
                        if let Some(key) = key
                            && uber_step < at.len()
                            && elapsed > at[uber_step]
                        {
                            if uber_step == 0 || uber_step == 2 {
                                main.update(cx, |m, cx| m.toggle_uber(&key, cx));
                            }
                            let m = main.read(cx);
                            println!(
                                "uber: step={uber_step} on={} held={} caffeinate={:?}",
                                m.settings.uber.contains(&key),
                                m.awake.held(),
                                m.awake.pid()
                            );
                            uber_step += 1;
                        }
                    }
                    if let Some(at) = a.notice_jump
                        && !notice_jumped
                        && elapsed > at
                    {
                        notice_jumped = true;
                        let newest = main.read(cx).inbox.notices.first().cloned();
                        match newest {
                            Some(n) => {
                                main.update(cx, |m, cx| m.open_notice(&n, window, cx));
                                let m = main.read(cx);
                                println!(
                                    "notice-jump: {} {} tab={} {}",
                                    n.terminal,
                                    n.title,
                                    m.active_tab,
                                    m.hub.read(cx).jump_debug(&n.terminal)
                                );
                            }
                            None => println!("notice-jump: no notices"),
                        }
                    }
                    if let Some(at) = a.exit_after.filter(|_| a.notice_jump.is_some())
                        && elapsed > at - 0.5
                    {
                        let m = main.read(cx);
                        let list: Vec<_> = m.inbox.notices.iter().map(|n| format!("{}:{}", n.title, n.state)).collect();
                        println!("inbox: unread={} {:?}", m.inbox.unread(), list);
                    }
                    if a.archive_pick.is_some() {
                        if !archive_opened && elapsed > 2.0 {
                            archive_opened = true;
                            main.update(cx, |m, cx| m.open_archive(window, cx));
                        }
                        let view = main.read(cx).archive_view();
                        if let (false, Some(q), Some(v)) = (archive_searched, a.archive_search.clone(), view.clone())
                            && elapsed > 5.0
                        {
                            archive_searched = true;
                            v.update(cx, |v, cx| v.demo_search(q, window, cx));
                        }
                        if let (false, Some(v)) = (archive_picked, view)
                            && elapsed > 8.0
                        {
                            archive_picked = true;
                            v.update(cx, |v, cx| v.demo_pick(a.archive_pick.unwrap_or(0), a.archive_find.clone(), window, cx));
                        }
                    }
                    if a.select_demo && !selected && elapsed > if a.archive_pick.is_some() { 10.0 } else { 6.0 } {
                        selected = true;
                        let spots: Vec<(f32, f32, f32, f32)> = TEXT_SPOTS.lock().map(|s| s.clone()).unwrap_or_default();
                        // The last two distinct lines drawn (the newest text), top one first.
                        let mut lines: Vec<(f32, f32, f32, f32)> = vec![];
                        for s in spots.iter().rev() {
                            if !lines.iter().any(|l| (l.1 - s.1).abs() < 1.0) {
                                lines.push(*s);
                            }
                            if lines.len() == 2 {
                                break;
                            }
                        }
                        lines.sort_by(|a, b| a.1.total_cmp(&b.1));
                        if let [a, b] = lines[..] {
                            let from = gpui::point(px(a.0 + 3.0), px((a.1 + a.3) / 2.0));
                            let to = gpui::point(px(b.0 + (b.2 - b.0) * 0.5), px((b.1 + b.3) / 2.0));
                            println!("select-demo: drag ({:.0},{:.0}) → ({:.0},{:.0})", from.x, from.y, to.x, to.y);
                            let m = gpui::Modifiers::default();
                            events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position: from,
                                pressed_button: None,
                                modifiers: m,
                            }));
                            events_now.push(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                button: MouseButton::Left,
                                position: from,
                                modifiers: m,
                                click_count: 1,
                                first_mouse: false,
                            }));
                            events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position: to,
                                pressed_button: Some(MouseButton::Left),
                                modifiers: m,
                            }));
                            events_now.push(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                button: MouseButton::Left,
                                position: to,
                                modifiers: m,
                                click_count: 1,
                            }));
                            if let Ok(k) = gpui::Keystroke::parse("cmd-c") {
                                events_now.push(gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
                                    keystroke: k,
                                    is_held: false,
                                    prefer_character_input: false,
                                }));
                            }
                        } else {
                            println!("select-demo: fewer than two lines drawn");
                        }
                    }
                    if (a.click_link || a.right_click_link) && !clicked_link && elapsed > 6.0 {
                        clicked_link = true;
                        // In a terminal tab: its first link, ⌘-clicked (a plain click would take the terminal over).
                        let term = main.read(cx).active_terminal_view(cx);
                        let in_terminal = term.is_some();
                        let term_spot = term.and_then(|t| t.update(cx, |t, _| t.first_link_spot()));
                        let cmd = term_spot.is_some();
                        let spot = term_spot
                            .map(|(at, url)| (f32::from(at.x), f32::from(at.y), url))
                            .or_else(|| if in_terminal { None } else { LINK_SPOTS.lock().ok().and_then(|s| s.last().cloned()) });
                        match spot {
                            Some((x, y, url)) => {
                                let button = if a.right_click_link { MouseButton::Right } else { MouseButton::Left };
                                println!("click-link: {url} at ({x:.0}, {y:.0}){}", if cmd { " with ⌘" } else { "" });
                                let at = gpui::point(px(x), px(y));
                                let m = gpui::Modifiers { platform: cmd, ..Default::default() };
                                events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                    position: at,
                                    pressed_button: None,
                                    modifiers: m,
                                }));
                                events_now.push(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                    button,
                                    position: at,
                                    modifiers: m,
                                    click_count: 1,
                                    first_mouse: false,
                                }));
                                events_now.push(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                    button,
                                    position: at,
                                    modifiers: m,
                                    click_count: 1,
                                }));
                            }
                            None => println!("click-link: no link drawn"),
                        }
                    }
                    if let Some(t) = a.nuke_demo.as_ref().filter(|_| !nuking && elapsed > 4.0) {
                        nuking = true;
                        main.update(cx, |m, cx| {
                            if let Some(member) = m.hub.read(cx).members().iter().find(|m| &m.terminal == t).cloned() {
                                m.edit_worktree(&member, WorktreeMode::Delete, cx);
                            }
                        });
                    }
                    if a.remove_demo && !removing && elapsed > 4.0 {
                        removing = true;
                        main.update(cx, |m, cx| {
                            if let Some(first) = m.hub.read(cx).members().iter().find(|m| !m.terminal.contains('/')).cloned() {
                                m.edit_worktree(&first, WorktreeMode::RemoveProject, cx);
                            }
                        });
                    }
                    if a.rename_demo && !renaming && elapsed > 4.0 {
                        renaming = true;
                        main.update(cx, |m, cx| {
                            if let Some(first) = m.hub.read(cx).members().iter().find(|m| !m.terminal.contains('/')).cloned() {
                                m.rename_at = Some((320.0, 260.0));
                                m.edit_worktree(&first, WorktreeMode::Rename, cx);
                            }
                        });
                    }
                    if a.reward_demo && !rewarded && elapsed > 4.0 {
                        rewarded = true;
                        main.update(cx, |m, cx| {
                            if let Some(first) = m.hub.read(cx).members().first().map(Member::key) {
                                m.quest_watch.demo(first);
                            }
                            cx.notify();
                        });
                    }
                    if !zoomed && elapsed > 1.5 {
                        zoomed = true;
                        if a.hearth {
                            main.update(cx, |m, cx| m.return_to_hearth(cx));
                        }
                        if let Some(project) = &a.focus_project {
                            main.read(cx).hub.clone().update(cx, |h, cx| h.demo_focus_project(project, cx));
                        }
                        if let Some(z) = a.zoom {
                            main.read(cx).hub.clone().update(cx, |h, cx| h.zoom_at_centre(z, cx));
                        }
                    }
                    if (2.0..3.6).contains(&elapsed)
                        && let Some(axis) = &a.pan_demo
                    {
                        events_now.push(gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                            position: gpui::point(px(400.), px(250.)),
                            delta: gpui::ScrollDelta::Pixels(gpui::point(
                                px(if axis == "x" { 22. } else { 0. }),
                                px(if axis == "x" { 0. } else { 22. }),
                            )),
                            modifiers: gpui::Modifiers { control: axis == "zoom", ..Default::default() },
                            touch_phase: gpui::TouchPhase::Moved,
                            source: gpui::ScrollSource::Pointer,
                        }));
                    }
                    if menu_toggles < a.menu_toggle_at.len() && elapsed > a.menu_toggle_at[menu_toggles] {
                        let m = main.read(cx);
                        if let Some((x, y)) = m.menu_dock.toggle_at.get() {
                            menu_camera.get_or_insert(m.hub.read(cx).camera);
                            let at = gpui::point(px(x as f32), px(y as f32));
                            events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position: at, ..Default::default() }));
                            events_now.push(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                position: at,
                                button: MouseButton::Left,
                                click_count: 1,
                                ..Default::default()
                            }));
                            events_now.push(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                position: at,
                                button: MouseButton::Left,
                                click_count: 1,
                                ..Default::default()
                            }));
                            menu_toggles += 1;
                        }
                    }
                    if let Some(moves) = &a.hearth_hover {
                        let steps: Vec<_> = moves.split(',').collect();
                        if hover_reported < hover_step && elapsed > 2.0 + (hover_step - 1) as f32 * 0.7 + 0.5 {
                            println!(
                                "hearth-hover-result: step={hover_reported} input={} {}",
                                steps[hover_reported],
                                main.read(cx).hub.read(cx).hearth_hover_debug()
                            );
                            hover_reported += 1;
                        }
                        if hover_step < steps.len() && elapsed > 2.0 + hover_step as f32 * 0.7 {
                            let (id, spot) = steps[hover_step].split_once('@').unwrap_or((steps[hover_step], "sprite"));
                            if let Some(target) = companion_hub::hearth::Target::ALL.into_iter().find(|t| t.id() == id) {
                                let m = main.read(cx);
                                let (ox, oy, _, _) = m.page_box.get();
                                if let Some(p) = m.hub.read(cx).hearth_target(target, spot) {
                                    events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                        position: gpui::point(px((ox + p.x) as f32), px((oy + p.y) as f32)),
                                        pressed_button: None,
                                        modifiers: Default::default(),
                                    }));
                                }
                            }
                            hover_step += 1;
                        }
                    }
                    if !hearth_clicked
                        && elapsed > 2.5
                        && let Some(want) = &a.hearth_click
                    {
                        hearth_clicked = true;
                        let button = if matches!(a.hearth_button.as_deref(), Some("right" | "control-right")) {
                            MouseButton::Right
                        } else {
                            MouseButton::Left
                        };
                        let modifiers = gpui::Modifiers {
                            control: matches!(a.hearth_button.as_deref(), Some("control-left" | "control-right")),
                            ..Default::default()
                        };
                        let (id, spot) = want.split_once('@').unwrap_or((want, "sprite"));
                        let (spot, release_spot) = spot.split_once('>').unwrap_or((spot, spot));
                        if let Some(target) = companion_hub::hearth::Target::ALL.into_iter().find(|t| t.id() == id) {
                            if spot == "focus" {
                                main.read(cx).hub.clone().update(cx, |h, cx| h.focus_hearth_target(target, window, cx));
                            }
                            let m = main.read(cx);
                            let (ox, oy, _, _) = m.page_box.get();
                            if let Some(p) = m.hub.read(cx).hearth_target(target, spot) {
                                let at = gpui::point(px((ox + p.x) as f32), px((oy + p.y) as f32));
                                println!("hearth-click: {} at {at:?}", target.id());
                                events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                    position: at,
                                    pressed_button: None,
                                    modifiers,
                                }));
                                if !matches!(spot, "hover" | "focus") {
                                    events_now.push(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                        button,
                                        position: at,
                                        modifiers,
                                        click_count: 1,
                                        first_mouse: false,
                                    }));
                                    let release = m.hub.read(cx).hearth_target(target, release_spot).unwrap_or(p);
                                    let release = gpui::point(px((ox + release.x) as f32), px((oy + release.y) as f32));
                                    if release != at {
                                        events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                            position: release,
                                            pressed_button: Some(button),
                                            modifiers,
                                        }));
                                    }
                                    events_now.push(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                        button,
                                        position: release,
                                        modifiers,
                                        click_count: 1,
                                    }));
                                }
                            }
                        }
                    }
                    if !panel_opened && elapsed > 1.0 {
                        panel_opened = true;
                        if let Some(kind) = a.panel.as_deref().and_then(PanelKind::parse) {
                            main.update(cx, |m, cx| {
                                if kind == PanelKind::Inn
                                    && let Some(member) = m.hub_members.first().cloned()
                                {
                                    m.open_inn(member, window, cx);
                                } else {
                                    m.toggle_panel(kind, cx);
                                }
                                if kind == PanelKind::KeyItems
                                    && let Some(p) = &a.focus_project
                                {
                                    m.inventory.update(cx, |v, cx| v.open(p, None, window, cx));
                                }
                                if a.panel_tall {
                                    let (vw, vh) = m.viewport;
                                    if let Some(w) = m.wins.iter_mut().find(|w| matches!(&w.content, Content::Panel(k) if *k == kind)) {
                                        w.bx = WindowBox { x: 8.0, y: 8.0, w: vw - 16.0, h: vh - 90.0 };
                                    }
                                }
                            });
                        }
                    }
                    if !quest_opened
                        && elapsed > 2.5
                        && let Some(want) = a.quest.as_deref()
                    {
                        quest_opened = main.update(cx, |m, cx| {
                            let quests = m.quests();
                            let id = match want {
                                "first" => quests.first().map(|q| q.id.clone()),
                                "open" => quests.iter().find(|q| q.state == "open").map(|q| q.id.clone()),
                                other => Some(other.to_string()),
                            };
                            match id {
                                Some(id) => {
                                    m.open_quest(&id, window, cx);
                                    if a.edit_quest
                                        && let Some(q) = m.quests().iter().find(|q| q.id == id).cloned()
                                    {
                                        m.start_quest_edit(&q, window, cx);
                                    }
                                    true
                                }
                                None => false,
                            }
                        });
                    }
                    if !tabbed
                        && elapsed > 2.5
                        && let (Some(t), Some(mode)) = (a.terminal.as_deref(), a.tab.as_deref())
                    {
                        tabbed = main.update(cx, |m, cx| {
                            let Some(member) = m.hub.read(cx).member_by_terminal(t).cloned() else { return false };
                            m.open_tab(member, window, cx);
                            if mode == "terminal" {
                                let i = m.active_tab;
                                if let Some(Tab::Chat { terminal, .. }) = m.tabs.get_mut(i) {
                                    *terminal = true;
                                }
                                m.activate_tab(i, window, cx);
                            }
                            true
                        });
                    }
                    for (done, keys, at) in [(&mut pressed, a.press.as_deref(), 2.5), (&mut pressed_later, a.press_later.as_deref(), 3.6)] {
                        if !*done
                            && elapsed > at
                            && let Some(keys) = keys
                        {
                            *done = true;
                            // Leave focus entirely to the real UI, including async dialog opens.
                            let os = cx.platform_info().os;
                            for k in keys.split_whitespace() {
                                match gpui::Keystroke::parse_with_os(k, os) {
                                    Ok(ks) => press_now.push(ks),
                                    Err(e) => println!("--press: cannot parse {k:?}: {e:?}"),
                                }
                            }
                        }
                    }
                    if a.save_quest && ((saves == 0 && elapsed > 4.0) || (saves == 1 && elapsed > 7.0)) {
                        saves += 1;
                        main.update(cx, |m, cx| {
                            let ids: Vec<String> = m.quest_edit.keys().cloned().collect();
                            for id in ids {
                                // Type into the title, as a person would, so the save carries a change.
                                if let Some(e) = m.quest_edit.get(&id) {
                                    let t = e.title.clone();
                                    t.update(cx, |s, cx| s.set_value(format!("Self-test edit {saves}"), window, cx));
                                }
                                m.save_quest_edit(&id, cx);
                            }
                        });
                    }
                    if !menu_shown && a.menu_demo && elapsed > 2.5 {
                        menu_shown = true;
                        main.update(cx, |m, cx| {
                            if let Some(first) = m.hub_members.first().cloned() {
                                m.menu = Some((first, 300.0, 300.0));
                                cx.notify();
                            }
                        });
                    }
                    if let Some(chat) = &chat {
                        if !typed && elapsed > 2.0 {
                            typed = true;
                            if let Some(text) = &a.type_text {
                                chat.update(cx, |v, cx| v.set_draft_for_test(text, window, cx));
                            }
                            if let Some(path) = &a.paste_file {
                                match std::fs::read_to_string(path) {
                                    Ok(text) => chat.update(cx, |chat, cx| chat.paste_for_test(&text, window, cx)),
                                    Err(error) => panic!("Could not read paste fixture: {error}"),
                                }
                            }
                            if a.send && (a.type_text.is_some() || a.paste_file.is_some()) {
                                chat.update(cx, |v, cx| v.send_for_test(window, cx));
                            }
                        }
                        if !opened && a.open_terminal && elapsed > 1.5 {
                            opened = true;
                            chat.update(cx, |v, cx| v.open_terminal_for_test(cx));
                        }
                        if !term_typed
                            && elapsed > 3.5
                            && let (Some(text), Some(term)) = (&a.term_type, chat.read(cx).terminal_view())
                        {
                            term_typed = true;
                            let text = format!("{text}\r");
                            term.update(cx, |t, cx| t.type_for_test(&text, cx));
                        }
                        if !answered && elapsed > 3.0 {
                            answered = true;
                            if let Some(word) = &a.answer {
                                chat.update(cx, |v, cx| v.answer_for_test(companion_state::Answer::Word(word.clone()), cx));
                            }
                        }
                    }
                    if !scrolled_at
                        && elapsed > 3.3
                        && let Some((x, y, dy, dx)) = a.scroll_at
                    {
                        scrolled_at = true;
                        scroll_camera = Some(main.read(cx).hub.read(cx).camera);
                        let at = gpui::point(px(x), px(y));
                        events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position: at,
                            pressed_button: None,
                            modifiers: Default::default(),
                        }));
                        events_now.push(gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                            position: at,
                            delta: gpui::ScrollDelta::Pixels(gpui::point(px(dx), px(dy))),
                            ..Default::default()
                        }));
                    }
                    let companion_point = a.pointer_companion.as_ref().and_then(|terminal| {
                        let m = main.read(cx);
                        let (ox, oy, _, _) = m.page_box.get();
                        m.hub.read(cx).companion_target(terminal).map(|p| gpui::point(px((ox + p.x) as f32), px((oy + p.y) as f32)))
                    });
                    for (done, position, when) in [
                        (&mut clicked_at, a.click_at, 3.1),
                        (&mut clicked_later, a.click_later, 3.9),
                        (&mut clicked_final, a.click_final, 4.6),
                        (&mut clicked_tail, a.click_tail, 5.3),
                    ] {
                        if !*done
                            && elapsed > when
                            && let Some((x, y)) = position
                        {
                            *done = true;
                            let at = if a.pointer_companion.is_some() {
                                companion_point.expect("companion must be painted")
                            } else {
                                gpui::point(px(x), px(y))
                            };
                            events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position: at,
                                pressed_button: None,
                                modifiers: Default::default(),
                            }));
                            events_now.push(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                position: at,
                                button: MouseButton::Left,
                                click_count: 1,
                                first_mouse: false,
                                modifiers: Default::default(),
                            }));
                            events_now.push(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                position: at,
                                button: MouseButton::Left,
                                click_count: 1,
                                modifiers: Default::default(),
                            }));
                        }
                    }
                    for (done, (when, step)) in stepped.iter_mut().zip(&a.steps) {
                        if *done || elapsed <= *when {
                            continue;
                        }
                        *done = true;
                        match step {
                            crate::probe::Step::Click(what) | crate::probe::Step::RightClick(what) => match crate::probe::target(what) {
                                Ok(at) => {
                                    let button = if matches!(step, crate::probe::Step::RightClick(_)) {
                                        MouseButton::Right
                                    } else {
                                        MouseButton::Left
                                    };
                                    events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                        position: at,
                                        pressed_button: None,
                                        modifiers: Default::default(),
                                    }));
                                    events_now.push(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                        position: at,
                                        button,
                                        click_count: 1,
                                        first_mouse: false,
                                        modifiers: Default::default(),
                                    }));
                                    events_now.push(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                        position: at,
                                        button,
                                        click_count: 1,
                                        modifiers: Default::default(),
                                    }));
                                }
                                // Said, not skipped in silence: the check's expectation then fails with the reason above it.
                                Err(why) => println!("step: click failed: {why}"),
                            },
                            crate::probe::Step::DropFiles(target, files) => match crate::probe::target(target) {
                                Ok(position) => {
                                    let paths = gpui::ExternalPaths(files.iter().cloned().collect());
                                    for event in
                                        [gpui::FileDropEvent::Entered { position, paths }, gpui::FileDropEvent::Submit { position }]
                                    {
                                        events_now.push(gpui::PlatformInput::FileDrop(event));
                                    }
                                }
                                Err(why) => println!("step: drop failed: {why}"),
                            },
                            crate::probe::Step::Press(keys) => {
                                let os = cx.platform_info().os;
                                for k in keys.split_whitespace() {
                                    match gpui::Keystroke::parse_with_os(k, os) {
                                        Ok(ks) => press_now.push(ks),
                                        Err(e) => println!("step: cannot parse key {k:?}: {e:?}"),
                                    }
                                }
                            }
                        }
                    }
                    if a.selftest
                        && drag_stage < 4
                        && elapsed > 3.0 + drag_stage as f32 * 0.25
                        && let Some([x, y, dx, dy]) = a.drag_at
                    {
                        let mut at = gpui::point(
                            px(if drag_stage == 0 {
                                x
                            } else if drag_stage == 3 {
                                dx + 50.
                            } else {
                                dx
                            }),
                            px(if drag_stage == 0 { y } else { dy }),
                        );
                        if drag_stage == 0 && a.pointer_companion.is_some() {
                            at = companion_point.expect("companion must be painted");
                            println!("companion-pointer: {at:?}");
                        }
                        if drag_stage == 1 && a.pointer_companion.is_some() {
                            println!("companion-grabbed={}", main.read(cx).hub.read(cx).debug_state().contains("hub_dragging=true"));
                        }
                        if drag_stage == 0 {
                            scroll_camera = Some(main.read(cx).hub.read(cx).camera);
                            events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position: at,
                                pressed_button: None,
                                modifiers: Default::default(),
                            }));
                            events_now.push(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                position: at,
                                button: gpui::MouseButton::Left,
                                click_count: 1,
                                modifiers: Default::default(),
                                first_mouse: false,
                            }));
                        } else if drag_stage == 2 {
                            events_now.push(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                position: at,
                                button: gpui::MouseButton::Left,
                                click_count: 1,
                                modifiers: Default::default(),
                            }));
                        } else {
                            events_now.push(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position: at,
                                pressed_button: if drag_stage == 1 { Some(gpui::MouseButton::Left) } else { None },
                                modifiers: Default::default(),
                            }));
                        }
                        drag_stage += 1;
                    }
                    // A case that waits for a state ends when the state is there, not after a guessed time.
                    let timed_out = a.exit_after.is_some_and(|s| elapsed > s);
                    waited_ticks += 1;
                    // The debug line is long: read it every other tick, and at the end.
                    if !a.exit_when.is_empty() && (timed_out || waited_ticks.is_multiple_of(2)) {
                        let missing = unmet(&a.exit_when, &main.read(cx).hub.read(cx).debug_state());
                        settled.see(missing.is_empty());
                        if timed_out && !(settled.reached() && elapsed > a.exit_when_after) {
                            let why =
                                if missing.is_empty() { "the state to be lacking first, or to last".into() } else { missing.join(" ") };
                            println!("exit-when: timed out at {elapsed:.1}s waiting for {why}");
                        }
                    }
                    let reached = settled.reached() && elapsed > a.exit_when_after;
                    if reached {
                        println!("exit-when: met at {elapsed:.1}s");
                    }
                    let finished = timed_out || reached;
                    if finished {
                        if let Some(target) = a.hearth_click.as_ref().and_then(|want| {
                            companion_hub::hearth::Target::ALL.into_iter().find(|t| t.id() == want.split('@').next().unwrap())
                        }) {
                            println!(
                                "hearth-click-result: {} open={}",
                                target.id(),
                                PanelKind::from_hearth(target).map_or_else(
                                    || {
                                        if target == companion_hub::hearth::Target::Waymarker {
                                            let m = main.read(cx);
                                            m.active_tab == 0 && m.hub.read(cx).hearth_focused()
                                        } else {
                                            main.read(cx).archive_open()
                                        }
                                    },
                                    |k| main.read(cx).panel_open(k)
                                )
                            );
                        }
                        let hub = main.read(cx).hub.clone();
                        if a.lighting_scene {
                            let camera = hub.read(cx).camera;
                            let (ox, oy, _, _) = main.read(cx).page_box.get();
                            println!("lighting-camera: {} {} {} {ox} {oy}", camera.x, camera.y, camera.zoom);
                        }
                        println!(
                            "menu-dock: collapsed={} hidden={:.3} height={:.1} camera_stable={}",
                            main.read(cx).settings.menu_collapsed,
                            main.read(cx).menu_dock.fraction(),
                            main.read(cx).menu_dock.height.get(),
                            menu_camera.is_none_or(|before| before == hub.read(cx).camera)
                        );
                        {
                            let m = main.read(cx);
                            let focused =
                                std::iter::once(&m.hearth_home_focus).chain(m.menu_dock.items.iter()).position(|f| f.is_focused(window));
                            let visible = focused.is_none_or(|index| {
                                if f32::from(window.viewport_size().width) > 680. {
                                    return true;
                                }
                                m.menu_dock.scroll.bounds_for_item(index).is_some_and(|b| {
                                    let viewport = m.menu_dock.scroll.bounds();
                                    let offset = m.menu_dock.scroll.offset().x;
                                    b.left() + offset >= viewport.left() && b.right() + offset <= viewport.right()
                                })
                            });
                            #[cfg(feature = "selftest")]
                            println!("memories: {}", main.read(cx).memories.read(cx).debug_state(cx));
                            println!("rootmind: {}", main.read(cx).hub.read(cx).rootmind_debug(cx));
                            #[cfg(feature = "selftest")]
                            println!("bestiary: {}", main.read(cx).bestiary.debug_state(&main.read(cx).app_home));
                            println!("machine: {}", main.read(cx).machine.read(cx).debug_state());
                            println!("toolbar: focused={focused:?} visible={visible}");
                            let m = main.read(cx);
                            println!(
                                "worktree-editor: inline={} value={:?}",
                                m.hub.read(cx).inline_rename.is_some(),
                                m.worktree_text.read(cx).value()
                            );
                        }
                        #[cfg(feature = "selftest")]
                        {
                            println!("{}", crate::card_effects::debug());
                            println!("{}", main.read(cx).inventory.read(cx).scope_debug(cx));
                        }
                        println!("hearth-hover: {}", hub.read(cx).hearth_hover_debug());
                        println!("hub: {}", hub.read(cx).debug_state());
                        #[cfg(feature = "hub-profile")]
                        {
                            let timings = window.frame_duration_snapshot();
                            for (name, hist) in [
                                ("draw", &timings.draw_duration_histogram),
                                ("present_interval", &timings.present_interval_histogram),
                                ("dirty_to_present", &timings.dirty_to_present_histogram),
                            ] {
                                println!(
                                    "frame-profile: {name} n={} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3}",
                                    hist.len(),
                                    hist.value_at_quantile(0.50) as f64 / 1e6,
                                    hist.value_at_quantile(0.95) as f64 / 1e6,
                                    hist.value_at_quantile(0.99) as f64 / 1e6,
                                );
                            }
                        }
                        println!("main: {} {}", main.read(cx).debug_state(), main.read(cx).tabs_debug(cx));
                        #[cfg(feature = "selftest")]
                        println!("bestiary-focus: {}", main.read(cx).bestiary.focus_debug(window, cx));
                        println!(
                            "waifudex-preview: {}",
                            main.read(cx).waifudex_preview.as_ref().map_or("closed".into(), |p| p.read(cx).debug_state())
                        );
                        println!(
                            "waifudex-dispatch: {}",
                            main.read(cx).waifudex_dispatch.as_ref().map_or("closed".into(), |p| p.read(cx).debug_state())
                        );
                        println!("{}", main.read(cx).journal.read(cx).debug());
                        println!("{}", main.read(cx).hall.read(cx).debug());
                        for page in menus::Page::ALL {
                            println!("{}", main.read(cx).menus[&page].read(cx).debug());
                        }
                        if let Some((member, view)) = &main.read(cx).hall_chat {
                            println!("hall-chat:{} draft={:?}", member.terminal, view.read(cx).draft_text(cx));
                        }
                        for win in &main.read(cx).wins {
                            if let Content::Chat { member, view } = &win.content {
                                println!(
                                    "menu-chat:{} draft={:?} {}",
                                    member.terminal,
                                    view.read(cx).draft_text(cx),
                                    view.read(cx).debug_state()
                                );
                            }
                        }
                        if let Some(before) = scroll_camera {
                            println!("scroll-world-stable={}", before == hub.read(cx).camera);
                        }
                        println!(
                            "wayfinder: {}",
                            main.read(cx).palette.as_ref().map(|p| p.read(cx).debug(cx)).unwrap_or_else(|| "closed".into())
                        );
                        if let Some(v) = main.read(cx).archive_view() {
                            println!("{}", v.read(cx).debug(cx));
                        }
                        if let Some(chat) = &chat {
                            if a.select_demo {
                                println!("history-selection-complete={}", chat.update(cx, |v, _| v.check_history_selection_for_test()));
                            }
                            println!("state: draft={:?} {}", chat.read(cx).draft_text(cx), chat.read(cx).debug_state());
                            if let Some(term) = chat.read(cx).terminal_view() {
                                println!("terminal: {}", term.update(cx, |t, _| t.debug_state()));
                            }
                        }
                        if chat.is_none()
                            && let Some(term) = main.read(cx).active_terminal_view(cx)
                        {
                            println!("terminal: {}", term.update(cx, |t, _| t.debug_state()));
                        }
                        if let Some(path) = &a.shot {
                            shot(window, path);
                        }
                    }
                    Some(finished)
                })
                .ok()
                .flatten()
                .unwrap_or(true);
            if !events_now.is_empty() {
                let events = std::mem::take(&mut events_now);
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    for ev in events {
                        window.dispatch_event(ev, cx);
                        // Refresh hover hitboxes between synthetic pointer transitions.
                        window.draw(cx).clear(cx);
                    }
                });
            }
            // Keystrokes dispatch outside the root's update: dispatching redraws, which updates the root again.
            if !press_now.is_empty() {
                let keys = std::mem::take(&mut press_now);
                let n = keys.len();
                let t = Instant::now();
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    for ks in keys {
                        window.dispatch_keystroke(ks.clone(), cx);
                        // Enter and Space come up again, as from a keyboard: a focused control's own click fires
                        // then, so a control that also acts as the key goes down would be seen acting twice.
                        if matches!(ks.key.as_str(), "enter" | "space") {
                            window.dispatch_event(gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: ks }), cx);
                        }
                    }
                });
                println!(
                    "press: {n} keys in {:.1} ms ({:.2} ms each, each one drawing the frame it dirtied)",
                    t.elapsed().as_secs_f64() * 1000.0,
                    t.elapsed().as_secs_f64() * 1000.0 / n as f64
                );
            }
            if done {
                cx.update(|cx| cx.quit());
                break;
            }
        }
    })
    .detach();
}

#[cfg(feature = "selftest")]
fn shot(window: &mut Window, path: &str) {
    match window.render_to_image() {
        Ok(img) => match img.save(path) {
            Ok(()) => println!("screenshot: {path}"),
            Err(e) => println!("screenshot failed: {e}"),
        },
        Err(e) => println!("screenshot failed: {e}"),
    }
}

#[cfg(not(feature = "selftest"))]
fn shot(_: &mut Window, _: &str) {
    println!("screenshots need --features selftest");
}

/// Whether an awaited state has been reached: seen lacking, then seen `Settled::HOLD` readings in
/// a row. A state that already holds at launch is not the state after the change a case makes, and
/// one reading that matches may be a value passing through.
#[derive(Default)]
struct Settled {
    lacked: bool,
    held: u32,
}

impl Settled {
    const HOLD: u32 = 3;

    fn see(&mut self, met: bool) {
        if met {
            self.held += 1;
        } else {
            self.lacked = true;
            self.held = 0;
        }
    }

    fn reached(&self) -> bool {
        self.lacked && self.held >= Self::HOLD
    }
}

/// The awaited `key=value` words that are not among the words of `line`.
fn unmet<'a>(awaited: &'a [String], line: &str) -> Vec<&'a str> {
    awaited.iter().map(String::as_str).filter(|want| !line.split_whitespace().any(|word| word == *want)).collect()
}

#[cfg(test)]
mod tests {
    use super::{Settled, unmet};

    #[test]
    fn a_state_is_reached_after_it_was_lacking_and_once_it_lasts() {
        let mut s = Settled::default();
        // Holding at launch is not reaching it.
        for _ in 0..10 {
            s.see(true);
        }
        assert!(!s.reached());
        s.see(false);
        s.see(true);
        s.see(true);
        assert!(!s.reached(), "two readings may be a value passing through");
        s.see(false);
        s.see(true);
        s.see(true);
        assert!(!s.reached(), "the count starts again after a miss");
        s.see(true);
        assert!(s.reached());
    }

    #[test]
    fn awaited_words_are_whole_words_of_the_line() {
        let awaited = ["hearth_busy=1".to_string(), "hearth_stage=1".to_string()];
        assert!(unmet(&awaited, "members=6 hearth_busy=1 hearth_stage=1 hearth_redraws=9").is_empty());
        assert_eq!(unmet(&awaited, "hearth_busy=1 hearth_stage=2"), ["hearth_stage=1"]);
        // 15 busy is not 1 busy, and a longer key is another key.
        assert_eq!(unmet(&awaited, "hearth_busy=15 old_hearth_stage=1"), ["hearth_busy=1", "hearth_stage=1"]);
        assert!(unmet(&[], "anything").is_empty());
    }
}
