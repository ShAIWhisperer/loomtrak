//! Small persistent display preferences (`display.conf`, `key=value` lines).
//!
//! Stored in the platform config directory:
//! - Linux/BSD: `$XDG_CONFIG_HOME/loomtrak` or `~/.config/loomtrak`
//! - macOS: `~/Library/Application Support/loomtrak`
//! - Windows: `%APPDATA%\loomtrak`
//!
//! Only GUI display settings live here (the CRT look); songs and projects are
//! never touched. Failures are silent: preferences are a convenience.

use std::path::PathBuf;

use super::crt::CrtSettings;

const FILE_NAME: &str = "display.conf";

pub fn config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("loomtrak"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("loomtrak")
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").filter(|x| !x.is_empty()) {
            return Some(PathBuf::from(x).join("loomtrak"));
        }
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("loomtrak"))
    }
}

/// Parse preference text into CRT settings (defaults for anything missing).
pub fn parse_crt(text: &str) -> CrtSettings {
    let mut s = CrtSettings::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            s.apply_pref(k.trim(), v);
        }
    }
    s
}

pub fn render_crt(s: &CrtSettings) -> String {
    let mut text = String::from("# LoomTrak display preferences\n");
    for line in s.to_lines() {
        text.push_str(&line);
        text.push('\n');
    }
    text
}

pub fn load_crt() -> CrtSettings {
    config_dir()
        .and_then(|d| std::fs::read_to_string(d.join(FILE_NAME)).ok())
        .map(|t| parse_crt(&t))
        .unwrap_or_default()
}

pub fn save_crt(s: &CrtSettings) {
    let Some(dir) = config_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join(FILE_NAME), render_crt(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::crt::{CrtParam, CrtPreset};

    #[test]
    fn text_round_trip_ignores_comments_and_junk() {
        let mut s = CrtSettings::preset(CrtPreset::Clean);
        s.set(CrtParam::Curvature, 3);
        let text = render_crt(&s) + "\n# note\nnonsense\nother=1\n";
        assert_eq!(parse_crt(&text), s);
        assert_eq!(parse_crt(""), CrtSettings::default());
    }
}
