//! Self-test: where named elements were last painted, so a check can click "the rename button
//! of project-0's pill" and not a pixel that the next layout change moves. An element is named
//! by giving it a `mark`; outside a self-test run a mark is nothing at all.
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, Point};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static SEEN: RefCell<HashMap<String, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

/// A child that records the box of the element it is put in (which must be positioned:
/// `relative` or `absolute`) under `id`, each time that element is painted.
pub(crate) fn mark(id: &str) -> Option<AnyElement> {
    if !crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let id = id.to_string();
    Some(
        gpui::canvas(
            move |bounds, _, _| {
                SEEN.with(|seen| seen.borrow_mut().insert(id.clone(), bounds));
            },
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0()
        .into_any_element(),
    )
}

/// Whether `id` is what `pattern` names: the same text, or with one `*` standing for any run of
/// characters (ids hold whole paths; a check knows the folder's name).
fn names(pattern: &str, id: &str) -> bool {
    match pattern.split_once('*') {
        Some((head, tail)) => id.len() >= head.len() + tail.len() && id.starts_with(head) && id.ends_with(tail),
        None => pattern == id,
    }
}

/// The middle of the one marked element `pattern` names. An error says what is marked, for a
/// pattern that names nothing or more than one.
pub(crate) fn find(pattern: &str) -> Result<Point<Pixels>, String> {
    SEEN.with(|seen| {
        let seen = seen.borrow();
        let mut found: Vec<_> = seen.iter().filter(|(id, _)| names(pattern, id)).collect();
        found.sort_by(|a, b| a.0.cmp(b.0));
        match found.as_slice() {
            [(_, bounds)] => Ok(bounds.center()),
            [] => {
                let mut known: Vec<_> = seen.keys().cloned().collect();
                known.sort();
                Err(format!("nothing marked {pattern:?}; marked now: {known:?}"))
            }
            many => {
                Err(format!("{pattern:?} names {} elements: {:?}", many.len(), many.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>()))
            }
        }
    })
}

/// One thing a self-test does at a time of its own choosing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// Click the marked element the pattern names, or the window position `x,y`.
    Click(String),
    /// The same with the secondary button: what opens a menu.
    RightClick(String),
    /// Press the keys, in order (`"x y z"`, `"escape"`).
    Press(String),
    DropFiles(String, Vec<std::path::PathBuf>),
}

/// `--steps "3.1 click worktree-members-*project-0; 3.9 click battle-rename-*project-0; 4.4 press x y z"`:
/// seconds after the start, then what to do. Steps that do not parse are an error, not skipped.
pub(crate) fn parse_steps(text: &str) -> Result<Vec<(f32, Step)>, String> {
    let mut steps = vec![];
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let mut words = part.splitn(3, ' ');
        let at = words.next().and_then(|t| t.parse::<f32>().ok()).ok_or_else(|| format!("step {part:?}: no time"))?;
        let rest = words.next().zip(words.next()).map(|(verb, what)| (verb, what.trim()));
        steps.push((
            at,
            match rest {
                Some(("click", what)) if !what.is_empty() => Step::Click(what.into()),
                Some(("rightclick", what)) if !what.is_empty() => Step::RightClick(what.into()),
                Some(("drop", what)) => {
                    let (target, files) = what.split_once(' ').ok_or_else(|| format!("step {part:?}: expected a target and file paths"))?;
                    Step::DropFiles(target.into(), files.split('|').map(Into::into).collect())
                }
                Some(("press", what)) if !what.is_empty() => Step::Press(what.into()),
                _ => return Err(format!("step {part:?}: expected `click TARGET` or `press KEYS`")),
            },
        ));
    }
    Ok(steps)
}

/// Where a click step lands: the window position it gives, or the marked element it names.
pub(crate) fn target(what: &str) -> Result<Point<Pixels>, String> {
    if let Some((x, y)) = what.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>())
    {
        return Ok(gpui::point(gpui::px(x), gpui::px(y)));
    }
    find(what)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_names_an_id_by_its_ends() {
        assert!(names("battle-rename-*project-0", "battle-rename-/tmp/x/project-0"));
        assert!(!names("battle-rename-*project-0", "battle-add-/tmp/x/project-0"));
        assert!(!names("battle-rename-*project-0", "battle-rename-/tmp/x/project-01"));
        assert!(names("exact", "exact") && !names("exact", "exactly"));
        // The star may stand for nothing, and the ends may not overlap.
        assert!(names("ab*cd", "abcd") && !names("ab*bc", "abc"));
    }

    #[test]
    fn steps_parse_in_order_and_refuse_what_they_do_not_understand() {
        let steps = parse_steps("3.1 click worktree-members-*project-0; 3.9 click 100,100 ;4.4 press x y z;").unwrap();
        assert_eq!(
            steps,
            vec![
                (3.1, Step::Click("worktree-members-*project-0".into())),
                (3.9, Step::Click("100,100".into())),
                (4.4, Step::Press("x y z".into())),
            ]
        );
        assert!(parse_steps("click here").is_err(), "no time");
        assert!(parse_steps("3 hover there").is_err(), "no such verb");
        assert!(parse_steps("3 click").is_err(), "nothing to click");
        assert_eq!(parse_steps("  ").unwrap(), vec![]);
        // A position is a position; anything else is a name, looked up when the step runs.
        assert_eq!(target("12.5, 40").unwrap(), gpui::point(gpui::px(12.5), gpui::px(40.)));
        assert!(target("nothing-marked").unwrap_err().contains("nothing marked"));
    }
}
