//! A prompt snippet's blanks: `{pr}`, `{file}`. A snippet chosen in the `/` list is written into the message
//! with its first blank selected, Tab going on to the next; `/name words…` + Enter fills the blanks in order
//! from the words and sends it at once.

use std::ops::Range;

/// The blanks of a text, in order: where each is (its braces included) and its name.
pub fn blanks(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{'
            && let Some(len) = text[i + 1..].find('}')
        {
            let name = &text[i + 1..i + 1 + len];
            let first = name.chars().next();
            if first.is_some_and(|c| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                out.push((i..i + len + 2, name.to_string()));
                i += len + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// The next blank after `from` (a cursor position), or the first one again.
pub fn next_blank(text: &str, from: usize) -> Option<Range<usize>> {
    let all = blanks(text);
    all.iter().find(|(r, _)| r.start >= from).or(all.first()).map(|(r, _)| r.clone())
}

/// `/name words…` typed in the field: the name and the words, when it names one of `names`.
pub fn invocation<'a>(draft: &'a str, names: &[String]) -> Option<(String, &'a str)> {
    let rest = draft.strip_prefix('/')?;
    let (name, words) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    names.iter().any(|n| n == name).then(|| (name.to_string(), words.trim()))
}

/// The text with its blanks filled from `words`, in order of their first appearance; the same blank twice
/// gets the same word, and the last blank takes all the words left. Words for a text without blanks follow
/// it as a paragraph of their own. Returns how many blanks stay empty.
pub fn fill(text: &str, words: &str) -> (String, usize) {
    let all = blanks(text);
    if all.is_empty() && !words.trim().is_empty() {
        return (format!("{}\n\n{}", text.trim_end(), words.trim()), 0);
    }
    let mut names: Vec<String> = Vec::new();
    for (_, n) in &all {
        if !names.contains(n) {
            names.push(n.clone());
        }
    }
    let mut values: Vec<String> = Vec::new();
    let mut rest = words.trim();
    for (i, _) in names.iter().enumerate() {
        if rest.is_empty() {
            break;
        }
        if i + 1 == names.len() {
            values.push(rest.to_string());
            rest = "";
        } else {
            let (word, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            values.push(word.to_string());
            rest = after.trim_start();
        }
    }
    let mut out = String::with_capacity(text.len() + words.len());
    let mut at = 0;
    for (range, name) in &all {
        out.push_str(&text[at..range.start]);
        match names.iter().position(|n| n == name).and_then(|i| values.get(i)) {
            Some(v) => out.push_str(v),
            None => out.push_str(&text[range.clone()]),
        }
        at = range.end;
    }
    out.push_str(&text[at..]);
    (out, names.len().saturating_sub(values.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blanks_are_found_and_code_is_not_one() {
        let t = "Review PR {pr} in {repo}; keep `fn x() {}` and {1} and { spaced }";
        assert_eq!(blanks(t).into_iter().map(|(_, n)| n).collect::<Vec<_>>(), ["pr", "repo"]);
        assert_eq!(&t[blanks(t)[0].0.clone()], "{pr}");
        assert_eq!(next_blank(t, 0), Some(10..14));
        assert_eq!(next_blank(t, 11), Some(18..24), "after the cursor");
        assert_eq!(next_blank(t, 40), Some(10..14), "round to the first");
        assert_eq!(next_blank("no blanks", 0), None);
    }

    #[test]
    fn words_fill_the_blanks_in_order() {
        assert_eq!(fill("Review PR {pr} against {base}", "3214 main"), ("Review PR 3214 against main".into(), 0));
        assert_eq!(
            fill("Fix {issue}: {why}", "SKA-1 the cursor wedges"),
            ("Fix SKA-1: the cursor wedges".into(), 0),
            "the last takes the rest"
        );
        assert_eq!(fill("{pr} and again {pr}", "42"), ("42 and again 42".into(), 0));
        assert_eq!(fill("Review PR {pr} against {base}", "3214"), ("Review PR 3214 against {base}".into(), 1));
        assert_eq!(fill("No blanks", "extra words"), ("No blanks\n\nextra words".into(), 0), "no word is lost");
        assert_eq!(fill("No blanks", ""), ("No blanks".into(), 0));
    }

    #[test]
    fn a_typed_snippet_is_recognised() {
        let names = vec!["review-pr".to_string(), "ship".to_string()];
        assert_eq!(invocation("/review-pr 3214 main", &names), Some(("review-pr".into(), "3214 main")));
        assert_eq!(invocation("/ship", &names), Some(("ship".into(), "")));
        assert_eq!(invocation("/compact", &names), None);
        assert_eq!(invocation("ship it", &names), None);
    }
}
