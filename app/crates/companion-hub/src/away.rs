//! "While you were away": what each waifu did while the app was not looked at, one line each, for the card
//! shown when the user comes back. A pure function of what the app knows; who it is about decides nothing.

/// How long the app must have been out of focus before the card is shown, in ms.
pub const AWAY_MS: u64 = 30 * 60 * 1000;

/// What the app knows about one waifu when the user comes back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Waifu {
    pub terminal: String,
    pub name: String,
    /// The session's state: `working`, `idle`, `done`, `blocked`, `error`.
    pub state: Option<String>,
    /// It asks for the user (a permission, a question): since when, and what about.
    pub ask: Option<(u64, String)>,
    pub question: bool,
    /// A finished turn not yet read: when it ended, and the start of the reply if known.
    pub unread: Option<(u64, String)>,
    /// Notices it sent: when, kind (`pr`, `needs-you`, `done`, `info`), title.
    pub notices: Vec<(u64, String, String)>,
    /// US dollars spent while the user was away, as far as the session reports it.
    pub spent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    Question,
    Attention,
    Reply,
    Spending,
    Notice,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub marker: Marker,
    pub terminal: String,
    pub name: String,
    pub text: String,
    /// It needs the user: listed first, marked.
    pub needs_you: bool,
}

/// The first sentence of a text's first line of prose, at most `max` characters, cut at a word: list
/// numbers, Markdown marks and code fences left out, and "e.g." or "v1.2" not taken for a sentence's end.
fn gist(text: &str, max: usize) -> String {
    let mut fenced = false;
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| {
            if l.starts_with("```") {
                fenced = !fenced;
                return false;
            }
            !fenced && !l.is_empty()
        })
        .unwrap_or("");
    // Headings, quotes, bullets and list numbers in front; emphasis and code marks anywhere.
    let line = line.trim_start_matches(['#', '>', '-', '*', '+', ' ']);
    let line = line.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).map_or(line, |(_, rest)| rest);
    let line: String = line.replace("**", "").replace('`', "");
    // A sentence ends at ". " after a word of three letters or more (not "e.g.", not "1.").
    let end = line
        .match_indices(". ")
        .find(|(i, _)| {
            line[..*i]
                .rsplit(|c: char| !c.is_alphanumeric())
                .next()
                .is_some_and(|w| w.chars().count() >= 3 && w.chars().all(char::is_alphabetic))
        })
        .map_or(line.len(), |(i, _)| i + 1);
    let sentence = line[..end].trim();
    if sentence.chars().count() <= max {
        return sentence.to_string();
    }
    let cut: String = sentence.chars().take(max).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head).trim_end_matches([',', ';', ':', ' ']);
    format!("{cut}…")
}

/// The lines for the user coming back after `since`: one for each waifu with something to tell, those that
/// need the user first, then the most recent. A waifu that only went on working, with nothing spent, is left out.
pub fn digest(since: u64, waifus: &[Waifu]) -> Vec<Line> {
    let mut lines: Vec<(bool, u64, Line)> = waifus
        .iter()
        .filter_map(|w| {
            let mut parts: Vec<String> = Vec::new();
            let mut latest = 0;
            let needs_you = w.ask.is_some() || w.state.as_deref() == Some("blocked");
            if let Some((at, what)) = &w.ask {
                parts.push(if what.is_empty() { "asks for you".into() } else { format!("asks for you: {}", gist(what, 90)) });
                latest = latest.max(*at);
            } else if needs_you {
                parts.push("waits for your answer".into());
            }
            let mut marker = Marker::Spending;
            for (at, kind, title) in w.notices.iter().filter(|(at, ..)| *at >= since) {
                marker = Marker::Notice;
                let title = gist(title, 90);
                parts.push(match kind.as_str() {
                    "pr" => format!("pull request: {title}"),
                    _ => title,
                });
                latest = latest.max(*at);
            }
            match (&w.unread, w.state.as_deref()) {
                (Some((at, reply)), _) if *at >= since => {
                    marker = Marker::Reply;
                    parts.push(if reply.trim().is_empty() {
                        "finished; the reply is unread".into()
                    } else {
                        format!("finished: {}", gist(reply, 110))
                    });
                    latest = latest.max(*at);
                }
                (_, Some("error")) => parts.push("stopped with an error".into()),
                (_, Some("working")) if !parts.is_empty() || w.spent.is_some_and(|d| d >= 0.01) => parts.push("still working".into()),
                _ => {}
            }
            if parts.is_empty() {
                return None;
            }
            if let Some(d) = w.spent.filter(|d| *d >= 0.01) {
                parts.push(format!("${d:.2} spent"));
            }
            if w.ask.is_some() && w.question {
                marker = Marker::Question;
            } else if needs_you || w.state.as_deref() == Some("error") {
                marker = Marker::Attention;
            }
            Some((
                needs_you,
                latest,
                Line { marker, terminal: w.terminal.clone(), name: w.name.clone(), text: parts.join(" · "), needs_you },
            ))
        })
        .collect();
    lines.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.name.cmp(&b.2.name)));
    lines.into_iter().map(|(_, _, l)| l).collect()
}

/// How long the user was away, in words: "35 min", "2 h 10 min".
pub fn away_for(ms: u64) -> String {
    let min = ms / 60_000;
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(name: &str) -> Waifu {
        Waifu { terminal: format!("t-{name}"), name: name.into(), state: Some("idle".into()), ..Waifu::default() }
    }

    #[test]
    fn those_who_need_you_come_first_then_the_most_recent() {
        let since = 1000;
        let asks = Waifu { ask: Some((1500, "Run pnpm install?".into())), state: Some("blocked".into()), ..w("Mina") };
        let done = Waifu { unread: Some((1800, "Both PRs are merged. CI is green on main.".into())), ..w("Carl") };
        let pr = Waifu { notices: vec![(1900, "pr".into(), "SKA-3107 coverage grid".into())], ..w("Pepe") };
        let quiet = Waifu { state: Some("working".into()), ..w("Soleil") };
        let old = Waifu { unread: Some((500, "Done before you left.".into())), ..w("Monke") };
        let lines = digest(since, &[done, quiet, asks, pr, old]);
        let names: Vec<&str> = lines.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Mina", "Pepe", "Carl"], "one who only went on working, or finished before, is left out");
        assert_eq!(lines[0].text, "asks for you: Run pnpm install?");
        assert!(lines[0].needs_you);
        assert_eq!(lines[0].marker, Marker::Attention);
        assert_eq!(lines[1].marker, Marker::Notice);
        assert_eq!(lines[2].marker, Marker::Reply);
        assert_eq!(lines[1].text, "pull request: SKA-3107 coverage grid");
        assert_eq!(lines[2].text, "finished: Both PRs are merged.", "the first sentence of the reply");
    }

    #[test]
    fn what_was_spent_and_how_it_stands() {
        let busy = Waifu { state: Some("working".into()), spent: Some(4.2), ..w("Diego") };
        assert_eq!(digest(0, std::slice::from_ref(&busy))[0].marker, Marker::Spending);
        assert_eq!(digest(0, &[busy])[0].text, "still working · $4.20 spent");
        let failed = Waifu { state: Some("error".into()), ..w("Roxie") };
        assert_eq!(digest(0, &[failed])[0].text, "stopped with an error");
        let cheap = Waifu { state: Some("working".into()), spent: Some(0.001), ..w("Vera") };
        assert!(digest(0, &[cheap]).is_empty(), "nothing worth a line");
        let long = Waifu { unread: Some((5, "x".repeat(300))), ..w("Miso") };
        assert!(digest(0, &[long])[0].text.ends_with('…'));
    }

    #[test]
    fn a_reply_is_told_by_its_first_sentence() {
        assert_eq!(gist("1. Fixed the cursor. Then the tests.", 90), "Fixed the cursor.");
        assert_eq!(gist("**Summary:** both PRs are merged. CI is green.", 90), "Summary: both PRs are merged.");
        assert_eq!(gist("```bash\npnpm test\n```\nAll green, e.g. the e2e suite. More.", 90), "All green, e.g. the e2e suite.");
        assert_eq!(gist("Bumped to v1.2. Done.", 90), "Bumped to v1.2. Done.", "not cut after a version: the line stays whole");
        assert_eq!(gist("one two three four five six seven", 14), "one two three…", "cut at a word");
    }

    #[test]
    fn time_away_in_words() {
        assert_eq!(away_for(35 * 60_000), "35 min");
        assert_eq!(away_for(120 * 60_000), "2 h");
        assert_eq!(away_for(130 * 60_000 + 59_000), "2 h 10 min");
    }
}
