//! Release 116: launching installed games, playtime records and the helpers behind the
//! library search/sort.
//!
//! Playtime lives in `playtime.json` next to `config.json` (one record per executable,
//! keyed by the normalised path). Launching finds the real game executable inside the
//! item's folder (or its bin/Binaries subfolder) using the same helper rules as detect.rs.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::Instant;

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct PlayRecord {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub seconds: u64,
    #[serde(default)]
    pub runs: u64,
    /// Unix seconds of the last launch; 0 when never played.
    #[serde(default)]
    pub last_played: i64,
}

fn play_file() -> PathBuf {
    crate::store::app_data_dir().join("playtime.json")
}

pub fn load_playtime() -> Vec<PlayRecord> {
    match fs::read_to_string(play_file()) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save_playtime(records: &[PlayRecord]) {
    let path = play_file();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(records) {
        let _ = fs::write(&path, text);
    }
}

pub fn record_key(path: &str) -> String {
    path.trim().replace('\\', "/").to_lowercase()
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn seconds_for(records: &[PlayRecord], path: &str) -> u64 {
    let key = record_key(path);
    if key.is_empty() {
        return 0;
    }
    records
        .iter()
        .find(|r| record_key(&r.path) == key)
        .map(|r| r.seconds)
        .unwrap_or(0)
}

pub fn last_played_for(records: &[PlayRecord], path: &str) -> i64 {
    let key = record_key(path);
    if key.is_empty() {
        return 0;
    }
    records
        .iter()
        .find(|r| record_key(&r.path) == key)
        .map(|r| r.last_played)
        .unwrap_or(0)
}

/// Add one finished session to the record for `path` (creating it on the first run).
pub fn add_playtime(records: &mut Vec<PlayRecord>, path: &str, title: &str, seconds: u64, now: i64) {
    let key = record_key(path);
    if key.is_empty() {
        return;
    }
    if let Some(existing) = records.iter_mut().find(|r| record_key(&r.path) == key) {
        existing.seconds = existing.seconds.saturating_add(seconds);
        existing.runs = existing.runs.saturating_add(1);
        existing.last_played = now;
        if existing.title.trim().is_empty() {
            existing.title = title.to_string();
        }
        return;
    }
    records.push(PlayRecord {
        path: path.to_string(),
        title: title.to_string(),
        seconds,
        runs: 1,
        last_played: now,
    });
}

fn fa_digits(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_digit() {
                char::from_u32(0x06F0 + (c as u32 - '0' as u32)).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// «۲ ساعت و ۱۵ دقیقه» / «۴۵ دقیقه» / «۳۰ ثانیه» — empty when never played.
pub fn format_playtime(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    let raw = if h > 0 {
        if m > 0 {
            format!("{} ساعت و {} دقیقه", h, m)
        } else {
            format!("{} ساعت", h)
        }
    } else if m > 0 {
        format!("{} دقیقه", m)
    } else {
        format!("{} ثانیه", s.max(1))
    };
    fa_digits(&raw)
}

const HELPER_NAMES: [&str; 15] = [
    "setup",
    "install",
    "unins",
    "uninstall",
    "vcredist",
    "redist",
    "dxsetup",
    "dxwebsetup",
    "dotnet",
    "crashhandler",
    "crashreport",
    "steamsetup",
    "update",
    "easyanticheat",
    "battleye",
];

const BIN_DIRS: [&str; 12] = [
    "bin", "bin64", "binaries", "x64", "x86", "win64", "win32", "system", "system32", "game",
    "build", "retail",
];

fn is_helper(stem: &str) -> bool {
    let low = stem.to_lowercase();
    HELPER_NAMES.iter().any(|h| low == *h || low.starts_with(h))
}

fn collect_exes(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for ent in rd.flatten() {
        let path = ent.path();
        let ft = match ent.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_file() {
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if ext == "exe" {
                out.push(path);
            }
        } else if ft.is_dir() && depth > 1 {
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let is_bin = BIN_DIRS.contains(&name.as_str()) || (name.starts_with("bin") && name.len() <= 6);
            if is_bin {
                collect_exes(&path, depth - 1, out);
            }
        }
    }
}

fn score_exe(path: &Path, title: &str) -> i64 {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let title_low = title.to_lowercase();
    let mut score: i64 = 0;
    if !stem.is_empty() && !title_low.is_empty() {
        if title_low.contains(&stem) || stem.contains(&title_low) {
            score += 500;
        }
    }
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0) as i64;
    score += size.min(400_000_000) / 1_000_000;
    if is_helper(&stem) {
        score -= 1000;
    }
    score
}

/// The executable that starts an installed item: the path itself when it is an exe, the
/// recorded relative file inside the folder, otherwise the best exe in the folder or its
/// bin/Binaries subfolders.
pub fn find_launch_exe(path: &str, file: &str, title: &str) -> Option<PathBuf> {
    let raw = path.trim();
    if raw.is_empty() {
        return None;
    }
    let base = PathBuf::from(raw);
    if base.is_file() {
        let ext = base
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        return if ext == "exe" { Some(base) } else { None };
    }
    if !base.is_dir() {
        return None;
    }
    let rel = file.trim().replace('\\', "/");
    if !rel.is_empty() {
        let direct = base.join(&rel);
        if direct.is_file() {
            let ext = direct
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if ext == "exe" {
                return Some(direct);
            }
        }
    }
    let mut exes: Vec<PathBuf> = Vec::new();
    collect_exes(&base, 2, &mut exes);
    if exes.is_empty() {
        return None;
    }
    exes.sort_by_key(|p| std::cmp::Reverse(score_exe(p, title)));
    exes.into_iter().next()
}

pub struct RunningGame {
    pub path: String,
    pub title: String,
    pub started: Instant,
    pub child: Child,
}

/// Start the game in its own process group; the poll loop checks `try_wait` and adds the
/// session to the playtime record when it exits.
pub fn launch(exe: &Path, title: &str) -> Result<RunningGame, String> {
    if !exe.is_file() {
        return Err("فایل اجرایی بازی پیدا نشد.".to_string());
    }
    let mut cmd = std::process::Command::new(exe);
    if let Some(parent) = exe.parent() {
        cmd.current_dir(parent);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("اجرای بازی ممکن نشد: {}", e))?;
    Ok(RunningGame {
        path: exe.to_string_lossy().to_string(),
        title: title.to_string(),
        started: Instant::now(),
        child,
    })
}
