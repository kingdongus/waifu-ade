//! Small, deterministic search ranking. No I/O or render work while the query changes.
#[derive(Clone, Debug)]
pub struct Entry {
    pub title: String,
    pub detail: String,
    pub keywords: String,
}

fn score(text: &str, term: &str) -> Option<usize> {
    if text == term {
        return Some(0);
    }
    if text.starts_with(term) {
        return Some(1);
    }
    if let Some(i) = text.find(term) {
        return Some(3 + i.min(20));
    }
    // Abbreviations such as "qj" for Quest journal. Unicode character positions,
    // not byte offsets, keep the fallback safe for project/quest names in any script.
    let mut chars = term.chars();
    let mut want = chars.next()?;
    let mut skipped = 0;
    for ch in text.chars() {
        if ch == want {
            match chars.next() {
                Some(next) => want = next,
                None => return Some(35 + skipped),
            }
        } else {
            skipped += 1;
        }
    }
    None
}

pub fn search(entries: &[Entry], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let terms: Vec<&str> = query.split_whitespace().collect();
    if terms.is_empty() {
        return (0..entries.len()).collect();
    }
    let mut found: Vec<(usize, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, e)| {
            let title = e.title.to_lowercase();
            let context = format!("{} {}", e.detail, e.keywords).to_lowercase();
            let cost = terms
                .iter()
                .map(|term| {
                    let name = score(&title, term);
                    let extra = context.find(term).map(|s| 25 + s.min(20));
                    name.into_iter().chain(extra).min()
                })
                .collect::<Option<Vec<_>>>()?
                .iter()
                .sum();
            Some((cost, index))
        })
        .collect();
    found.sort();
    // Prefer recognizable matches when they exist; retain abbreviations when they are needed.
    if found.first().is_some_and(|(score, _)| *score < 25 * terms.len()) {
        found.retain(|(score, _)| *score < 35 * terms.len());
    }
    found.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_names_outrank_context_and_every_query_word_must_match() {
        let entries = vec![
            Entry { title: "Open settings".into(), detail: "Action".into(), keywords: "workshop".into() },
            Entry { title: "Mina".into(), detail: "Companion · garden · main · Claude".into(), keywords: "chat".into() },
            Entry { title: "Miso".into(), detail: "Companion · garden · Mina's worktree · Codex".into(), keywords: "chat".into() },
            Entry { title: "Quest journal".into(), detail: "Action".into(), keywords: "quests board".into() },
            Entry { title: "庭園の計画".into(), detail: "Quest".into(), keywords: "".into() },
        ];
        assert_eq!(search(&entries, "mina")[0], 1);
        assert_eq!(search(&entries, "mina claude"), vec![1]);
        assert_eq!(search(&entries, "garden codex"), vec![2]);
        assert_eq!(search(&entries, "qj"), vec![3]);
        assert_eq!(search(&entries, "庭計"), vec![4]);
        assert!(search(&entries, "no-such-item").is_empty());
        assert_eq!(search(&entries, "  "), vec![0, 1, 2, 3, 4]);
    }
}
