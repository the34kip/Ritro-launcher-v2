//! One-click install helpers (release 115+).
//!
//! * picks the smallest edition / part set of a listing so the download uses the least space
//! * skips duplicate parts (same URL twice)
//! * extracts the downloaded archives with the listing's password
//! * applies a crack folder when the archive ships one (game installs)
//! * installs mods / فارسی‌سازها into a game folder with a backup of every overwritten file
//!   and can restore that backup later
//! * names the external mod sources (Nexus Mods, ModDB, ModdingWay, ...) shown beside parts

use crate::api::{Detail, Part};
use crate::download;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Parse labels like "2.5 GB", "450 MB", "900 KB" into bytes.
pub fn parse_size_label(label: &str) -> Option<u64> {
    let text = label.trim().replace(',', ".");
    if text.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let mut num = String::new();
    let mut unit = String::new();
    let mut seen_digit = false;
    for ch in lower.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            if !unit.is_empty() {
                break;
            }
            num.push(ch);
            seen_digit = true;
        } else if seen_digit && ch.is_alphabetic() {
            unit.push(ch);
            if unit.len() >= 2 {
                break;
            }
        }
    }
    let value: f64 = num.parse().ok()?;
    let mult: f64 = if unit.starts_with('t') {
        1024.0 * 1024.0 * 1024.0 * 1024.0
    } else if unit.starts_with('g') {
        1024.0 * 1024.0 * 1024.0
    } else if unit.starts_with('m') {
        1024.0 * 1024.0
    } else if unit.starts_with('k') {
        1024.0
    } else {
        1.0
    };
    Some((value * mult) as u64)
}

#[derive(Clone)]
pub struct Choice {
    pub edition_id: Option<i64>,
    pub label: String,
    /// (part number 1-based inside the group, part data)
    pub parts: Vec<(u32, Part)>,
    pub size_bytes: Option<u64>,
}

fn dedupe_parts(parts: &[Part]) -> Vec<(u32, Part)> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<(u32, Part)> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let url = p.url.trim().to_string();
        let usable = p.hosted || !url.is_empty();
        if !usable {
            continue;
        }
        if !url.is_empty() {
            let key = format!("{}|{}", url, p.hosted);
            if !seen.insert(key) {
                continue;
            }
        }
        out.push((i as u32 + 1, p.clone()));
    }
    out
}

pub fn choices(detail: &Detail) -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    if !detail.parts.is_empty() {
        let parts = dedupe_parts(&detail.parts);
        if !parts.is_empty() {
            out.push(Choice {
                edition_id: None,
                label: "فایل‌های اصلی".to_string(),
                parts,
                size_bytes: parse_size_label(&detail.size_label),
            });
        }
    }
    for ed in &detail.editions {
        if ed.parts.is_empty() {
            continue;
        }
        let parts = dedupe_parts(&ed.parts);
        if parts.is_empty() {
            continue;
        }
        let label = if ed.title.trim().is_empty() {
            if ed.kind == "dlc" {
                "DLC".to_string()
            } else {
                "نسخه".to_string()
            }
        } else {
            ed.title.clone()
        };
        let size = parse_size_label(&ed.size_label).or_else(|| parse_size_label(&detail.size_label));
        out.push(Choice {
            edition_id: Some(ed.id),
            label,
            parts,
            size_bytes: size,
        });
    }
    out
}

/// The smallest choice for this listing: smallest known size first, then fewest parts,
/// then duplicate URLs dropped. Returns the mode's parts only.
pub fn least_size(detail: &Detail) -> Option<Choice> {
    let mut list = choices(detail);
    list.retain(|c| !c.parts.is_empty());
    list.sort_by(|a, b| {
        let sa = a.size_bytes.unwrap_or(u64::MAX);
        let sb = b.size_bytes.unwrap_or(u64::MAX);
        sa.cmp(&sb)
            .then(a.parts.len().cmp(&b.parts.len()))
            .then(a.edition_id.unwrap_or(0).cmp(&b.edition_id.unwrap_or(0)))
    });
    list.into_iter().next()
}

/// A short file-host name for an external link (mod managers and mirrors).
pub fn source_name(url: &str) -> &'static str {
    let lower = url.to_lowercase();
    if lower.contains("nexusmods.com") {
        "Nexus Mods"
    } else if lower.contains("moddb.com") {
        "ModDB"
    } else if lower.contains("moddingway.com") {
        "ModdingWay"
    } else if lower.contains("gamebanana.com") {
        "GameBanana"
    } else if lower.contains("github.com") || lower.contains("githubusercontent.com") {
        "GitHub"
    } else if lower.contains("google.com") || lower.contains("drive.google.com") {
        "Google Drive"
    } else if lower.contains("mega.nz") {
        "MEGA"
    } else if lower.contains("mediafire.com") {
        "MediaFire"
    } else if lower.contains("telegram") || lower.contains("t.me") {
        "Telegram"
    } else if lower.contains("steamcommunity.com") {
        "Steam"
    } else {
        "لینک خارجی"
    }
}

/// True for the first volume of an archive (the file a tool should open).
pub fn is_main_archive(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.ends_with(".ritro-part") {
        return false;
    }
    let ext = lower.rsplit('.').next().unwrap_or("");
    let ok_ext = matches!(ext, "zip" | "rar" | "7z" | "001" | "tar" | "gz" | "xz" | "bz2");
    if !ok_ext {
        return false;
    }
    // .partNN.rar / .partNN.zip: only part 1 is the archive entry point.
    if let Some(idx) = lower.rfind(".part") {
        let rest = &lower[idx + 5..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u32>() {
            if n > 1 {
                return false;
            }
        }
    }
    true
}

/// Extract every main archive in `staging` into `dest` (password optional), then remove
/// the archives that were unpacked to save disk space. When staging has no archive at all
/// (loose files) they are copied over as they are.
pub fn extract_staging(staging: &Path, dest: &Path, password: &str) -> Result<usize, String> {
    fs::create_dir_all(dest).map_err(|e| format!("ساخت پوشه مقصد ممکن نشد: {}", e))?;
    let rd = fs::read_dir(staging).map_err(|e| format!("پوشه دانلود موقت خوانده نشد: {}", e))?;
    let mut names: Vec<String> = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if ent.path().is_file() && !name.ends_with(".ritro-part") && !name.starts_with('.') {
            names.push(name);
        }
    }
    names.sort();
    let mains: Vec<String> = names.iter().filter(|n| is_main_archive(n)).cloned().collect();
    if mains.is_empty() {
        let mut copied = 0usize;
        for name in &names {
            let src = staging.join(name);
            let out = dest.join(name);
            if fs::copy(&src, &out).is_ok() {
                copied += 1;
                let _ = fs::remove_file(&src);
            }
        }
        if copied == 0 {
            return Err("فایل قابل نصبی در پوشه دانلود پیدا نشد.".to_string());
        }
        return Ok(copied);
    }
    let mut ok_count = 0usize;
    let mut last_err = String::new();
    for name in &mains {
        let archive = staging.join(name);
        match download::extract_archive_pw(&archive, dest, password) {
            Ok(_) => {
                ok_count += 1;
                let _ = fs::remove_file(&archive);
            }
            Err(e) => last_err = e,
        }
    }
    // Remove the consumed volume files (.r00 / .z01 / .part2...) after a good extract.
    if ok_count > 0 {
        for name in &names {
            if !mains.contains(name) {
                let low = name.to_lowercase();
                if low.ends_with(".r00")
                    || low.ends_with(".r01")
                    || low.ends_with(".z01")
                    || low.contains(".part")
                    || low.ends_with(".002")
                    || low.ends_with(".003")
                {
                    let _ = fs::remove_file(staging.join(name));
                }
            }
        }
        return Ok(ok_count);
    }
    Err(if last_err.is_empty() {
        "استخراج فایل‌ها انجام نشد.".to_string()
    } else {
        last_err
    })
}

const CRACK_DIRS: [&str; 11] = [
    "crack",
    "crack only",
    "cracked",
    "nodvd",
    "codex",
    "rune",
    "goldberg",
    "onlinefix",
    "online-fix",
    "elmigos",
    "steam emu",
];

fn find_crack_dir(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth > 3 || !dir.is_dir() {
        return None;
    }
    let rd = fs::read_dir(dir).ok()?;
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for ent in rd.flatten() {
        let ft = match ent.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if !ft.is_dir() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        let low = name.trim().to_lowercase();
        if CRACK_DIRS.contains(&low.as_str()) {
            return Some(ent.path());
        }
        subdirs.push(ent.path());
    }
    for sub in subdirs {
        if let Some(found) = find_crack_dir(&sub, depth + 1) {
            return Some(found);
        }
    }
    None
}

fn copy_tree(src: &Path, dst: &Path) -> Result<usize, String> {
    let mut count = 0usize;
    fs::create_dir_all(dst).map_err(|e| format!("ساخت پوشه {}: {}", dst.display(), e))?;
    let rd = fs::read_dir(src).map_err(|e| format!("خواندن پوشه {}: {}", src.display(), e))?;
    for ent in rd.flatten() {
        let path = ent.path();
        let out = dst.join(ent.file_name());
        let ft = match ent.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_dir() {
            count += copy_tree(&path, &out)?;
        } else if ft.is_file() {
            if let Some(parent) = out.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::copy(&path, &out).map_err(|e| format!("کپی {}: {}", path.display(), e))?;
            count += 1;
        }
    }
    Ok(count)
}

/// Copy a crack folder's files over the game root when the archive has one.
pub fn apply_crack(root: &Path) -> usize {
    let crack = match find_crack_dir(root, 0) {
        Some(p) => p,
        None => return 0,
    };
    match copy_tree(&crack, root) {
        Ok(n) => n,
        Err(_) => 0,
    }
}

fn collect_rel_files(root: &Path, cur: &Path, out: &mut Vec<PathBuf>) {
    let rd = match fs::read_dir(cur) {
        Ok(r) => r,
        Err(_) => return,
    };
    for ent in rd.flatten() {
        let path = ent.path();
        let ft = match ent.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_dir() {
            collect_rel_files(root, &path, out);
        } else if ft.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_path_buf());
            }
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct BackupManifest {
    pub target: String,
    pub backup_dir: String,
    pub overwritten: Vec<String>,
    pub added: Vec<String>,
}

/// Install extracted mod / فارسی‌ساز files into `target` (a game folder), saving every
/// file it overwrites into `backup_dir` first and recording new files so a restore can
/// put the game back the way it was.
pub fn install_mod_with_backup(
    extracted: &Path,
    target: &Path,
    backup_dir: &Path,
    slug: &str,
) -> Result<BackupManifest, String> {
    if !extracted.is_dir() {
        return Err("پوشه استخراج‌شده پیدا نشد.".to_string());
    }
    fs::create_dir_all(target).map_err(|e| format!("ساخت پوشه بازی ممکن نشد: {}", e))?;
    let mut files: Vec<PathBuf> = Vec::new();
    collect_rel_files(extracted, extracted, &mut files);
    if files.is_empty() {
        return Err("فایلی برای نصب در آرشیو نبود.".to_string());
    }
    // When the archive wrapped everything in one top-level folder that already exists in
    // the game folder, merge inside it instead of nesting a second copy.
    let mut root = extracted.to_path_buf();
    if !files.is_empty() {
        let top_key = files[0]
            .components()
            .next()
            .map(|c| c.as_os_str().to_os_string());
        let all_under_top = files.iter().all(|f| {
            f.components()
                .next()
                .map(|c| c.as_os_str().to_os_string())
                == top_key
        });
        if all_under_top {
            if let Some(top_os) = top_key {
                let candidate = extracted.join(&top_os);
                let in_target = target.join(&top_os);
                if candidate.is_dir() && in_target.is_dir() {
                    root = candidate;
                }
            }
        }
    }
    let mut rels: Vec<PathBuf> = Vec::new();
    collect_rel_files(&root, &root, &mut rels);

    if backup_dir.exists() {
        let _ = fs::remove_dir_all(backup_dir);
    }
    fs::create_dir_all(backup_dir).map_err(|e| format!("ساخت پوشه پشتیبان ممکن نشد: {}", e))?;

    let mut manifest = BackupManifest {
        target: target.to_string_lossy().to_string(),
        backup_dir: backup_dir.to_string_lossy().to_string(),
        overwritten: Vec::new(),
        added: Vec::new(),
    };
    for rel in &rels {
        let src = root.join(rel);
        let dst = target.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("ساخت پوشه مقصد: {}", e))?;
        }
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        if dst.exists() {
            let bak = backup_dir.join(rel);
            if let Some(parent) = bak.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::copy(&dst, &bak).map_err(|e| format!("پشتیبان‌گیری {}: {}", rel_s, e))?;
            manifest.overwritten.push(rel_s.clone());
        } else {
            manifest.added.push(rel_s.clone());
        }
        fs::copy(&src, &dst).map_err(|e| format!("نصب {}: {}", rel_s, e))?;
    }
    let manifest_path = backup_dir.join("manifest.json");
    if let Ok(text) = serde_json::to_string_pretty(&manifest) {
        let _ = fs::write(&manifest_path, text);
    }
    let _ = slug;
    Ok(manifest)
}

/// Put back everything the mod replaced and delete the files it added.
pub fn restore_backup(backup_dir: &Path) -> Result<String, String> {
    let manifest_path = backup_dir.join("manifest.json");
    let text = fs::read_to_string(&manifest_path).map_err(|e| format!("فایل پشتیبان خوانده نشد: {}", e))?;
    let manifest: BackupManifest =
        serde_json::from_str(&text).map_err(|e| format!("فایل پشتیبان معتبر نیست: {}", e))?;
    let target = PathBuf::from(&manifest.target);
    let mut restored = 0usize;
    for rel in &manifest.overwritten {
        let bak = backup_dir.join(rel);
        let dst = target.join(rel);
        if bak.is_file() {
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::copy(&bak, &dst).map_err(|e| format!("بازگردانی {}: {}", rel, e))?;
            restored += 1;
        }
    }
    let mut removed = 0usize;
    for rel in &manifest.added {
        let dst = target.join(rel);
        if dst.is_file() && fs::remove_file(&dst).is_ok() {
            removed += 1;
        }
    }
    Ok(format!("پشتیبان بازیابی شد: {} فایل برگشت، {} فایل حذف شد.", restored, removed))
}
