//! Local achievement reader (release 105).
//!
//! Scans the emulator files and Achievement Watcher's cache on this machine and turns
//! them into rows of `appid + api_name + unlocked (+ time, icon hash, title)` that the
//! launcher uploads to the account with the user's API token. Only identifiers travel:
//! no image is sent or stored, the site builds Steam's CDN icon address itself.
//!
//! Sources read:
//! * Goldberg: `%APPDATA%\Goldberg SteamEmu Saves\<appid>\achievements.json`
//!   (and `%LOCALAPPDATA%`), format `{"ACH": {"earned": true, "earned_time": 1700000000}}`
//! * Achievement Watcher Next / Achievement Watcher cache under `%APPDATA%`
//!   (every `.json` cache file, appid from its path or its own fields)
//! * RUNE / CODEX ini-style files:
//!   `%PUBLIC%\Documents\Steam\CODEX\<appid>\achievements.ini` and `...\RUNE\...`,
//!   `%PROGRAMDATA%\Steam\{CODEX,RUNE}\<appid>\achievements.ini`
//! * online-fix: `OnlineFix.ini` / `steam_appid.txt` in an installed game folder plus
//!   `steam_settings\achievements.json` / `.ini`, and `%APPDATA%\OnlineFix`
//! * installed folders known to the launcher (their `steam_settings` and `OnlineFix.ini`)

use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct AchRow {
    pub appid: i64,
    pub api_name: String,
    pub unlocked: bool,
    pub unlocked_at: i64,
    pub game_title: String,
    pub icon_hash: String,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
}

fn appid_from_path(path: &Path) -> Option<i64> {
    for part in path.components().rev() {
        let text = part.as_os_str().to_string_lossy();
        let stem = text.split('.').next().unwrap_or("");
        if stem.len() >= 2 && stem.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(value) = stem.parse::<i64>() {
                if value > 0 && value < 10_000_000 {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn parse_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(flag) => Some(*flag),
        Value::Number(number) => Some(number.as_i64().unwrap_or(0) != 0),
        Value::String(text) => {
            let lower = text.trim().to_lowercase();
            if ["1", "true", "yes", "unlocked", "earned"].contains(&lower.as_str()) {
                Some(true)
            } else if ["0", "false", "no", "locked"].contains(&lower.as_str()) {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_time(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number.as_i64().unwrap_or(0).max(0),
        Value::String(text) => text.trim().parse::<i64>().unwrap_or(0).max(0),
        _ => 0,
    }
}

fn clean_hash(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() || text.len() > 80 {
        return String::new();
    }
    if text.chars().all(|c| c.is_ascii_hexdigit()) {
        text.to_string()
    } else {
        String::new()
    }
}

fn push_row(
    map: &mut HashMap<(i64, String), AchRow>,
    appid: i64,
    api_name: String,
    unlocked: bool,
    unlocked_at: i64,
    title: &str,
    icon_hash: &str,
) {
    let name = api_name.trim().to_string();
    if appid <= 0 || name.is_empty() || name.len() > 191 {
        return;
    }
    let key = (appid, name.clone());
    let row = map.entry(key).or_insert_with(|| AchRow {
        appid,
        api_name: name,
        ..Default::default()
    });
    row.unlocked = row.unlocked || unlocked;
    if unlocked && unlocked_at > 0 {
        row.unlocked_at = if row.unlocked_at > 0 {
            row.unlocked_at.min(unlocked_at)
        } else {
            unlocked_at
        };
    }
    if !title.trim().is_empty() && row.game_title.is_empty() {
        row.game_title = title.trim().chars().take(200).collect();
    }
    let hash = clean_hash(icon_hash);
    if !hash.is_empty() && row.icon_hash.is_empty() {
        row.icon_hash = hash;
    }
}

/// Parse a Goldberg-style achievements.json (object of name -> {earned, earned_time}):
/// `{"ACH_ONE": {"earned": true, "earned_time": 1700000000}, ...}`.
pub fn parse_achievements_json(appid: i64, text: &str, out: &mut HashMap<(i64, String), AchRow>) {
    let value: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return,
    };
    let title = value
        .get("game_title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let root_appid = value
        .get("appid")
        .or_else(|| value.get("app_id"))
        .and_then(|v| v.as_i64())
        .filter(|id| *id > 0)
        .unwrap_or(appid);
    match &value {
        Value::Object(obj) => {
            for (key, item) in obj {
                if ["appid", "app_id", "game_title", "title", "name", "schema", "achievements", "stats"]
                    .contains(&key.as_str())
                {
                    continue;
                }
                if let Some(entry) = item.as_object() {
                    let unlocked = entry
                        .get("earned")
                        .or_else(|| entry.get("unlocked"))
                        .or_else(|| entry.get("achieved"))
                        .and_then(parse_bool)
                        .unwrap_or(false);
                    let stamp = entry
                        .get("earned_time")
                        .or_else(|| entry.get("unlocked_at"))
                        .or_else(|| entry.get("unlock_time"))
                        .or_else(|| entry.get("timestamp"))
                        .map(parse_time)
                        .unwrap_or(0);
                    let icon = entry
                        .get("icon_hash")
                        .or_else(|| entry.get("icon"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    push_row(out, root_appid, key.clone(), unlocked, stamp, &title, icon);
                } else if let Some(flag) = parse_bool(item) {
                    push_row(out, root_appid, key.clone(), flag, 0, &title, "");
                }
            }
            // Achievement Watcher Next wraps the list as {"achievements": {...}} or [...] .
            if let Some(inner) = value.get("achievements") {
                parse_achievements_value(root_appid, inner, &title, out);
            }
        }
        _ => parse_achievements_value(root_appid, &value, &title, out),
    }
}

fn parse_achievements_value(appid: i64, value: &Value, title: &str, out: &mut HashMap<(i64, String), AchRow>) {
    match value {
        Value::Object(obj) => {
            for (key, item) in obj {
                if let Some(entry) = item.as_object() {
                    let unlocked = entry
                        .get("earned")
                        .or_else(|| entry.get("unlocked"))
                        .or_else(|| entry.get("achieved"))
                        .and_then(parse_bool)
                        .unwrap_or(false);
                    let stamp = entry
                        .get("earned_time")
                        .or_else(|| entry.get("unlocked_at"))
                        .map(parse_time)
                        .unwrap_or(0);
                    let icon = entry
                        .get("icon_hash")
                        .or_else(|| entry.get("icon"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    push_row(out, appid, key.clone(), unlocked, stamp, title, icon);
                } else if let Some(flag) = parse_bool(item) {
                    push_row(out, appid, key.clone(), flag, 0, title, "");
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                let Some(entry) = item.as_object() else { continue };
                let name = entry
                    .get("api_name")
                    .or_else(|| entry.get("name"))
                    .or_else(|| entry.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if name.is_empty() {
                    continue;
                }
                let unlocked = entry
                    .get("earned")
                    .or_else(|| entry.get("unlocked"))
                    .or_else(|| entry.get("achieved"))
                    .and_then(parse_bool)
                    .unwrap_or(false);
                let stamp = entry
                    .get("earned_time")
                    .or_else(|| entry.get("unlocked_at"))
                    .map(parse_time)
                    .unwrap_or(0);
                let icon = entry
                    .get("icon_hash")
                    .or_else(|| entry.get("icon"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                push_row(out, appid, name.to_string(), unlocked, stamp, title, icon);
            }
        }
        _ => {}
    }
}

/// Parse a RUNE/CODEX ini-style file: `[Achievements]` with `ACH_NAME=1` lines.
pub fn parse_ini_achievements(appid: i64, text: &str, out: &mut HashMap<(i64, String), AchRow>) {
    const SKIP: [&str; 14] = [
        "appid", "app_id", "realappid", "fakeappid", "language", "name", "steamid",
        "username", "accountid", "unlockall", "steam", "achievements", "version", "run",
    ];
    let mut in_section = true; // some files have no section header at all
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line.trim_matches(|c| c == '[' || c == ']').to_lowercase();
            in_section = section.contains("achiev");
            continue;
        }
        if !in_section || !line.contains('=') {
            continue;
        }
        let mut parts = line.splitn(2, '=');
        let key = parts.next().unwrap_or("").trim();
        let value = parts.next().unwrap_or("").trim();
        if key.is_empty() || key.len() > 191 || key.contains(' ') {
            continue;
        }
        if SKIP.contains(&key.to_lowercase().as_str()) {
            continue;
        }
        if let Some(flag) = parse_bool(&Value::String(value.to_string())) {
            push_row(out, appid, key.to_string(), flag, 0, "", "");
        }
    }
}

fn scan_json_file(appid: i64, path: &Path, map: &mut HashMap<(i64, String), AchRow>) {
    let Ok(meta) = fs::metadata(path) else { return };
    if meta.len() > 8 * 1024 * 1024 {
        return;
    }
    let Ok(text) = fs::read_to_string(path) else { return };
    let parsed: Option<Value> = serde_json::from_str(&text).ok();
    let own_appid = parsed
        .as_ref()
        .and_then(|v| v.get("appid").or_else(|| v.get("app_id")).and_then(|x| x.as_i64()))
        .filter(|id| *id > 0)
        .unwrap_or(appid);
    let title = parsed
        .as_ref()
        .and_then(|v| v.get("game_title").or_else(|| v.get("title")).and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    parse_achievements_json(own_appid, &text, map);
    // An explicit game title in the cache file is kept when the row has none yet.
    if !title.is_empty() {
        for row in map.values_mut() {
            if row.appid == own_appid && row.game_title.is_empty() {
                row.game_title = title.clone();
            }
        }
    }
}

fn walk_json_dir(root: &Path, depth: usize, map: &mut HashMap<(i64, String), AchRow>) {
    if depth > 4 || !root.exists() {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_json_dir(&path, depth + 1, map);
        } else {
            let is_json = path
                .extension()
                .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("json"))
                .unwrap_or(false);
            if !is_json {
                continue;
            }
            if let Some(appid) = appid_from_path(&path) {
                scan_json_file(appid, &path, map);
            } else {
                // A cache file without a numeric path: read its own appid if it has one.
                let Ok(text) = fs::read_to_string(&path) else { continue };
                if text.len() > 8 * 1024 * 1024 {
                    continue;
                }
                let Ok(parsed) = serde_json::from_str::<Value>(&text) else { continue };
                if let Some(appid) = parsed
                    .get("appid")
                    .or_else(|| parsed.get("app_id"))
                    .and_then(|v| v.as_i64())
                    .filter(|id| *id > 0)
                {
                    scan_json_file(appid, &path, map);
                }
            }
        }
    }
}

fn scan_goldberg_root(root: &Path, map: &mut HashMap<(i64, String), AchRow>) {
    if !root.exists() {
        return;
    }
    // Single saves root: <root>\<appid>\achievements.json
    if root.is_dir() {
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if let Ok(appid) = name.parse::<i64>() {
                        if appid > 0 {
                            let file = path.join("achievements.json");
                            if file.is_file() {
                                scan_json_file(appid, &file, map);
                            }
                            // Some fixes keep the file under steam_settings.
                            let nested = path.join("steam_settings").join("achievements.json");
                            if nested.is_file() {
                                scan_json_file(appid, &nested, map);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn scan_ini_tree(root: &Path, map: &mut HashMap<(i64, String), AchRow>) {
    if !root.exists() {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if let Ok(appid) = name.parse::<i64>() {
                if appid > 0 {
                    let file = path.join("achievements.ini");
                    if file.is_file() {
                        if let Ok(text) = fs::read_to_string(&file) {
                            parse_ini_achievements(appid, &text, map);
                        }
                    }
                }
            }
        }
    }
}

fn appid_from_folder(dir: &Path) -> Option<i64> {
    for name in ["steam_appid.txt", "OnlineFix.ini", "onlinefix.ini", "steam_emu.ini"] {
        let file = dir.join(name);
        if !file.is_file() {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&file) {
            if name.to_lowercase().contains("appid") || name.ends_with(".txt") {
                if let Ok(value) = text.trim().parse::<i64>() {
                    if value > 0 {
                        return Some(value);
                    }
                }
            }
            for line in text.lines() {
                let line = line.trim();
                let lower = line.to_lowercase();
                for key in ["realappid", "appid", "app_id"] {
                    if lower.starts_with(&format!("{}=", key)) {
                        if let Some(value) = line.splitn(2, '=').nth(1) {
                            if let Ok(id) = value.trim().parse::<i64>() {
                                if id > 0 {
                                    return Some(id);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn scan_game_folder(dir: &Path, map: &mut HashMap<(i64, String), AchRow>) {
    if !dir.is_dir() {
        return;
    }
    let appid = match appid_from_folder(dir) {
        Some(id) => id,
        None => return,
    };
    for rel in [
        ["steam_settings", "achievements.json"],
        ["SteamData", "achievements.json"],
        ["steam_settings", "achievements.ini"],
        ["", "achievements.ini"],
        ["", "achievements.json"],
    ] {
        let path = rel.iter().fold(dir.to_path_buf(), |acc, part| acc.join(part));
        if !path.is_file() {
            continue;
        }
        if path.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("json")).unwrap_or(false) {
            scan_json_file(appid, &path, map);
        } else if let Ok(text) = fs::read_to_string(&path) {
            parse_ini_achievements(appid, &text, map);
        }
    }
}

/// Walk every known location and return the deduped achievement rows.
pub fn scan(installed_dirs: &[String]) -> Vec<AchRow> {
    let mut map: HashMap<(i64, String), AchRow> = HashMap::new();

    // Goldberg SteamEmu saves.
    if let Some(appdata) = env_path("APPDATA") {
        scan_goldberg_root(&appdata.join("Goldberg SteamEmu Saves"), &mut map);
        scan_goldberg_root(&appdata.join("OnlineFix"), &mut map);
        // Achievement Watcher Next and the older Achievement Watcher cache.
        walk_json_dir(&appdata.join("Achievement Watcher Next"), 0, &mut map);
        walk_json_dir(&appdata.join("Achievement Watcher"), 0, &mut map);
        // Steam folder for RUNE/CODEX leftovers.
        scan_ini_tree(&appdata.join("Steam").join("CODEX"), &mut map);
        scan_ini_tree(&appdata.join("Steam").join("RUNE"), &mut map);
    }
    if let Some(local) = env_path("LOCALAPPDATA") {
        scan_goldberg_root(&local.join("Goldberg SteamEmu Saves"), &mut map);
        scan_goldberg_root(&local.join("OnlineFix"), &mut map);
        walk_json_dir(&local.join("Achievement Watcher Next"), 0, &mut map);
        walk_json_dir(&local.join("Achievement Watcher"), 0, &mut map);
    }
    // RUNE/CODEX put their achievement files under the public documents folder.
    if let Some(public) = env_path("PUBLIC") {
        let docs = public.join("Documents").join("Steam");
        scan_ini_tree(&docs.join("CODEX"), &mut map);
        scan_ini_tree(&docs.join("RUNE"), &mut map);
    }
    if let Some(program_data) = env_path("PROGRAMDATA") {
        scan_ini_tree(&program_data.join("Steam").join("CODEX"), &mut map);
        scan_ini_tree(&program_data.join("Steam").join("RUNE"), &mut map);
    }
    // Installed game folders known to the launcher (steam_settings / OnlineFix.ini).
    for dir in installed_dirs {
        let path = Path::new(dir);
        scan_game_folder(path, &mut map);
        if let Some(parent) = path.parent() {
            scan_game_folder(parent, &mut map);
        }
    }

    let mut rows: Vec<AchRow> = map.into_values().collect();
    rows.sort_by(|a, b| a.appid.cmp(&b.appid).then(a.api_name.cmp(&b.api_name)));
    rows
}

/// The request body the site expects: identifiers only, no image data.
pub fn to_json(rows: &[AchRow]) -> Value {
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "appid": row.appid,
                "api_name": row.api_name,
                "unlocked": row.unlocked,
                "unlocked_at": if row.unlocked && row.unlocked_at > 0 {
                    Some(row.unlocked_at.to_string())
                } else {
                    None
                },
                "game_title": row.game_title,
                "icon_hash": row.icon_hash,
            })
        })
        .collect();
    json!({ "achievements": items })
}

/// A short Persian line for the toast: how many rows and games were found.
pub fn summary_line(rows: &[AchRow], uploaded: bool) -> String {
    if rows.is_empty() {
        return "اچیومنتی روی این سیستم پیدا نشد.".to_string();
    }
    let mut games: Vec<i64> = rows.iter().map(|row| row.appid).collect();
    games.sort();
    games.dedup();
    let unlocked = rows.iter().filter(|row| row.unlocked).count();
    let verb = if uploaded { "برای حساب فرستاده شد" } else { "پیدا شد" };
    format!(
        "{} اچیومنت از {} بازی ({} باز شده) {}.",
        rows.len(),
        games.len(),
        unlocked,
        verb
    )
}
