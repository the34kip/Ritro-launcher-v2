//! Release 117: Steam backup restore.
//!
//! Installs a game's «Steam Backup» edition straight into the user's Steam library:
//! finds Steam (registry + common paths), reads `libraryfolders.vdf`, picks the library
//! with free space, extracts the backup into `steamapps/common/<installdir>`, applies the
//! crack when the archive ships one, and writes a valid `appmanifest_<appid>.acf` so Steam
//! lists the game as installed.

use crate::api::Detail;
use crate::install;
use std::fs;
use std::path::{Path, PathBuf};

/// True when an edition/listing title, notes or format names a Steam backup:
/// بکاپ / بک‌آپ / بک آپ / بکاپ استیم / Steam Backup / backup.
pub fn is_steam_backup(title: &str, notes: &str, format: &str) -> bool {
    let hay = format!("{} {} {}", title, notes, format).to_lowercase();
    if hay.contains("بکاپ") || hay.contains("بک آپ") || hay.contains("بک\u{200c}آپ") {
        return true;
    }
    hay.contains("steam backup")
        || hay.contains("steam-backup")
        || hay.contains("steam_backup")
        || hay.contains("backup")
}

/// Choices of this listing that are Steam backups, smallest first.
pub fn backup_choices(detail: &Detail) -> Vec<install::Choice> {
    let listing_backup = is_steam_backup(&detail.title, &detail.summary, &detail.format);
    let mut out: Vec<install::Choice> = Vec::new();
    for choice in install::choices(detail) {
        let is_backup = match choice.edition_id {
            None => listing_backup,
            Some(ed_id) => detail
                .editions
                .iter()
                .find(|e| e.id == ed_id)
                .map(|e| is_steam_backup(&e.title, &e.notes, &e.file_format))
                .unwrap_or(false),
        };
        if is_backup && !choice.parts.is_empty() {
            out.push(choice);
        }
    }
    out.sort_by(|a, b| {
        a.size_bytes
            .unwrap_or(u64::MAX)
            .cmp(&b.size_bytes.unwrap_or(u64::MAX))
            .then(a.parts.len().cmp(&b.parts.len()))
    });
    out
}

/// The smallest Steam backup choice of the listing, if any.
pub fn best_backup_choice(detail: &Detail) -> Option<install::Choice> {
    backup_choices(detail).into_iter().next()
}

#[cfg(windows)]
fn reg_value(args: &[&str], value_name: &str) -> Option<String> {
    let out = std::process::Command::new("reg")
        .args(args)
        .args(["/v", value_name])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let l = line.trim();
        if let Some(idx) = l.find(value_name) {
            let rest = &l[idx + value_name.len()..];
            if let Some(pos) = rest.find("REG_SZ") {
                let val = rest[pos + "REG_SZ".len()..].trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// True when this path looks like a Steam installation.
pub fn is_steam_dir(p: &Path) -> bool {
    if !p.is_dir() {
        return false;
    }
    p.join("steamapps").is_dir()
        || p.join("SteamApps").is_dir()
        || p.join("steam.exe").is_file()
        || p.join("libraryfolders.vdf").is_file()
}

/// Find the Steam install folder: STEAM_DIR, the Windows registry, then common paths.
pub fn find_steam() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("STEAM_DIR") {
        let p = PathBuf::from(env_dir.trim().trim_matches('"'));
        if is_steam_dir(&p) {
            return Some(p);
        }
    }
    #[cfg(windows)]
    {
        let queries: [(&[&str], &str); 3] = [
            (&["query", "HKCU\\Software\\Valve\\Steam"], "SteamPath"),
            (&["query", "HKLM\\SOFTWARE\\WOW6432Node\\Valve\\Steam"], "InstallPath"),
            (&["query", "HKLM\\SOFTWARE\\Valve\\Steam"], "InstallPath"),
        ];
        for (args, value) in queries {
            if let Some(raw) = reg_value(args, value) {
                let p = PathBuf::from(raw.replace('/', "\\").trim().to_string());
                if is_steam_dir(&p) {
                    return Some(p);
                }
            }
        }
        let mut candidates: Vec<PathBuf> = Vec::new();
        for key in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Ok(base) = std::env::var(key) {
                let b = base.trim();
                if !b.is_empty() {
                    candidates.push(PathBuf::from(b).join("Steam"));
                }
            }
        }
        if let Ok(sys_drive) = std::env::var("SystemDrive") {
            let d = sys_drive.trim();
            if !d.is_empty() {
                candidates.push(PathBuf::from(format!("{}\\Steam", d)));
            }
        }
        for drive in ["C", "D", "E", "F"] {
            candidates.push(PathBuf::from(format!("{}:\\Steam", drive)));
            candidates.push(PathBuf::from(format!("{}:\\Program Files (x86)\\Steam", drive)));
            candidates.push(PathBuf::from(format!("{}:\\Program Files\\Steam", drive)));
            candidates.push(PathBuf::from(format!("{}:\\SteamLibrary", drive)));
        }
        for c in candidates {
            if is_steam_dir(&c) {
                return Some(c);
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            for c in [
                h.join(".steam").join("steam"),
                h.join(".local").join("share").join("Steam"),
            ] {
                if is_steam_dir(&c) {
                    return Some(c);
                }
            }
        }
    }
    None
}

fn unescape_vdf(s: &str) -> String {
    s.replace("\\\\", "\\").replace("\\\"", "\"")
}

fn quoted_tokens(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if !in_q {
            if c == '"' {
                in_q = true;
                cur.clear();
            }
        } else if c == '\\' {
            cur.push('\\');
            if let Some(n) = chars.next() {
                cur.push(n);
            }
        } else if c == '"' {
            in_q = false;
            out.push(unescape_vdf(&cur));
        } else {
            cur.push(c);
        }
    }
    out
}

fn vdf_pairs(text: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let quoted = quoted_tokens(line);
        if quoted.len() >= 2 {
            pairs.push((quoted[0].clone(), quoted[1].clone()));
        }
    }
    pairs
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim()
            .trim_end_matches(|c| c == '\\' || c == '/')
            .replace('\\', "/")
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Parse a libraryfolders.vdf body into library folder paths (new "path" format and the
/// old numbered format). Keeps only folders that exist on disk.
pub fn parse_library_folders(text: &str, steam_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for (key, value) in vdf_pairs(text) {
        let k = key.trim().to_lowercase();
        let is_number = !k.is_empty() && k.chars().all(|c| c.is_ascii_digit());
        if k != "path" && !is_number {
            continue;
        }
        let raw = value.trim();
        if raw.is_empty() || same_path(Path::new(raw), steam_dir) {
            continue;
        }
        let p = PathBuf::from(raw);
        if !p.is_dir() {
            continue;
        }
        if !out.iter().any(|x| same_path(x, &p)) && !same_path(steam_dir, &p) {
            out.push(p);
        }
    }
    out
}

/// All Steam libraries for this install: the Steam folder first, then libraryfolders.vdf.
pub fn read_library_folders(steam_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if is_steam_dir(steam_dir) {
        out.push(steam_dir.to_path_buf());
    }
    let candidates = [
        steam_dir.join("steamapps").join("libraryfolders.vdf"),
        steam_dir.join("SteamApps").join("libraryfolders.vdf"),
        steam_dir.join("libraryfolders.vdf"),
        steam_dir.join("config").join("libraryfolders.vdf"),
    ];
    for path in candidates {
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => continue,
        };
        for lib in parse_library_folders(&text, steam_dir) {
            if !out.iter().any(|x| same_path(x, &lib)) {
                out.push(lib);
            }
        }
    }
    if out.is_empty() && steam_dir.is_dir() {
        out.push(steam_dir.to_path_buf());
    }
    out
}

#[cfg(windows)]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(avail)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn free_space(dir: &Path) -> Option<u64> {
    let out = std::process::Command::new("df")
        .arg("-k")
        .arg("--output=avail")
        .arg(dir)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().last()?.trim();
    line.parse::<u64>().ok().map(|kb| kb * 1024)
}

/// Pick the Steam library with enough free space for `needed_bytes` (the one with the
/// most room when several fit). A 512 MB margin is kept free.
pub fn pick_library(steam_dir: &Path, needed_bytes: u64) -> Result<PathBuf, String> {
    let libs = read_library_folders(steam_dir);
    if libs.is_empty() {
        return Err("کتابخانه استیم پیدا نشد.".to_string());
    }
    let need = needed_bytes.saturating_add(512 * 1024 * 1024);
    let mut fitting: Option<(PathBuf, u64)> = None;
    let mut biggest: Option<(PathBuf, u64)> = None;
    let mut any_known = false;
    for lib in &libs {
        let free = free_space(lib);
        if free.is_some() {
            any_known = true;
        }
        let f = free.unwrap_or(0);
        if free.map(|x| x >= need).unwrap_or(false)
            && fitting.as_ref().map(|(_, b)| f > *b).unwrap_or(true)
        {
            fitting = Some((lib.clone(), f));
        }
        if biggest.as_ref().map(|(_, b)| f > *b).unwrap_or(true) {
            biggest = Some((lib.clone(), f));
        }
    }
    if let Some((lib, _)) = fitting {
        return Ok(lib);
    }
    if any_known {
        let biggest_free = biggest.as_ref().map(|(_, f)| *f).unwrap_or(0);
        if biggest_free >= needed_bytes.max(1) {
            return Ok(biggest.unwrap().0);
        }
        return Err("فضای کافی در کتابخانه استیم برای این بکاپ نیست.".to_string());
    }
    Ok(libs.into_iter().next().unwrap_or_else(|| steam_dir.to_path_buf()))
}

/// A folder name for steamapps/common: keeps letters/digits/spaces, drops forbidden
/// Windows characters; falls back to the slug when the title is empty.
pub fn safe_installdir(name: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if "\\/:*?\"<>|".contains(ch) || ch.is_control() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_end_matches('.').trim().to_string();
    if !trimmed.is_empty() {
        return trimmed;
    }
    let fb: String = fallback
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if fb.is_empty() {
        "Game".to_string()
    } else {
        fb
    }
}

fn vdf_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// A minimal, valid `appmanifest_<appid>.acf` body (AppState with StateFlags 4 = fully
/// installed, so Steam shows the game in its library and can launch it).
pub fn appmanifest_text(appid: i64, name: &str, installdir: &str, size: u64, now: i64) -> String {
    format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{}\"\n\t\"Universe\"\t\t\"1\"\n\t\"name\"\t\t\"{}\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"installdir\"\t\t\"{}\"\n\t\"LastUpdated\"\t\t\"{}\"\n\t\"LastPlayed\"\t\t\"{}\"\n\t\"SizeOnDisk\"\t\t\"{}\"\n\t\"StagingSize\"\t\t\"0\"\n\t\"buildid\"\t\t\"0\"\n\t\"LastOwner\"\t\t\"0\"\n\t\"UpdateResult\"\t\t\"0\"\n\t\"BytesToDownload\"\t\t\"{}\"\n\t\"BytesDownloaded\"\t\t\"{}\"\n\t\"BytesToStage\"\t\t\"{}\"\n\t\"BytesStaged\"\t\t\"{}\"\n\t\"AutoUpdateBehavior\"\t\t\"0\"\n\t\"AllowOtherDownloadsWhileRunning\"\t\t\"0\"\n\t\"ScheduledAutoUpdate\"\t\t\"0\"\n}}\n",
        appid,
        vdf_escape(name),
        vdf_escape(installdir),
        now,
        now,
        size,
        size,
        size,
        size,
        size
    )
}

pub fn write_appmanifest(
    library: &Path,
    appid: i64,
    name: &str,
    installdir: &str,
    size: u64,
) -> Result<PathBuf, String> {
    let steamapps = library.join("steamapps");
    fs::create_dir_all(&steamapps).map_err(|e| format!("ساخت پوشه steamapps ممکن نشد: {}", e))?;
    let path = steamapps.join(format!("appmanifest_{}.acf", appid));
    let text = appmanifest_text(appid, name, installdir, size, crate::library::now_unix());
    fs::write(&path, text).map_err(|e| format!("نوشتن appmanifest ممکن نشد: {}", e))?;
    Ok(path)
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return 0,
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if let Ok(ft) = ent.file_type() {
            if ft.is_dir() {
                total = total.saturating_add(dir_size(&p));
            } else if ft.is_file() {
                if let Ok(m) = ent.metadata() {
                    total = total.saturating_add(m.len());
                }
            }
        }
    }
    total
}

fn single_top_dir(dir: &Path) -> Option<PathBuf> {
    let mut entries = fs::read_dir(dir).ok()?.flatten();
    let first = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    if first.file_type().ok()?.is_dir() {
        Some(first.path())
    } else {
        None
    }
}

fn move_dir_contents(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("ساخت پوشه مقصد ممکن نشد: {}", e))?;
    let rd = fs::read_dir(src).map_err(|e| format!("خواندن پوشه استخراج ممکن نشد: {}", e))?;
    for ent in rd.flatten() {
        let from = ent.path();
        let to = dst.join(ent.file_name());
        if to.exists() {
            if to.is_dir() && from.is_dir() {
                move_dir_contents(&from, &to)?;
                let _ = fs::remove_dir_all(&from);
                continue;
            }
            let _ = fs::remove_file(&to);
        }
        if fs::rename(&from, &to).is_err() {
            if from.is_dir() {
                move_dir_contents(&from, &to)?;
                let _ = fs::remove_dir_all(&from);
            } else {
                fs::copy(&from, &to).map_err(|e| format!("انتقال فایل بازی ممکن نشد: {}", e))?;
                let _ = fs::remove_file(&from);
            }
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct SteamInstall {
    pub game_dir: PathBuf,
    pub library: PathBuf,
    pub appmanifest: PathBuf,
    pub archives: usize,
    pub crack_files: usize,
    pub size: u64,
}

/// Restore a downloaded Steam backup from `staging` into the best Steam library:
/// extract into `steamapps/common/<installdir>`, apply the crack if present, write the
/// appmanifest. `needed_hint` is the backup size in bytes (0 to measure staging).
pub fn restore_backup_to_steam(
    staging: &Path,
    password: &str,
    appid: i64,
    title: &str,
    slug: &str,
    needed_hint: u64,
) -> Result<SteamInstall, String> {
    if appid <= 0 {
        return Err("این بازی Steam App ID ندارد.".to_string());
    }
    let steam_dir = find_steam().ok_or_else(|| "استیم روی این سیستم پیدا نشد.".to_string())?;
    let installdir = safe_installdir(title, slug);
    let needed = if needed_hint > 0 {
        needed_hint
    } else {
        dir_size(staging)
    };
    let library = pick_library(&steam_dir, needed)?;
    let common = library.join("steamapps").join("common");
    fs::create_dir_all(&common).map_err(|e| format!("ساخت پوشه common استیم ممکن نشد: {}", e))?;
    let game_dir = common.join(&installdir);
    fs::create_dir_all(&game_dir).map_err(|e| format!("ساخت پوشه بازی در استیم ممکن نشد: {}", e))?;
    let archives = install::extract_staging(staging, &game_dir, password)?;
    // A repack sometimes wraps everything in one folder; flatten it so the game files sit
    // directly in steamapps/common/<installdir>.
    if let Some(inner) = single_top_dir(&game_dir) {
        let tmp = common.join(format!("_ritro_{}_tmp", appid));
        let _ = fs::remove_dir_all(&tmp);
        if fs::rename(&inner, &tmp).is_ok() {
            let moved = move_dir_contents(&tmp, &game_dir);
            let _ = fs::remove_dir_all(&tmp);
            moved?;
        }
    }
    let crack_files = install::apply_crack(&game_dir);
    let _ = fs::remove_dir_all(staging);
    let size = dir_size(&game_dir);
    let appmanifest = write_appmanifest(&library, appid, title, &installdir, size)?;
    Ok(SteamInstall {
        game_dir,
        library,
        appmanifest,
        archives,
        crack_files,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_backup_words() {
        assert!(is_steam_backup("Steam Backup", "", ""));
        assert!(is_steam_backup("بکاپ استیم", "", ""));
        assert!(is_steam_backup("نسخه بکاپ", "", ""));
        assert!(is_steam_backup("بک‌آپ", "", ""));
        assert!(is_steam_backup("", "Steam backup files", ""));
        assert!(is_steam_backup("", "", "Backup"));
        assert!(!is_steam_backup("فارسی ساز", "ترجمه کامل", "zip"));
        assert!(!is_steam_backup("Deadlock", "نسخه اصلی", "rar"));
    }

    #[test]
    fn parses_library_folders_vdf() {
        let new_fmt = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t\t\"label\"\t\t\"\"\n\t}\n}\n";
        let pairs = vdf_pairs(new_fmt);
        assert!(pairs.iter().any(|(k, v)| k.as_str() == "path" && v.as_str() == "D:\\SteamLibrary"));
        let old_fmt = "\"LibraryFolders\"\n{\n\t\"TimeNextStatsReport\"\t\"1\"\n\t\"1\"\t\"E:\\\\SteamLib\"\n}\n";
        assert!(vdf_pairs(old_fmt)
            .iter()
            .any(|(k, v)| k.as_str() == "1" && v.as_str() == "E:\\SteamLib"));
    }

    #[test]
    fn appmanifest_is_valid_appstate() {
        let text = appmanifest_text(12345, "Game \"X\"", "Game X", 1024, 1700000000);
        assert!(text.starts_with("\"AppState\"\n{"));
        assert!(text.contains("\"appid\"\t\t\"12345\""));
        assert!(text.contains("\"StateFlags\"\t\t\"4\""));
        assert!(text.contains("\"installdir\"\t\t\"Game X\""));
        assert!(text.contains("\"name\"\t\t\"Game \\\"X\\\"\""));
        assert!(text.contains("\"SizeOnDisk\"\t\t\"1024\""));
    }

    #[test]
    fn safe_installdir_drops_bad_chars() {
        assert_eq!(safe_installdir("Half-Life: 2", "hl2"), "Half-Life 2");
        assert_eq!(safe_installdir("", "my-game"), "my-game");
        assert_eq!(safe_installdir("???", "???"), "Game");
    }
}
