//! What a floating window over the Hub measures and says in its title bar: decisions `Main::window`
//! makes from plain values, apart from the elements it builds.
use crate::{TITLE_H, WorktreeMode};
use companion_hub::world::{self, Member, WindowBox, basename, clamp_window};

/// A window's box and title bar for this frame.
#[derive(Debug, PartialEq)]
pub(crate) struct Frame {
    /// The title bar's height.
    pub title_h: f32,
    /// The whole window's height when folded.
    pub folded_h: f64,
    /// The window's box, kept inside the page.
    pub bx: WindowBox,
}

/// Where a window stands in a page of `viewport`. A chat has the plain title bar; the panels,
/// quests and the worktree editor (`rpg`) have the ornate one, lower on a narrow window, and stay
/// clear of the menu dock, of which `dock_clearance` is in their way.
pub(crate) fn frame(rpg: bool, wanted: WindowBox, viewport: (f64, f64), folded: bool, dock_clearance: f64) -> Frame {
    let title_h = if !rpg {
        TITLE_H
    } else if wanted.w.min(viewport.0) < 500. {
        52.
    } else {
        64.
    };
    let folded_h = if rpg { title_h as f64 + 28. } else { TITLE_H as f64 + 4.0 };
    let height = viewport.1 - if rpg { dock_clearance } else { 0. };
    Frame { title_h, folded_h, bx: clamp_window(wanted, viewport.0, height, folded.then_some(folded_h)) }
}

/// The room `clamp_window` already keeps free under every window.
const RESERVED_BELOW: f64 = 60.;
/// The gap kept between a window and the dock.
const ABOVE_DOCK: f64 = 24.;

/// How much more than `clamp_window`'s own reserve the menu dock takes from the page, for a
/// dock with `visible` pixels of its height on screen: a wrapped dock can be much taller than one
/// row, and every control of a window stays reachable above it.
pub(crate) fn dock_clearance(visible: f32) -> f64 {
    (f64::from(visible) + ABOVE_DOCK - RESERVED_BELOW).max(0.)
}

/// A chat window's title: the character, the project, the worktree (its given name, else its
/// folder as a label) and the terminal.
pub(crate) fn chat_title(character: &str, m: &Member) -> String {
    let worktree = if m.name.is_empty() { world::worktree_label(basename(&m.worktree)) } else { m.name.clone() };
    format!("{character} · {} · {worktree} · {}", basename(&m.project), m.terminal)
}

/// The worktree editor's title for what it is doing.
pub(crate) fn worktree_title(mode: Option<WorktreeMode>) -> &'static str {
    match mode {
        Some(WorktreeMode::Delete) => "Delete worktree",
        Some(WorktreeMode::RemoveProject) => "Remove project",
        Some(WorktreeMode::Gone) => "Worktree gone",
        Some(WorktreeMode::Rename) => "Rename worktree",
        None => "Worktree",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: (f64, f64) = (1440., 900.);
    const BOX: WindowBox = WindowBox { x: 100., y: 80., w: 640., h: 480. };

    #[test]
    fn a_chat_has_the_plain_title_bar_and_ignores_the_dock() {
        let f = frame(false, BOX, PAGE, false, 200.);
        assert_eq!(f.title_h, TITLE_H);
        assert_eq!(f.folded_h, TITLE_H as f64 + 4.);
        assert_eq!(f.bx, clamp_window(BOX, 1440., 900., None));
    }

    #[test]
    fn a_panel_has_the_ornate_bar_lower_when_narrow() {
        assert_eq!(frame(true, BOX, PAGE, false, 0.).title_h, 64.);
        assert_eq!(frame(true, WindowBox { w: 420., ..BOX }, PAGE, false, 0.).title_h, 52.);
        // On a page narrower than the window, the page's width decides.
        assert_eq!(frame(true, BOX, (480., 900.), false, 0.).title_h, 52.);
        assert_eq!(frame(true, BOX, PAGE, false, 0.).folded_h, 92.);
    }

    #[test]
    fn a_panel_stays_above_the_dock_and_a_folded_window_may_sit_lower() {
        let low = WindowBox { y: 800., ..BOX };
        let free = frame(true, low, PAGE, false, 0.).bx;
        let above_dock = frame(true, low, PAGE, false, 120.).bx;
        assert_eq!(free.y - above_dock.y, 120.);
        // Folded, only the title bar has to fit.
        let folded = frame(true, low, PAGE, true, 0.).bx;
        assert!(folded.y > free.y);
        assert_eq!(folded, clamp_window(low, 1440., 900., Some(92.)));
    }

    #[test]
    fn the_dock_takes_what_it_shows_beyond_the_reserve_under_every_window() {
        // 36 px of dock and its 24 px gap fit in the 60 px that are free anyway.
        assert_eq!(dock_clearance(36.), 0.);
        assert_eq!(dock_clearance(0.), 0.);
        // The usual row of 64 px takes 28 more; a wrapped dock of two rows, 92.
        assert_eq!(dock_clearance(64.), 28.);
        assert_eq!(dock_clearance(128.), 92.);
    }

    fn member(worktree: &str, name: &str) -> Member {
        serde_json::from_value(serde_json::json!({
            "terminal": "t7", "character": "mina", "project": "/code/herdr", "worktree": worktree, "name": name
        }))
        .unwrap()
    }

    #[test]
    fn a_chat_is_titled_by_who_where_and_on_which_terminal() {
        assert_eq!(chat_title("Mina", &member("/code/herdr/fix-login", "")), "Mina · herdr · fix-login · t7");
        // A worktree's given name wins over its folder.
        assert_eq!(chat_title("Mina", &member("/code/herdr/fix-login", "Login")), "Mina · herdr · Login · t7");
        // A quest's worktree is shown by the quest's words, without its id.
        assert_eq!(chat_title("Mina", &member("/code/herdr/quest-tidy-the-docs-0a1b2c3d", "")), "Mina · herdr · tidy the docs · t7");
    }

    #[test]
    fn the_worktree_editor_is_titled_by_what_it_does() {
        assert_eq!(worktree_title(None), "Worktree");
        assert_eq!(worktree_title(Some(WorktreeMode::Rename)), "Rename worktree");
        assert_eq!(worktree_title(Some(WorktreeMode::Delete)), "Delete worktree");
        assert_eq!(worktree_title(Some(WorktreeMode::RemoveProject)), "Remove project");
        assert_eq!(worktree_title(Some(WorktreeMode::Gone)), "Worktree gone");
    }
}
