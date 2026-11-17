//! The sentences several views say the same way: that a filter emptied a list, that the core is
//! not reachable. One place, so that the same thing reads the same everywhere. (That something
//! loads is said as "Loading {what}…" where it is said; no two views load the same thing.)

/// A list that a search or a filter emptied: what is missing, and what to try. `things` in the
/// plural ("quests"), `hint` what can be changed ("search or worktree").
pub fn no_match(things: &str, hint: &str) -> String {
    format!("No matching {things}. Try another {hint}.")
}

/// The core cannot be reached, and what was asked for did not happen.
pub const NOT_CONNECTED: &str = "Not connected to the core.";

/// The core has not been reached yet since the app started; what is on screen is what was saved.
pub const CONNECTING: &str = "Connecting to the core. What was saved stays visible.";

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
        assert_eq!(no_match("quests", "search or worktree"), "No matching quests. Try another search or worktree.");
        assert_eq!(reconnecting(""), "Reconnecting to the core. What is shown may be out of date.");
        assert_eq!(reconnecting(" socket closed "), "Reconnecting to the core. What is shown may be out of date. socket closed");
    }
}
