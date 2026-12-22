//! Finds games that are already downloaded or extracted on disk and brings them
//! back into the installed list, so the library page can pick them up in one click.
//!
//! Signals, the same ones the launcher and the games themselves leave behind:
//! * `steam_appid.txt` / `OnlineFix.ini` / `steam_emu.ini` in a game folder
//! * a real game executable (installers, uninstallers, redistributables and crash
//!   handlers are ignored)
//! * the download manager's listing layout `download_dir/<listing>/<file>` — an
//!   archive, an exe or an extracted folder inside the listing folder
//! * favourites from the account library, used to restore slug, id and the
//!   Persian kind label when a found folder name matches one

use crate::store::{FavItem, InstalledItem};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 3;
const MAX_DIRS: usize = 3000;

const ARCHIVE_EXT: [&str; 5] = ["zip", "rar", "7z", "tar", "gz"];
const BIN_DIRS: [&str; 12] = [
    "bin", "bin64", "binaries", "x64", "x86", "win64", "win32", "system", "system32", "game", "build", "retail",
];
const SKIP_DIRS: [&str; 8] = [
    "$recycle.bin",
    "system volume information",
    "node_modules",
    ".git",
    "windows",
    "program files",
    "program files (x86)",
    "appdata",
];
const HELPER_EXE: [&str; 15] = [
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
const MARKERS: [&str; 3] = ["steam_appid.txt", "onlinefix.ini", "steam_emu.ini"];

pub struct ScanOutcome {
    pub items: Vec<InstalledItem>,
    pub missing: bool,
    pub dirs: usize,
}

/// Scan `root` (recursively, bounded) and return library entries for every game
/// folder or listing folder found. `favs` is the local favourites list from the
/// account library; it only enriches entries, never filters them.
pub fn scan(root: &Path, favs: &[FavItem]) -> ScanOutcome {
    let mut out = ScanOutcome { items: Vec::new(), missing: false, dirs: 0 };
    if root.as_os_str().is_empty() || !root.is_dir() {
        out.missing = true;
        return out;
    }
    let mut budget = MAX_DIRS;
    let mut seen: HashSet<String> = HashSet::new();
    walk(root, root, 0, favs, &mut budget, &mut seen, &mut out.items, &mut out.dirs);
    out
}

#[allow(clippy::too_many_arguments)]
fn walk(
    dir: &Path,
    root: &Path,
    depth: usize,
    favs: &[FavItem],
    budget: &mut usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<InstalledItem>,
    dirs: &mut usize,
) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    *dirs += 1;

    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return false,
    };
    let mut files: Vec<PathBuf> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for ent in rd.flatten() {
        let ft = match ent.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.ends_with(".ritro-part") {
            continue;
        }
        if ft.is_dir() {
            let low = name.to_lowercase();
            if SKIP_DIRS.contains(&low.as_str()) {
                continue;
            }
            subdirs.push(ent.path());
        } else if ft.is_file() {
            files.push(ent.path());
        }
    }

    // ---- signals directly inside this folder ----
    let dir_name = clean_name(&dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    let mut has_marker = false;
    let mut game_exes: Vec<PathBuf> = Vec::new();
    let mut archives: Vec<PathBuf> = Vec::new();
    for f in &files {
        let name = f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if MARKERS.contains(&name.to_lowercase().as_str()) {
            has_marker = true;
            continue;
        }
        let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "exe" {
            let stem = f.file_stem().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
            if !is_helper_exe(&stem) {
                game_exes.push(f.clone());
            }
        } else if ARCHIVE_EXT.contains(&ext.as_str()) {
            archives.push(f.clone());
        }
    }
    sort_exes(&mut game_exes, &dir_name);

    // 1. this folder itself is a game (exe or Steam marker)
    let mut added_loose = false;
    if dir == root {
        // The scanned folder itself: loose exes are registered one by one and the
        // scan still walks its subfolders (the download folder has many listing
        // folders next to each other).
        if has_marker {
            let exe_name = game_exes
                .first()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "steam_appid.txt".to_string());
            let exe_stem = game_exes
                .first()
                .and_then(|p| p.file_stem())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let exe_clean = clean_name(&exe_stem);
            let title = if !exe_clean.is_empty() { exe_clean } else { dir_name.clone() };
            add_item(out, seen, favs, &title, &dir.to_string_lossy().to_string(), &exe_name);
            return true;
        }
        for exe in &game_exes {
            let exe_name = exe
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let stem = clean_name(
                &exe.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
            );
            let title = if stem.is_empty() { dir_name.clone() } else { stem };
            add_item(out, seen, favs, &title, &exe.to_string_lossy().to_string(), &exe_name);
            added_loose = true;
        }
    } else if !game_exes.is_empty() || has_marker {
        let exe_name = game_exes
            .first()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let exe_stem = game_exes
            .first()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let exe_clean = clean_name(&exe_stem);
        let title = if !dir_name.is_empty() {
            dir_name.clone()
        } else {
            exe_clean
        };
        add_item(out, seen, favs, &title, &dir.to_string_lossy().to_string(), &exe_name);
        return true;
    }

    // 2. Steam/Unreal layout: <game>/bin/<game>.exe or <game>/Binaries/Win64/<game>.exe
    if !subdirs.is_empty() {
        let mut bin_hits: Vec<(PathBuf, PathBuf)> = Vec::new();
        for sd in &subdirs {
            let nm = sd.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let is_bin = BIN_DIRS.contains(&nm.as_str()) || (nm.starts_with("bin") && nm.len() <= 6);
            if !is_bin {
                continue;
            }
            if let Some(exe) = bin_exe(sd, 2) {
                bin_hits.push((sd.clone(), exe));
            }
        }
        if bin_hits.len() == 1 {
            let exe = &bin_hits[0].1;
            // At the scanned root only accept this layout when the exe belongs to
            // the folder itself (Hades/bin/Hades.exe), otherwise the root may just
            // be the download folder holding one listing folder named like a bin.
            let exe_n = norm_text(
                &exe.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
            );
            let root_n = norm_text(&dir_name);
            let exe_matches_root = !exe_n.is_empty()
                && !root_n.is_empty()
                && (exe_n == root_n || exe_n.contains(&root_n) || root_n.contains(&exe_n));
            if dir == root && !exe_matches_root {
                bin_hits.clear();
            }
        }
        if bin_hits.len() == 1 {
            let (sd, exe) = &bin_hits[0];
            let rel = match (sd.file_name(), exe.strip_prefix(sd).ok()) {
                (Some(sdn), Some(inner)) => format!(
                    "{}/{}",
                    sdn.to_string_lossy(),
                    inner.to_string_lossy().replace('\\', "/")
                ),
                _ => exe
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
            };
            let title = if !dir_name.is_empty() {
                dir_name.clone()
            } else {
                clean_name(
                    &exe.file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default(),
                )
            };
            add_item(out, seen, favs, &title, &dir.to_string_lossy().to_string(), &rel);
            return true;
        }
    }

    // 3. recurse into subfolders
    let mut added_in_children = false;
    if depth < MAX_DEPTH {
        for sd in &subdirs {
            if walk(sd, root, depth + 1, favs, budget, seen, out, dirs) {
                added_in_children = true;
            }
            if *budget == 0 {
                break;
            }
        }
    }
    if added_in_children || added_loose {
        return true;
    }

    // 4. download manager listing folder: download_dir/<listing>/<archive>
    if depth <= 1 && !archives.is_empty() {
        let want = norm_text(&dir_name);
        let pick = archives
            .iter()
            .find(|a| {
                let stem = a.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let n = norm_text(&stem);
                !n.is_empty() && (n == want || n.contains(&want) || want.contains(&n))
            })
            .or_else(|| archives.first());
        if let Some(arc) = pick {
            let file_name = arc.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let stem = arc.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let title = if dir == root {
                let t = clean_name(&stem);
                if t.is_empty() { dir_name.clone() } else { t }
            } else if !dir_name.is_empty() {
                dir_name.clone()
            } else {
                clean_name(&stem)
            };
            add_item(out, seen, favs, &title, &arc.to_string_lossy().to_string(), &file_name);
            return true;
        }
    }

    false
}

fn add_item(
    out: &mut Vec<InstalledItem>,
    seen: &mut HashSet<String>,
    favs: &[FavItem],
    title: &str,
    path: &str,
    file: &str,
) {
    let title = title.trim();
    if title.is_empty() || path.trim().is_empty() {
        return;
    }
    let norm_path_key = norm_path(path);
    if norm_path_key.is_empty() || !seen.insert(norm_path_key) {
        return;
    }

    // Release info from the folder/file names: base title, version and crack.
    let mut base = String::new();
    let mut version = String::new();
    let mut crack = String::new();
    let (b, v, c) = parse_release(title);
    if !b.is_empty() {
        base = b;
    }
    if !v.is_empty() {
        version = v;
    }
    if !c.is_empty() {
        crack = c;
    }
    if let Some(stem) = Path::new(file).file_stem().and_then(|s| s.to_str()) {
        let (b2, v2, c2) = parse_release(stem);
        if base.is_empty() && !b2.is_empty() {
            base = b2;
        }
        if version.is_empty() {
            version = v2;
        }
        if crack.is_empty() {
            crack = c2;
        }
    }
    if base.is_empty() || version.is_empty() || crack.is_empty() {
        // Nearest ancestor first: a version/crack folder like "Game v1.0-RUNE"
        // inside the listing folder names the edition, its parent is the game.
        let comps: Vec<_> = Path::new(path).components().collect();
        for (idx, comp) in comps.iter().rev().enumerate() {
            let s = match *comp {
                std::path::Component::Normal(s) => s,
                _ => continue,
            };
            let mut raw = s.to_string_lossy().to_string();
            if idx == 0 {
                let lower = raw.to_lowercase();
                let is_fileish = ["exe", "zip", "rar", "7z", "tar", "gz"]
                    .iter()
                    .any(|e| lower.ends_with(&format!(".{}", e)));
                if is_fileish {
                    if let Some(stem) = Path::new(&raw).file_stem().and_then(|x| x.to_str()) {
                        raw = stem.to_string();
                    }
                }
            }
            let (b3, v3, c3) = parse_release(&raw);
            if base.is_empty() && !b3.is_empty() {
                base = b3;
            }
            if version.is_empty() {
                version = v3;
            }
            if crack.is_empty() {
                crack = c3;
            }
            if !base.is_empty() && !version.is_empty() && !crack.is_empty() {
                break;
            }
        }
    }
    if base.is_empty() {
        base = title.to_string();
    }

    let fav = find_fav(favs, &base, path);
    let (id, slug, final_title, kind_label) = match fav {
        Some(f) => (f.id, f.slug.clone(), f.title.clone(), f.kind_label.clone()),
        None => (0, slugify(&base, path), base.clone(), "بازی".to_string()),
    };
    out.push(InstalledItem {
        id,
        slug,
        title: final_title,
        kind_label,
        path: path.to_string(),
        file: file.to_string(),
        version,
        crack,
        kind: String::new(),
        backup: String::new(),
        steam_appid: 0,
    });
}

fn find_fav<'a>(favs: &'a [FavItem], title: &str, path: &str) -> Option<&'a FavItem> {
    let nt = norm_text(title);
    for f in favs {
        let ft = norm_text(&f.title);
        if ft.is_empty() || nt.is_empty() {
            continue;
        }
        if ft == nt {
            return Some(f);
        }
        if ft.chars().count() >= 4 && (nt.contains(&ft) || ft.contains(&nt)) {
            return Some(f);
        }
    }
    // fall back to matching a folder/file name along the path (listing folder)
    let parts: Vec<String> = Path::new(path)
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(norm_text(&s.to_string_lossy())),
            _ => None,
        })
        .filter(|s| !s.is_empty())
        .collect();
    for f in favs {
        let ft = norm_text(&f.title);
        if !ft.is_empty() && parts.iter().any(|p| p == &ft) {
            return Some(f);
        }
    }
    None
}

/// True when `found` is already covered by the installed list: same path or one
/// path inside the other. Editions of the same game (different version/crack
/// folders) are separate entries and are not merged.
pub fn already_installed(existing: &[InstalledItem], found: &InstalledItem) -> bool {
    let f = norm_path(&found.path);
    for e in existing {
        let ep = norm_path(&e.path);
        if ep.is_empty() {
            continue;
        }
        if f == ep {
            return true;
        }
        if f.starts_with(&format!("{}/", ep)) || ep.starts_with(&format!("{}/", f)) {
            return true;
        }
    }
    false
}

fn is_helper_exe(stem: &str) -> bool {
    let l = stem.to_lowercase();
    HELPER_EXE.iter().any(|h| l == *h || l.starts_with(h) || l.contains(h))
}

fn sort_exes(exes: &mut [PathBuf], dir_name: &str) {
    let want = norm_text(dir_name);
    exes.sort_by_key(|p| {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let n = norm_text(&stem);
        let exact = if !want.is_empty() && n == want { 0 } else { 1 };
        (exact, stem.len())
    });
}

/// First real game exe directly inside `dir`.
fn first_game_exe(dir: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    let mut exes: Vec<PathBuf> = Vec::new();
    for ent in rd.flatten() {
        if !ent.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = ent.path();
        if path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() != Some("exe") {
            continue;
        }
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if !is_helper_exe(&stem) {
            exes.push(path);
        }
    }
    if exes.is_empty() {
        return None;
    }
    let want = norm_text(&dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    exes.sort_by_key(|p| {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let n = norm_text(&stem);
        let exact = if !want.is_empty() && n == want { 0 } else { 1 };
        (exact, stem.len())
    });
    exes.into_iter().next()
}

/// Game exe inside a bin folder, up to `depth` levels down (Binaries/Win64/...).
fn bin_exe(sub: &Path, depth: usize) -> Option<PathBuf> {
    if let Some(p) = first_game_exe(sub) {
        return Some(p);
    }
    if depth == 0 {
        return None;
    }
    let rd = fs::read_dir(sub).ok()?;
    for ent in rd.flatten() {
        if !ent.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if let Some(p) = bin_exe(&ent.path(), depth - 1) {
            return Some(p);
        }
    }
    None
}

fn clean_name(s: &str) -> String {
    let replaced: String = s
        .chars()
        .map(|c| if c == '_' { ' ' } else { c })
        .collect();
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lowercase, drop punctuation and ZWNJ, unify Arabic yeh/kaf, keep letters/digits.
pub fn norm_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c == '\u{200c}' || c == '\u{200d}' || c == '\u{200f}' || c == '\u{200e}' {
            continue;
        }
        let c = match c {
            'ي' => 'ی',
            'ك' => 'ک',
            'ة' => 'ه',
            _ => c,
        };
        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

fn norm_path(p: &str) -> String {
    let mut s: String = p.trim().replace('\\', "/");
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    while s.ends_with('/') && s.len() > 1 {
        s.pop();
    }
    let s = s.to_lowercase();
    let trimmed = s.trim_end_matches('/').to_string();
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        trimmed
    } else {
        trimmed.trim_end_matches('/').to_string()
    }
}

fn slugify(title: &str, path: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if (c.is_whitespace() || c == '-' || c == '_' || c == '.') && !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_matches('-').to_string();
    if !s.is_empty() {
        return s;
    }
    let mut h: u64 = 1469598103934665603;
    for b in path.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    format!("local-{:x}", h & 0xff_ffff)
}

// --- release name parsing ---------------------------------------------------------
//
// Folder and file names of downloaded games usually carry the release info:
// "Game v1.2.3-RUNE", "Game [CODEX] v1.0", "Game Update 5-ElAmigos",
// "بازی نسخه ۱.۰". parse_release splits that into (base title, version, crack)
// so each version/crack copy stays its own edition entry in the library.

const CRACKS: [(&str, &str); 33] = [
    ("r.g. mechanics", "R.G. Mechanics"),
    ("r.g.mechanics", "R.G. Mechanics"),
    ("rg mechanics", "R.G. Mechanics"),
    ("codex", "CODEX"),
    ("rune", "RUNE"),
    ("plaza", "PLAZA"),
    ("skidrow", "SKIDROW"),
    ("reloaded", "RELOADED"),
    ("cpy", "CPY"),
    ("hoodlum", "HOODLUM"),
    ("empress", "EMPRESS"),
    ("flt", "FLT"),
    ("razor1911", "Razor1911"),
    ("tinyiso", "TiNYiSO"),
    ("goldberg", "Goldberg"),
    ("online-fix", "OnlineFix"),
    ("onlinefix", "OnlineFix"),
    ("elamigos", "ElAmigos"),
    ("fitgirl", "FitGirl"),
    ("dodi", "DODI"),
    ("xatab", "xatab"),
    ("darksiders", "DARKSiDERS"),
    ("tenoke", "TENOKE"),
    ("venom", "VENOM"),
    ("prophet", "PROPHET"),
    ("steampunks", "STEAMPUNKS"),
    ("z10yded", "Z10YDED"),
    ("masquerade", "MASQUERADE"),
    ("gog", "GOG"),
    ("kaoskrew", "KaOsKrew"),
    ("corepack", "CorePack"),
    ("mrdj", "MrDJ"),
    ("p2p", "P2P"),
];

pub fn parse_release(name: &str) -> (String, String, String) {
    let name = name.trim();
    if name.is_empty() {
        return (String::new(), String::new(), String::new());
    }
    let low: String = name.chars().map(|c| c.to_ascii_lowercase()).collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut version = String::new();
    if let Some((s, e)) = find_version(&low) {
        if s < e && e <= name.len() && name.is_char_boundary(s) && name.is_char_boundary(e) {
            version = name[s..e].trim().to_string();
            ranges.push((s, e));
        }
    }
    let mut crack = String::new();
    if let Some((s, e, label)) = find_crack(&low) {
        crack = label;
        if s < e && e <= name.len() && name.is_char_boundary(s) && name.is_char_boundary(e) {
            ranges.push((s, e));
        }
    }
    let base = build_base(name, &ranges);
    (base, version, crack)
}

fn boundary_ok(s: &str, start: usize, end: usize) -> bool {
    let before = s[..start].chars().next_back();
    let after = s[end..].chars().next();
    !before.map(|c| c.is_alphanumeric()).unwrap_or(false)
        && !after.map(|c| c.is_alphanumeric()).unwrap_or(false)
}

fn is_digit_char(c: char) -> bool {
    c.is_ascii_digit() || ('\u{06F0}'..='\u{06F9}').contains(&c) || ('\u{0660}'..='\u{0669}').contains(&c)
}

fn skip_spaces(s: &str, mut i: usize) -> usize {
    while i < s.len() {
        let c = match s[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        if c.is_whitespace() {
            i += c.len_utf8();
        } else {
            break;
        }
    }
    i
}

fn skip_seps(s: &str, i: usize) -> usize {
    let mut i = skip_spaces(s, i);
    if let Some(c) = s[i..].chars().next() {
        if matches!(c, ':' | '-' | '_' | '=' | '.' | ',' | '\u{060C}') {
            i += c.len_utf8();
            i = skip_spaces(s, i);
        }
    }
    i
}

fn take_version_number(s: &str, start: usize) -> Option<usize> {
    let mut i = start;
    let mut last_digit_end: Option<usize> = None;
    let mut prev_digit = false;
    while i < s.len() {
        let c = match s[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        if is_digit_char(c) {
            i += c.len_utf8();
            last_digit_end = Some(i);
            prev_digit = true;
        } else if (c == '.' || c == '\u{066B}' || c == ',') && prev_digit {
            let j = i + c.len_utf8();
            let next = s[j..].chars().next();
            if next.map(is_digit_char).unwrap_or(false) {
                i = j;
                prev_digit = false;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if prev_digit {
        last_digit_end
    } else {
        None
    }
}

fn find_version(low: &str) -> Option<(usize, usize)> {
    for kw in ["نسخه", "آپدیت", "update", "version", "build", "ver"] {
        let mut from = 0usize;
        while from <= low.len() {
            let rel = match low[from..].find(kw) {
                Some(r) => r,
                None => break,
            };
            let pos = from + rel;
            let end_kw = pos + kw.len();
            if kw.is_ascii() && !boundary_ok(low, pos, end_kw) {
                from = end_kw;
                continue;
            }
            let after = skip_seps(low, end_kw);
            if let Some(e) = take_version_number(low, after) {
                return Some((pos, e));
            }
            from = end_kw;
        }
    }
    // v1.2.3 / v.1.2 / v 1.2
    for (i, c) in low.char_indices() {
        if c != 'v' {
            continue;
        }
        if i > 0 {
            if let Some(prev) = low[..i].chars().next_back() {
                if prev.is_alphanumeric() {
                    continue;
                }
            }
        }
        let mut s = i + 1;
        if let Some(n) = low[s..].chars().next() {
            if n == '.' || n.is_whitespace() {
                s += n.len_utf8();
            }
        }
        if let Some(e) = take_version_number(low, s) {
            let after = low[e..].chars().next();
            if !after.map(|c| c.is_alphanumeric()).unwrap_or(false) {
                return Some((i, e));
            }
        }
    }
    find_bare_dotted(low)
}

fn find_bare_dotted(low: &str) -> Option<(usize, usize)> {
    let chars: Vec<(usize, char)> = low.char_indices().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let (start, c) = chars[i];
        if !c.is_ascii_digit() {
            i += 1;
            continue;
        }
        if i > 0 && chars[i - 1].1.is_alphanumeric() {
            i += 1;
            while i < chars.len() && (chars[i].1.is_alphanumeric() || chars[i].1 == '.') {
                i += 1;
            }
            continue;
        }
        let mut j = i;
        while j < chars.len() && chars[j].1.is_ascii_digit() {
            j += 1;
        }
        let mut dots = 0usize;
        let mut end_byte = chars[j - 1].0 + chars[j - 1].1.len_utf8();
        while j + 1 < chars.len()
            && (chars[j].1 == '.' || chars[j].1 == '\u{066B}')
            && chars[j + 1].1.is_ascii_digit()
        {
            dots += 1;
            j += 1;
            while j < chars.len() && chars[j].1.is_ascii_digit() {
                j += 1;
            }
            end_byte = chars[j - 1].0 + chars[j - 1].1.len_utf8();
        }
        if dots >= 1 {
            return Some((start, end_byte));
        }
        i = j.max(i + 1);
    }
    None
}

fn find_crack(low: &str) -> Option<(usize, usize, String)> {
    let mut best: Option<(usize, usize, String, usize)> = None;
    for (key, label) in CRACKS {
        let mut from = 0usize;
        while from <= low.len() {
            let rel = match low[from..].find(key) {
                Some(r) => r,
                None => break,
            };
            let pos = from + rel;
            let end = pos + key.len();
            // A name that is only the crack word is probably the game title itself.
            if pos == 0 && end == low.len() {
                from = end;
                continue;
            }
            if boundary_ok(low, pos, end) {
                let better = match &best {
                    None => true,
                    Some(b) => key.len() > b.3,
                };
                if better {
                    best = Some((pos, end, label.to_string(), key.len()));
                }
                break;
            }
            from = end;
        }
    }
    best.map(|(s, e, l, _)| (s, e, l))
}

fn build_base(name: &str, ranges: &[(usize, usize)]) -> String {
    let mut sorted: Vec<(usize, usize)> = ranges.to_vec();
    sorted.sort();
    let mut buf = String::new();
    let mut last = 0usize;
    for (s, e) in sorted {
        if s < last || e > name.len() || s > e {
            continue;
        }
        if !name.is_char_boundary(s) || !name.is_char_boundary(e) {
            continue;
        }
        buf.push_str(&name[last..s]);
        buf.push(' ');
        last = e;
    }
    if last <= name.len() {
        buf.push_str(&name[last..]);
    }
    let noisy = ["repack", "ریپک", "complete", "unlocked", "preinstalled", "x64", "x86"];
    let mut parts: Vec<String> = Vec::new();
    for raw in buf.split_whitespace() {
        let p = raw.trim_matches(|c: char| {
            matches!(
                c,
                '-' | '_' | '.' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | ',' | '+' | '~' | '!' | '&' | '#' | '\u{061B}' | '\u{060C}'
            )
        });
        if p.is_empty() {
            continue;
        }
        parts.push(p.to_string());
    }
    while !parts.is_empty() {
        let drop_it = noisy.contains(&parts.last().unwrap().to_lowercase().as_str());
        if drop_it {
            parts.pop();
        } else {
            break;
        }
    }
    parts.join(" ")
}

/// Grouping key for the library's versions section: editions of the same game
/// share it regardless of trailing version/crack text.
pub fn group_key(title: &str) -> String {
    let k = norm_text(title);
    if k.is_empty() {
        title.trim().to_lowercase()
    } else {
        k
    }
}
