//! The sentences every view says the same way: that something is loading, that a list is empty,
//! that the core is not reachable. One place, so that the same thing reads the same everywhere.

/// "Loading memories…"
pub fn loading(things: &str) -> String {
    format!("Loading {things}…")
}

/// Where there is no room to say what loads.
pub const LOADING: &str = "Loading…";

/// A list that a search or a filter emptied: what is missing, and what to try. `things` in the
/// plural ("quests"), `hint` what can be changed ("search or worktree").
pub fn no_match(things: &str, hint: &str) -> String {
    format!("No matching {things}. Try another {hint}.")
}

/// The same in two parts, for a view that shows a heading over the advice.
pub fn no_match_titled(things: &str, hint: &str) -> (String, String) {
    (format!("No matching {things}"), format!("Try another {hint}."))
}

/// The core cannot be reached, and what was asked for did not happen.
pub const NOT_CONNECTED: &str = "Not connected to the core.";

/// The core is being reached again; what is on screen was read before. `why` is the core's own
/// word on it, when there is one.
pub fn reconnecting(why: &str) -> String {
    let said = "Reconnecting to the core. What is shown may be out of date.";
    if why.trim().is_empty() { said.into() } else { format!("{said} {}", why.trim()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_thing_reads_the_same() {
        assert_eq!(loading("memories"), "Loading memories…");
        assert_eq!(no_match("quests", "search or worktree"), "No matching quests. Try another search or worktree.");
        assert_eq!(no_match_titled("waifus", "name or project"), ("No matching waifus".into(), "Try another name or project.".into()));
        assert_eq!(reconnecting(""), "Reconnecting to the core. What is shown may be out of date.");
        assert_eq!(reconnecting(" socket closed "), "Reconnecting to the core. What is shown may be out of date. socket closed");
    }
}
