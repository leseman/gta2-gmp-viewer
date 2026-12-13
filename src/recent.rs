//! Persistent most-recently-used map list.

use std::path::{Path, PathBuf};

pub const RECENT_LIMIT: usize = 3;
const RECENT_KEY_FILE: &str = "recent-maps.txt";
const RECENT_STYLES_KEY_FILE: &str = "recent-styles.txt";
pub(crate) const APP_DIRECTORY: &str = "GTA2 GMP Viewer";

/// Location of the small per-user recent-maps file, when a home/config
/// directory can be found.
pub fn recent_file_path() -> Option<PathBuf> {
    let root = config_root()?;
    Some(root.join(APP_DIRECTORY).join(RECENT_KEY_FILE))
}

/// Location of the per-user recent-styles file.
pub fn recent_styles_file_path() -> Option<PathBuf> {
    let root = config_root()?;
    Some(root.join(APP_DIRECTORY).join(RECENT_STYLES_KEY_FILE))
}

pub(crate) fn config_root() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support"),
        )
    }

    #[cfg(target_os = "windows")]
    {
        let app_data = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(app_data))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
            return Some(PathBuf::from(config));
        }
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".config"))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        None
    }
}

pub fn load_recent() -> Vec<PathBuf> {
    load_from(recent_file_path())
}

pub fn save_recent(recent: &[PathBuf]) {
    save_to(recent_file_path(), recent);
}

pub fn load_recent_styles() -> Vec<PathBuf> {
    load_from(recent_styles_file_path())
}

pub fn save_recent_styles(recent: &[PathBuf]) {
    save_to(recent_styles_file_path(), recent);
}

fn load_from(path: Option<PathBuf>) -> Vec<PathBuf> {
    path.map(|path| load_recent_from(&path)).unwrap_or_default()
}

fn save_to(path: Option<PathBuf>, recent: &[PathBuf]) {
    if let Some(path) = path {
        let _ = save_recent_to(&path, recent);
    }
}

pub fn load_recent_from(path: &Path) -> Vec<PathBuf> {
    let Ok(contents) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut recent = Vec::new();
    for line in contents.lines() {
        if line.is_empty() {
            continue;
        }
        let path = PathBuf::from(decode_path(line));
        if recent.iter().all(|old| *old != path) {
            recent.push(path);
        }
        if recent.len() == RECENT_LIMIT {
            break;
        }
    }
    recent
}

pub fn save_recent_to(path: &Path, recent: &[PathBuf]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut output = String::new();
    for entry in recent.iter().take(RECENT_LIMIT) {
        output.push_str(&encode_path(&entry.to_string_lossy()));
        output.push('\n');
    }
    std::fs::write(path, output)
}

fn encode_path(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => encoded.push_str("\\\\"),
            '\n' => encoded.push_str("\\n"),
            '\r' => encoded.push_str("\\r"),
            _ => encoded.push(character),
        }
    }
    encoded
}

fn decode_path(value: &str) -> String {
    let mut decoded = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            decoded.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => decoded.push('\n'),
            Some('r') => decoded.push('\r'),
            Some('\\') => decoded.push('\\'),
            Some(other) => decoded.push(other),
            None => decoded.push('\\'),
        }
    }
    decoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_file(name: &str) -> PathBuf {
        let directory = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let unique = format!("gmp-viewer-recent-{}-{name}", std::process::id());
        let directory = directory.join(unique);
        let _ = std::fs::remove_dir_all(&directory);
        directory.join(RECENT_KEY_FILE)
    }

    #[test]
    fn saves_and_reloads_at_most_three_mru_paths() {
        let path = temporary_file("roundtrip");
        let entries = [
            PathBuf::from("/maps/a.gmp"),
            PathBuf::from("/maps/b.gmp"),
            PathBuf::from("/maps/c.gmp"),
            PathBuf::from("/maps/d.gmp"),
        ];
        save_recent_to(&path, &entries).expect("save recent maps");
        assert_eq!(
            load_recent_from(&path),
            vec![entries[0].clone(), entries[1].clone(), entries[2].clone()]
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn persistence_format_round_trips_escaped_paths() {
        let encoded = encode_path("folder\\name\nwith\rslashes");
        assert_eq!(decode_path(&encoded), "folder\\name\nwith\rslashes");

        let path = temporary_file("escaped");
        let entry = PathBuf::from("folder/name\nwith\rslashes\\map.gmp");
        save_recent_to(&path, std::slice::from_ref(&entry)).expect("save recent map");
        assert_eq!(load_recent_from(&path), vec![entry]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
