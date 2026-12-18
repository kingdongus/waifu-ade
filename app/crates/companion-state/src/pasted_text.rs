use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub fn save(home: &Path, id: &str, text: &str) -> io::Result<PathBuf> {
    if id.len() != 36 || !id.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid paste identifier"));
    }
    let directory = home.join("attachments/companion");
    DirBuilder::new().recursive(true).mode(0o700).create(&directory)?;
    let path = directory.join(format!("paste-{id}.txt"));
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    if let Err(error) = file.write_all(text.as_bytes()) {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn pasted_text_is_private_exact_and_never_overwritten() {
        let home = std::env::temp_dir().join(format!("pasted-text-{}", std::process::id()));
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let text = format!("  {{\"result\": \"日本語 🦍\"}}\r\n{}\n", "A long row\n".repeat(100_000));
        let path = save(&home, id, &text).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(save(&home, id, "replacement").unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert_eq!(save(&home, "../escape", "bad").unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert!(save(&path, id, "bad").is_err());
        fs::remove_dir_all(home).unwrap();
    }
}
