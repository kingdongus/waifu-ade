//! What the app is started with: its command-line flags, its theme and its fonts.
use super::{
    DIM, EDGE, ESTABLISHED, GLIDE, GOLD, HEARTBEAT, HEARTH_GUIDES, PANEL, PARTICLES, RESTORE_VIEW_TEST, SATELLITE_GUIDES, SELFTEST, TEXT,
    probe, ui,
};
use gpui::App;
use std::borrow::Cow;
use ui::hex;

#[derive(Default, Clone)]
pub(crate) struct Args {
    pub(crate) terminal: Option<String>,
    pub(crate) selftest: bool,
    pub(crate) type_text: Option<String>,
    pub(crate) paste_file: Option<String>,
    pub(crate) send: bool,
    pub(crate) answer: Option<String>,
    pub(crate) shot: Option<String>,
    /// Native rendering proof frames (selftest only): PNGs at 10 Hz, 3–6 seconds.
    pub(crate) record_lighting: Option<String>,
    pub(crate) record_world: Option<String>,
    pub(crate) lighting_scene: bool,
    pub(crate) exit_after: Option<f32>,
    /// End the self-test once the Hub's debug line has all of these `key=value` words and keeps
    /// them, having lacked one before, and `exit_when_after` seconds have passed; `exit_after` is
    /// then the time allowed for that.
    pub(crate) exit_when: Vec<String>,
    pub(crate) exit_when_after: f32,
    pub(crate) open_terminal: bool,
    pub(crate) term_type: Option<String>,
    /// `--chat-scroll-top`: at 5 s the chat scrolls to its oldest lines ("Jump to bottom" shows).
    pub(crate) chat_scroll_top: bool,
    /// `--away MINUTES`: at 3 s the window comes back as if it had been out of focus that long.
    pub(crate) away_minutes: Option<u64>,
    /// `--pick tH0,tH1`: at 2.5 s these waifus are picked on the Hub, as Shift+click would.
    pub(crate) pick: Vec<String>,
    /// `--clearings FILE`: the projects' clearings come from this file (a JSON list of the CLI's reports)
    /// at 1.5 s, and are not read from the CLI.
    pub(crate) clearings: Option<String>,
    /// `--jump-to`: at 6 s the `--terminal` chat's "Locate" centres the Hub on its companion.
    pub(crate) jump_to: bool,
    /// `--uber-demo`: Ubermode on for the `--terminal` companion at 4 s, off again at 8 s.
    pub(crate) uber_demo: bool,
    pub(crate) uber_toggle_at: Vec<f32>,
    /// `--notice-jump S`: at S seconds "Locate" on the newest notice.
    pub(crate) notice_jump: Option<f32>,
    pub(crate) mail_demo: bool,
    pub(crate) panel: Option<String>,
    /// A quest id, or `first`: its window opens once quests are known.
    pub(crate) quest: Option<String>,
    pub(crate) menu_demo: bool,
    /// The panel opened by `--panel` takes the whole view (to see its lower parts in a screenshot).
    pub(crate) panel_tall: bool,
    /// `--tab chat|terminal`: the `--terminal` companion opens in a tab, in that mode.
    pub(crate) tab: Option<String>,
    /// With `--quest`: its window opens in edit mode.
    pub(crate) edit_quest: bool,
    /// With `--edit-quest`: Save at 4 s, and once more at 7 s if that one was refused (changed meanwhile).
    pub(crate) save_quest: bool,
    /// `--press KEYS`: keystrokes (gpui syntax, space-separated) dispatched at 2.5 s, after `--type`.
    pub(crate) press: Option<String>,
    /// A second input batch after async UI events have settled.
    pub(crate) press_later: Option<String>,
    pub(crate) click_at: Option<(f32, f32)>,
    pub(crate) click_later: Option<(f32, f32)>,
    pub(crate) click_final: Option<(f32, f32)>,
    pub(crate) click_tail: Option<(f32, f32)>,
    /// `--steps "3.1 click NAME; 3.9 press escape"`: clicks on marked elements (or `x,y`) and key
    /// presses, each at its own time. For what a check does to a named thing, where a pixel
    /// position would break with the next layout change.
    pub(crate) steps: Vec<(f32, probe::Step)>,
    /// Native pointer gesture for isolated UI smoke checks.
    pub(crate) drag_at: Option<[f32; 4]>,
    /// Aim pointer smoke gestures at the currently painted companion, not a stale coordinate.
    pub(crate) pointer_companion: Option<String>,
    pub(crate) scroll_at: Option<(f32, f32, f32, f32)>,
    /// `--toast-demo`: the toast a finished worktree deletion shows, at 1 s.
    pub(crate) toast_demo: bool,
    /// `--reward-demo`: the first companion on the field delivers 3 coins and 2 skulls at 4 s, and wears
    /// the quest badge.
    pub(crate) reward_demo: bool,
    /// `--rename-demo`: the rename editor opens for the first local companion's worktree at 4 s.
    pub(crate) rename_demo: bool,
    /// `--nuke-demo T`: ☢'s window for terminal T's worktree at 4 s (only shown: nothing is deleted or dismissed).
    pub(crate) nuke_demo: Option<String>,
    /// `--select-demo`: at 6 s, a drag across the last two chat lines drawn, then ⌘C (copying prints).
    pub(crate) select_demo: bool,
    /// `--remove-demo`: the Remove project confirmation for the first local companion's project at 4 s
    /// (only shown; nothing is dismissed).
    pub(crate) remove_demo: bool,
    /// `--click-link`: at 6 s, a real mouse click (move, down, up) on the last chat link drawn.
    pub(crate) click_link: bool,
    /// The self-test right-clicks the chat's last link, as `click_link` clicks it.
    pub(crate) right_click_link: bool,
    /// `--zoom Z`: the Hub's camera zooms to Z around the view's centre at 1.5 s.
    pub(crate) zoom: Option<f64>,
    /// Self-test: focus the Hearth, optionally click a building through real input dispatch.
    pub(crate) hearth: bool,
    pub(crate) hearth_click: Option<String>,
    /// Self-test: left (default), right, control-left or control-right mouse input.
    pub(crate) hearth_button: Option<String>,
    /// Self-test: comma-separated target@spot pointer moves, without clicks.
    pub(crate) hearth_hover: Option<String>,
    /// Self-test: click the menu's moving arrow at these elapsed seconds.
    pub(crate) menu_toggle_at: Vec<f32>,
    /// Native render tests: centre a project, or exercise both camera pan axes/zoom.
    pub(crate) focus_project: Option<String>,
    pub(crate) pan_demo: Option<String>,
    pub(crate) window_size: Option<(f32, f32)>,
    /// `--archive-pick N`, `--archive-find TEXT`, `--archive-search TEXT`: in an Archive tab opened at
    /// 2 s, the N-th session listed (after the search inside the logs), with the text found in it.
    pub(crate) archive_pick: Option<usize>,
    pub(crate) archive_find: Option<String>,
    pub(crate) archive_search: Option<String>,
}

pub(crate) fn args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--pointer-companion" => a.pointer_companion = it.next(),
            "--drag-at" => {
                if let Some(s) = it.next() {
                    let coords: Option<Vec<f32>> = s.split(',').map(|v| v.parse().ok()).collect();
                    a.drag_at = coords.and_then(|v| v.try_into().ok());
                }
            }
            "--steps" => match probe::parse_steps(&it.next().unwrap_or_default()) {
                Ok(steps) => a.steps = steps,
                Err(why) => {
                    eprintln!("--steps: {why}");
                    std::process::exit(2);
                }
            },
            "--click-later" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_later = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--click-tail" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_tail = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--click-final" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_final = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--click-at" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_at = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--terminal" => a.terminal = it.next(),
            "--selftest" => {
                a.selftest = true;
                SELFTEST.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            "--restore-view" => {
                RESTORE_VIEW_TEST.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            "--hub" => {} // the Hub is always on screen; kept for the scenario scripts
            "--mail-demo" => a.mail_demo = true,
            "--panel" => a.panel = it.next(),
            "--quest" => a.quest = it.next(),
            "--menu-demo" => a.menu_demo = true,
            "--panel-tall" => a.panel_tall = true,
            "--tab" => a.tab = it.next(),
            "--edit-quest" => a.edit_quest = true,
            "--save-quest" => a.save_quest = true,
            "--scroll-at" => {
                a.scroll_at = it.next().and_then(|s| {
                    let v: Vec<f32> = s.split(',').filter_map(|s| s.parse().ok()).collect();
                    // x, y, down and, if given, sideways.
                    match v[..] {
                        [x, y, dy] => Some((x, y, dy, 0.)),
                        [x, y, dy, dx] => Some((x, y, dy, dx)),
                        _ => None,
                    }
                })
            }
            "--press" => a.press = it.next(),
            "--press-later" => a.press_later = it.next(),
            "--toast-demo" => a.toast_demo = true,
            "--reward-demo" => a.reward_demo = true,
            "--rename-demo" => a.rename_demo = true,
            "--click-link" => a.click_link = true,
            "--right-click-link" => a.right_click_link = true,
            "--remove-demo" => a.remove_demo = true,
            "--select-demo" => a.select_demo = true,
            "--nuke-demo" => a.nuke_demo = it.next(),
            "--zoom" => a.zoom = it.next().and_then(|s| s.parse().ok()),
            "--hearth" => a.hearth = true,
            "--archive-pick" => a.archive_pick = it.next().and_then(|s| s.parse().ok()),
            "--archive-find" => a.archive_find = it.next(),
            "--archive-search" => a.archive_search = it.next(),
            "--focus-project" => a.focus_project = it.next(),
            "--pan-demo" => a.pan_demo = it.next(),
            "--established" => ESTABLISHED.store(true, std::sync::atomic::Ordering::Relaxed),
            "--glide" => GLIDE.store(
                match it.next().as_deref() {
                    Some("pan") => 1,
                    Some("zoom") => 2,
                    _ => 0,
                },
                std::sync::atomic::Ordering::Relaxed,
            ),
            "--hearth-click" => {
                a.hearth = true;
                a.hearth_click = it.next();
            }
            "--hearth-button" => a.hearth_button = it.next(),
            "--hearth-hover" => {
                a.hearth = true;
                a.hearth_hover = it.next();
            }
            "--menu-toggle-at" => {
                a.menu_toggle_at = it.next().unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
            }
            "--window" => {
                a.window_size = it.next().and_then(|s| {
                    let (w, h) = s.split_once('x')?;
                    Some((w.parse::<f32>().ok()?.clamp(360.0, 4000.0), h.parse::<f32>().ok()?.clamp(360.0, 3000.0)))
                })
            }
            "--type" => a.type_text = it.next(),
            "--paste-file" => a.paste_file = it.next(),
            "--send" => a.send = true,
            "--answer" => a.answer = it.next(),
            "--open-terminal" => a.open_terminal = true,
            "--term-type" => a.term_type = it.next(),
            "--chat-scroll-top" => a.chat_scroll_top = true,
            "--away" => a.away_minutes = it.next().and_then(|v| v.parse().ok()),
            "--clearings" => a.clearings = it.next(),
            "--pick" => a.pick = it.next().map(|v| v.split(',').map(str::to_owned).collect()).unwrap_or_default(),
            "--jump-to" => a.jump_to = true,
            "--uber-demo" => a.uber_demo = true,
            "--uber-toggle-at" => a.uber_toggle_at = it.next().unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect(),
            "--notice-jump" => a.notice_jump = it.next().and_then(|s| s.parse().ok()),
            "--shot" => a.shot = it.next(),
            "--record-lighting" => a.record_lighting = it.next(),
            "--record-world" => {
                a.record_world = it.next();
                SATELLITE_GUIDES.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            "--lighting-scene" => a.lighting_scene = true,
            "--hearth-guides" => HEARTH_GUIDES.store(true, std::sync::atomic::Ordering::Relaxed),
            "--exit-after" => a.exit_after = it.next().and_then(|s| s.parse().ok()),
            "--exit-when" => {
                a.exit_when =
                    it.next().unwrap_or_default().split(',').map(str::trim).filter(|w| !w.is_empty()).map(str::to_owned).collect();
                if a.exit_when.is_empty() {
                    eprintln!("--exit-when needs words to wait for, as K=V,K=V");
                    std::process::exit(2);
                }
            }
            "--exit-when-after" => a.exit_when_after = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.),
            "--particles" => PARTICLES.store(true, std::sync::atomic::Ordering::Relaxed),
            "--no-heartbeat" => HEARTBEAT.store(false, std::sync::atomic::Ordering::Relaxed),
            "-h" | "--help" => {
                println!("waifu-ade [--terminal T] [--selftest ...]");
                std::process::exit(0);
            }
            other => eprintln!("ignoring unknown argument {other}"),
        }
    }
    a
}

/// The kit's widgets (dropdowns, checkboxes) in the Hub's own palette: dark panels, gold accents.
pub(crate) fn theme(cx: &mut App) {
    use gpui_component::{Theme, ThemeMode};
    Theme::change(ThemeMode::Dark, None, cx);
    let c = |rgb: u32| -> gpui::Hsla { hex(rgb).into() };
    // A second update after the mode switch (which loads its own colours), through `update` so the
    // tokens and the base layer (scrollbars, resize handles) follow.
    Theme::update(cx, |t| {
        t.colors.background = c(PANEL);
        t.colors.foreground = c(TEXT);
        t.colors.border = c(EDGE);
        t.colors.input = c(EDGE);
        t.colors.ring = c(GOLD);
        t.colors.popover = c(PANEL);
        t.colors.popover_foreground = c(TEXT);
        t.colors.list = c(PANEL);
        t.colors.list_hover = c(0x353449);
        t.colors.list_active = c(0x353e48);
        t.colors.list_active_border = c(GOLD);
        t.colors.accent = c(0x353449);
        t.colors.accent_foreground = c(TEXT);
        t.colors.muted = c(0x29283e);
        t.colors.muted_foreground = c(DIM);
        t.colors.primary = c(GOLD);
        t.colors.primary_hover = c(0xe6cc8a);
        t.colors.primary_active = c(0xc9ac68);
        t.colors.primary_foreground = c(0x171b1b);
        t.colors.secondary = c(0x353449);
        t.colors.secondary_foreground = c(TEXT);
        t.colors.selection = c(0x354e50);
        t.colors.caret = c(TEXT);
        t.colors.scrollbar = c(PANEL);
        t.colors.scrollbar_thumb = c(EDGE);
        t.colors.scrollbar_thumb_hover = c(GOLD);
    });
}

/// The characters' box fonts (app/assets/fonts).
pub(crate) fn load_fonts(cx: &mut App) {
    let dir = ui::repo().join("app/assets/fonts");
    let fonts: Vec<Cow<'static, [u8]>> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "ttf" || x == "otf"))
        .filter_map(|e| std::fs::read(e.path()).ok())
        .map(Cow::Owned)
        .collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("fonts: {e}");
    }
}
