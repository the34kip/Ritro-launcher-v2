//! In-launcher download manager: streaming to disk, resume via HTTP Range, pause/cancel,
//! disk-space check, zip extraction and external archive tools.
//!
//! Workers run on plain std threads and report through the shared `DlStatus`; the UI
//! polls it every frame and workers call the repaint closure to wake egui.

use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Spec {
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub part: u32,
    #[serde(default)]
    pub edition_id: Option<i64>,
    #[serde(default)]
    pub cookie: String,
    #[serde(default)]
    pub token: String,
    /// Set for external source-site links that need no site request.
    #[serde(default)]
    pub direct_url: Option<String>,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub dest_dir: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind_label: String,
    #[serde(default)]
    pub listing_id: i64,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub extract: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DlState {
    Queued,
    Running,
    Paused,
    Extracting,
    Done,
    Failed,
    Cancelled,
}

#[derive(Default)]
pub struct Flags {
    pub paused: AtomicBool,
    pub cancelled: AtomicBool,
    pub active: AtomicBool,
}

#[derive(Clone)]
pub struct DlStatus {
    pub state: DlState,
    pub done: u64,
    pub total: u64,
    pub speed: f32,
    pub error: String,
    pub message: String,
    pub file_name: String,
    pub dest_file: String,
}

impl Default for DlStatus {
    fn default() -> Self {
        DlStatus {
            state: DlState::Queued,
            done: 0,
            total: 0,
            speed: 0.0,
            error: String::new(),
            message: String::new(),
            file_name: String::new(),
            dest_file: String::new(),
        }
    }
}

#[derive(Clone)]
pub struct DlEntry {
    pub key: u64,
    pub title: String,
    pub slug: String,
    pub listing_id: i64,
    pub kind_label: String,
    pub cover: String,
    pub spec: Spec,
    pub flags: Arc<Flags>,
    pub status: Arc<Mutex<DlStatus>>,
}

impl DlEntry {
    pub fn new(key: u64, spec: Spec) -> DlEntry {
        let title = spec.title.clone();
        let slug = spec.slug.clone();
        let listing_id = spec.listing_id;
        let kind_label = spec.kind_label.clone();
        let cover = spec.cover.clone();
        let mut st = DlStatus::default();
        st.file_name = spec.file_name.clone();
        if !spec.dest_dir.is_empty() && !spec.file_name.is_empty() {
            st.done = fs::metadata(part_path_for(Path::new(&spec.dest_dir), &spec.file_name))
                .map(|m| m.len())
                .unwrap_or(0);
        }
        if st.done > 0 {
            st.state = DlState::Paused;
        }
        DlEntry {
            key,
            title,
            slug,
            listing_id,
            kind_label,
            cover,
            spec,
            flags: Arc::new(Flags::default()),
            status: Arc::new(Mutex::new(st)),
        }
    }
}

pub fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = trimmed.trim_matches('.').trim().to_string();
    if trimmed.is_empty() {
        "download".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

pub fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn part_path_for(dir: &Path, file_name: &str) -> PathBuf {
    dir.join(format!("{}.ritro-part", file_name))
}

fn apply_auth(rb: reqwest::blocking::RequestBuilder, spec: &Spec) -> reqwest::blocking::RequestBuilder {
    if !spec.cookie.is_empty() {
        rb.header(reqwest::header::COOKIE, &spec.cookie)
    } else if !spec.token.is_empty() {
        rb.header(reqwest::header::AUTHORIZATION, format!("Bearer {}", spec.token))
    } else {
        rb
    }
}

struct Resolved {
    url: String,
    filename: String,
}

fn resolve(spec: &Spec) -> Result<Resolved, String> {
    if let Some(u) = &spec.direct_url {
        if !u.trim().is_empty() {
            return Ok(Resolved { url: u.trim().to_string(), filename: spec.file_name.clone() });
        }
    }
    if spec.slug.trim().is_empty() {
        return Err("لینک دانلود این بخش در دسترس نیست.".to_string());
    }
    let url = format!(
        "{}/api/downloads/{}/request",
        spec.base.trim().trim_end_matches('/'),
        spec.slug.trim_matches('/')
    );
    let body = serde_json::json!({ "part": spec.part, "edition_id": spec.edition_id });
    let rb = apply_auth(crate::api::download_http().post(&url).json(&body), spec);
    let resp = rb.send().map_err(|e| format!("اتصال به سرور برقرار نشد: {}", e))?;
    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    let val: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
    if !status.is_success() {
        let detail = val.get("detail").and_then(|d| d.as_str()).unwrap_or("").to_string();
        let msg = if detail.is_empty() {
            format!("درخواست دانلود رد شد ({})", status.as_u16())
        } else {
            detail
        };
        return Err(msg);
    }
    let ready = val.get("ready").and_then(|v| v.as_bool()).unwrap_or(false);
    if !ready {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("فایل هنوز روی سرور آماده نیست.")
            .to_string();
        return Err(msg);
    }
    let raw_url = val.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if raw_url.is_empty() {
        return Err("لینک دانلود از سرور دریافت نشد.".to_string());
    }
    let url = crate::api::abs_url(&spec.base, &raw_url);
    let filename = val.get("filename").and_then(|v| v.as_str()).unwrap_or("").to_string();
    Ok(Resolved { url, filename })
}

fn set_state(status: &Arc<Mutex<DlStatus>>, state: DlState, repaint: &Repaint) {
    if let Ok(mut st) = status.lock() {
        st.state = state;
        if state != DlState::Running {
            st.speed = 0.0;
        }
    }
    repaint();
}

fn fail(status: &Arc<Mutex<DlStatus>>, message: &str, repaint: &Repaint) {
    if let Ok(mut st) = status.lock() {
        st.state = DlState::Failed;
        st.speed = 0.0;
        st.error = message.to_string();
    }
    repaint();
}

/// Start (or resume) a download on its own thread.
pub fn spawn(entry: DlEntry, repaint: Repaint) {
    {
        if let Ok(mut st) = entry.status.lock() {
            if st.state == DlState::Running || st.state == DlState::Extracting {
                return;
            }
            st.state = DlState::Queued;
            st.error.clear();
            st.message.clear();
        }
    }
    entry.flags.cancelled.store(false, Ordering::SeqCst);
    entry.flags.paused.store(false, Ordering::SeqCst);
    if entry.flags.active.swap(true, Ordering::SeqCst) {
        return;
    }
    repaint();
    let e = entry.clone();
    let rp = repaint.clone();
    std::thread::spawn(move || {
        run(e.clone(), rp.clone(), false);
        e.flags.active.store(false, Ordering::SeqCst);
        rp();
    });
}

fn run(entry: DlEntry, repaint: Repaint, restarted: bool) {
    let flags = entry.flags.clone();
    let status = entry.status.clone();
    set_state(&status, DlState::Running, &repaint);

    let resolved = match resolve(&entry.spec) {
        Ok(r) => r,
        Err(msg) => {
            fail(&status, &msg, &repaint);
            return;
        }
    };
    let mut url = resolved.url;
    let file_name = if !resolved.filename.trim().is_empty() {
        sanitize(&resolved.filename)
    } else if !entry.spec.file_name.trim().is_empty() {
        sanitize(&entry.spec.file_name)
    } else {
        format!("{}-{}.zip", sanitize(&entry.spec.title), entry.spec.part.max(1))
    };
    let dest_dir = if entry.spec.dest_dir.trim().is_empty() {
        PathBuf::from(crate::store::default_download_dir())
    } else {
        PathBuf::from(entry.spec.dest_dir.trim())
    };
    if let Err(e) = fs::create_dir_all(&dest_dir) {
        fail(&status, &format!("ساخت پوشه دانلود ممکن نشد: {}", e), &repaint);
        return;
    }
    let part_path = part_path_for(&dest_dir, &file_name);
    let mut offset = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    {
        if let Ok(mut st) = status.lock() {
            st.file_name = file_name.clone();
            st.done = offset;
        }
    }
    repaint();

    let mut retried_auth = false;
    let resp = loop {
        let mut rb = crate::api::download_http().get(&url);
        rb = apply_auth(rb, &entry.spec);
        if offset > 0 {
            rb = rb.header(reqwest::header::RANGE, format!("bytes={}-", offset));
        }
        match rb.send() {
            Ok(r) => {
                let code = r.status().as_u16();
                if (code == 401 || code == 403 || code == 410) && !retried_auth && !entry.spec.slug.is_empty() {
                    retried_auth = true;
                    match resolve(&entry.spec) {
                        Ok(nu) => {
                            url = nu.url;
                            continue;
                        }
                        Err(e) => {
                            fail(&status, &e, &repaint);
                            return;
                        }
                    }
                }
                break r;
            }
            Err(e) => {
                fail(&status, &format!("دانلود شروع نشد: {}", e), &repaint);
                return;
            }
        }
    };

    let code = resp.status().as_u16();
    if code == 416 {
        // Range not satisfiable: the partial file is either complete or stale.
        let range = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let full = range.rsplit('/').next().and_then(|s| s.trim().parse::<u64>().ok());
        if offset > 0 && full == Some(offset) {
            finish(entry.clone(), dest_dir.clone(), part_path.clone(), file_name.clone(), offset, offset, &repaint);
            return;
        }
        let _ = fs::remove_file(&part_path);
        offset = 0;
        if !restarted {
            run(entry, repaint, true);
            return;
        }
        fail(&status, "سرور درخواست ادامه دانلود را نپذیرفت.", &repaint);
        return;
    }
    if code != 200 && code != 206 {
        let text = resp.text().unwrap_or_default();
        let val: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
        let detail = val.get("detail").and_then(|d| d.as_str()).unwrap_or("").to_string();
        let msg = if detail.is_empty() {
            format!("خطای سرور هنگام دانلود ({})", code)
        } else {
            detail
        };
        fail(&status, &msg, &repaint);
        return;
    }

    let resuming = code == 206 && offset > 0;
    let clen = resp.content_length().unwrap_or(0);
    let total = if resuming { offset + clen } else { clen };
    if total > 0 {
        if let Some(free) = free_space(&dest_dir) {
            if free < total.saturating_add(64 * 1024 * 1024) {
                fail(
                    &status,
                    &format!(
                        "فضای دیسک کافی نیست: نیاز {} اما {} آزاد است.",
                        human_size(total),
                        human_size(free)
                    ),
                    &repaint,
                );
                return;
            }
        }
    }

    let mut done = if resuming { offset } else { 0 };
    let mut file = match open_part(&part_path, resuming) {
        Ok(f) => f,
        Err(e) => {
            fail(&status, &format!("فایل مقصد ساخته نشد: {}", e), &repaint);
            return;
        }
    };
    {
        if let Ok(mut st) = status.lock() {
            st.state = DlState::Running;
            st.done = done;
            st.total = total;
            st.speed = 0.0;
        }
    }
    repaint();

    let mut reader = resp;
    let mut buf = vec![0u8; 64 * 1024];
    let mut last_time = Instant::now();
    let mut last_bytes = done;
    loop {
        if flags.cancelled.load(Ordering::SeqCst) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            if let Ok(mut st) = status.lock() {
                st.state = DlState::Cancelled;
                st.speed = 0.0;
            }
            repaint();
            return;
        }
        if flags.paused.load(Ordering::SeqCst) {
            let _ = file.flush();
            drop(file);
            if let Ok(mut st) = status.lock() {
                st.state = DlState::Paused;
                st.done = done;
                st.speed = 0.0;
            }
            repaint();
            return;
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(file);
                // keep the partial file so the user can resume
                fail(&status, &format!("قطع شدن دانلود: {}", e), &repaint);
                return;
            }
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            drop(file);
            fail(&status, &format!("نوشتن فایل ممکن نشد: {}", e), &repaint);
            return;
        }
        done += n as u64;
        let now = Instant::now();
        if now.duration_since(last_time).as_millis() >= 350 {
            let dt = now.duration_since(last_time).as_secs_f32().max(0.001);
            let speed = done.saturating_sub(last_bytes) as f32 / dt;
            if let Ok(mut st) = status.lock() {
                st.done = done;
                st.speed = speed;
                if total > 0 {
                    st.total = total;
                }
            }
            last_time = now;
            last_bytes = done;
            repaint();
        }
    }
    let _ = file.flush();
    drop(file);
    let total = if total == 0 { done } else { total };
    finish(entry, dest_dir, part_path, file_name, done, total, &repaint);
}

fn open_part(path: &Path, append: bool) -> std::io::Result<File> {
    if append {
        OpenOptions::new().append(true).create(true).open(path)
    } else {
        File::create(path)
    }
}

fn finish(
    entry: DlEntry,
    dest_dir: PathBuf,
    part_path: PathBuf,
    file_name: String,
    done: u64,
    total: u64,
    repaint: &Repaint,
) {
    let status = entry.status.clone();
    let mut target = dest_dir.join(&file_name);
    if target.exists() {
        let stem = Path::new(&file_name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "download".to_string());
        let ext = Path::new(&file_name)
            .extension()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        for n in 2..999 {
            let candidate = if ext.is_empty() {
                dest_dir.join(format!("{} ({})", stem, n))
            } else {
                dest_dir.join(format!("{} ({}).{}", stem, n, ext))
            };
            if !candidate.exists() {
                target = candidate;
                break;
            }
        }
    }
    if let Err(e) = fs::rename(&part_path, &target) {
        fail(&status, &format!("فایل نهایی ساخته نشد: {}", e), repaint);
        return;
    }
    {
        if let Ok(mut st) = status.lock() {
            st.state = DlState::Done;
            st.done = done;
            st.total = total;
            st.speed = 0.0;
            st.dest_file = target.to_string_lossy().to_string();
            st.file_name = target
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| file_name.clone());
        }
    }
    repaint();

    if entry.spec.extract && is_archive(&target) {
        set_state(&status, DlState::Extracting, repaint);
        let result = extract_archive(&target, &dest_dir);
        if let Ok(mut st) = status.lock() {
            st.state = DlState::Done;
            st.message = match result {
                Ok(msg) => msg,
                Err(e) => format!("استخراج انجام نشد: {}", e),
            };
        }
        repaint();
    }
}

pub fn is_archive(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2")
}

/// Extract an archive into `dest`. Zip uses the bundled `zip` crate; other formats use
/// 7-Zip / WinRAR / UnRAR / tar when one of them is installed.
pub fn extract_archive(archive: &Path, dest: &Path) -> Result<String, String> {
    extract_archive_pw(archive, dest, "")
}

/// Same as `extract_archive` with an optional archive password (7-Zip/WinRAR/unzip).
pub fn extract_archive_pw(archive: &Path, dest: &Path, password: &str) -> Result<String, String> {
    let ext = archive
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    fs::create_dir_all(dest).map_err(|e| format!("پوشه مقصد ساخته نشد: {}", e))?;
    if ext == "zip" {
        match extract_zip(archive, dest) {
            Ok(msg) => return Ok(msg),
            Err(e) => {
                if password.trim().is_empty() {
                    return Err(e);
                }
                return extract_with_tool(archive, dest, password);
            }
        }
    }
    extract_with_tool(archive, dest, password)
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<String, String> {
    let file = File::open(archive).map_err(|e| format!("فایل باز نشد: {}", e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("فایل زیپ معتبر نیست: {}", e))?;
    let mut count = 0usize;
    for i in 0..zip.len() {
        let mut item = zip.by_index(i).map_err(|e| format!("خواندن زیپ: {}", e))?;
        let enclosed = match item.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };
        let out_path = dest.join(&enclosed);
        if item.is_dir() {
            let _ = fs::create_dir_all(&out_path);
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("ساخت پوشه: {}", e))?;
        }
        let mut out = File::create(&out_path).map_err(|e| format!("ساخت فایل: {}", e))?;
        std::io::copy(&mut item, &mut out).map_err(|e| format!("نوشتن فایل: {}", e))?;
        count += 1;
    }
    Ok(format!("{} فایل استخراج شد", count))
}

fn candidate_tools() -> Vec<(String, Vec<String>)> {
    let mut tools: Vec<(String, Vec<String>)> = Vec::new();
    let archive_arg = String::new();
    let _ = archive_arg;
    #[cfg(windows)]
    {
        let paths = [
            r"C:\Program Files\7-Zip\7z.exe",
            r"C:\Program Files (x86)\7-Zip\7z.exe",
            r"C:\Program Files\WinRAR\UnRAR.exe",
            r"C:\Program Files\WinRAR\WinRAR.exe",
            r"C:\Program Files (x86)\WinRAR\UnRAR.exe",
            r"C:\Program Files (x86)\WinRAR\WinRAR.exe",
        ];
        for p in paths {
            if Path::new(p).exists() {
                tools.push((p.to_string(), Vec::new()));
            }
        }
        if tools.is_empty() {
            tools.push(("tar.exe".to_string(), Vec::new()));
        }
    }
    #[cfg(not(windows))]
    {
        tools.push(("7z".to_string(), Vec::new()));
        tools.push(("unzip".to_string(), Vec::new()));
        tools.push(("tar".to_string(), Vec::new()));
    }
    tools
}

fn extract_with_tool(archive: &Path, dest: &Path, password: &str) -> Result<String, String> {
    let archive_s = archive.to_string_lossy().to_string();
    let dest_s = dest.to_string_lossy().to_string();
    let pw = password.trim();
    for (tool, _) in candidate_tools() {
        let lower = tool.to_lowercase();
        let mut cmd = std::process::Command::new(&tool);
        if lower.contains("7z") {
            cmd.arg("x").arg("-y");
            if !pw.is_empty() {
                cmd.arg(format!("-p{}", pw));
            }
            cmd.arg(format!("-o{}", dest_s)).arg(&archive_s);
        } else if lower.contains("unrar") || lower.contains("winrar") {
            cmd.arg("x").arg("-y");
            if !pw.is_empty() {
                cmd.arg(format!("-p{}", pw));
            }
            cmd.arg(&archive_s).arg(format!("{}\\", dest_s));
        } else if lower.ends_with("unzip") {
            cmd.arg("-o");
            if !pw.is_empty() {
                cmd.arg(format!("-P{}", pw));
            }
            cmd.arg(&archive_s).arg("-d").arg(&dest_s);
        } else {
            // Windows tar.exe (bsdtar) or unix tar
            cmd.arg("-xf").arg(&archive_s).arg("-C").arg(&dest_s);
        }
        match cmd.output() {
            Ok(out) if out.status.success() => {
                return Ok(format!("استخراج شد با {}", Path::new(&tool).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or(tool.clone())));
            }
            Ok(_) => continue,
            Err(_) => continue,
        }
    }
    Err("ابزار استخراج این فرمت پیدا نشد (7-Zip یا WinRAR نصب کن یا خودت فایل را باز کن).".to_string())
}

#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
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
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut free: u64 = 0;
    let mut total: u64 = 0;
    let mut total_free: u64 = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free) };
    if ok != 0 {
        Some(free)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn free_space(_dir: &Path) -> Option<u64> {
    None
}
