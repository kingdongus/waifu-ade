//! Links a person can open: where a chat link points, and URLs in a terminal's text.
//!
//! The chat's rich text keeps a link's words but not its target (src/rich.ts: a markdown link becomes
//! its text, a bare URL itself), so the target is found again in the message as written. The terminal
//! finds bare URLs in a logical line (soft-wrapped rows joined); OSC 8 links come from the emulator.

use fancy_regex::Regex;
use std::sync::LazyLock;

/// rich.ts's bare URL, so the chat and the parser agree on where one ends.
static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^\s)<>]+[^\s)<>.,;:!?'"]"#).unwrap());
/// `[text](target "title")`; images (`![…](…)`) are left out by the caller.
static MARKDOWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(!?)\[([^\]]+)\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)"#).unwrap());

/// Web pages and mail. (Local files go through `resolve`, which checks them.)
pub fn openable(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")) && !url.chars().any(char::is_whitespace)
}

/// Kinds of file a link opens with their app: documents, source, images, media, and files without an
/// extension (README, Makefile) that are not executable. They show something and run nothing. Anything
/// else (a location file, a disk image, a profile, an installer, a script, a bundle) is not opened: its
/// folder is, so the person sees it and decides.
const SHOWS: [&str; 59] = [
    "txt", "md", "markdown", "rst", "json", "jsonl", "yaml", "yml", "toml", "csv", "tsv", "log", "xml", "html", "htm", "svg", "rs", "ts",
    "tsx", "js", "jsx", "mjs", "cjs", "css", "scss", "vue", "go", "java", "kt", "swift", "c", "h", "cc", "cpp", "hpp", "php", "lua", "sql",
    "diff", "patch", "ini", "cfg", "conf", "png", "jpg", "jpeg", "gif", "webp", "heic", "bmp", "tif", "tiff", "pdf", "mp4", "mov", "mp3",
    "wav", "m4a", "",
];

/// Folders macOS treats as one thing that runs or installs when opened.
const BUNDLES: [&str; 18] = [
    "app",
    "appex",
    "prefpane",
    "bundle",
    "plugin",
    "kext",
    "qlgenerator",
    "saver",
    "xpc",
    "framework",
    "mdimporter",
    "systemextension",
    "workflow",
    "action",
    "pkg",
    "mpkg",
    "component",
    "service",
];

/// What the system is asked to open for a link target, or nothing: a web or mail link as it is; an
/// absolute path (or `file://` URL) to something that exists, as a `file://` URL of what it resolves to
/// (a `#fragment` kept) when it is a folder that is not a bundle or a file of a kind in `SHOWS`, else of
/// its folder; anything else (relative paths, `javascript:`) not at all. The URL names the resolved
/// target, and the app resolves it again when it opens it (`open_link`), so a link swapped after it was
/// shown opens nothing it was not checked as.
pub fn resolve(target: &str) -> Option<String> {
    let target = target.trim();
    if openable(target) {
        return Some(target.to_string());
    }
    // `file://host/path` (`ls --hyperlink` names the machine) and `file:///path`; the terminals here are
    // this Mac's, so the path is looked up here, and only opened if it exists.
    let path = match target.strip_prefix("file://") {
        Some(rest) => &rest[rest.find('/')?..],
        None => target,
    };
    if !path.starts_with('/') {
        return None;
    }
    let (path, fragment) = match path.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (path, None),
    };
    let decoded = percent_decode(path)?;
    let real = std::fs::canonicalize(&decoded).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    let ext = real.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let shows = if meta.is_dir() {
        !BUNDLES.contains(&ext.as_str()) && !real.join("Contents/Info.plist").exists()
    } else {
        SHOWS.contains(&ext.as_str())
    };
    #[cfg(unix)]
    let shows = shows && {
        use std::os::unix::fs::PermissionsExt;
        meta.is_dir() || meta.permissions().mode() & 0o111 == 0
    };
    let (path, fragment) = if shows { (real, fragment) } else { (real.parent()?.to_path_buf(), None) };
    let path = path.to_string_lossy();
    let mut url = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    if let Some(f) = fragment {
        url.push('#');
        url.push_str(f);
    }
    Some(url)
}

/// `%XX` escapes decoded (a URL's path); `None` when they do not make UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// Byte ranges of the bare URLs in `text`.
pub fn bare_urls(text: &str) -> Vec<(usize, usize)> {
    BARE.find_iter(text).filter_map(Result::ok).map(|m| (m.start(), m.end())).collect()
}

/// Where a chat link with the words `shown` points, given the message as the agent wrote it (a target
/// for `resolve`). A markdown link with those words wins, then one whose words contain them (inline
/// code splits a link's words into pieces); then the bare URL containing them (a long URL is split
/// across lines, each piece its own segment); then the words themselves when they are a URL.
pub fn link_target(shown: &str, raw: &str) -> Option<String> {
    find_target(shown, raw, |target| resolve(target).is_some())
}

fn find_target(shown: &str, raw: &str, usable: impl Fn(&str) -> bool) -> Option<String> {
    let shown = shown.trim();
    if shown.is_empty() {
        return None;
    }
    let links: Vec<(String, String)> = MARKDOWN
        .captures_iter(raw)
        .filter_map(Result::ok)
        .filter(|c| c.get(1).is_none_or(|m| m.as_str().is_empty()))
        .filter_map(|c| Some((c.get(2)?.as_str().trim().to_string(), c.get(3)?.as_str().to_string())))
        .collect();
    // Only links that can open count, so one that cannot does not hide another with the same words.
    let links: Vec<(String, String)> = links.into_iter().filter(|(_, t)| usable(t)).collect();
    let words = |w: &str| w.replace('`', "");
    if let Some((_, target)) = links.iter().find(|(w, _)| words(w) == shown) {
        return Some(target.clone());
    }
    // Bare URLs as the parser finds them: in the text outside markdown links.
    let plain = MARKDOWN.replace_all(raw, " ");
    if let Some(url) = bare_urls(&plain).into_iter().map(|(a, b)| &plain[a..b]).find(|u| u.contains(shown)) {
        return Some(url.to_string());
    }
    // A piece of a link's words (split by inline code): last, and only for pieces long enough to tell.
    if shown.chars().count() >= 3
        && let Some((_, target)) = links.iter().find(|(w, _)| words(w).contains(shown))
    {
        return Some(target.clone());
    }
    openable(shown).then(|| shown.to_string())
}

/// A relative file needs the session's working directory and spawn check in companion-examine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatLink {
    Url(String),
    SessionFile(String),
}

impl ChatLink {
    pub fn destination(&self) -> &str {
        match self {
            Self::Url(s) | Self::SessionFile(s) => s,
        }
    }
}

pub fn chat_link(shown: &str, raw: &str) -> Option<ChatLink> {
    let relative = |target: &str| {
        if target.starts_with('/') || target.starts_with("file://") {
            return None;
        }
        crate::extras::markdown_file(target).filter(|r| !r.path.starts_with('/'))
    };
    let target = find_target(shown, raw, |t| resolve(t).is_some() || relative(t).is_some())?;
    resolve(&target).map(ChatLink::Url).or_else(|| relative(&target).map(|file| ChatLink::SessionFile(file.label)))
}

/// The URL covering cell `at` of a logical terminal line (`cells`: one string per cell, wide characters'
/// spacers as their own cells), and the cells it covers.
pub fn url_at(cells: &[String], at: usize) -> Option<(String, std::ops::Range<usize>)> {
    let mut text = String::new();
    let mut starts = Vec::with_capacity(cells.len() + 1);
    for c in cells {
        starts.push(text.len());
        text.push_str(c);
    }
    starts.push(text.len());
    let cell_of = |byte: usize| starts.partition_point(|&s| s <= byte).saturating_sub(1);
    bare_urls(&text).into_iter().find_map(|(a, b)| {
        let (first, last) = (cell_of(a), cell_of(b - 1));
        (first..=last).contains(&at).then(|| (text[a..b].to_string(), first..last + 1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(s: &str) -> Vec<String> {
        s.chars().map(String::from).collect()
    }

    #[test]
    fn markdown_links_point_where_they_were_written() {
        let raw = "See [the docs](https://example.com/docs \"Docs\") and ![a picture](https://img.example/x.png).";
        assert_eq!(link_target("the docs", raw).as_deref(), Some("https://example.com/docs"));
        assert_eq!(link_target("a picture", raw), None, "images are not links");
        // Inline code splits a link's words; each piece finds the link.
        let split = "GitHub [retired `macos-14`](https://github.blog/changelog/x) runners";
        assert_eq!(link_target("retired ", split).as_deref(), Some("https://github.blog/changelog/x"));
        assert_eq!(link_target("macos-14", split).as_deref(), Some("https://github.blog/changelog/x"));
    }

    #[test]
    fn relative_markdown_uses_the_same_session_file_as_the_footer() {
        let raw = "The [updated Example Studio app](dist/Example%20Studio.app) is built and signed.";
        let refs = crate::extras::file_references(raw);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].label, "dist/Example Studio.app");
        for shown in ["updated Example Studio app", "Example", "app"] {
            assert_eq!(chat_link(shown, raw), Some(ChatLink::SessionFile(refs[0].label.clone())));
        }
        assert_eq!(chat_link("source", "[source](src/My%20File.rs#L7)"), Some(ChatLink::SessionFile("src/My File.rs:7".into())));
        assert_eq!(chat_link("note", "[note](README.md:4)").unwrap().destination(), "README.md:4");
        assert_eq!(chat_link("app", "[app](dist/My%2520App.app)").unwrap().destination(), "dist/My%20App.app");
        for raw in ["[app](javascript:alert)", "[app](//host/path.app)", "[app](dist/a%00.app)", "![app](dist/test.app)"] {
            assert_eq!(chat_link("app", raw), None);
        }
    }

    #[test]
    fn local_files_open_as_file_urls_unless_they_run_or_install() {
        let dir = std::env::temp_dir().join(format!("links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let report = dir.join("triage report.html");
        std::fs::write(&report, "<p>").unwrap();
        let script = dir.join("go.command");
        std::fs::write(&script, "echo").unwrap();
        let p = report.to_string_lossy().to_string();
        let real = std::fs::canonicalize(&report).unwrap().to_string_lossy().to_string();
        assert_eq!(resolve(&format!("{p}#top")), Some(format!("file://{}#top", real.replace(' ', "%20"))));
        assert_eq!(resolve(&format!("file://{p}")).map(|u| u.starts_with("file://")), Some(true));
        // `ls --hyperlink`: a host before the path, and escapes in it.
        let escaped = format!("file://my-mac.local{}", p.replace(' ', "%20"));
        assert_eq!(resolve(&escaped), resolve(&p));
        // What runs or installs when opened shows its folder instead, judged by what the path resolves to.
        let folder = format!("file://{}", std::fs::canonicalize(&dir).unwrap().to_string_lossy());
        assert_eq!(resolve(&script.to_string_lossy()), Some(folder.clone()), "scripts never open");
        let webloc = dir.join("notes.webloc");
        std::fs::write(&webloc, "<plist/>").unwrap();
        assert_eq!(resolve(&webloc.to_string_lossy()), Some(folder.clone()));
        let disguised = dir.join("notes.md");
        std::os::unix::fs::symlink(&webloc, &disguised).unwrap();
        assert_eq!(resolve(&disguised.to_string_lossy()), Some(folder.clone()), "a harmless name on a link to something else");
        let bundle = dir.join("Thing.prefPane");
        std::fs::create_dir_all(&bundle).unwrap();
        assert_eq!(resolve(&bundle.to_string_lossy()), Some(folder.clone()), "a bundle is a folder that installs");
        let real_dir = std::fs::canonicalize(&dir).unwrap().to_string_lossy().to_string();
        for name in ["src", "next.js", "Makefile"] {
            let at = dir.join(name);
            if name == "Makefile" {
                std::fs::write(&at, "all:").unwrap();
            } else {
                std::fs::create_dir_all(&at).unwrap();
            }
            assert_eq!(resolve(&at.to_string_lossy()), Some(format!("file://{real_dir}/{name}")), "{name} opens itself");
        }
        let unnamed_bundle = dir.join("Tool");
        std::fs::create_dir_all(unnamed_bundle.join("Contents")).unwrap();
        std::fs::write(unnamed_bundle.join("Contents/Info.plist"), "<plist/>").unwrap();
        assert_eq!(resolve(&unnamed_bundle.to_string_lossy()), Some(folder.clone()), "a bundle without its extension");
        let runnable = dir.join("tool.txt");
        std::fs::write(&runnable, "x").unwrap();
        std::fs::set_permissions(&runnable, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        assert_eq!(resolve(&runnable.to_string_lossy()), Some(folder), "an executable file never opens");
        assert_eq!(resolve(&dir.join("missing.html").to_string_lossy()), None);
        assert_eq!(resolve("relative/file.md"), None);
        assert_eq!(resolve("https://example.com").as_deref(), Some("https://example.com"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bare_url_split_across_lines_opens_whole() {
        let raw = "Open https://github.com/kingdongus/herdr-companions/pull/12, then reply.";
        let whole = Some("https://github.com/kingdongus/herdr-companions/pull/12".to_string());
        assert_eq!(link_target("https://github.com/kingdongus/", raw), whole);
        assert_eq!(link_target("herdr-companions/pull/12", raw), whole);
        assert_eq!(link_target("https://example.org/a", "no raw text here"), Some("https://example.org/a".into()));
    }

    #[test]
    fn only_web_and_mail_links_open() {
        assert!(openable("https://example.com") && openable("HTTP://x.y") && openable("mailto:a@b.c"));
        assert!(!openable("javascript:alert(1)") && !openable("file:///etc/passwd") && !openable("./README.md"));
        assert_eq!(link_target("readme", "[readme](./README.md)").and_then(|t| resolve(&t)), None);
        // A link that cannot open does not hide a URL with the same words; a short piece matches no link.
        assert_eq!(link_target("https://x.io/a", "[https://x.io/a](./a.md) or https://x.io/a").as_deref(), Some("https://x.io/a"));
        assert_eq!(link_target("a", "[a b](https://one.io) [c](https://two.io)"), None);
    }

    #[test]
    fn terminal_urls_are_found_by_cell_and_stop_like_the_chat() {
        let line = cells("see https://example.com/a?b=1. next");
        let (url, span) = url_at(&line, 10).expect("a URL under cell 10");
        assert_eq!(url, "https://example.com/a?b=1");
        assert_eq!(span, 4..29);
        assert!(url_at(&line, 2).is_none());
        assert!(url_at(&line, 29).is_none(), "the full stop is not part of it");
        // A wide character's spacer is its own (empty) cell and does not shift the columns.
        let mut wide = vec!["日".to_string(), String::new()];
        wide.extend(cells(" http://a.io"));
        assert_eq!(url_at(&wide, 5).map(|(_, s)| s), Some(3..14));
    }
}
