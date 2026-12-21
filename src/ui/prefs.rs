//! Small persistent display preferences (`display.conf`, `key=value` lines).
//!
//! Stored in the platform config directory:
//! - Linux/BSD: `$XDG_CONFIG_HOME/loomtrak` or `~/.config/loomtrak`
//! - macOS: `~/Library/Application Support/loomtrak`
//! - Windows: `%APPDATA%\loomtrak`
//!
//! Only GUI display settings live here (the CRT look and the colour skin);
//! songs and projects are never touched. Failures are silent: preferences are
//! a convenience. Files written before skins existed simply have no `skin=`
//! line and load with the Default skin.

use std::path::PathBuf;

use super::crt::CrtSettings;
use super::skin::Skin;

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

/// Everything stored in `display.conf`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DisplayPrefs {
    pub crt: CrtSettings,
    pub skin: Skin,
}

/// Parse preference text (defaults for anything missing or unknown).
pub fn parse_display(text: &str) -> DisplayPrefs {
    let mut p = DisplayPrefs::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if k == "skin" {
                if let Some(skin) = Skin::from_name(v.trim()) {
                    p.skin = skin;
                }
            } else {
                p.crt.apply_pref(k, v);
            }
        }
    }
    p
}

pub fn render_display(p: &DisplayPrefs) -> String {
    let mut text = String::from("# LoomTrak display preferences\n");
    for line in p.crt.to_lines() {
        text.push_str(&line);
        text.push('\n');
    }
    text.push_str(&format!("skin={}\n", p.skin.key()));
    text
}

/// Parse only the CRT part of preference text.
pub fn parse_crt(text: &str) -> CrtSettings {
    parse_display(text).crt
}

pub fn load_display() -> DisplayPrefs {
    config_dir()
        .and_then(|d| std::fs::read_to_string(d.join(FILE_NAME)).ok())
        .map(|t| parse_display(&t))
        .unwrap_or_default()
}

pub fn save_display(p: &DisplayPrefs) {
    let Some(dir) = config_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join(FILE_NAME), render_display(p));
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
        let prefs = DisplayPrefs {
            crt: s,
            skin: Skin::Default,
        };
        let text = render_display(&prefs) + "\n# note\nnonsense\nother=1\n";
        assert_eq!(parse_crt(&text), s);
        assert_eq!(parse_display(&text), prefs);
        assert_eq!(parse_crt(""), CrtSettings::default());
    }

    #[test]
    fn skin_round_trips_and_old_files_still_load() {
        for skin in Skin::ALL {
            let prefs = DisplayPrefs {
                crt: CrtSettings::preset(CrtPreset::Arcade),
                skin,
            };
            assert_eq!(parse_display(&render_display(&prefs)), prefs);
        }
        // A display.conf written before skins existed: CRT loads, Default skin.
        let old = "# LoomTrak display preferences\ncrt=1\ncrt_curvature=5\ncrt_scanlines=6\n\
                   crt_glow=5\ncrt_mask=4\ncrt_vignette=5\ncrt_persistence=4\n";
        let p = parse_display(old);
        assert_eq!(p.crt, CrtSettings::preset(CrtPreset::Arcade));
        assert_eq!(p.skin, Skin::Default);
        // Unknown skin names are ignored; full names and odd spacing work.
        assert_eq!(parse_display("skin=plaid").skin, Skin::Default);
        assert_eq!(parse_display(" skin = Retro Amber ").skin, Skin::RetroAmber);
    }
}
