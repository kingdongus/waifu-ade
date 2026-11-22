use std::path::Path;

pub(crate) fn append_reference(text: &mut String, path: &Path) {
    let path = path.to_string_lossy();
    if text.lines().any(|line| line == path) {
        return;
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&path);
}
