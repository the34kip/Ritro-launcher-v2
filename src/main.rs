//! Ritro Launcher — desktop client for RitroHub (mods, فارسی سازها, games, tools).
//! Pure Rust: eframe/egui + reqwest blocking + serde_json + image + zip.

mod achievements;
mod api;
mod covers;
mod detect;
mod download;
mod install;
mod library;
mod shaping;
mod steam;
mod store;

use api::{ApiClient, Card, Detail, FeedData, Part, UserInfo};
use covers::CoverLoader;
use download::{DlEntry, DlState, Spec};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke};
use shaping::fa;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TOP_H: f32 = 64.0;
const DOCK_W: f32 = 72.0;
const PAD: f32 = 16.0;
const APP_VERSION: &str = match option_env!("RITRO_BUILD_VERSION") { Some(v) => v, None => "1.0.0" };
// Release 105 tiles: a 2:3 portrait cover with title and meta lines under it.
const CARD_W: f32 = 150.0;
const CARD_BODY_H: f32 = 52.0;
const CARD_H: f32 = CARD_W * 1.5 + CARD_BODY_H;

// --- palette ---------------------------------------------------------------------

#[derive(Clone)]
struct Palette {
    bg: Color32,
    surface: Color32,
    surface2: Color32,
    hover: Color32,
    title: Color32,
    text: Color32,
    muted: Color32,
    faint: Color32,
    line: Color32,
    accent: Color32,
    accent_ink: Color32,
}

fn parse_hex(hex: &str) -> [u8; 3] {
    let h = hex.trim().trim_start_matches('#');
    let full = if h.len() == 3 {
        format!("{}{}{}{}{}{}", &h[0..1], &h[0..1], &h[1..2], &h[1..2], &h[2..3], &h[2..3])
    } else {
        h.to_string()
    };
    if full.len() < 6 {
        return [255, 255, 255];
    }
    let r = u8::from_str_radix(&full[0..2], 16).unwrap_or(255);
    let g = u8::from_str_radix(&full[2..4], 16).unwrap_or(255);
    let b = u8::from_str_radix(&full[4..6], 16).unwrap_or(255);
    [r, g, b]
}

impl Palette {
    fn from_accent(hex: &str) -> Self {
        let [r, g, b] = parse_hex(hex);
        let lum = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        Palette {
            // Fluent dark (mica-like) surfaces with the site accent on top.
            bg: Color32::from_rgb(0x0f, 0x0f, 0x0f),
            surface: Color32::from_rgb(0x19, 0x19, 0x19),
            surface2: Color32::from_rgb(0x23, 0x23, 0x23),
            hover: Color32::from_rgb(0x2f, 0x2f, 0x2f),
            title: Color32::from_rgb(255, 255, 255),
            text: Color32::from_rgb(0xd6, 0xd6, 0xd6),
            muted: Color32::from_rgb(0x9c, 0x9c, 0x9c),
            faint: Color32::from_rgb(0x6c, 0x6c, 0x6c),
            line: Color32::from_rgb(0x2c, 0x2c, 0x2c),
            accent: Color32::from_rgb(r, g, b),
            accent_ink: if lum > 150.0 { Color32::from_rgb(0, 0, 0) } else { Color32::from_rgb(255, 255, 255) },
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn apply_style(ctx: &egui::Context, pal: &Palette) {
    let mut vis = egui::Visuals::dark();
    vis.override_text_color = Some(pal.text);
    vis.panel_fill = pal.bg;
    vis.window_fill = pal.surface;
    vis.extreme_bg_color = pal.surface;
    vis.faint_bg_color = pal.surface2;
    vis.selection.bg_fill = pal.accent;
    vis.selection.stroke = Stroke::new(1.0, pal.accent_ink);
    vis.widgets.noninteractive.bg_fill = pal.surface;
    vis.widgets.noninteractive.bg_stroke = Stroke::NONE;
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
    vis.widgets.inactive.bg_fill = pal.surface2;
    vis.widgets.inactive.weak_bg_fill = pal.surface2;
    vis.widgets.inactive.bg_stroke = Stroke::NONE;
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text);
    vis.widgets.hovered.bg_fill = pal.hover;
    vis.widgets.hovered.weak_bg_fill = pal.hover;
    vis.widgets.hovered.bg_stroke = Stroke::NONE;
    vis.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.title);
    vis.widgets.active.bg_fill = pal.accent;
    vis.widgets.active.weak_bg_fill = pal.accent;
    vis.widgets.active.bg_stroke = Stroke::NONE;
    vis.widgets.active.fg_stroke = Stroke::new(1.0, pal.accent_ink);
    vis.window_rounding = egui::Rounding::same(10.0);
    vis.menu_rounding = egui::Rounding::same(8.0);
    vis.widgets.inactive.rounding = egui::Rounding::same(6.0);
    vis.widgets.hovered.rounding = egui::Rounding::same(6.0);
    vis.widgets.active.rounding = egui::Rounding::same(6.0);
    vis.widgets.noninteractive.rounding = egui::Rounding::same(6.0);
    vis.widgets.open.rounding = egui::Rounding::same(6.0);
    ctx.all_styles_mut(|style| style.visuals = vis.clone());
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(10.0, 6.0);
    });
}

// --- icons -------------------------------------------------------------------------

struct Icons {
    map: HashMap<&'static str, egui::TextureHandle>,
    cat: egui::TextureHandle,
    logo: egui::TextureHandle,
}

fn tex_from_bytes(ctx: &egui::Context, name: &str, bytes: &[u8], nearest: bool) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba.into_raw());
    let opts = if nearest { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR };
    Some(ctx.load_texture(name, ci, opts))
}

impl Icons {
    fn new(ctx: &egui::Context) -> Self {
        let mut map: HashMap<&'static str, egui::TextureHandle> = HashMap::new();
        macro_rules! icon {
            ($name:literal) => {
                if let Some(t) = tex_from_bytes(ctx, concat!("ico_", $name), include_bytes!(concat!("../assets/icons/", $name, ".png")), true) {
                    map.insert($name, t);
                }
            };
        }
        icon!("home");
        icon!("search");
        icon!("download");
        icon!("gamepad");
        icon!("library");
        icon!("settings");
        icon!("puzzle");
        icon!("heart");
        icon!("star");
        icon!("user");
        icon!("play");
        icon!("folder");
        icon!("trash");
        icon!("check");
        icon!("book");
        icon!("tools");
        icon!("persian-maker");
        icon!("external");
        icon!("clock");
        icon!("eye");
        icon!("link");
        icon!("menu");
        icon!("logout");
        icon!("shield");
        icon!("image");
        icon!("arrow-right");
        icon!("arrow-left");
        icon!("sort");
        icon!("filter");
        icon!("plus");
        icon!("x");
        icon!("more");
        let cat = tex_from_bytes(ctx, "brand_cat", include_bytes!("../assets/brand/cat.png"), false)
            .unwrap_or_else(|| ctx.load_texture("brand_cat_fallback", egui::ColorImage::from_rgba_unmultiplied([1, 1], &[0xab, 0xad, 0x7c, 255]), egui::TextureOptions::LINEAR));
        let logo = tex_from_bytes(ctx, "brand_logo", include_bytes!("../assets/brand/logo.png"), false)
            .unwrap_or_else(|| ctx.load_texture("brand_logo_fallback", egui::ColorImage::from_rgba_unmultiplied([1, 1], &[0xab, 0xad, 0x7c, 255]), egui::TextureOptions::LINEAR));
        Icons { map, cat, logo }
    }

    fn draw(&self, p: &egui::Painter, name: &str, rect: Rect, tint: Color32) {
        if let Some(t) = self.map.get(name) {
            p.image(t.id(), rect, uv(), tint);
        }
    }
}

fn uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

// --- text & painting helpers ---------------------------------------------------------

fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

fn ft(p: &egui::Painter, pos: Pos2, anchor: Align2, text: &str, size: f32, color: Color32) -> Rect {
    p.text(pos, anchor, fa(text), font(size), color)
}

/// Draw wrapped text inside `clip`, return the height used.
fn paragraph(p: &egui::Painter, clip: Rect, pos: Pos2, width: f32, text: &str, size: f32, color: Color32) -> f32 {
    if text.trim().is_empty() {
        return 0.0;
    }
    let cp = p.with_clip_rect(clip);
    let galley = cp.layout(fa(text), font(size), color, width.max(40.0));
    let h = galley.size().y;
    cp.galley(pos, galley, color);
    h
}

fn ellipsis_line(p: &egui::Painter, max_rect: Rect, text: &str, size: f32, color: Color32, align: Align2) {
    let cp = p.with_clip_rect(max_rect);
    let shaped = fa(text);
    let galley = cp.layout_no_wrap(shaped, font(size), color);
    let pos = if align == Align2::RIGHT_TOP {
        pos2(max_rect.right() - galley.size().x, max_rect.top())
    } else if align == Align2::LEFT_TOP {
        max_rect.left_top()
    } else if align == Align2::CENTER_CENTER {
        pos2(
            max_rect.center().x - galley.size().x / 2.0,
            max_rect.center().y - galley.size().y / 2.0,
        )
    } else if align == Align2::LEFT_CENTER {
        pos2(max_rect.left(), max_rect.center().y - galley.size().y / 2.0)
    } else if align == Align2::RIGHT_CENTER {
        pos2(max_rect.right() - galley.size().x, max_rect.center().y - galley.size().y / 2.0)
    } else {
        max_rect.left_top()
    };
    cp.galley(pos, galley, color);
}

#[derive(Clone, Copy, PartialEq)]
enum BtnStyle {
    Primary,
    Ghost,
    Danger,
}

#[allow(clippy::too_many_arguments)]
fn button(
    ui: &egui::Ui,
    p: &egui::Painter,
    clip: Rect,
    rect: Rect,
    label: &str,
    icon: Option<&'static str>,
    style: BtnStyle,
    pal: &Palette,
    icons: &Icons,
    id: impl std::hash::Hash,
) -> bool {
    if !rect.intersects(clip) || rect.width() < 4.0 {
        return false;
    }
    let resp = ui.interact(rect, egui::Id::new(("btn", id)), Sense::click());
    let hovered = resp.hovered();
    let (fill, fg) = match style {
        BtnStyle::Primary => (
            if hovered { mix(pal.accent, pal.title, 0.18) } else { pal.accent },
            pal.accent_ink,
        ),
        BtnStyle::Ghost => (if hovered { pal.hover } else { pal.surface2 }, if hovered { pal.title } else { pal.text }),
        BtnStyle::Danger => (if hovered { Color32::from_rgb(0x3a, 0x18, 0x18) } else { Color32::from_rgb(0x26, 0x12, 0x12) }, Color32::from_rgb(0xff, 0x8a, 0x8a)),
    };
    p.rect_filled(rect, 6.0, fill);
    if style == BtnStyle::Ghost {
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, pal.line));
    }
    let cp = p.with_clip_rect(rect);
    let galley = cp.layout_no_wrap(fa(label), font(13.0), fg);
    let icon_sz = 16.0;
    let gap = if icon.is_some() { 6.0 } else { 0.0 };
    let total = galley.size().x + if icon.is_some() { icon_sz + gap } else { 0.0 };
    let mut x = rect.center().x - total / 2.0;
    if let Some(ic) = icon {
        let ir = Rect::from_min_size(pos2(x, rect.center().y - icon_sz / 2.0), vec2(icon_sz, icon_sz));
        icons.draw(&cp, ic, ir, fg);
        x += icon_sz + gap;
    }
    let ty = rect.center().y - galley.size().y / 2.0;
    cp.galley(pos2(x, ty), galley, fg);
    resp.clicked()
}

fn progress_bar(p: &egui::Painter, rect: Rect, frac: f32, pal: &Palette) {
    p.rect_filled(rect, 3.0, pal.surface2);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        p.rect_filled(Rect::from_min_size(rect.min, vec2((rect.width() * f).max(2.0), rect.height())), 3.0, pal.accent);
    }
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "game" | "featured" => "gamepad",
        "mod" => "puzzle",
        "localization" => "persian-maker",
        "tool" => "tools",
        // The site sends the Persian kind_label; keep the same icons for it.
        "بازی" | "پیشنهادی" => "gamepad",
        "مود" => "puzzle",
        "فارسی‌ساز" | "فارسی ساز" => "persian-maker",
        "ابزار" => "tools",
        _ => "book",
    }
}

fn state_label(state: DlState) -> &'static str {
    match state {
        DlState::Queued => "در صف",
        DlState::Running => "در حال دانلود",
        DlState::Paused => "متوقف",
        DlState::Extracting => "در حال استخراج",
        DlState::Done => "تمام شد",
        DlState::Failed => "خطا",
        DlState::Cancelled => "لغو شد",
    }
}

fn open_url(url: &str) {
    if url.trim().is_empty() {
        return;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn open_folder(path: &Path) {
    if path.as_os_str().is_empty() {
        return;
    }
    #[cfg(windows)]
    {
        if path.is_file() {
            let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
        } else if path.exists() {
            let _ = std::process::Command::new("explorer").arg(path).spawn();
        } else if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("explorer").arg(parent).spawn();
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

/// Native folder picker for the "find downloaded games" action. Returns Ok(None)
/// when the user closes the dialog without picking a folder.
fn pick_folder() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.FolderBrowserDialog; $f.Description = 'Select games folder'; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Out.Write($f.SelectedPath) }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("{}", e))?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if text.is_empty() { None } else { Some(text) })
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .args(["-e", "POSIX path of (choose folder with prompt \"Select games folder\")"])
            .output()
            .map_err(|e| format!("{}", e))?;
        if !out.status.success() {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_end_matches('/')
            .to_string();
        Ok(if text.is_empty() { None } else { Some(text) })
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let attempts: [(&str, &[&str]); 2] = [
            ("zenity", &["--file-selection", "--directory", "--title=Select games folder"]),
            ("kdialog", &["--getexistingdirectory"]),
        ];
        for (bin, args) in attempts {
            match std::process::Command::new(bin).args(args).output() {
                Ok(out) if out.status.success() => {
                    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    return Ok(if text.is_empty() { None } else { Some(text) });
                }
                Ok(_) => return Ok(None),
                Err(_) => continue,
            }
        }
        Err("پنجره انتخاب پوشه در این سیستم در دسترس نیست".to_string())
    }
    #[cfg(not(any(windows, unix)))]
    {
        Ok(None)
    }
}

// --- messages ------------------------------------------------------------------------

#[derive(Clone, Default)]
struct UpdateItem {
    title: String,
    version: String,
    body: String,
    date: String,
}

#[derive(Clone, Default)]
struct CommentItem {
    author: String,
    body: String,
    rating: i64,
    date: String,
}

#[derive(Clone, Default)]
struct CommentData {
    form_token: String,
    items: Vec<CommentItem>,
    count: i64,
}

#[derive(Clone)]
struct PendingInstall {
    detail: Detail,
    choice: install::Choice,
    mode: u8,
    password: String,
}

#[derive(Clone)]
struct InstallJob {
    id: u64,
    title: String,
    kind_label: String,
    slug: String,
    listing_id: i64,
    detail_kind: String,
    cover: String,
    mode: u8,
    /// 0 = downloading, 1 = extracting/installing, 2 = done, 3 = failed
    phase: u8,
    message: String,
    target: String,
    backup: String,
    staging: String,
    password: String,
    keys: Vec<u64>,
    /// Steam App ID for a «نصب در استیم» job (mode 3); 0 otherwise.
    steam_appid: i64,
}

enum Msg {
    Feed(Result<FeedData, String>),
    List {
        seq: u64,
        append: bool,
        res: Result<(Vec<Card>, i64), String>,
    },
    Detail {
        id: i64,
        res: Result<Detail, String>,
    },
    Login(Result<(String, serde_json::Value), String>),
    Me(Result<Option<UserInfo>, String>),
    ServerLib(Result<Vec<Card>, String>),
    Fav(Result<serde_json::Value, String>),
    Achievements(Result<String, String>),
    Scan(Result<Option<detect::ScanOutcome>, String>),
    Update(Result<Option<(String, String, String)>, String>),
    UpdateInstall(String),
    Preset(String),
    Updates(Result<Vec<UpdateItem>, String>),
    Comments(Result<CommentData, String>),
    RatingPosted(Result<String, String>),
    CommentPosted(Result<String, String>),
    PickedFolder(Result<Option<String>, String>, PendingInstall),
    InstallDone(u64, Result<(String, String), String>),
    Restore(Result<String, String>, String),
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Store,
    Detail,
    Library,
    Account,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum LibTab {
    Downloading,
    Installed,
    Favourites,
    Wishlist,
}

struct App {
    ctx: egui::Context,
    cfg: store::Config,
    pal: Palette,
    api: ApiClient,
    icons: Icons,
    covers: CoverLoader,
    screen: Screen,
    lib_tab: LibTab,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    // store
    feed: Option<FeedData>,
    feed_err: String,
    feed_loading: bool,
    query: String,
    search_input: String,
    kind: String,
    sort: String,
    search_mode: bool,
    results: Vec<Card>,
    results_total: i64,
    results_loading: bool,
    results_err: String,
    list_seq: u64,

    // detail
    detail: Option<Detail>,
    detail_err: String,
    detail_loading: bool,
    detail_id: i64,
    gallery_idx: usize,
    pending_open: Option<(i64, String)>,

    // account
    user: Option<UserInfo>,
    login_id: String,
    login_pw: String,
    login_token: String,
    login_busy: bool,
    login_err: String,
    ach_busy: bool,
    ach_note: String,

    // library
    favs: Vec<store::FavItem>,
    installed: Vec<store::InstalledItem>,
    playtime: Vec<library::PlayRecord>,
    running: Vec<library::RunningGame>,
    lib_query: String,
    lib_sort: u8,
    downloads: Vec<Arc<DlEntry>>,
    next_key: u64,
    scan_busy: bool,

    // settings
    base_edit: String,
    accent_edit: String,
    dir_edit: String,

    // view
    scroll: f32,
    content_height: f32,
    last_screen: Screen,
    toast: String,
    toast_until: Instant,
    update_tag: String,
    update_asset: String,
    update_url: String,
    update_dismissed: bool,
    update_busy: bool,
    preset_busy: bool,
    updates: Vec<UpdateItem>,
    updates_loading: bool,
    comments: CommentData,
    comments_loading: bool,
    rating_value: i64,
    post_busy: bool,
    comment_input: String,
    wishlist: Vec<store::WishItem>,
    install_jobs: Vec<InstallJob>,
    job_seq: u64,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let cfg = store::load_config();
        let pal = Palette::from_accent(&cfg.accent);
        apply_style(&ctx, &pal);

        // Persian font (Estedad, SIL OFL) as the first proportional family.
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "estedad".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/Estedad-Regular.ttf")).into(),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "estedad".to_owned());
        }
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "estedad".to_owned());
        }
        ctx.set_fonts(fonts);

        let icons = Icons::new(&ctx);
        let covers = CoverLoader::new();
        let (tx, rx) = channel::<Msg>();
        let api = ApiClient::new(&cfg.base_url, &cfg.cookie, &cfg.token);

        let mut app = App {
            ctx,
            base_edit: cfg.base_url.clone(),
            accent_edit: cfg.accent.clone(),
            dir_edit: cfg.download_dir.clone(),
            api,
            pal,
            icons,
            covers,
            cfg,
            screen: Screen::Store,
            lib_tab: LibTab::Downloading,
            tx,
            rx,
            feed: None,
            feed_err: String::new(),
            feed_loading: false,
            query: String::new(),
            search_input: String::new(),
            kind: String::new(),
            sort: "newest".to_string(),
            search_mode: false,
            results: Vec::new(),
            results_total: 0,
            results_loading: false,
            results_err: String::new(),
            list_seq: 0,
            detail: None,
            detail_err: String::new(),
            detail_loading: false,
            detail_id: 0,
            gallery_idx: 0,
            pending_open: None,
            user: None,
            login_id: String::new(),
            login_pw: String::new(),
            login_token: String::new(),
            login_busy: false,
            login_err: String::new(),
            ach_busy: false,
            ach_note: String::new(),
            favs: store::load_favs(),
            installed: store::load_installed(),
            playtime: library::load_playtime(),
            running: Vec::new(),
            lib_query: String::new(),
            lib_sort: 0,
            downloads: Vec::new(),
            next_key: 1,
            scan_busy: false,
            scroll: 0.0,
            content_height: 0.0,
            last_screen: Screen::Store,
            toast: String::new(),
            toast_until: Instant::now(),
            update_tag: String::new(),
            update_asset: String::new(),
            update_url: String::new(),
            update_dismissed: false,
            update_busy: false,
            preset_busy: false,
            updates: Vec::new(),
            updates_loading: false,
            comments: CommentData::default(),
            comments_loading: false,
            rating_value: 0,
            post_busy: false,
            comment_input: String::new(),
            wishlist: store::load_wishlist(),
            install_jobs: Vec::new(),
            job_seq: 0,
        };

        // Restore paused downloads from the previous run (resume continues from .part file).
        let saved: Vec<Spec> = store::load_queue::<Spec>();
        for spec in saved {
            let key = app.next_key;
            app.next_key += 1;
            let entry = DlEntry::new(key, spec);
            entry.flags.paused.store(true, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut st) = entry.status.lock() {
                st.state = DlState::Paused;
            }
            app.downloads.push(Arc::new(entry));
        }

        app.load_feed();
        app.handle_ritro_args();
        app.check_update();
        if !app.cfg.cookie.is_empty() || !app.cfg.token.is_empty() {
            app.check_me();
        }
        app
    }

    fn say(&mut self, text: &str) {
        self.toast = text.to_string();
        self.toast_until = Instant::now() + Duration::from_secs(5);
    }

    /// ritro://login?token=<api token> (also cookie=) — the site's one-click login link.
    fn handle_ritro_args(&mut self) {
        let mut url = String::new();
        for a in std::env::args().skip(1) {
            if a.starts_with("ritro://") { url = a; }
        }
        if url.is_empty() { return; }
        let rest = url.trim_start_matches("ritro://").to_string();
        let (path, query) = match rest.split_once('?') { Some((p, q)) => (p.to_string(), q.to_string()), None => (rest, String::new()) };
        let (mut token, mut cookie) = (String::new(), String::new());
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                match k { "token" | "t" => token = v.to_string(), "cookie" | "c" => cookie = v.to_string(), _ => {} }
            }
        }
        if (path.starts_with("login") || path.starts_with("auth")) && (!token.is_empty() || !cookie.is_empty()) {
            self.cfg.token = token;
            self.cfg.cookie = cookie;
            self.cfg.username.clear();
            store::save_config(&self.cfg);
            self.rebuild_api();
            self.login_busy = true;
            self.check_me();
            self.say("ورود از طریق ritro:// انجام شد.");
        }
    }

    /// Notify-then-update: check GitHub Releases; a newer build shows a notice bar
    /// and only installs when the user clicks.
    fn check_update(&mut self) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let cur = APP_VERSION.to_string();
        std::thread::spawn(move || {
            let res: Result<Option<(String, String, String)>, String> = (|| {
                let resp = api::http()
                    .get("https://api.github.com/repos/the34kip/Ritro-launcher-v2/releases?per_page=100")
                    .header("Accept", "application/vnd.github+json")
                    .send()
                    .map_err(|e| e.to_string())?;
                if !resp.status().is_success() {
                    return Ok(None);
                }
                let releases: Vec<serde_json::Value> = resp.json().map_err(|e| e.to_string())?;
                let parse = |s: &str| -> Vec<u32> {
                    s.trim_start_matches("launcher-v")
                        .trim_start_matches('v')
                        .split('.')
                        .map(|p| {
                            p.chars()
                                .take_while(|c| c.is_ascii_digit())
                                .collect::<String>()
                                .parse::<u32>()
                                .unwrap_or(0)
                        })
                        .collect()
                };
                let ver_gt = |a: &Vec<u32>, b: &Vec<u32>| -> bool {
                    for i in 0..a.len().max(b.len()) {
                        let (x, y) = (*a.get(i).unwrap_or(&0), *b.get(i).unwrap_or(&0));
                        if x != y {
                            return x > y;
                        }
                    }
                    false
                };
                let cur_ver = parse(&cur);
                let mut best_ver: Vec<u32> = Vec::new();
                let mut best_tag = String::new();
                let mut best_url = String::new();
                let mut best_asset = String::new();
                for rel in releases.iter() {
                    if rel.get("draft").and_then(|x| x.as_bool()).unwrap_or(false) {
                        continue;
                    }
                    if rel.get("prerelease").and_then(|x| x.as_bool()).unwrap_or(false) {
                        continue;
                    }
                    let tag = rel.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
                    if !tag.starts_with("launcher-v") {
                        continue;
                    }
                    let ver = parse(&tag);
                    if ver.is_empty() {
                        continue;
                    }
                    if !best_ver.is_empty() && !ver_gt(&ver, &best_ver) {
                        continue;
                    }
                    let url = rel.get("html_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let mut asset = String::new();
                    if let Some(items) = rel.get("assets").and_then(|x| x.as_array()) {
                        for a in items {
                            let name = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
                            if name.eq_ignore_ascii_case("RitroLauncher-Setup.exe") {
                                asset = a
                                    .get("browser_download_url")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                break;
                            }
                        }
                    }
                    best_ver = ver;
                    best_tag = tag;
                    best_url = url;
                    best_asset = asset;
                }
                if !best_ver.is_empty() && ver_gt(&best_ver, &cur_ver) {
                    Ok(Some((best_tag, best_url, best_asset)))
                } else {
                    Ok(None)
                }
            })();
            if let Ok(Some(v)) = res {
                let _ = tx.send(Msg::Update(Ok(Some(v))));
            }
            ctx.request_repaint();
        });
    }

    fn start_update_install(&mut self, url: String) {
        if self.update_busy || url.is_empty() { return; }
        self.update_busy = true;
        self.say("در حال دانلود به‌روزرسانی...");
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = (|| -> Result<String, String> {
                let bytes = api::download_http().get(&url).send().map_err(|e| e.to_string())?.bytes().map_err(|e| e.to_string())?;
                let mut path = std::env::temp_dir();
                path.push("RitroLauncher-Setup.exe");
                std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
                std::process::Command::new(&path).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]).spawn().map_err(|e| e.to_string())?;
                Ok("به‌روزرسانی شروع شد؛ برنامه دوباره باز می‌شود.".to_string())
            })();
            let _ = tx.send(Msg::UpdateInstall(match res { Ok(t) => t, Err(e) => format!("به‌روزرسانی نشد: {}", e) }));
            ctx.request_repaint();
        });
    }

    /// Download the site's /assets/Ritro.awpreset and place it for Achievement Watcher Next.
    fn install_aw_preset(&mut self) {
        if self.preset_busy { return; }
        self.preset_busy = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let url = format!("{}/assets/Ritro.awpreset", self.api.base().trim_end_matches('/'));
        std::thread::spawn(move || {
            let res = (|| -> Result<String, String> {
                let resp = api::download_http().get(&url).send().map_err(|e| e.to_string())?;
                if !resp.status().is_success() { return Err(format!("دانلود پریست نشد ({})", resp.status().as_u16())); }
                let bytes = resp.bytes().map_err(|e| e.to_string())?;
                let base = store::app_data_dir().join("presets");
                let _ = std::fs::create_dir_all(&base);
                let _ = std::fs::write(base.join("Ritro.awpreset"), &bytes);
                if let Ok(appdata) = std::env::var("APPDATA") {
                    let dir = PathBuf::from(&appdata).join("Achievement Watcher Next").join("presets");
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(dir.join("Ritro.awpreset"), &bytes);
                }
                Ok("پریست Ritro در AWNext نصب شد.".to_string())
            })();
            let _ = tx.send(Msg::Preset(match res { Ok(t) => t, Err(e) => format!("نصب پریست نشد: {}", e) }));
            ctx.request_repaint();
        });
    }

    /// Load the listing's updates (اخبار و تغییرات) and its comments/rating thread.
    fn load_extra(&mut self, slug: &str) {
        self.updates.clear();
        self.updates_loading = true;
        self.comments = CommentData::default();
        self.comments_loading = true;
        let slug1 = slug.to_string();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = (|| -> Result<Vec<UpdateItem>, String> {
                let v = api.get_value(&format!("/api/downloads/{}/updates?limit=5", slug1))?;
                let mut out: Vec<UpdateItem> = Vec::new();
                if let Some(arr) = v.get("items").and_then(|x| x.as_array()) {
                    for it in arr {
                        let shown = api::vs(it, "shown_at");
                        let date = if shown.is_empty() { api::vs(it, "released_at") } else { shown };
                        out.push(UpdateItem {
                            title: api::vs(it, "title"),
                            version: api::vs(it, "version"),
                            body: api::vs(it, "body"),
                            date,
                        });
                    }
                }
                Ok(out)
            })();
            let _ = tx.send(Msg::Updates(res));
            ctx.request_repaint();
        });
        let slug2 = slug.to_string();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = (|| -> Result<CommentData, String> {
                let v = api.get_value(&format!("/api/downloads/{}/comments", slug2))?;
                let mut data = CommentData {
                    form_token: api::vs(&v, "form_token"),
                    count: api::vi(&v, "count"),
                    items: Vec::new(),
                };
                if let Some(arr) = v.get("root").and_then(|x| x.as_array()) {
                    for c in arr.iter().take(20) {
                        data.items.push(CommentItem {
                            author: api::vs(c, "author"),
                            body: api::vs(c, "body"),
                            rating: api::vi(c, "rating"),
                            date: api::vs(c, "created_at"),
                        });
                    }
                }
                Ok(data)
            })();
            let _ = tx.send(Msg::Comments(res));
            ctx.request_repaint();
        });
    }

    fn toggle_wish_from_detail(&mut self, d: &Detail) {
        if let Some(i) = self.wishlist.iter().position(|w| w.slug == d.slug) {
            self.wishlist.remove(i);
            self.say("از ویش‌لیست حذف شد.");
        } else {
            self.wishlist.push(store::WishItem {
                id: d.id,
                slug: d.slug.clone(),
                title: d.title.clone(),
                kind_label: d.kind_label.clone(),
                cover: api::abs_url(&self.cfg.base_url, &d.cover),
            });
            self.say("به ویش‌لیست اضافه شد.");
        }
        store::save_wishlist(&self.wishlist);
    }

    fn start_entry(&mut self, entry: &Arc<DlEntry>) {
        let max_parallel = self.cfg.parallel_downloads.max(1) as usize;
        let active = self
            .downloads
            .iter()
            .filter(|e| e.flags.active.load(std::sync::atomic::Ordering::SeqCst))
            .count();
        if active >= max_parallel {
            return;
        }
        let repaint: download::Repaint = {
            let ctx = self.ctx.clone();
            Arc::new(move || ctx.request_repaint())
        };
        download::spawn((**entry).clone(), repaint);
    }

    /// Queue one part into `dest_dir` (used by the plain download list and by one-click
    /// install). Existing active or finished copies of the exact same part are reused so
    /// nothing is downloaded twice.
    fn queue_part_at(
        &mut self,
        detail: &Detail,
        part_index: u32,
        edition_id: Option<i64>,
        part: &Part,
        dest_dir: &str,
        extract: bool,
    ) -> Option<u64> {
        let base = self.cfg.base_url.trim().trim_end_matches('/').to_string();
        let direct = if !part.hosted && !part.url.trim().is_empty() {
            Some(api::abs_url(&base, &part.url))
        } else {
            None
        };
        if part.hosted && self.cfg.cookie.is_empty() && self.cfg.token.is_empty() {
            self.say("این فایل روی سرور ریترو است؛ اول از بخش حساب وارد شو یا در مرورگر باز کن.");
            return None;
        }
        if !part.hosted && direct.is_none() {
            self.say("لینک دانلود این بخش خالی است.");
            return None;
        }
        if let Some(existing) = self.downloads.iter().find(|e| {
            let st = e.status.lock().map(|g| g.state).unwrap_or(DlState::Cancelled);
            e.spec.slug == detail.slug
                && e.spec.part == part_index
                && e.spec.edition_id == edition_id
                && e.spec.dest_dir == dest_dir
                && !matches!(st, DlState::Cancelled | DlState::Failed)
        }) {
            let st = existing.status.lock().map(|g| g.clone()).unwrap_or_default();
            if st.state == DlState::Done && !st.dest_file.is_empty() && Path::new(&st.dest_file).exists() {
                return Some(existing.key);
            }
            if st.state != DlState::Done {
                return Some(existing.key);
            }
        }
        let spec = Spec {
            base: base.clone(),
            slug: detail.slug.clone(),
            part: part_index,
            edition_id,
            cookie: self.cfg.cookie.clone(),
            token: self.cfg.token.clone(),
            direct_url: direct,
            file_name: String::new(),
            dest_dir: dest_dir.to_string(),
            title: detail.title.clone(),
            kind_label: detail.kind_label.clone(),
            listing_id: detail.id,
            cover: api::abs_url(&base, &detail.cover),
            extract,
        };
        let key = self.next_key;
        self.next_key += 1;
        let entry = Arc::new(DlEntry::new(key, spec));
        self.downloads.push(entry.clone());
        self.start_entry(&entry);
        self.persist_queue();
        Some(key)
    }

    /// Start a one-click install (mode 1 = game) or a mod/فارسی‌ساز install (mode 2):
    /// pick the smallest part set now, ask for the destination folder, then download,
    /// extract, apply the crack (games) or back up + copy (mods) in the background.
    fn begin_install(&mut self, detail: &Detail, mode: u8) {
        let choice = match install::least_size(detail) {
            Some(c) => c,
            None => {
                self.say("لینک دانلودی برای این آیتم ثبت نشده است.");
                return;
            }
        };
        if choice.parts.iter().any(|(_, p)| p.hosted)
            && self.cfg.cookie.is_empty()
            && self.cfg.token.is_empty()
        {
            self.say("این فایل روی سرور ریترو است؛ اول از بخش حساب وارد شو.");
            return;
        }
        let tip = if mode == 1 {
            "پوشه نصب بازی را انتخاب کن."
        } else {
            "پوشه بازی را برای نصب ماد / فارسی‌ساز انتخاب کن."
        };
        self.say(tip);
        let pending = PendingInstall {
            detail: detail.clone(),
            choice,
            mode,
            password: detail.archive_password.clone(),
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = pick_folder();
            let _ = tx.send(Msg::PickedFolder(res, pending));
            ctx.request_repaint();
        });
    }

    /// Start a «نصب در استیم» job (mode 3): download the Steam Backup edition's parts
    /// into a staging folder, then restore them into the user's Steam library with a
    /// valid appmanifest. No folder picker: Steam and a library with free space are found
    /// automatically.
    fn begin_steam_install(&mut self, detail: &Detail, choice: install::Choice) {
        if detail.steam_appid <= 0 {
            self.say("این بازی Steam App ID ندارد؛ نصب در استیم ممکن نیست.");
            return;
        }
        if choice.parts.is_empty() {
            self.say("لینک دانلودی برای بکاپ استیم ثبت نشده است.");
            return;
        }
        if choice.parts.iter().any(|(_, p)| p.hosted)
            && self.cfg.cookie.is_empty()
            && self.cfg.token.is_empty()
        {
            self.say("این فایل روی سرور ریترو است؛ اول از بخش حساب وارد شو.");
            return;
        }
        self.job_seq += 1;
        let job_id = self.job_seq;
        let ed_tag = choice
            .edition_id
            .map(|e| format!("ed{}", e))
            .unwrap_or_else(|| "base".to_string());
        let staging = PathBuf::from(&self.cfg.download_dir)
            .join("_staging")
            .join(format!("{}-{}-{}", download::sanitize(&detail.slug), ed_tag, job_id));
        let _ = std::fs::create_dir_all(&staging);
        let staging_s = staging.to_string_lossy().to_string();
        let mut keys: Vec<u64> = Vec::new();
        for (part_no, part) in choice.parts.clone() {
            if let Some(k) = self.queue_part_at(detail, part_no, choice.edition_id, &part, &staging_s, false) {
                keys.push(k);
            }
        }
        if keys.is_empty() {
            self.say("هیچ پارتی برای دانلود آماده نشد.");
            return;
        }
        let ed_password = detail
            .editions
            .iter()
            .find(|e| Some(e.id) == choice.edition_id)
            .map(|e| e.archive_password.clone())
            .unwrap_or_default();
        let password = if ed_password.trim().is_empty() {
            detail.archive_password.clone()
        } else {
            ed_password
        };
        let cover = api::abs_url(&self.cfg.base_url, &detail.cover);
        self.install_jobs.push(InstallJob {
            id: job_id,
            title: detail.title.clone(),
            kind_label: detail.kind_label.clone(),
            slug: detail.slug.clone(),
            listing_id: detail.id,
            detail_kind: detail.kind.clone(),
            cover,
            mode: 3,
            phase: 0,
            message: format!("دانلود بکاپ استیم ({})", choice.label),
            target: String::new(),
            backup: String::new(),
            staging: staging_s,
            password,
            keys,
            steam_appid: detail.steam_appid,
        });
        self.say(&format!("نصب «{}» در استیم شروع شد.", detail.title));
    }

    fn start_pending_install(&mut self, target: String, pending: PendingInstall) {
        self.job_seq += 1;
        let job_id = self.job_seq;
        let ed_tag = pending
            .choice
            .edition_id
            .map(|e| format!("ed{}", e))
            .unwrap_or_else(|| "base".to_string());
        let staging = PathBuf::from(&self.cfg.download_dir)
            .join("_staging")
            .join(format!("{}-{}-{}", download::sanitize(&pending.detail.slug), ed_tag, job_id));
        let _ = std::fs::create_dir_all(&staging);
        let staging_s = staging.to_string_lossy().to_string();
        let detail = pending.detail.clone();
        let mut keys: Vec<u64> = Vec::new();
        for (part_no, part) in pending.choice.parts.clone() {
            if let Some(k) = self.queue_part_at(&detail, part_no, pending.choice.edition_id, &part, &staging_s, false) {
                keys.push(k);
            }
        }
        if keys.is_empty() {
            self.say("هیچ پارتی برای دانلود آماده نشد.");
            return;
        }
        let backup = if pending.mode == 2 {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            store::app_data_dir()
                .join("backups")
                .join(download::sanitize(&detail.slug))
                .join(format!("{}", ts))
                .to_string_lossy()
                .to_string()
        } else {
            String::new()
        };
        let title = detail.title.clone();
        let cover = api::abs_url(&self.cfg.base_url, &detail.cover);
        self.install_jobs.push(InstallJob {
            id: job_id,
            title: title.clone(),
            kind_label: detail.kind_label.clone(),
            slug: detail.slug.clone(),
            listing_id: detail.id,
            detail_kind: detail.kind.clone(),
            cover,
            mode: pending.mode,
            phase: 0,
            message: format!("دانلود {} پارت ({})", keys.len(), pending.choice.label),
            target,
            backup,
            staging: staging_s,
            password: pending.password.clone(),
            keys,
            steam_appid: 0,
        });
        self.say(&format!("نصب «{}» شروع شد.", title));
    }

    /// Advance install jobs: report download progress, and when every part is on disk
    /// start the extract/install worker.
    fn tick_installs(&mut self) {
        let mut toast: Option<String> = None;
        let mut to_start: Vec<InstallJob> = Vec::new();
        for job in self.install_jobs.iter_mut() {
            if job.phase != 0 {
                continue;
            }
            let mut total: u64 = 0;
            let mut done: u64 = 0;
            let mut all_done = true;
            let mut failed: Option<String> = None;
            for k in &job.keys {
                let ent = match self.downloads.iter().find(|e| e.key == *k) {
                    Some(e) => e,
                    None => {
                        all_done = false;
                        continue;
                    }
                };
                let st = ent.status.lock().map(|g| g.clone()).unwrap_or_default();
                total += st.total;
                done += st.done;
                match st.state {
                    DlState::Done => {}
                    DlState::Failed => {
                        failed = Some(if st.error.is_empty() {
                            "دانلود ناموفق بود".to_string()
                        } else {
                            st.error.clone()
                        });
                    }
                    DlState::Cancelled => failed = Some("دانلود لغو شد".to_string()),
                    _ => all_done = false,
                }
            }
            if let Some(err) = failed {
                job.phase = 3;
                job.message = format!("نصب انجام نشد: {}", err);
                toast = Some(format!("نصب «{}» انجام نشد.", job.title));
                continue;
            }
            if total > 0 {
                job.message = format!(
                    "دانلود پارت‌ها: {} از {} ({:.0}%)",
                    download::human_size(done),
                    download::human_size(total),
                    (done as f32 / total as f32) * 100.0
                );
            }
            if all_done {
                job.phase = 1;
                job.message = if job.mode == 3 {
                    "در حال استخراج بکاپ در استیم...".to_string()
                } else {
                    "در حال استخراج و نصب...".to_string()
                };
                to_start.push(job.clone());
            }
        }
        if let Some(t) = toast {
            self.say(&t);
        }
        for job in to_start {
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            let staging = PathBuf::from(&job.staging);
            let target = PathBuf::from(&job.target);
            let backup = PathBuf::from(&job.backup);
            let password = job.password.clone();
            let mode = job.mode;
            let slug = job.slug.clone();
            let id = job.id;
            let title = job.title.clone();
            let steam_appid = job.steam_appid;
            std::thread::spawn(move || {
                let res = (|| -> Result<(String, String), String> {
                    if mode == 1 {
                        std::fs::create_dir_all(&target)
                            .map_err(|e| format!("ساخت پوشه نصب ممکن نشد: {}", e))?;
                        let n = install::extract_staging(&staging, &target, &password)?;
                        let crack_n = install::apply_crack(&target);
                        let _ = std::fs::remove_dir_all(&staging);
                        let msg = if crack_n > 0 {
                            format!("نصب شد ({} فایل، {} فایل کرک اعمال شد)", n, crack_n)
                        } else {
                            format!("نصب شد ({} فایل)", n)
                        };
                        Ok((msg, String::new()))
                    } else if mode == 3 {
                        let info = steam::restore_backup_to_steam(
                            &staging,
                            &password,
                            steam_appid,
                            &title,
                            &slug,
                            0,
                        )?;
                        let crack_note = if info.crack_files > 0 {
                            format!("، {} فایل کرک اعمال شد", info.crack_files)
                        } else {
                            String::new()
                        };
                        let msg = format!(
                            "در استیم نصب شد: {} ({}{})",
                            info.game_dir.to_string_lossy(),
                            download::human_size(info.size),
                            crack_note
                        );
                        Ok((msg, info.game_dir.to_string_lossy().to_string()))
                    } else {
                        let work = staging.join("_extracted");
                        let _ = std::fs::remove_dir_all(&work);
                        install::extract_staging(&staging, &work, &password)?;
                        let manifest = install::install_mod_with_backup(&work, &target, &backup, &slug)?;
                        let _ = std::fs::remove_dir_all(&staging);
                        Ok((
                            format!(
                                "نصب شد: {} فایل ({} فایل پشتیبان‌گیری شد)",
                                manifest.overwritten.len() + manifest.added.len(),
                                manifest.overwritten.len()
                            ),
                            manifest.backup_dir,
                        ))
                    }
                })();
                let _ = tx.send(Msg::InstallDone(id, res));
                ctx.request_repaint();
            });
        }
    }

    fn post_rating(&mut self, value: i64) {
        if self.cfg.cookie.is_empty() && self.cfg.token.is_empty() {
            self.say("برای امتیاز دادن اول وارد حساب شو.");
            return;
        }
        let slug = match &self.detail {
            Some(d) => d.slug.clone(),
            None => return,
        };
        if self.post_busy {
            return;
        }
        self.post_busy = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = api
                .post_json(&format!("/api/downloads/{}/rate", slug), &serde_json::json!({ "value": value }))
                .map(|_| format!("امتیاز {} از 5 ثبت شد.", value));
            let _ = tx.send(Msg::RatingPosted(res));
            ctx.request_repaint();
        });
    }

    fn post_comment(&mut self) {
        if self.cfg.cookie.is_empty() && self.cfg.token.is_empty() {
            self.say("برای فرستادن نظر اول وارد حساب شو.");
            return;
        }
        let text = self.comment_input.trim().to_string();
        if text.chars().count() < 2 {
            self.say("متن نظر کوتاه است.");
            return;
        }
        let slug = match &self.detail {
            Some(d) => d.slug.clone(),
            None => return,
        };
        if self.post_busy {
            return;
        }
        self.post_busy = true;
        let token = self.comments.form_token.clone();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let body = serde_json::json!({ "body": text, "form_token": token, "website": "" });
            let res = api
                .post_json(&format!("/api/downloads/{}/comments", slug), &body)
                .map(|_| "نظر ثبت شد.".to_string());
            let _ = tx.send(Msg::CommentPosted(res));
            ctx.request_repaint();
        });
    }

    fn rebuild_api(&mut self) {
        self.api = ApiClient::new(&self.cfg.base_url, &self.cfg.cookie, &self.cfg.token);
    }

    // --- server calls ------------------------------------------------------------------

    fn load_feed(&mut self) {
        if self.feed_loading {
            return;
        }
        self.feed_loading = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = api.get_value("/api/feed").map(|v| api::parse_feed(&v));
            let _ = tx.send(Msg::Feed(res));
            ctx.request_repaint();
        });
    }

    fn load_list(&mut self, append: bool) {
        if append && self.results_loading {
            return;
        }
        if !append {
            self.list_seq += 1;
        }
        let seq = self.list_seq;
        self.results_loading = true;
        self.results_err.clear();
        let offset = if append { self.results.len() as i64 } else { 0 };
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let q = self.query.clone();
        let kind = self.kind.clone();
        let sort = self.sort.clone();
        std::thread::spawn(move || {
            let params = vec![
                ("q", q),
                ("kind", kind),
                ("sort", sort),
                ("limit", "24".to_string()),
                ("offset", offset.to_string()),
            ];
            let res = api.get_query("/api/downloads", &params).map(|v| (api::parse_cards(&v), api::parse_total(&v)));
            let _ = tx.send(Msg::List { seq, append, res });
            ctx.request_repaint();
        });
    }

    fn open_detail(&mut self, id: i64) {
        self.screen = Screen::Detail;
        self.scroll = 0.0;
        self.content_height = 0.0;
        self.detail = None;
        self.detail_err.clear();
        self.detail_loading = true;
        self.detail_id = id;
        self.gallery_idx = 0;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = api
                .get_value(&format!("/api/listings/{}", id))
                .map(|v| api::parse_detail(&v));
            let _ = tx.send(Msg::Detail { id, res });
            ctx.request_repaint();
        });
    }

    fn check_me(&mut self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = api.me().map(|opt| opt.map(|v| UserInfo::from_value(&v)));
            let _ = tx.send(Msg::Me(res));
            ctx.request_repaint();
        });
    }

    fn sync_server_library(&mut self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = api.get_value("/api/account/library").map(|v| api::parse_cards(&v));
            let _ = tx.send(Msg::ServerLib(res));
            ctx.request_repaint();
        });
    }

    fn scan_default_dir(&mut self) {
        if self.scan_busy {
            return;
        }
        let dir = self.cfg.download_dir.clone();
        self.start_scan_dir(dir);
    }

    fn scan_picked_dir(&mut self) {
        if self.scan_busy {
            return;
        }
        self.scan_busy = true;
        let favs = self.favs.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = match pick_folder() {
                Ok(Some(dir)) => Ok(Some(detect::scan(Path::new(&dir), &favs))),
                Ok(None) => Ok(None),
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::Scan(res));
            ctx.request_repaint();
        });
    }

    fn start_scan_dir(&mut self, dir: String) {
        if self.scan_busy {
            return;
        }
        self.scan_busy = true;
        let favs = self.favs.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let out = detect::scan(Path::new(&dir), &favs);
            let _ = tx.send(Msg::Scan(Ok(Some(out))));
            ctx.request_repaint();
        });
    }

    fn merge_found(&mut self, items: Vec<store::InstalledItem>) -> usize {
        let mut added = 0usize;
        let mut batch: Vec<store::InstalledItem> = Vec::new();
        for it in items {
            if detect::already_installed(&self.installed, &it) || detect::already_installed(&batch, &it) {
                continue;
            }
            batch.push(it);
            added += 1;
        }
        if added > 0 {
            self.installed.extend(batch);
            store::save_installed(&self.installed);
        }
        added
    }

    fn do_login(&mut self) {
        if self.login_busy {
            return;
        }
        self.login_err.clear();
        self.login_busy = true;
        let id = self.login_id.trim().to_string();
        let pw = self.login_pw.clone();
        let base = self.cfg.base_url.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        if id.is_empty() || pw.is_empty() {
            self.login_err = "نام کاربری و رمز عبور را وارد کن.".to_string();
            self.login_busy = false;
            return;
        }
        std::thread::spawn(move || {
            let res = api::login(&base, &id, &pw);
            let _ = tx.send(Msg::Login(res));
            ctx.request_repaint();
        });
    }

    fn do_token_login(&mut self) {
        let token = self.login_token.trim().to_string();
        if token.is_empty() {
            self.login_err = "توکن API را وارد کن.".to_string();
            return;
        }
        self.login_err.clear();
        self.cfg.token = token;
        self.cfg.cookie.clear();
        self.cfg.username.clear();
        store::save_config(&self.cfg);
        self.rebuild_api();
        self.login_busy = true;
        self.check_me();
    }

    fn sync_achievements(&mut self) {
        if self.ach_busy {
            return;
        }
        if self.cfg.token.is_empty() && self.cfg.cookie.is_empty() {
            self.say("اول وارد حساب شو تا اچیومنت‌ها فرستاده شن.");
            return;
        }
        self.ach_busy = true;
        self.ach_note = "در حال خواندن اچیومنت‌های سیستم...".to_string();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let dirs: Vec<String> = self
            .installed
            .iter()
            .filter_map(|item| {
                let p = Path::new(&item.path);
                p.parent().map(|parent| parent.to_string_lossy().to_string())
            })
            .collect();
        std::thread::spawn(move || {
            let rows = achievements::scan(&dirs);
            let res = if rows.is_empty() {
                Ok(achievements::summary_line(&rows, false))
            } else {
                let body = achievements::to_json(&rows);
                match api.sync_achievements(&body) {
                    Ok(_) => Ok(achievements::summary_line(&rows, true)),
                    Err(e) => Err(e),
                }
            };
            let _ = tx.send(Msg::Achievements(res));
            ctx.request_repaint();
        });
    }

    fn logout(&mut self) {
        self.cfg.cookie.clear();
        self.cfg.token.clear();
        self.cfg.username.clear();
        store::save_config(&self.cfg);
        self.rebuild_api();
        self.user = None;
        self.say("از حساب خارج شدی.");
    }

    fn fav_index(&self, slug: &str) -> Option<usize> {
        self.favs.iter().position(|f| f.slug == slug)
    }

    fn toggle_fav_from_detail(&mut self, d: &Detail) {
        if let Some(idx) = self.fav_index(&d.slug) {
            self.favs.remove(idx);
        } else {
            self.favs.push(store::FavItem {
                id: d.id,
                slug: d.slug.clone(),
                title: d.title.clone(),
                kind_label: d.kind_label.clone(),
                cover: api::abs_url(&self.cfg.base_url, &d.cover),
            });
            self.say("به کتابخانه اضافه شد.");
        }
        store::save_favs(&self.favs);
        if self.user.is_some() {
            let api = self.api.clone();
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            let slug = d.slug.clone();
            std::thread::spawn(move || {
                let res = api.post_json(&format!("/api/downloads/{}/favourite", slug), &serde_json::json!({}));
                let _ = tx.send(Msg::Fav(res));
                ctx.request_repaint();
            });
        }
    }

    fn persist_queue(&self) {
        let mut list: Vec<Spec> = Vec::new();
        for entry in &self.downloads {
            let st = match entry.status.lock() {
                Ok(g) => g.clone(),
                Err(_) => continue,
            };
            if matches!(st.state, DlState::Queued | DlState::Running | DlState::Paused | DlState::Extracting | DlState::Failed) {
                let mut spec = entry.spec.clone();
                if !st.file_name.is_empty() {
                    spec.file_name = st.file_name.clone();
                }
                list.push(spec);
            }
        }
        store::save_queue(&list);
    }

    fn queue_download(&mut self, detail: &Detail, part_index: u32, edition_id: Option<i64>, part: &Part, group_label: &str) {
        let _ = group_label;
        if part.hosted && self.cfg.cookie.is_empty() && self.cfg.token.is_empty() {
            self.say("این فایل روی سرور ریترو است؛ اول از بخش حساب وارد شو یا در مرورگر باز کن.");
            return;
        }
        let already = self.downloads.iter().any(|e| {
            let st = e.status.lock().map(|g| g.state).unwrap_or(DlState::Cancelled);
            e.spec.slug == detail.slug
                && e.spec.part == part_index
                && e.spec.edition_id == edition_id
                && !matches!(st, DlState::Cancelled | DlState::Failed)
                && st != DlState::Done
        });
        if already {
            self.say("این دانلود همین حالا در صف است.");
            return;
        }
        let dest_dir = PathBuf::from(&self.cfg.download_dir)
            .join(download::sanitize(&detail.title))
            .to_string_lossy()
            .to_string();
        let extract = self.cfg.auto_extract;
        if self
            .queue_part_at(detail, part_index, edition_id, part, &dest_dir, extract)
            .is_some()
        {
            self.say("دانلود شروع شد.");
        }
    }

    fn remove_download(&mut self, key: u64) {
        self.downloads.retain(|e| e.key != key);
        self.persist_queue();
    }

    // --- messages & background polling -----------------------------------------------

    fn poll(&mut self) {
        self.covers.poll(&self.ctx);
        let mut got: Vec<Msg> = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            got.push(msg);
        }
        for msg in got {
            match msg {
                Msg::Feed(res) => {
                    self.feed_loading = false;
                    match res {
                        Ok(f) => {
                            self.feed = Some(f);
                            self.feed_err.clear();
                        }
                        Err(e) => self.feed_err = e,
                    }
                }
                Msg::List { seq, append, res } => {
                    if seq != self.list_seq {
                        continue;
                    }
                    self.results_loading = false;
                    match res {
                        Ok((mut cards, total)) => {
                            if append {
                                self.results.append(&mut cards);
                            } else {
                                self.results = cards;
                            }
                            self.results_total = total;
                            self.results_err.clear();
                        }
                        Err(e) => self.results_err = e,
                    }
                }
                Msg::Detail { id, res } => {
                    if id != self.detail_id {
                        continue;
                    }
                    self.detail_loading = false;
                    match res {
                        Ok(d) => {
                            let slug = d.slug.clone();
                            self.detail = Some(d);
                            self.detail_err.clear();
                            self.comment_input.clear();
                            self.rating_value = 0;
                            self.load_extra(&slug);
                        }
                        Err(e) => self.detail_err = e,
                    }
                }
                Msg::Login(res) => {
                    self.login_busy = false;
                    match res {
                        Ok((cookie, user_val)) => {
                            self.cfg.cookie = cookie;
                            self.cfg.token.clear();
                            let user = UserInfo::from_value(&user_val);
                            self.cfg.username = user.username.clone();
                            store::save_config(&self.cfg);
                            self.rebuild_api();
                            self.user = Some(user.clone());
                            self.login_pw.clear();
                            self.login_err.clear();
                            self.say(&format!("خوش آمدی {}", user.username));
                            self.sync_server_library();
                        }
                        Err(e) => self.login_err = e,
                    }
                }
                Msg::Me(res) => {
                    self.login_busy = false;
                    match res {
                        Ok(Some(u)) => {
                            self.user = Some(u);
                            self.login_token.clear();
                        }
                        Ok(None) => {
                            if self.user.is_some() || !self.cfg.token.is_empty() {
                                self.say("نشست حساب منقضی شده؛ دوباره وارد شو.");
                            }
                            self.user = None;
                            self.cfg.cookie.clear();
                            self.cfg.token.clear();
                            store::save_config(&self.cfg);
                            self.rebuild_api();
                        }
                        Err(e) => self.login_err = e,
                    }
                }
                Msg::ServerLib(res) => match res {
                    Ok(cards) => {
                        let mut changed = false;
                        for c in cards {
                            if self.fav_index(&c.slug).is_none() {
                                self.favs.push(store::FavItem {
                                    id: c.id,
                                    slug: c.slug,
                                    title: c.title,
                                    kind_label: c.kind_label,
                                    cover: api::abs_url(&self.api.base(), &c.cover),
                                });
                                changed = true;
                            }
                        }
                        if changed {
                            store::save_favs(&self.favs);
                        }
                        self.say("کتابخانه سایت همگام شد.");
                    }
                    Err(e) => self.say(&format!("همگامسازی نشد: {}", e)),
                },
                Msg::Fav(res) => {
                    if let Err(e) = res {
                        self.say(&format!("ذخیره در حساب سایت نشد: {}", e));
                    }
                }
                Msg::Achievements(res) => {
                    self.ach_busy = false;
                    match res {
                        Ok(text) => {
                            self.ach_note = text.clone();
                            self.say(&text);
                            self.install_aw_preset();
                        }
                        Err(e) => {
                            let text = format!("فرستادن اچیومنت‌ها نشد: {}", e);
                            self.ach_note = text.clone();
                            self.say(&text);
                        }
                    }
                }
                Msg::Scan(res) => {
                    self.scan_busy = false;
                    match res {
                        Ok(Some(out)) => {
                            if out.missing {
                                self.say("پوشه دانلود پیدا نشد.");
                            } else {
                                let added = self.merge_found(out.items);
                                if added > 0 {
                                    self.say(&format!("{} مورد جدید به کتابخانه اضافه شد.", added));
                                } else {
                                    self.say("چیز جدیدی پیدا نشد؛ همه از قبل در کتابخانه هستند.");
                                }
                            }
                        }
                        Ok(None) => {}
                        Err(e) => self.say(&format!("انتخاب پوشه نشد: {}", e)),
                    }
                }
                Msg::Update(res) => {
                    if let Ok(Some((tag, url, asset))) = res {
                        self.update_tag = tag;
                        self.update_url = url;
                        self.update_asset = asset;
                    }
                }
                Msg::UpdateInstall(text) => {
                    self.update_busy = false;
                    self.say(&text);
                    if !text.starts_with("به‌روزرسانی نشد") {
                        std::thread::sleep(Duration::from_millis(1000));
                        std::process::exit(0);
                    }
                }
                Msg::Preset(text) => {
                    self.preset_busy = false;
                    self.say(&text);
                }
                Msg::Updates(res) => {
                    self.updates_loading = false;
                    if let Ok(items) = res {
                        self.updates = items;
                    }
                }
                Msg::Comments(res) => {
                    self.comments_loading = false;
                    if let Ok(data) = res {
                        self.comments = data;
                    }
                }
                Msg::RatingPosted(res) => {
                    self.post_busy = false;
                    match res {
                        Ok(t) => self.say(&t),
                        Err(e) => self.say(&format!("امتیاز ثبت نشد: {}", e)),
                    }
                }
                Msg::CommentPosted(res) => {
                    self.post_busy = false;
                    match res {
                        Ok(t) => {
                            self.comment_input.clear();
                            self.say(&t);
                            let slug_opt = self.detail.as_ref().map(|d| d.slug.clone());
                            if let Some(slug) = slug_opt {
                                self.load_extra(&slug);
                            }
                        }
                        Err(e) => self.say(&format!("نظر ثبت نشد: {}", e)),
                    }
                }
                Msg::PickedFolder(res, pending) => match res {
                    Ok(Some(dir)) => self.start_pending_install(dir, pending),
                    Ok(None) => self.say("نصب لغو شد؛ پوشه‌ای انتخاب نشد."),
                    Err(e) => self.say(&format!("انتخاب پوشه نشد: {}", e)),
                },
                Msg::InstallDone(id, res) => {
                    let job = self.install_jobs.iter().find(|j| j.id == id).cloned();
                    if let Some(job) = job {
                        match res {
                            Ok((msg, backup)) => {
                                let is_steam = job.mode == 3;
                                let installed_path = if is_steam {
                                    backup.clone()
                                } else {
                                    job.target.clone()
                                };
                                let saved_backup = if is_steam {
                                    String::new()
                                } else {
                                    backup.clone()
                                };
                                if let Some(j) = self.install_jobs.iter_mut().find(|j| j.id == id) {
                                    j.phase = 2;
                                    j.message = msg.clone();
                                    j.backup = saved_backup.clone();
                                }
                                let exists = self.installed.iter().any(|i| i.path == installed_path && i.slug == job.slug);
                                if !exists {
                                    self.installed.push(store::InstalledItem {
                                        id: job.listing_id,
                                        slug: job.slug.clone(),
                                        title: job.title.clone(),
                                        kind_label: job.kind_label.clone(),
                                        path: installed_path,
                                        file: String::new(),
                                        version: String::new(),
                                        crack: String::new(),
                                        kind: if is_steam { "game".to_string() } else { job.detail_kind.clone() },
                                        backup: saved_backup,
                                        steam_appid: if is_steam { job.steam_appid } else { 0 },
                                    });
                                    store::save_installed(&self.installed);
                                }
                                self.say(&format!("«{}»: {}", job.title, msg));
                            }
                            Err(e) => {
                                if let Some(j) = self.install_jobs.iter_mut().find(|j| j.id == id) {
                                    j.phase = 3;
                                    j.message = format!("نصب انجام نشد: {}", e);
                                }
                                self.say(&format!("نصب «{}» انجام نشد: {}", job.title, e));
                            }
                        }
                    }
                }
                Msg::Restore(res, backup) => match res {
                    Ok(msg) => {
                        self.installed.retain(|i| i.backup != backup);
                        store::save_installed(&self.installed);
                        self.say(&msg);
                    }
                    Err(e) => self.say(&format!("بازگردانی نشد: {}", e)),
                },
            }
        }

        // Record finished downloads in the installed list.
        let mut changed = false;
        let mut done_items: Vec<store::InstalledItem> = Vec::new();
        for entry in &self.downloads {
            let st = match entry.status.lock() {
                Ok(g) => g.clone(),
                Err(_) => continue,
            };
            if st.state == DlState::Done && !st.dest_file.is_empty() {
                self.covers.want(&entry.cover);
                let path = st.dest_file.clone();
                let exists = self.installed.iter().any(|i| i.path == path);
                if !exists {
                    done_items.push(store::InstalledItem {
                        id: entry.listing_id,
                        slug: entry.slug.clone(),
                        title: entry.title.clone(),
                        kind_label: entry.kind_label.clone(),
                        path,
                        file: st.file_name.clone(),
                        version: String::new(),
                        crack: String::new(),
                        kind: String::new(),
                        backup: String::new(),
                        steam_appid: 0,
                    });
                }
            }
        }
        if !done_items.is_empty() {
            self.installed.extend(done_items);
            store::save_installed(&self.installed);
            changed = true;
        }
        if changed {
            self.persist_queue();
        }

        // Pick up queued / resumed downloads while the parallel slot limit allows.
        let mut to_start: Vec<Arc<DlEntry>> = Vec::new();
        for entry in &self.downloads {
            let paused_flag = entry.flags.paused.load(std::sync::atomic::Ordering::SeqCst);
            let active = entry.flags.active.load(std::sync::atomic::Ordering::SeqCst);
            let st = entry.status.lock().map(|g| g.state).unwrap_or(DlState::Cancelled);
            let wants_run = matches!(st, DlState::Queued)
                || (st == DlState::Paused && !entry.spec.slug.is_empty());
            if wants_run && !paused_flag && !active {
                to_start.push(entry.clone());
            }
        }
        for entry in to_start {
            self.start_entry(&entry);
        }
        // Release 116: a launched game that exited adds its session to the playtime record.
        let now = library::now_unix();
        let mut finished: Vec<library::RunningGame> = Vec::new();
        let mut keep: Vec<library::RunningGame> = Vec::new();
        for mut run in self.running.drain(..) {
            let done = match run.child.try_wait() {
                Ok(Some(_)) => true,
                Ok(None) => false,
                Err(_) => true,
            };
            if done {
                finished.push(run);
            } else {
                keep.push(run);
            }
        }
        self.running = keep;
        if !finished.is_empty() {
            for run in finished {
                let secs = run.started.elapsed().as_secs();
                library::add_playtime(&mut self.playtime, &run.path, &run.title, secs, now);
            }
            library::save_playtime(&self.playtime);
        }
        self.tick_installs();
    }

    // --- top bar -----------------------------------------------------------------------

    fn draw_top(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let p = ui.painter().clone();
        let c = self.pal.clone();
        let top = Rect::from_min_size(area.min, vec2(area.width(), TOP_H));
        // Site header: pure black ground, one quiet hairline, brand -> search -> account.
        p.rect_filled(top, 0.0, c.bg);
        p.line_segment([pos2(area.left(), TOP_H), pos2(area.right(), TOP_H)], Stroke::new(1.0, c.line));

        // Brand on the right: white-on-black cat mark + RITROHUB.IR logotype
        // (the site's own assets: cat 512x396, logotype 519x161, both white on transparent).
        let cat_h = 38.0;
        let cat_w = cat_h * (512.0 / 396.0);
        let cat_rect = Rect::from_min_size(pos2(area.right() - PAD - cat_w, (TOP_H - cat_h) / 2.0), vec2(cat_w, cat_h));
        p.image(self.icons.cat.id(), cat_rect, uv(), Color32::WHITE);
        let logo_h = 22.0;
        let logo_w = logo_h * (519.0 / 161.0);
        let logo_rect = Rect::from_min_size(
            pos2(cat_rect.left() - 10.0 - logo_w, (TOP_H - logo_h) / 2.0),
            vec2(logo_w, logo_h),
        );
        p.image(self.icons.logo.id(), logo_rect, uv(), Color32::WHITE);

        // Search field sits right beside the brand, same order as the site header.
        let search_w = (area.width() * 0.22).clamp(180.0, 280.0);
        let field_rect = Rect::from_min_size(
            pos2(logo_rect.left() - 16.0 - search_w, (TOP_H - 34.0) / 2.0),
            vec2(search_w, 34.0),
        );
        if field_rect.left() > area.left() + PAD + 150.0 {
            p.rect_filled(field_rect, 8.0, c.surface2);
            p.rect_stroke(field_rect, 8.0, Stroke::new(1.0, c.line));
            let icon_rect = Rect::from_center_size(pos2(field_rect.right() - 18.0, field_rect.center().y), vec2(18.0, 18.0));
            let edit_rect = Rect::from_min_max(field_rect.min, pos2(field_rect.right() - 34.0, field_rect.bottom()));
            let resp = ui.put(
                edit_rect.shrink2(vec2(8.0, 5.0)),
                egui::TextEdit::singleline(&mut self.search_input)
                    .frame(false)
                    .desired_width((edit_rect.width() - 16.0).max(40.0))
                    .hint_text(fa("دنبال بازی، مود یا فارسی ساز بگرد")),
            );
            let btn_resp = ui.interact(icon_rect, egui::Id::new("top_search_btn"), Sense::click());
            self.icons.draw(&p, "search", icon_rect, if btn_resp.hovered() { c.accent } else { c.muted });
            if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || btn_resp.clicked() {
                self.start_search();
            }
        }

        // Account chip on the far left (site places it last, after search).
        let chip_w = 128.0;
        let chip_rect = Rect::from_min_size(pos2(area.left() + PAD, (TOP_H - 34.0) / 2.0), vec2(chip_w, 34.0));
        let chip_label = match &self.user {
            Some(u) => {
                if u.display_name.trim().is_empty() {
                    u.username.clone()
                } else {
                    u.display_name.clone()
                }
            }
            None => "ورود".to_string(),
        };
        if button(ui, &p, top, chip_rect, &chip_label, Some("user"), BtnStyle::Ghost, &c, &self.icons, "top_account") {
            self.screen = Screen::Account;
            self.scroll = 0.0;
        }

    }

    /// Vertical side dock (Fluent/Steam blend) under the top bar; RTL sits on the right.
    fn draw_dock(&mut self, ui: &mut egui::Ui, area: Rect) {
        let p = ui.painter().clone();
        let c = self.pal.clone();
        let dock = Rect::from_min_max(pos2(area.right() - DOCK_W, area.top() + TOP_H), area.right_bottom());
        p.rect_filled(dock, 0.0, c.bg);
        p.line_segment([pos2(dock.left(), dock.top()), pos2(dock.left(), dock.bottom())], Stroke::new(1.0, c.line));
        let tabs: [(&str, Screen, &'static str); 4] = [
            ("فروشگاه", Screen::Store, "home"),
            ("کتابخانه", Screen::Library, "library"),
            ("حساب", Screen::Account, "user"),
            ("تنظیمات", Screen::Settings, "settings"),
        ];
        let mut y = dock.top() + 10.0;
        for (i, (label, screen, icon)) in tabs.iter().enumerate() {
            let rect = Rect::from_min_size(pos2(dock.left() + 6.0, y), vec2(DOCK_W - 12.0, 58.0));
            y += 58.0 + 4.0;
            let active = self.screen == *screen || (*screen == Screen::Store && self.screen == Screen::Detail);
            let resp = ui.interact(rect, egui::Id::new(("docknav", i)), Sense::click());
            let hovered = resp.hovered();
            if active || hovered { p.rect_filled(rect, 0.0, c.surface2); }
            if active { p.rect_filled(Rect::from_min_size(pos2(rect.left(), rect.top() + 6.0), vec2(3.0, rect.height() - 12.0)), 2.0, c.accent); }
            let fg = if active { c.accent } else if hovered { c.title } else { c.muted };
            let ic_sz = 20.0;
            let ir = Rect::from_min_size(pos2(rect.center().x - ic_sz / 2.0, rect.top() + 9.0), vec2(ic_sz, ic_sz));
            self.icons.draw(&p, icon, ir, fg);
            let galley = p.layout_no_wrap(fa(label), font(11.0), fg);
            p.galley(pos2(rect.center().x - galley.size().x / 2.0, ir.bottom() + 6.0), galley, fg);
            if resp.clicked() {
                if *screen != self.screen { self.screen = *screen; self.scroll = 0.0; self.content_height = 0.0; }
                if *screen == Screen::Store { self.search_mode = false; self.query.clear(); self.kind.clear(); }
            }
        }
    }

    /// Notice bar for a newer launcher build: installs on click, × hides.
    fn draw_update_bar(&mut self, ui: &mut egui::Ui, content: Rect) -> Rect {
        if self.update_tag.is_empty() || self.update_dismissed { return content; }
        let p = ui.painter().clone();
        let c = self.pal.clone();
        let bar = Rect::from_min_size(content.min, vec2(content.width(), 44.0));
        p.rect_filled(bar, 0.0, c.surface2);
        p.rect_filled(Rect::from_min_size(bar.min, vec2(3.0, bar.height())), 0.0, c.accent);
        ft(&p, pos2(bar.left() + 16.0, bar.center().y), Align2::LEFT_CENTER, "نسخه جدید Ritro Launcher موجود است", 13.0, c.title);
        let install_rect = Rect::from_min_size(pos2(bar.right() - 150.0, bar.top() + 8.0), vec2(134.0, 28.0));
        if button(ui, &p, bar, install_rect, "به‌روزرسانی", Some("download"), BtnStyle::Primary, &c, &self.icons, "upd_install") {
            let url = if self.update_asset.is_empty() { self.update_url.clone() } else { self.update_asset.clone() };
            if self.update_asset.is_empty() && url.contains("github.com") { open_url(&url); } else { self.start_update_install(url); }
        }
        let later_rect = Rect::from_min_size(pos2(install_rect.left() - 84.0, bar.top() + 8.0), vec2(76.0, 28.0));
        if button(ui, &p, bar, later_rect, "بعدا", None, BtnStyle::Ghost, &c, &self.icons, "upd_later") { self.update_dismissed = true; }
        Rect::from_min_max(pos2(content.left(), content.top() + 44.0), content.right_bottom())
    }

    fn start_search(&mut self) {
        self.query = self.search_input.trim().to_string();
        self.search_mode = true;
        self.screen = Screen::Store;
        self.scroll = 0.0;
        self.content_height = 0.0;
        self.load_list(false);
    }

    // --- store screen ------------------------------------------------------------------

    fn draw_store(&mut self, ui: &egui::Ui, content: Rect) {
        let base = self.cfg.base_url.clone();
        let pal = self.pal.clone();
        let p = ui.painter().with_clip_rect(content);
        let left = content.left() + PAD;
        let right = content.right() - PAD;
        let width = right - left;

        let mut y = content.top() + PAD - self.scroll;
        let clip = content;

        // filter chips row
        let chips: [(&str, &str); 5] = [
            ("همه", ""),
            ("بازی", "game"),
            ("ماد", "mod"),
            ("فارسی ساز", "localization"),
            ("ابزار", "tool"),
        ];
        let mut cx = right;
        let chip_y = y;
        for (label, kind) in chips {
            let w = 86.0;
            let rect = Rect::from_min_size(pos2(cx - w, chip_y), vec2(w, 32.0));
            cx -= w + 6.0;
            let active = self.kind == kind && self.search_mode;
            if button(ui, &p, clip, rect, label, None, if active { BtnStyle::Primary } else { BtnStyle::Ghost }, &pal, &self.icons, ("chip", label)) {
                self.kind = kind.to_string();
                self.search_mode = true;
                self.scroll = 0.0;
                self.content_height = 0.0;
                self.load_list(false);
            }
        }
        // sort buttons to the left of the chips
        let sorts: [(&str, &str); 3] = [("جدیدترین", "newest"), ("محبوب", "popular"), ("امتیاز", "rating")];
        for (label, key) in sorts {
            let w = 78.0;
            let rect = Rect::from_min_size(pos2(cx - w, chip_y), vec2(w, 32.0));
            cx -= w + 6.0;
            let active = self.sort == key;
            if button(ui, &p, clip, rect, label, None, if active { BtnStyle::Primary } else { BtnStyle::Ghost }, &pal, &self.icons, ("sort", label)) {
                self.sort = key.to_string();
                if self.search_mode {
                    self.scroll = 0.0;
                    self.content_height = 0.0;
                    self.load_list(false);
                }
            }
        }
        if self.search_mode {
            let w = 96.0;
            let rect = Rect::from_min_size(pos2(cx - w, chip_y), vec2(w, 32.0));
            cx -= w + 6.0;
            if button(ui, &p, clip, rect, "صفحه اصلی", Some("home"), BtnStyle::Ghost, &pal, &self.icons, "home_btn") {
                self.search_mode = false;
                self.query.clear();
                self.kind.clear();
                self.scroll = 0.0;
                self.content_height = 0.0;
            }
        }
        let _ = cx;
        y += 44.0;

        if self.search_mode {
            // results header
            let head = if self.query.is_empty() {
                format!("نتایج فیلتر ({} مورد)", self.results_total)
            } else {
                format!("نتایج جستجو برای «{}» ({} مورد)", self.query, self.results_total)
            };
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, &head, 16.0, pal.title);
            y += 30.0;
            if self.results_loading && self.results.is_empty() {
                ft(&p, pos2(right, y), Align2::RIGHT_TOP, "در حال جستجو...", 14.0, pal.muted);
                y += 30.0;
            }
            if !self.results_err.is_empty() {
                ft(&p, pos2(right, y), Align2::RIGHT_TOP, &format!("خطا: {}", self.results_err), 13.0, Color32::from_rgb(255, 140, 140));
                y += 28.0;
                let r = Rect::from_min_size(pos2(right - 110.0, y), vec2(110.0, 32.0));
                if button(ui, &p, clip, r, "تلاش دوباره", None, BtnStyle::Ghost, &pal, &self.icons, "retry_list") {
                    self.load_list(false);
                }
                y += 44.0;
            }
            let cards: Vec<Card> = self.results.clone();
            for c in &cards {
                let url = api::abs_url(&base, &c.cover);
                self.covers.want(&url);
            }
            let (ny, clicked) = self.card_grid(ui, &p, clip, &cards, left, right, y, CARD_W, CARD_H, 12.0, "res", &base, &pal);
            y = ny;
            if let Some((id, _slug)) = clicked {
                self.pending_open = Some((id, _slug));
            }
            if !self.results.is_empty() && (self.results.len() as i64) < self.results_total {
                let r = Rect::from_min_size(pos2(right - 150.0, y + 4.0), vec2(150.0, 36.0));
                let label = if self.results_loading { "در حال بارگذاری..." } else { "بیشتر" };
                if button(ui, &p, clip, r, label, Some("plus"), BtnStyle::Ghost, &pal, &self.icons, "more_results") {
                    self.load_list(true);
                }
                y += 48.0;
            }
            if !self.results_loading && self.results.is_empty() && self.results_err.is_empty() {
                ft(&p, pos2(right, y), Align2::RIGHT_TOP, "چیزی پیدا نشد.", 14.0, pal.muted);
                y += 30.0;
            }
        } else {
            let feed_opt = self.feed.clone();
            match feed_opt {
                None => {
                    if self.feed_loading {
                        ft(&p, pos2(right, y + 20.0), Align2::RIGHT_TOP, "در حال بارگذاری صفحه اصلی...", 14.0, pal.muted);
                        y += 60.0;
                    }
                    if !self.feed_err.is_empty() {
                        ft(&p, pos2(right, y), Align2::RIGHT_TOP, &format!("خطا: {}", self.feed_err), 13.0, Color32::from_rgb(255, 140, 140));
                        y += 30.0;
                        let r = Rect::from_min_size(pos2(right - 120.0, y), vec2(120.0, 34.0));
                        if button(ui, &p, clip, r, "تلاش دوباره", Some("home"), BtnStyle::Ghost, &pal, &self.icons, "retry_feed") {
                            self.feed_loading = false;
                            self.load_feed();
                        }
                        y += 46.0;
                    }
                }
                Some(feed) => {
                    // Release 105: the store homepage is rows of 2:3 portrait tiles, the
                    // Top Picks block is no longer part of the site home.
                    for row in &feed.rows {
                        ft(&p, pos2(right, y), Align2::RIGHT_TOP, &row.title, 18.0, pal.title);
                        if !row.eyebrow.is_empty() {
                            ft(&p, pos2(right - 200.0, y + 5.0), Align2::RIGHT_TOP, &row.eyebrow, 11.0, pal.accent);
                        }
                        y += 30.0;
                        for c in &row.items {
                            let url = api::abs_url(&base, &c.cover);
                            self.covers.want(&url);
                        }
                        let (ny, clicked) = self.card_grid(ui, &p, clip, &row.items, left, right, y, CARD_W, CARD_H, 12.0, &row.key, &base, &pal);
                        y = ny;
                        if let Some(c) = clicked {
                            self.pending_open = Some(c);
                        }
                        y += 10.0;
                    }
                    if feed.rows.is_empty() {
                        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "صفحه اصلی خالی است.", 14.0, pal.muted);
                        y += 30.0;
                    }
                }
            }
        }

        self.content_height = (y + self.scroll - content.top() + PAD).max(0.0);
    }

    /// Draw a right-to-left grid of cards; returns (new_y, clicked (id, slug)).
    #[allow(clippy::too_many_arguments)]
    fn card_grid(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        clip: Rect,
        cards: &[Card],
        left: f32,
        right: f32,
        mut y: f32,
        cw: f32,
        ch: f32,
        gap: f32,
        salt: &str,
        base: &str,
        pal: &Palette,
    ) -> (f32, Option<(i64, String)>) {
        let width = (right - left).max(cw);
        let cols = (((width + gap) / (cw + gap)).floor() as usize).max(1);
        let mut clicked: Option<(i64, String)> = None;
        for chunk in cards.chunks(cols) {
            let row_h = ch;
            if y + row_h > clip.top() && y < clip.bottom() {
                for (i, card) in chunk.iter().enumerate() {
                    let x = right - cw - (i as f32) * (cw + gap);
                    let rect = Rect::from_min_size(pos2(x, y), vec2(cw, ch));
                    let card_url = api::abs_url(base, &card.cover);
                    let cover_uv = self.covers.uv_for(&card_url, cw / (cw * 1.5));
                    if card_clicked(ui, p, clip, rect, card, &card_url, self.covers.textures.get(&card_url), cover_uv, pal, &self.icons, salt) {
                        clicked = Some((card.id, card.slug.clone()));
                    }
                }
            }
            y += row_h + gap;
        }
        (y, clicked)
    }

    // --- detail screen -----------------------------------------------------------------

    fn draw_detail(&mut self, ui: &mut egui::Ui, content: Rect) {
        let pal = self.pal.clone();
        let p = ui.painter().with_clip_rect(content);
        let base = self.cfg.base_url.clone();
        let left = content.left() + PAD;
        let right = content.right() - PAD;
        let width = right - left;
        let mut y = content.top() + PAD - self.scroll;
        let clip = content;

        // Back button (right side, RTL back arrow points right)
        let back = Rect::from_min_size(pos2(right - 108.0, y), vec2(108.0, 34.0));
        if button(ui, &p, clip, back, "بازگشت", Some("arrow-right"), BtnStyle::Ghost, &pal, &self.icons, "detail_back") {
            self.screen = Screen::Store;
            self.scroll = 0.0;
            self.content_height = 0.0;
        }
        y += 48.0;

        if self.detail_loading && self.detail.is_none() {
            ft(&p, pos2(right, y + 20.0), Align2::RIGHT_TOP, "در حال بارگذاری صفحه...", 14.0, pal.muted);
            y += 60.0;
        }
        if !self.detail_err.is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, &format!("خطا: {}", self.detail_err), 13.0, Color32::from_rgb(255, 140, 140));
            y += 30.0;
            let r = Rect::from_min_size(pos2(right - 120.0, y), vec2(120.0, 34.0));
            if button(ui, &p, clip, r, "تلاش دوباره", None, BtnStyle::Ghost, &pal, &self.icons, "detail_retry") {
                let id = self.detail_id;
                self.open_detail(id);
            }
            y += 46.0;
        }

        let detail = match &self.detail {
            Some(d) => d.clone(),
            None => {
                self.content_height = (y + self.scroll - content.top() + PAD).max(0.0);
                return;
            }
        };

        // Hero: the image keeps its own natural aspect ratio, fitted inside the hero box
        // (max width ~34% of the page, max height 420px), never stretched.
        let hero_max_w = (width * 0.34).clamp(260.0, 420.0);
        let hero_max_h = 420.0_f32.min((content.height() - 140.0).max(240.0));
        let hero_url = if self.gallery_idx < detail.images.len() && !detail.images[self.gallery_idx].is_empty() {
            api::abs_url(&base, &detail.images[self.gallery_idx])
        } else {
            api::abs_url(&base, &detail.cover)
        };
        self.covers.want(&hero_url);
        let (cover_w, cover_h) = match self.covers.size(&hero_url) {
            Some((iw, ih)) if iw > 0.0 && ih > 0.0 => {
                let scale = (hero_max_w / iw).min(hero_max_h / ih);
                ((iw * scale).max(1.0), (ih * scale).max(1.0))
            }
            _ => {
                let w = (width * 0.30).clamp(260.0, 380.0);
                (w, w * 9.0 / 16.0)
            }
        };
        let cover_rect = Rect::from_min_size(pos2(left, y), vec2(cover_w, cover_h));
        if cover_rect.intersects(clip) {
            p.rect_filled(cover_rect, 0.0, pal.surface2);
            self.covers.paint(&p, &hero_url, cover_rect);
            if self.covers.textures.get(&hero_url).is_none() {
                let ic_sz = 42.0;
                self.icons.draw(&p, kind_icon(&detail.kind), Rect::from_center_size(cover_rect.center(), vec2(ic_sz, ic_sz)), pal.faint);
            }
        }
        // info on the right of the cover
        let info_left = left + cover_w + 24.0;
        let info_w = (right - info_left).max(240.0);
        let mut iy = y;
        if !detail.kind_label.is_empty() {
            ft(&p, pos2(right, iy), Align2::RIGHT_TOP, &detail.kind_label, 12.0, pal.accent);
            iy += 22.0;
        }
        let title_h = paragraph(&p, clip, pos2(info_left, iy), info_w, &detail.title, 24.0, pal.title);
        iy += title_h + 8.0;
        let mut meta: Vec<String> = Vec::new();
        if !detail.version.is_empty() {
            meta.push(format!("نسخه {}", detail.version));
        }
        if !detail.size_label.is_empty() {
            meta.push(detail.size_label.clone());
        }
        if !detail.format.is_empty() {
            meta.push(detail.format.clone());
        }
        if detail.rating_count > 0 {
            meta.push(format!("امتیاز {:.1} از 5 ({} رای)", detail.rating_avg, detail.rating_count));
        }
        if detail.download_count > 0 {
            meta.push(format!("{} دانلود", detail.download_count));
        }
        if !meta.is_empty() {
            ft(&p, pos2(right, iy), Align2::RIGHT_TOP, &meta.join("  ·  "), 12.5, pal.muted);
            iy += 24.0;
        }
        if !detail.publisher.is_empty() {
            ft(&p, pos2(right, iy), Align2::RIGHT_TOP, &detail.publisher, 12.0, pal.faint);
            iy += 22.0;
        }
        if !detail.summary.is_empty() {
            iy += paragraph(&p, clip, pos2(info_left, iy), info_w, &detail.summary, 13.0, pal.text) + 10.0;
        }
        // tags
        if !detail.tags.is_empty() {
            let mut tx = right;
            for tag in detail.tags.iter().take(6) {
                let galley = p.layout_no_wrap(fa(&format!("#{}", tag)), font(11.5), pal.muted);
                let tw = galley.size().x + 14.0;
                if tx - tw < info_left {
                    break;
                }
                let r = Rect::from_min_size(pos2(tx - tw, iy), vec2(tw, 24.0));
                p.rect_filled(r, 0.0, pal.surface2);
                p.galley(pos2(r.left() + 7.0, r.center().y - galley.size().y / 2.0), galley, pal.muted);
                tx -= tw + 6.0;
            }
            iy += 32.0;
        }
        // action buttons
        let in_fav = self.fav_index(&detail.slug).is_some();
        let b1 = Rect::from_min_size(pos2(right - 168.0, iy), vec2(168.0, 36.0));
        let fav_label = if in_fav { "حذف از کتابخانه" } else { "افزودن به کتابخانه" };
        if button(ui, &p, clip, b1, fav_label, Some("heart"), if in_fav { BtnStyle::Ghost } else { BtnStyle::Primary }, &pal, &self.icons, "detail_fav") {
            self.toggle_fav_from_detail(&detail);
        }
        let b2 = Rect::from_min_size(pos2(b1.left() - 12.0 - 170.0, iy), vec2(170.0, 36.0));
        if button(ui, &p, clip, b2, "باز کردن در مرورگر", Some("external"), BtnStyle::Ghost, &pal, &self.icons, "detail_browser") {
            let url = if detail.url_path.is_empty() {
                format!("{}/downloads/{}", base.trim_end_matches('/'), detail.slug)
            } else {
                api::abs_url(&base, &detail.url_path)
            };
            open_url(&url);
        }
        iy += 46.0;

        // One-click install (smallest part set) and wishlist
        let choice_opt = install::least_size(&detail);
        let is_game = detail.kind == "game" || detail.kind_label.contains("بازی");
        let b_inst = Rect::from_min_size(pos2(right - 244.0, iy), vec2(244.0, 38.0));
        let inst_label = if is_game { "نصب یک‌کلیکی (کم‌حجم‌ترین)" } else { "نصب روی بازی (با پشتیبان)" };
        if button(ui, &p, clip, b_inst, inst_label, Some("download"), BtnStyle::Primary, &pal, &self.icons, "detail_install") {
            self.begin_install(&detail, if is_game { 1 } else { 2 });
        }
        let in_wish = self.wishlist.iter().any(|w| w.slug == detail.slug);
        let b_wish = Rect::from_min_size(pos2(b_inst.left() - 12.0 - 124.0, iy), vec2(124.0, 38.0));
        if button(ui, &p, clip, b_wish, if in_wish { "در ویش‌لیست" } else { "ویش‌لیست" }, Some("bookmark"), BtnStyle::Ghost, &pal, &self.icons, "detail_wish") {
            self.toggle_wish_from_detail(&detail);
        }
        if let Some(ch) = &choice_opt {
            let mut info = format!("کم‌حجم‌ترین: {} · {} پارت", ch.label, ch.parts.len());
            if let Some(sz) = ch.size_bytes {
                info.push_str(&format!(" · {}", download::human_size(sz)));
            }
            ft(&p, pos2(left, iy + 12.0), Align2::LEFT_TOP, &info, 11.5, pal.muted);
        }
        // Release 117: «نصب در استیم» when the game has a Steam App ID and a Steam Backup
        // edition (its title/notes/format says بکاپ / Steam Backup / backup).
        let steam_backup = if is_game && detail.steam_appid > 0 {
            steam::best_backup_choice(&detail)
        } else {
            None
        };
        if let Some(bch) = &steam_backup {
            let b_steam = Rect::from_min_size(pos2(right - 190.0, iy + 42.0), vec2(190.0, 38.0));
            if button(ui, &p, clip, b_steam, "نصب در استیم", Some("download"), BtnStyle::Primary, &pal, &self.icons, "detail_steam") {
                self.begin_steam_install(&detail, bch.clone());
            }
            let sinfo = format!(
                "بکاپ استیم شناسایی شد · App ID {} · {} پارت",
                detail.steam_appid,
                bch.parts.len()
            );
            ft(&p, pos2(left, iy + 54.0), Align2::LEFT_TOP, &sinfo, 11.5, pal.muted);
            iy += 48.0;
        }
        iy += 50.0;
        y = (y + cover_h).max(iy) + 16.0;
        if !cover_rect.intersects(clip) {
            y = y.max(iy);
        }

        // Gallery thumbs
        if detail.images.len() > 1 {
            y += 4.0;
            let tw = 136.0;
            let th = tw * 9.0 / 16.0;
            let mut tx = right;
            let clip_p = &p;
            for (i, img) in detail.images.iter().take(8).enumerate() {
                if tx - tw < left {
                    break;
                }
                let r = Rect::from_min_size(pos2(tx - tw, y), vec2(tw, th));
                tx -= tw + 8.0;
                if y + th < clip.top() || y > clip.bottom() {
                    continue;
                }
                let url = api::abs_url(&base, img);
                self.covers.want(&url);
                clip_p.rect_filled(r, 0.0, pal.surface2);
                if let Some(t) = self.covers.textures.get(&url) {
                    let guv = self.covers.uv_for(&url, r.width() / r.height().max(1.0));
                    clip_p.with_clip_rect(r).image(t.id(), r, guv, Color32::WHITE);
                } else {
                    clip_p.with_clip_rect(r).image(self.icons.cat.id(), r, uv(), Color32::from_rgb(20, 20, 20));
                }
                if i == self.gallery_idx {
                    clip_p.rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom() - 2.0), vec2(r.width(), 2.0)), 0.0, pal.accent);
                }
                let resp = ui.interact(r, egui::Id::new(("gal", i)), Sense::click());
                if resp.clicked() {
                    self.gallery_idx = i;
                }
            }
            y += th + 14.0;
        }

        // Description / body
        if !detail.description.trim().is_empty() || !detail.body.trim().is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "توضیحات", 16.0, pal.title);
            y += 28.0;
            if !detail.description.trim().is_empty() {
                y += paragraph(&p, clip, pos2(left, y), width, &detail.description, 13.0, pal.text) + 8.0;
            }
            if !detail.body.trim().is_empty() {
                y += paragraph(&p, clip, pos2(left, y), width, &detail.body, 13.5, pal.text) + 10.0;
            }
            y += 8.0;
        }

        // Requirements
        if !detail.requirements_min.trim().is_empty() || !detail.requirements_recommended.trim().is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "سیستم مورد نیاز", 16.0, pal.title);
            y += 28.0;
            let col_gap = 16.0;
            let col_w = if width > 640.0 { (width - col_gap) / 2.0 } else { width };
            let mut my = y;
            if !detail.requirements_min.trim().is_empty() {
                ft(&p, pos2(right, my), Align2::RIGHT_TOP, "حداقل", 12.0, pal.accent);
                my += 20.0;
                let h = paragraph(&p, clip, pos2(right - col_w, my), col_w, &detail.requirements_min, 12.5, pal.text);
                my += h + 12.0;
            }
            if !detail.requirements_recommended.trim().is_empty() {
                if width > 640.0 {
                    let lx = left;
                    ft(&p, pos2(lx + col_w, y), Align2::RIGHT_TOP, "پیشنهادی", 12.0, pal.accent);
                    let h = paragraph(&p, clip, pos2(lx, y + 20.0), col_w, &detail.requirements_recommended, 12.5, pal.text);
                    my = my.max(y + 20.0 + h);
                } else {
                    ft(&p, pos2(right, my), Align2::RIGHT_TOP, "پیشنهادی", 12.0, pal.accent);
                    my += 20.0;
                    let h = paragraph(&p, clip, pos2(left, my), width, &detail.requirements_recommended, 12.5, pal.text);
                    my += h;
                }
                my += 12.0;
            }
            y = my + 10.0;
        }

        // News & updates (اخبار و تغییرات)
        if self.updates_loading && self.updates.is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "در حال خواندن اخبار و آپدیت‌ها...", 12.0, pal.muted);
            y += 24.0;
        } else if !self.updates.is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "اخبار و آپدیت‌ها", 16.0, pal.title);
            y += 28.0;
            for up in self.updates.iter().take(5) {
                let mut head = up.version.trim().to_string();
                if !up.title.trim().is_empty() {
                    if !head.is_empty() {
                        head.push_str(" · ");
                    }
                    head.push_str(up.title.trim());
                }
                if head.is_empty() {
                    head = "آپدیت".to_string();
                }
                let date_short: String = up.date.chars().take(10).collect();
                ft(&p, pos2(right, y), Align2::RIGHT_TOP, &head, 12.5, pal.title);
                if !date_short.is_empty() {
                    ft(&p, pos2(left, y), Align2::LEFT_TOP, &date_short, 10.5, pal.faint);
                }
                y += 20.0;
                let body: String = up.body.chars().take(280).collect();
                if !body.trim().is_empty() {
                    y += paragraph(&p, clip, pos2(left, y), width, &body, 12.0, pal.muted) + 8.0;
                }
                y += 6.0;
            }
            y += 6.0;
        }

        // Downloads
        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "دانلود", 16.0, pal.title);
        y += 28.0;
        if !detail.archive_password.trim().is_empty() {
            let txt = format!("رمز فایل: {}", detail.archive_password);
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, &txt, 13.0, pal.text);
            let copy_r = Rect::from_min_size(pos2(right - 320.0, y), vec2(78.0, 26.0));
            let _ = copy_r;
            y += 26.0;
        }
        let logged_in = !self.cfg.cookie.is_empty() || !self.cfg.token.is_empty();
        if !logged_in {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "برای دانلود داخل لانچر وارد حساب ریترو شو؛ لینک خارجی در مرورگر هم باز می شود.", 12.0, pal.muted);
            y += 24.0;
        }

        // Listing parts
        let mut queued: Option<(u32, Option<i64>)> = None;
        if !detail.parts.is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "فایل های اصلی", 13.5, pal.title);
            y += 24.0;
            for (i, part) in detail.parts.iter().enumerate() {
                let row_rect = Rect::from_min_size(pos2(left, y), vec2(width, 48.0));
                if row_rect.bottom() > clip.top() && row_rect.top() < clip.bottom() {
                    p.rect_filled(row_rect, 0.0, pal.surface);
                    let label = if part.label.trim().is_empty() { format!("پارت {}", i + 1) } else { part.label.clone() };
                    ellipsis_line(&p, Rect::from_min_size(pos2(left + 250.0, row_rect.top() + 6.0), vec2(width - 260.0, 20.0)), &label, 13.0, pal.title, Align2::RIGHT_TOP);
                    let sub = if part.hosted { "روی سرور ریترو".to_string() } else { "لینک خارجی".to_string() };
                    ft(&p, pos2(left + 250.0, row_rect.top() + 26.0), Align2::LEFT_TOP, &sub, 11.0, pal.muted);
                    let dl_r = Rect::from_min_size(pos2(left + 8.0, row_rect.top() + 8.0), vec2(92.0, 32.0));
                    if button(ui, &p, clip, dl_r, "دانلود", Some("download"), BtnStyle::Primary, &pal, &self.icons, ("dl_part", detail.id, i)) {
                        queued = Some((i as u32 + 1, None));
                    }
                    let br_r = Rect::from_min_size(pos2(dl_r.right() + 8.0, row_rect.top() + 8.0), vec2(96.0, 32.0));
                    if button(ui, &p, clip, br_r, "مرورگر", Some("external"), BtnStyle::Ghost, &pal, &self.icons, ("br_part", detail.id, i)) {
                        let url = if part.hosted {
                            format!("{}/api/downloads/{}/go?part={}", base.trim_end_matches('/'), detail.slug, i + 1)
                        } else {
                            api::abs_url(&base, &part.url)
                        };
                        open_url(&url);
                    }
                }
                y += 54.0;
            }
        }
        if let Some((pi, ed)) = queued {
            if let Some(part) = detail.parts.get((pi - 1) as usize).cloned() {
                self.queue_download(&detail, pi, ed, &part, "");
            }
        }

        // Editions
        for (ei, ed) in detail.editions.iter().enumerate() {
            if ed.parts.is_empty() {
                continue;
            }
            let mut head = ed.title.clone();
            if head.trim().is_empty() {
                head = if ed.kind == "dlc" { "DLC".to_string() } else { "نسخه".to_string() };
            }
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, &head, 13.5, pal.title);
            let mut sub: Vec<String> = Vec::new();
            if !ed.platform_label.is_empty() {
                sub.push(ed.platform_label.clone());
            }
            if !ed.version.is_empty() {
                sub.push(format!("نسخه {}", ed.version));
            }
            if !ed.size_label.is_empty() {
                sub.push(ed.size_label.clone());
            }
            if !ed.file_format.is_empty() {
                sub.push(ed.file_format.clone());
            }
            if !sub.is_empty() {
                ft(&p, pos2(left, y + 2.0), Align2::LEFT_TOP, &sub.join(" · "), 11.5, pal.muted);
            }
            y += 24.0;
            if !ed.notes.trim().is_empty() {
                y += paragraph(&p, clip, pos2(left, y), width, &ed.notes, 12.0, pal.muted) + 6.0;
            }
            if !ed.archive_password.trim().is_empty() && detail.archive_password.trim().is_empty() {
                ft(&p, pos2(right, y), Align2::RIGHT_TOP, &format!("رمز فایل: {}", ed.archive_password), 12.0, pal.text);
                y += 22.0;
            }
            let mut picked: Option<u32> = None;
            for (i, part) in ed.parts.iter().enumerate() {
                let row_rect = Rect::from_min_size(pos2(left, y), vec2(width, 48.0));
                if row_rect.bottom() > clip.top() && row_rect.top() < clip.bottom() {
                    p.rect_filled(row_rect, 0.0, pal.surface);
                    let label = if part.label.trim().is_empty() { format!("پارت {}", i + 1) } else { part.label.clone() };
                    ellipsis_line(&p, Rect::from_min_size(pos2(left + 250.0, row_rect.top() + 6.0), vec2(width - 260.0, 20.0)), &label, 13.0, pal.title, Align2::RIGHT_TOP);
                    let sub2 = if part.hosted { "روی سرور ریترو".to_string() } else { "لینک خارجی".to_string() };
                    ft(&p, pos2(left + 250.0, row_rect.top() + 26.0), Align2::LEFT_TOP, &sub2, 11.0, pal.muted);
                    let dl_r = Rect::from_min_size(pos2(left + 8.0, row_rect.top() + 8.0), vec2(92.0, 32.0));
                    if button(ui, &p, clip, dl_r, "دانلود", Some("download"), BtnStyle::Primary, &pal, &self.icons, ("dl_ed", detail.id, ei, i)) {
                        picked = Some(i as u32 + 1);
                    }
                    let br_r = Rect::from_min_size(pos2(dl_r.right() + 8.0, row_rect.top() + 8.0), vec2(96.0, 32.0));
                    if button(ui, &p, clip, br_r, "مرورگر", Some("external"), BtnStyle::Ghost, &pal, &self.icons, ("br_ed", detail.id, ei, i)) {
                        let url = if part.hosted {
                            let listing_url = if detail.url_path.is_empty() {
                                format!("{}/downloads/{}", base.trim_end_matches('/'), detail.slug)
                            } else {
                                api::abs_url(&base, &detail.url_path)
                            };
                            listing_url
                        } else {
                            api::abs_url(&base, &part.url)
                        };
                        open_url(&url);
                    }
                }
                y += 54.0;
            }
            if let Some(pi) = picked {
                if let Some(part) = ed.parts.get((pi - 1) as usize).cloned() {
                    self.queue_download(&detail, pi, Some(ed.id), &part, &head);
                }
            }
            y += 8.0;
        }

        if detail.parts.is_empty() && detail.editions.iter().all(|e| e.parts.is_empty()) {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "لینک دانلودی برای این آیتم ثبت نشده است.", 13.0, pal.muted);
            y += 26.0;
        }

        // Reviews & rating
        y += 10.0;
        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "نظرها و امتیاز", 16.0, pal.title);
        y += 28.0;
        if detail.rating_count > 0 {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, &format!("میانگین {:.1} از 5 ({} رای)", detail.rating_avg, detail.rating_count), 12.0, pal.muted);
            y += 22.0;
        }
        let logged_rev = !self.cfg.cookie.is_empty() || !self.cfg.token.is_empty();
        if logged_rev {
            let mut rx = right;
            for star in 1..=5i64 {
                let r = Rect::from_min_size(pos2(rx - 34.0, y), vec2(32.0, 28.0));
                rx -= 36.0;
                let active = self.rating_value == star;
                if button(ui, &p, clip, r, &format!("{}", star), None, if active { BtnStyle::Primary } else { BtnStyle::Ghost }, &pal, &self.icons, ("star_rate", star)) {
                    self.rating_value = star;
                }
            }
            if self.rating_value > 0 {
                let rb = Rect::from_min_size(pos2(rx - 96.0, y), vec2(92.0, 28.0));
                if button(ui, &p, clip, rb, "ثبت امتیاز", None, BtnStyle::Ghost, &pal, &self.icons, "rate_send") {
                    let v = self.rating_value;
                    self.post_rating(v);
                }
            }
            y += 36.0;
            let input_w = (width - 124.0).max(120.0);
            let inp = Rect::from_min_size(pos2(left + 124.0, y), vec2(input_w, 32.0));
            ui.put(inp, egui::TextEdit::singleline(&mut self.comment_input).desired_width(input_w).hint_text(fa("نظرت را بنویس...")));
            let send = Rect::from_min_size(pos2(left, y), vec2(112.0, 32.0));
            let label = if self.post_busy { "در حال ارسال..." } else { "ارسال نظر" };
            if button(ui, &p, clip, send, label, None, BtnStyle::Primary, &pal, &self.icons, "comment_send") {
                self.post_comment();
            }
            y += 42.0;
        } else {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "برای امتیاز و نظر، از بخش حساب وارد شو.", 12.0, pal.muted);
            y += 26.0;
        }
        if self.comments_loading && self.comments.items.is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "در حال خواندن نظرها...", 12.0, pal.muted);
            y += 24.0;
        }
        for c in self.comments.items.iter().take(6) {
            let mut head = c.author.clone();
            if c.rating > 0 {
                head.push_str(&format!("  ·  {} از 5", c.rating));
            }
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, &head, 12.0, pal.accent);
            y += 18.0;
            let body: String = c.body.chars().take(300).collect();
            y += paragraph(&p, clip, pos2(left, y), width, &body, 12.0, pal.text) + 8.0;
            y += 6.0;
        }
        if !self.comments_loading && self.comments.items.is_empty() {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "هنوز نظری ثبت نشده.", 12.0, pal.muted);
            y += 24.0;
        }

        self.content_height = (y + self.scroll - content.top() + PAD).max(0.0);
    }

    // --- library screen ----------------------------------------------------------------

    fn draw_library(&mut self, ui: &mut egui::Ui, content: Rect) {
        let pal = self.pal.clone();
        let p = ui.painter().with_clip_rect(content);
        let left = content.left() + PAD;
        let right = content.right() - PAD;
        let width = right - left;
        let clip = content;
        let mut y = content.top() + PAD - self.scroll;

        // Tabs (right to left)
        let tabs: [(&str, LibTab); 4] = [
            ("در حال دانلود", LibTab::Downloading),
            ("نصب شده", LibTab::Installed),
            ("محبوب ها", LibTab::Favourites),
            ("ویش‌لیست", LibTab::Wishlist),
        ];
        let mut tx = right;
        for (i, (label, tab)) in tabs.iter().enumerate() {
            let w = 134.0;
            let rect = Rect::from_min_size(pos2(tx - w, y), vec2(w, 36.0));
            tx -= w + 6.0;
            let active = self.lib_tab == *tab;
            if button(ui, &p, clip, rect, label, None, if active { BtnStyle::Primary } else { BtnStyle::Ghost }, &pal, &self.icons, ("libtab", i)) {
                self.lib_tab = *tab;
                self.scroll = 0.0;
                self.content_height = 0.0;
            }
        }
        y += 50.0;

        // Release 116: library search and sort, shared by installed, favourites and wishlist.
        if self.lib_tab != LibTab::Downloading {
            let search_w = (width * 0.34).clamp(180.0, 320.0);
            let search_rect = Rect::from_min_size(pos2(right - search_w, y), vec2(search_w, 34.0));
            p.rect_filled(search_rect, 0.0, pal.surface2);
            p.rect_stroke(search_rect, 0.0, Stroke::new(1.0, Color32::from_rgb(0x2a, 0x2a, 0x2a)));
            let edit_rect = Rect::from_min_max(search_rect.min, pos2(search_rect.right() - 30.0, search_rect.bottom()));
            ui.put(
                edit_rect.shrink2(vec2(8.0, 5.0)),
                egui::TextEdit::singleline(&mut self.lib_query)
                    .frame(false)
                    .desired_width((edit_rect.width() - 16.0).max(40.0))
                    .hint_text(fa("جستجو در کتابخانه")),
            );
            if !self.lib_query.is_empty() {
                let clear_rect = Rect::from_center_size(pos2(search_rect.right() - 16.0, search_rect.center().y), vec2(16.0, 16.0));
                let c_resp = ui.interact(clear_rect, egui::Id::new("lib_q_clear"), Sense::click());
                self.icons.draw(&p, "x", clear_rect, if c_resp.hovered() { pal.accent } else { pal.muted });
                if c_resp.clicked() {
                    self.lib_query.clear();
                }
            }
            let mut sx = search_rect.left() - 8.0;
            let sort_labels = ["آخرین اجرا", "نام", "بیشترین بازی"];
            for (i, label) in sort_labels.iter().enumerate() {
                let w = 92.0;
                let rect = Rect::from_min_size(pos2(sx - w, y), vec2(w, 34.0));
                sx -= w + 6.0;
                let active = self.lib_sort == (i as u8 + 1);
                if button(ui, &p, clip, rect, label, None, if active { BtnStyle::Primary } else { BtnStyle::Ghost }, &pal, &self.icons, ("libsort", i)) {
                    self.lib_sort = if active { 0 } else { i as u8 + 1 };
                    self.scroll = 0.0;
                    self.content_height = 0.0;
                }
            }
            y += 44.0;
        }

        match self.lib_tab {
            LibTab::Downloading => {
                let entries: Vec<Arc<DlEntry>> = self.downloads.clone();
                // Release 116: queue controls — pause all, resume all, clear finished.
                let mut active_count = 0usize;
                let mut paused_count = 0usize;
                let mut finished_count = 0usize;
                for entry in &entries {
                    let st = entry.status.lock().map(|g| g.clone()).unwrap_or_default();
                    match st.state {
                        DlState::Running | DlState::Queued => active_count += 1,
                        DlState::Paused | DlState::Failed => paused_count += 1,
                        DlState::Done | DlState::Cancelled => finished_count += 1,
                        _ => {}
                    }
                }
                if !entries.is_empty() {
                    let mut qx = right;
                    if finished_count > 0 {
                        let rect = Rect::from_min_size(pos2(qx - 160.0, y), vec2(160.0, 32.0));
                        if button(ui, &p, clip, rect, "پاک کردن تمام شده ها", Some("trash"), BtnStyle::Ghost, &pal, &self.icons, "queue_clear_done") {
                            self.downloads.retain(|e| {
                                let st = e.status.lock().map(|g| g.state).unwrap_or(DlState::Cancelled);
                                !matches!(st, DlState::Done | DlState::Cancelled)
                            });
                            self.persist_queue();
                            self.say("دانلودهای تمام شده از لیست پاک شد.");
                        }
                        qx -= 166.0;
                    }
                    if paused_count > 0 {
                        let rect = Rect::from_min_size(pos2(qx - 104.0, y), vec2(104.0, 32.0));
                        if button(ui, &p, clip, rect, "ادامه همه", Some("play"), BtnStyle::Primary, &pal, &self.icons, "queue_resume_all") {
                            for entry in &entries {
                                let st = entry.status.lock().map(|g| g.state).unwrap_or(DlState::Cancelled);
                                if matches!(st, DlState::Paused | DlState::Failed) {
                                    entry.flags.paused.store(false, std::sync::atomic::Ordering::SeqCst);
                                    entry.flags.cancelled.store(false, std::sync::atomic::Ordering::SeqCst);
                                    if !entry.flags.active.load(std::sync::atomic::Ordering::SeqCst) {
                                        self.start_entry(entry);
                                    }
                                }
                            }
                            self.persist_queue();
                        }
                        qx -= 110.0;
                    }
                    if active_count > 0 {
                        let rect = Rect::from_min_size(pos2(qx - 104.0, y), vec2(104.0, 32.0));
                        if button(ui, &p, clip, rect, "توقف همه", Some("clock"), BtnStyle::Ghost, &pal, &self.icons, "queue_pause_all") {
                            for entry in &entries {
                                let st = entry.status.lock().map(|g| g.state).unwrap_or(DlState::Cancelled);
                                if matches!(st, DlState::Running | DlState::Queued) {
                                    entry.flags.paused.store(true, std::sync::atomic::Ordering::SeqCst);
                                    if let Ok(mut g) = entry.status.lock() {
                                        if g.state == DlState::Queued {
                                            g.state = DlState::Paused;
                                        }
                                    }
                                }
                            }
                            self.persist_queue();
                        }
                    }
                    ft(&p, pos2(left + 4.0, y + 8.0), Align2::LEFT_TOP, &format!("{} در حال دانلود · {} متوقف", active_count, paused_count), 12.0, pal.muted);
                    y += 42.0;
                }
                if entries.is_empty() {
                    ft(&p, pos2(right, y), Align2::RIGHT_TOP, "هیچ دانلودی در صف نیست.", 14.0, pal.muted);
                    y += 30.0;
                }
                let mut action: Option<(u64, u8)> = None;
                for entry in &entries {
                    let st = entry.status.lock().map(|g| g.clone()).unwrap_or_default();
                    let row_h = 92.0;
                    let row = Rect::from_min_size(pos2(left, y), vec2(width, row_h));
                    if row.bottom() > clip.top() && row.top() < clip.bottom() {
                        p.rect_filled(row, 0.0, pal.surface);
                        // cover thumb (right)
                        let thumb = Rect::from_min_size(pos2(right - 116.0, y + 12.0), vec2(104.0, 58.0));
                        let curl = entry.cover.clone();
                        self.covers.want(&curl);
                        p.rect_filled(thumb, 0.0, pal.surface2);
                        self.covers.paint_cover(&p, &curl, thumb);
                        // title + state
                        let info_right = thumb.left() - 12.0;
                        ellipsis_line(&p, Rect::from_min_size(pos2(left + 420.0, y + 10.0), vec2((info_right - left - 420.0).max(120.0), 22.0)), &entry.title, 14.0, pal.title, Align2::RIGHT_TOP);
                        let state_txt = state_label(st.state);
                        let state_color = match st.state {
                            DlState::Failed => Color32::from_rgb(255, 140, 140),
                            DlState::Done => pal.accent,
                            _ => pal.muted,
                        };
                        ft(&p, pos2(info_right, y + 34.0), Align2::RIGHT_TOP, state_txt, 12.0, state_color);
                        if !st.error.is_empty() {
                            ellipsis_line(&p, Rect::from_min_size(pos2(left + 300.0, y + 52.0), vec2((info_right - left - 300.0).max(120.0), 18.0)), &st.error, 11.5, Color32::from_rgb(255, 140, 140), Align2::RIGHT_TOP);
                        } else if !st.message.is_empty() {
                            ellipsis_line(&p, Rect::from_min_size(pos2(left + 300.0, y + 52.0), vec2((info_right - left - 300.0).max(120.0), 18.0)), &st.message, 11.5, pal.muted, Align2::RIGHT_TOP);
                        } else if st.total > 0 {
                            let frac = st.done as f32 / st.total as f32;
                            let bar = Rect::from_min_size(pos2(left + 300.0, y + 62.0), vec2((info_right - left - 300.0).max(120.0), 8.0));
                            progress_bar(&p, bar, frac, &pal);
                            let stats = format!(
                                "{} / {}  ·  {:.1}%  ·  {}",
                                download::human_size(st.done),
                                download::human_size(st.total),
                                frac * 100.0,
                                speed_label(st.speed)
                            );
                            ft(&p, pos2(left + 300.0, y + 72.0), Align2::LEFT_TOP, &stats, 11.0, pal.muted);
                        } else if st.state == DlState::Running {
                            ft(&p, pos2(left + 300.0, y + 62.0), Align2::LEFT_TOP, &format!("{} دانلود شده", download::human_size(st.done)), 11.5, pal.muted);
                        }
                        // buttons on the left
                        let mut bx = left + 12.0;
                        match st.state {
                            DlState::Running | DlState::Queued => {
                                if button(ui, &p, clip, Rect::from_min_size(pos2(bx, y + 28.0), vec2(84.0, 32.0)), "توقف", Some("clock"), BtnStyle::Ghost, &pal, &self.icons, ("dl_pause", entry.key)) {
                                    action = Some((entry.key, 1));
                                }
                                bx += 90.0;
                                if button(ui, &p, clip, Rect::from_min_size(pos2(bx, y + 28.0), vec2(84.0, 32.0)), "لغو", Some("x"), BtnStyle::Danger, &pal, &self.icons, ("dl_cancel", entry.key)) {
                                    action = Some((entry.key, 2));
                                }
                            }
                            DlState::Paused | DlState::Failed => {
                                if button(ui, &p, clip, Rect::from_min_size(pos2(bx, y + 28.0), vec2(84.0, 32.0)), "ادامه", Some("play"), BtnStyle::Primary, &pal, &self.icons, ("dl_resume", entry.key)) {
                                    action = Some((entry.key, 3));
                                }
                                bx += 90.0;
                                if button(ui, &p, clip, Rect::from_min_size(pos2(bx, y + 28.0), vec2(84.0, 32.0)), "حذف", Some("trash"), BtnStyle::Danger, &pal, &self.icons, ("dl_remove", entry.key)) {
                                    action = Some((entry.key, 4));
                                }
                            }
                            DlState::Done => {
                                if button(ui, &p, clip, Rect::from_min_size(pos2(bx, y + 28.0), vec2(104.0, 32.0)), "باز کردن پوشه", Some("folder"), BtnStyle::Ghost, &pal, &self.icons, ("dl_open", entry.key)) {
                                    action = Some((entry.key, 5));
                                }
                                bx += 110.0;
                                if button(ui, &p, clip, Rect::from_min_size(pos2(bx, y + 28.0), vec2(76.0, 32.0)), "حذف", None, BtnStyle::Ghost, &pal, &self.icons, ("dl_remove", entry.key)) {
                                    action = Some((entry.key, 4));
                                }
                            }
                            _ => {
                                if button(ui, &p, clip, Rect::from_min_size(pos2(bx, y + 28.0), vec2(76.0, 32.0)), "حذف", Some("trash"), BtnStyle::Ghost, &pal, &self.icons, ("dl_remove", entry.key)) {
                                    action = Some((entry.key, 4));
                                }
                            }
                        }
                        // progress bar under the whole row for running/paused
                        if matches!(st.state, DlState::Running | DlState::Paused | DlState::Queued | DlState::Extracting) && st.total > 0 {
                            let bar = Rect::from_min_size(pos2(left, row.bottom() - 4.0), vec2(width, 4.0));
                            progress_bar(&p, bar, st.done as f32 / st.total as f32, &pal);
                        }
                    }
                    y += row_h + 10.0;
                }
                if let Some((key, act)) = action {
                    self.handle_dl_action(key, act);
                }
                // One-click install jobs (download all parts -> extract/crack or backup+copy)
                let jobs: Vec<InstallJob> = self.install_jobs.clone();
                for job in &jobs {
                    let row_h = 82.0;
                    let row = Rect::from_min_size(pos2(left, y), vec2(width, row_h));
                    if row.bottom() > clip.top() && row.top() < clip.bottom() {
                        p.rect_filled(row, 6.0, pal.surface);
                        ellipsis_line(&p, Rect::from_min_size(pos2(left + 150.0, y + 8.0), vec2((width - 170.0).max(120.0), 22.0)), &job.title, 13.5, pal.title, Align2::RIGHT_TOP);
                        let steam_job = job.mode == 3;
                        let (phase_txt, col) = match job.phase {
                            0 => (if steam_job { "در حال دانلود بکاپ استیم" } else { "در حال دانلود برای نصب" }, pal.muted),
                            1 => (if steam_job { "در حال نصب در استیم" } else { "در حال استخراج و نصب" }, pal.muted),
                            2 => (if steam_job { "در استیم نصب شد" } else { "نصب شد" }, pal.accent),
                            _ => ("خطا", Color32::from_rgb(255, 140, 140)),
                        };
                        ft(&p, pos2(right - 14.0, y + 32.0), Align2::RIGHT_TOP, phase_txt, 11.5, col);
                        ellipsis_line(&p, Rect::from_min_size(pos2(left + 150.0, y + 32.0), vec2((width - 190.0).max(100.0), 18.0)), &job.message, 11.0, pal.muted, Align2::RIGHT_CENTER);
                        let mut frac = 0.0f32;
                        if job.phase == 0 {
                            let mut t = 0u64;
                            let mut d = 0u64;
                            for k in &job.keys {
                                if let Some(e) = self.downloads.iter().find(|e| e.key == *k) {
                                    let st = e.status.lock().map(|g| g.clone()).unwrap_or_default();
                                    t += st.total;
                                    d += st.done;
                                }
                            }
                            if t > 0 {
                                frac = d as f32 / t as f32;
                            }
                        } else if job.phase == 1 {
                            frac = 0.5;
                        } else if job.phase == 2 {
                            frac = 1.0;
                        }
                        let bar = Rect::from_min_size(pos2(left + 14.0, row.bottom() - 12.0), vec2((width - 28.0).max(40.0), 5.0));
                        progress_bar(&p, bar, frac, &pal);
                        if job.phase >= 2 {
                            let rb = Rect::from_min_size(pos2(left + 8.0, y + 10.0), vec2(84.0, 30.0));
                            if button(ui, &p, clip, rb, "حذف", Some("trash"), BtnStyle::Ghost, &pal, &self.icons, ("job_rm", job.id)) {
                                self.install_jobs.retain(|j| j.id != job.id);
                            }
                        }
                    }
                    y += row_h + 10.0;
                }
            }
            LibTab::Installed => {
                let scan_label = if self.scan_busy { "در حال بررسی..." } else { "بازی های دانلودشده را پیدا کن" };
                let b_scan = Rect::from_min_size(pos2(right - 236.0, y), vec2(236.0, 34.0));
                let mut do_default = false;
                let mut do_pick = false;
                if button(ui, &p, clip, b_scan, scan_label, Some("search"), BtnStyle::Primary, &pal, &self.icons, "inst_scan_default") {
                    do_default = true;
                }
                let b_pick = Rect::from_min_size(pos2(b_scan.left() - 12.0 - 116.0, y), vec2(116.0, 34.0));
                if button(ui, &p, clip, b_pick, "پوشه دیگر", Some("folder"), BtnStyle::Ghost, &pal, &self.icons, "inst_scan_pick") {
                    do_pick = true;
                }
                if !self.scan_busy && do_default {
                    self.scan_default_dir();
                } else if !self.scan_busy && do_pick {
                    self.scan_picked_dir();
                }
                y += 46.0;

                let filter_q = self.lib_query.trim().to_lowercase();
                let items: Vec<store::InstalledItem> = self
                    .installed
                    .iter()
                    .filter(|it| {
                        filter_q.is_empty()
                            || it.title.to_lowercase().contains(&filter_q)
                            || it.path.to_lowercase().contains(&filter_q)
                    })
                    .cloned()
                    .collect();
                if items.is_empty() {
                    ft(&p, pos2(right, y), Align2::RIGHT_TOP, "هنوز چیزی نصب نشده.", 14.0, pal.muted);
                    y += 30.0;
                }
                // Editions of the same game share a group; scanned copies with a
                // version/crack show inside a versions section instead of merging.
                let mut groups: Vec<(String, String, Vec<store::InstalledItem>)> = Vec::new();
                for it in &items {
                    let key = detect::group_key(&it.title);
                    if let Some(g) = groups.iter_mut().find(|g| g.0 == key) {
                        g.2.push(it.clone());
                    } else {
                        groups.push((key, it.title.clone(), vec![it.clone()]));
                    }
                }
                let sort_mode = self.lib_sort;
                if sort_mode != 0 {
                    let play = &self.playtime;
                    groups.sort_by(|a, b| {
                        let a_path = a.2.first().map(|i| i.path.as_str()).unwrap_or("");
                        let b_path = b.2.first().map(|i| i.path.as_str()).unwrap_or("");
                        match sort_mode {
                            1 => library::last_played_for(play, a_path)
                                .cmp(&library::last_played_for(play, b_path))
                                .reverse(),
                            2 => a.1.to_lowercase().cmp(&b.1.to_lowercase()),
                            _ => library::seconds_for(play, a_path)
                                .cmp(&library::seconds_for(play, b_path))
                                .reverse(),
                        }
                    });
                }
                let mut remove: Option<String> = None;
                let mut open: Option<String> = None;
                let mut restore: Option<String> = None;
                for (_key, title, group) in &groups {
                    let has_editions = group.len() > 1
                        || group.iter().any(|i| !i.version.trim().is_empty() || !i.crack.trim().is_empty());
                    if !has_editions {
                        let it = &group[0];
                        let row = Rect::from_min_size(pos2(left, y), vec2(width, 64.0));
                        if row.bottom() > clip.top() && row.top() < clip.bottom() {
                            p.rect_filled(row, 0.0, pal.surface);
                            self.icons.draw(&p, kind_icon(&it.kind_label), Rect::from_min_size(pos2(right - 34.0, y + 18.0), vec2(20.0, 20.0)), pal.faint);
                            ellipsis_line(&p, Rect::from_min_size(pos2(left + 320.0, y + 8.0), vec2(width - 364.0, 22.0)), title, 13.5, pal.title, Align2::RIGHT_TOP);
                            ellipsis_line(&p, Rect::from_min_size(pos2(left + 320.0, y + 34.0), vec2((width - 540.0).max(60.0), 18.0)), &it.path, 11.0, pal.muted, Align2::RIGHT_TOP);
                            {
                                let secs = library::seconds_for(&self.playtime, &it.path);
                                let running = self.running.iter().any(|r| r.path == it.path || r.title == it.title);
                                let badge = if running { "در حال اجرا".to_string() } else { library::format_playtime(secs) };
                                if !badge.is_empty() {
                                    ellipsis_line(&p, Rect::from_min_size(pos2(right - 208.0, y + 34.0), vec2(164.0, 18.0)), &badge, 11.0, if running { pal.accent } else { pal.muted }, Align2::RIGHT_TOP);
                                }
                            }
                            let has_bak = !it.backup.is_empty();
                            let mut do_launch = false;
                            if button(ui, &p, clip, Rect::from_min_size(pos2(left + 12.0, y + 16.0), vec2(76.0, 32.0)), "اجرا", Some("play"), BtnStyle::Primary, &pal, &self.icons, ("inst_run", &it.path)) {
                                do_launch = true;
                            }
                            if button(ui, &p, clip, Rect::from_min_size(pos2(left + 94.0, y + 16.0), vec2(104.0, 32.0)), "باز کردن پوشه", Some("folder"), BtnStyle::Ghost, &pal, &self.icons, ("inst_open", &it.path)) {
                                open = Some(it.path.clone());
                            }
                            if has_bak {
                                if button(ui, &p, clip, Rect::from_min_size(pos2(left + 204.0, y + 16.0), vec2(106.0, 32.0)), "بازگردانی پشتیبان", Some("clock"), BtnStyle::Ghost, &pal, &self.icons, ("inst_restore", &it.path)) {
                                    restore = Some(it.backup.clone());
                                }
                            } else if button(ui, &p, clip, Rect::from_min_size(pos2(left + 204.0, y + 16.0), vec2(76.0, 32.0)), "حذف", Some("trash"), BtnStyle::Ghost, &pal, &self.icons, ("inst_remove", &it.path)) {
                                remove = Some(it.path.clone());
                            }
                            if do_launch {
                                self.launch_installed(it);
                            }
                        }
                        y += 72.0;
                        continue;
                    }
                    let head = Rect::from_min_size(pos2(left, y), vec2(width, 44.0));
                    if head.bottom() > clip.top() && head.top() < clip.bottom() {
                        self.icons.draw(&p, kind_icon(&group[0].kind_label), Rect::from_min_size(pos2(right - 34.0, y + 6.0), vec2(20.0, 20.0)), pal.accent);
                        ellipsis_line(&p, Rect::from_min_size(pos2(left + 140.0, y + 4.0), vec2(width - 188.0, 22.0)), title, 14.5, pal.title, Align2::RIGHT_TOP);
                        ft(&p, pos2(right - 44.0, y + 26.0), Align2::RIGHT_TOP, "نسخه‌ها", 11.0, pal.accent);
                        let cnt = format!("{} نسخه", group.len());
                        ft(&p, pos2(left + 14.0, y + 25.0), Align2::LEFT_TOP, &cnt, 11.0, pal.muted);
                    }
                    y += 48.0;
                    for it in group {
                        let row = Rect::from_min_size(pos2(left, y), vec2(width, 56.0));
                        if row.bottom() > clip.top() && row.top() < clip.bottom() {
                            p.rect_filled(row, 0.0, pal.surface);
                            let ver_txt = if it.version.trim().is_empty() { "بدون نسخه".to_string() } else { it.version.clone() };
                            let ver_col = if it.version.trim().is_empty() { pal.faint } else { pal.title };
                            ft(&p, pos2(right - 14.0, y + 14.0), Align2::RIGHT_TOP, &ver_txt, 12.5, ver_col);
                            if !it.crack.trim().is_empty() {
                                let vw = p.layout_no_wrap(fa(&ver_txt), font(12.5), ver_col).size().x;
                                let gw = p.layout_no_wrap(fa(&it.crack), font(11.0), pal.accent).size().x;
                                let badge_right = right - 14.0 - vw - 10.0;
                                let badge = Rect::from_min_size(pos2(badge_right - gw - 14.0, y + 11.0), vec2(gw + 14.0, 20.0));
                                p.rect_filled(badge, 0.0, pal.surface2);
                                ft(&p, badge.center(), Align2::CENTER_CENTER, &it.crack, 11.0, pal.accent);
                            }
                            ellipsis_line(&p, Rect::from_min_size(pos2(left + 320.0, y + 34.0), vec2((width - 540.0).max(60.0), 16.0)), &it.path, 10.5, pal.muted, Align2::RIGHT_TOP);
                            {
                                let secs = library::seconds_for(&self.playtime, &it.path);
                                let running = self.running.iter().any(|r| r.path == it.path || r.title == it.title);
                                let badge = if running { "در حال اجرا".to_string() } else { library::format_playtime(secs) };
                                if !badge.is_empty() {
                                    ellipsis_line(&p, Rect::from_min_size(pos2(right - 208.0, y + 34.0), vec2(164.0, 16.0)), &badge, 11.0, if running { pal.accent } else { pal.muted }, Align2::RIGHT_TOP);
                                }
                            }
                            let has_bak = !it.backup.is_empty();
                            let mut do_launch = false;
                            if button(ui, &p, clip, Rect::from_min_size(pos2(left + 12.0, y + 12.0), vec2(76.0, 32.0)), "اجرا", Some("play"), BtnStyle::Primary, &pal, &self.icons, ("inst_run", &it.path)) {
                                do_launch = true;
                            }
                            if button(ui, &p, clip, Rect::from_min_size(pos2(left + 94.0, y + 12.0), vec2(104.0, 32.0)), "باز کردن پوشه", Some("folder"), BtnStyle::Ghost, &pal, &self.icons, ("inst_open", &it.path)) {
                                open = Some(it.path.clone());
                            }
                            if has_bak {
                                if button(ui, &p, clip, Rect::from_min_size(pos2(left + 204.0, y + 12.0), vec2(106.0, 32.0)), "بازگردانی پشتیبان", Some("clock"), BtnStyle::Ghost, &pal, &self.icons, ("inst_restore", &it.path)) {
                                    restore = Some(it.backup.clone());
                                }
                            } else if button(ui, &p, clip, Rect::from_min_size(pos2(left + 204.0, y + 12.0), vec2(76.0, 32.0)), "حذف", Some("trash"), BtnStyle::Ghost, &pal, &self.icons, ("inst_remove", &it.path)) {
                                remove = Some(it.path.clone());
                            }
                            if do_launch {
                                self.launch_installed(it);
                            }
                        }
                        y += 62.0;
                    }
                    y += 8.0;
                }
                if let Some(pth) = open {
                    open_folder(Path::new(&pth));
                }
                if let Some(pth) = remove {
                    self.installed.retain(|i| i.path != pth);
                    store::save_installed(&self.installed);
                }
                if let Some(bpath) = restore {
                    let tx = self.tx.clone();
                    let ctx = self.ctx.clone();
                    std::thread::spawn(move || {
                        let res = install::restore_backup(Path::new(&bpath));
                        let _ = tx.send(Msg::Restore(res, bpath));
                        ctx.request_repaint();
                    });
                }
            }
            LibTab::Favourites => {
                let base = self.cfg.base_url.clone();
                let fav_q = self.lib_query.trim().to_lowercase();
                let mut items: Vec<store::FavItem> = self.favs.clone();
                if !fav_q.is_empty() {
                    items.retain(|f| {
                        f.title.to_lowercase().contains(&fav_q) || f.kind_label.to_lowercase().contains(&fav_q)
                    });
                }
                if self.lib_sort == 2 {
                    items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
                }
                if items.is_empty() {
                    ft(&p, pos2(right, y), Align2::RIGHT_TOP, "کتابخانه خالی است؛ از صفحه هر آیتم آن را اضافه کن.", 14.0, pal.muted);
                    y += 30.0;
                }
                let cw = CARD_W;
                let ch = CARD_H;
                let gap = 12.0;
                let cols = (((width + gap) / (cw + gap)).floor() as usize).max(1);
                let mut remove_slug: Option<String> = None;
                let mut open_id: Option<i64> = None;
                for chunk in items.chunks(cols) {
                    if y + ch > clip.top() && y < clip.bottom() {
                        for (i, fav) in chunk.iter().enumerate() {
                            let x = right - cw - (i as f32) * (cw + gap);
                            let rect = Rect::from_min_size(pos2(x, y), vec2(cw, ch));
                            self.covers.want(&fav.cover);
                            let cover_h = (cw * 1.5).min(ch - 44.0);
                            let cover_rect = Rect::from_min_size(rect.min, vec2(cw, cover_h));
                            p.rect_filled(cover_rect, 0.0, pal.surface2);
                            self.covers.paint_cover(&p, &fav.cover, cover_rect);
                            ellipsis_line(&p, Rect::from_min_size(pos2(rect.left(), cover_rect.bottom() + 8.0), vec2(cw, 19.0)), &fav.title, 13.0, pal.title, Align2::RIGHT_TOP);
                            ellipsis_line(&p, Rect::from_min_size(pos2(rect.left(), cover_rect.bottom() + 30.0), vec2(cw, 17.0)), &fav.kind_label, 11.0, pal.accent, Align2::RIGHT_TOP);
                            let resp = ui.interact(rect, egui::Id::new(("favcard", fav.slug.clone())), Sense::click());
                            if resp.clicked() {
                                open_id = Some(fav.id);
                            }
                            let xr = Rect::from_min_size(pos2(rect.left() + 6.0, rect.top() + 6.0), vec2(24.0, 24.0));
                            let xresp = ui.interact(xr, egui::Id::new(("favremove", fav.slug.clone())), Sense::click());
                            p.rect_filled(xr, 0.0, if xresp.hovered() { Color32::from_rgb(0x3a, 0x18, 0x18) } else { Color32::from_rgb(0x0b, 0x0b, 0x0b) });
                            self.icons.draw(&p, "x", Rect::from_center_size(xr.center(), vec2(12.0, 12.0)), pal.text);
                            if xresp.clicked() {
                                remove_slug = Some(fav.slug.clone());
                            }
                        }
                    }
                    y += ch + gap;
                }
                if let Some(slug) = remove_slug {
                    self.favs.retain(|f| f.slug != slug);
                    store::save_favs(&self.favs);
                }
                if let Some(id) = open_id {
                    self.open_detail(id);
                    return;
                }
                let _ = base;
            }
            LibTab::Wishlist => {
                let wish_q = self.lib_query.trim().to_lowercase();
                let mut items: Vec<store::WishItem> = self.wishlist.clone();
                if !wish_q.is_empty() {
                    items.retain(|w| {
                        w.title.to_lowercase().contains(&wish_q) || w.kind_label.to_lowercase().contains(&wish_q)
                    });
                }
                if self.lib_sort == 2 {
                    items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
                }
                if items.is_empty() {
                    ft(&p, pos2(right, y), Align2::RIGHT_TOP, "ویش‌لیست خالی است؛ از صفحه هر آیتم آن را اضافه کن.", 14.0, pal.muted);
                    y += 30.0;
                }
                let cw = CARD_W;
                let ch = CARD_H;
                let gap = 12.0;
                let cols = (((width + gap) / (cw + gap)).floor() as usize).max(1);
                let mut remove_slug: Option<String> = None;
                let mut open_id: Option<i64> = None;
                for chunk in items.chunks(cols) {
                    if y + ch > clip.top() && y < clip.bottom() {
                        for (i, wish) in chunk.iter().enumerate() {
                            let x = right - cw - (i as f32) * (cw + gap);
                            let rect = Rect::from_min_size(pos2(x, y), vec2(cw, ch));
                            self.covers.want(&wish.cover);
                            let cover_h = (cw * 1.5).min(ch - 44.0);
                            let cover_rect = Rect::from_min_size(rect.min, vec2(cw, cover_h));
                            p.rect_filled(cover_rect, 6.0, pal.surface2);
                            self.covers.paint_cover(&p, &wish.cover, cover_rect);
                            ellipsis_line(&p, Rect::from_min_size(pos2(rect.left(), cover_rect.bottom() + 8.0), vec2(cw, 19.0)), &wish.title, 13.0, pal.title, Align2::RIGHT_TOP);
                            ellipsis_line(&p, Rect::from_min_size(pos2(rect.left(), cover_rect.bottom() + 30.0), vec2(cw, 17.0)), &wish.kind_label, 11.0, pal.accent, Align2::RIGHT_TOP);
                            let resp = ui.interact(rect, egui::Id::new(("wishcard", wish.slug.clone())), Sense::click());
                            if resp.clicked() {
                                open_id = Some(wish.id);
                            }
                            let xr = Rect::from_min_size(pos2(rect.left() + 6.0, rect.top() + 6.0), vec2(24.0, 24.0));
                            let xresp = ui.interact(xr, egui::Id::new(("wishremove", wish.slug.clone())), Sense::click());
                            p.rect_filled(xr, 4.0, if xresp.hovered() { Color32::from_rgb(0x3a, 0x18, 0x18) } else { pal.surface2 });
                            self.icons.draw(&p, "x", Rect::from_center_size(xr.center(), vec2(12.0, 12.0)), pal.text);
                            if xresp.clicked() {
                                remove_slug = Some(wish.slug.clone());
                            }
                        }
                    }
                    y += ch + gap;
                }
                if let Some(slug) = remove_slug {
                    self.wishlist.retain(|w| w.slug != slug);
                    store::save_wishlist(&self.wishlist);
                }
                if let Some(id) = open_id {
                    self.open_detail(id);
                    return;
                }
            }
        }

        self.content_height = (y + self.scroll - content.top() + PAD).max(0.0);
    }

    fn handle_dl_action(&mut self, key: u64, act: u8) {
        let entry = match self.downloads.iter().find(|e| e.key == key) {
            Some(e) => e.clone(),
            None => return,
        };
        let state = entry.status.lock().map(|g| g.state).unwrap_or(DlState::Cancelled);
        match act {
            1 => {
                // pause
                entry.flags.paused.store(true, std::sync::atomic::Ordering::SeqCst);
                if let Ok(mut st) = entry.status.lock() {
                    if st.state == DlState::Queued {
                        st.state = DlState::Paused;
                    }
                }
                self.persist_queue();
            }
            2 => {
                // cancel
                entry.flags.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
                if state == DlState::Queued || state == DlState::Paused || state == DlState::Failed {
                    // not active: clear the partial immediately
                    if let Ok(mut st) = entry.status.lock() {
                        st.state = DlState::Cancelled;
                    }
                }
                self.persist_queue();
            }
            3 => {
                // resume / retry
                entry.flags.paused.store(false, std::sync::atomic::Ordering::SeqCst);
                entry.flags.cancelled.store(false, std::sync::atomic::Ordering::SeqCst);
                if !entry.flags.active.load(std::sync::atomic::Ordering::SeqCst) {
                    self.start_entry(&entry);
                }
                self.persist_queue();
            }
            4 => {
                // remove from list (cancel first if running)
                entry.flags.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
                self.remove_download(key);
            }
            5 => {
                // open folder
                let st = entry.status.lock().map(|g| g.clone()).unwrap_or_default();
                if !st.dest_file.is_empty() {
                    open_folder(Path::new(&st.dest_file));
                } else {
                    open_folder(Path::new(&entry.spec.dest_dir));
                }
            }
            _ => {}
        }
    }

    fn launch_installed(&mut self, item: &store::InstalledItem) {
        match library::find_launch_exe(&item.path, &item.file, &item.title) {
            Some(exe) => match library::launch(&exe, &item.title) {
                Ok(run) => {
                    self.running.push(run);
                    self.say(&format!("{} اجرا شد.", item.title));
                }
                Err(e) => self.say(&e),
            },
            None => self.say("فایل اجرایی این بازی پیدا نشد؛ از باز کردن پوشه خودت اجرا کن."),
        }
    }

    // --- account screen ----------------------------------------------------------------

    fn draw_account(&mut self, ui: &mut egui::Ui, content: Rect) {
        let pal = self.pal.clone();
        let p = ui.painter().with_clip_rect(content);
        let left = content.left() + PAD + 40.0;
        let right = content.right() - PAD - 40.0;
        let clip = content;
        let mut y = content.top() + PAD;

        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "حساب ریترو", 20.0, pal.title);
        y += 40.0;

        if let Some(user) = self.user.clone() {
            p.rect_filled(Rect::from_min_size(pos2(left, y), vec2(right - left, 116.0)), 0.0, pal.surface);
            ft(&p, pos2(right - 16.0, y + 14.0), Align2::RIGHT_TOP, &format!("@{}", user.username), 16.0, pal.title);
            let name = if user.display_name.trim().is_empty() { user.username.clone() } else { user.display_name.clone() };
            ft(&p, pos2(right - 16.0, y + 42.0), Align2::RIGHT_TOP, &name, 13.0, pal.text);
            let mut line = format!("سطح {}  ·  نقش {}", user.level, if user.role.is_empty() { "عضو" } else { user.role.as_str() });
            if user.is_pro {
                line.push_str("  ·  پرو فعال");
            }
            ft(&p, pos2(right - 16.0, y + 66.0), Align2::RIGHT_TOP, &line, 12.0, pal.muted);
            if !user.email.is_empty() {
                ft(&p, pos2(right - 16.0, y + 88.0), Align2::RIGHT_TOP, &user.email, 11.5, pal.faint);
            }
            y += 130.0;
            let b1 = Rect::from_min_size(pos2(right - 180.0, y), vec2(180.0, 36.0));
            if button(ui, &p, clip, b1, "همگام سازی کتابخانه سایت", Some("library"), BtnStyle::Ghost, &pal, &self.icons, "acc_sync") {
                self.sync_server_library();
            }
            let b_ach = Rect::from_min_size(pos2(b1.left() - 12.0 - 190.0, y), vec2(190.0, 36.0));
            let ach_label = if self.ach_busy { "در حال خواندن اچیومنت..." } else { "فرستادن اچیومنت‌ها" };
            if button(ui, &p, clip, b_ach, ach_label, Some("check"), BtnStyle::Ghost, &pal, &self.icons, "acc_achievements") {
                self.sync_achievements();
            }
            let b2 = Rect::from_min_size(pos2(b_ach.left() - 12.0 - 120.0, y), vec2(120.0, 36.0));
            if button(ui, &p, clip, b2, "خروج", Some("logout"), BtnStyle::Danger, &pal, &self.icons, "acc_logout") {
                self.logout();
            }
            y += 54.0;
            let links_line = format!(
                "حساب واحد ریترو · GitHub: {}  ·  Steam: {}",
                if user.github_linked {
                    if user.github_username.is_empty() { "وصل".to_string() } else { format!("@{}", user.github_username) }
                } else {
                    "وصل نیست".to_string()
                },
                if user.steam_linked {
                    if user.steam_persona.is_empty() { "وصل".to_string() } else { user.steam_persona.clone() }
                } else {
                    "وصل نیست".to_string()
                }
            );
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, &links_line, 12.0, pal.text);
            y += 24.0;
            let gl = Rect::from_min_size(pos2(right - 250.0, y), vec2(250.0, 32.0));
            if button(ui, &p, clip, gl, "اتصال GitHub و Steam در سایت", Some("external"), BtnStyle::Ghost, &pal, &self.icons, "acc_link") {
                open_url(&format!("{}/auth", self.cfg.base_url.trim_end_matches('/')));
            }
            y += 42.0;
            if !self.ach_note.is_empty() {
                ft(&p, pos2(right, y), Align2::RIGHT_TOP, &self.ach_note, 12.0, pal.muted);
                y += 22.0;
            }
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "دانلود فایل های میزبانی شده روی سرور ریترو با همین حساب انجام می شود.", 12.0, pal.muted);
            y += 24.0;
        } else {
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "ورود با نام کاربری و رمز عبور سایت", 15.0, pal.title);
            y += 30.0;
            let fw = (right - left).min(420.0);
            let id_rect = Rect::from_min_size(pos2(right - fw, y), vec2(fw, 36.0));
            ui.put(id_rect, egui::TextEdit::singleline(&mut self.login_id).desired_width(fw).hint_text(fa("نام کاربری یا ایمیل")));
            y += 44.0;
            let pw_rect = Rect::from_min_size(pos2(right - fw, y), vec2(fw, 36.0));
            ui.put(
                pw_rect,
                egui::TextEdit::singleline(&mut self.login_pw).desired_width(fw).hint_text(fa("رمز عبور")).password(true),
            );
            y += 44.0;
            let b = Rect::from_min_size(pos2(right - 140.0, y), vec2(140.0, 36.0));
            let label = if self.login_busy { "در حال ورود..." } else { "ورود" };
            if button(ui, &p, clip, b, label, Some("user"), BtnStyle::Primary, &pal, &self.icons, "acc_login") {
                self.do_login();
            }
            y += 50.0;
            p.line_segment([pos2(left, y), pos2(right, y)], Stroke::new(1.0, pal.line));
            y += 20.0;
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "یا ورود با توکن API", 15.0, pal.title);
            y += 26.0;
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "در سایت وارد شو، از بخش حساب یک توکن بساز و همان را اینجا بگذار.", 12.0, pal.muted);
            y += 24.0;
            let tok_rect = Rect::from_min_size(pos2(right - fw, y), vec2(fw, 36.0));
            ui.put(tok_rect, egui::TextEdit::singleline(&mut self.login_token).desired_width(fw).hint_text(fa("توکن API")));
            y += 44.0;
            let tb = Rect::from_min_size(pos2(right - 160.0, y), vec2(160.0, 36.0));
            if button(ui, &p, clip, tb, "ذخیره توکن", Some("shield"), BtnStyle::Ghost, &pal, &self.icons, "acc_token") {
                self.do_token_login();
            }
            if !self.login_err.is_empty() {
                y += 46.0;
                ft(&p, pos2(right, y), Align2::RIGHT_TOP, &format!("خطا: {}", self.login_err), 12.5, Color32::from_rgb(255, 140, 140));
                y += 24.0;
            }
            y += 44.0;
            let gh = Rect::from_min_size(pos2(right - 190.0, y), vec2(190.0, 34.0));
            if button(ui, &p, clip, gh, "ورود با GitHub", Some("external"), BtnStyle::Ghost, &pal, &self.icons, "acc_gh") {
                open_url(&format!("{}/auth", self.cfg.base_url.trim_end_matches('/')));
            }
            let st = Rect::from_min_size(pos2(gh.left() - 12.0 - 190.0, y), vec2(190.0, 34.0));
            if button(ui, &p, clip, st, "ورود با Steam", Some("external"), BtnStyle::Ghost, &pal, &self.icons, "acc_steam") {
                open_url(&format!("{}/auth", self.cfg.base_url.trim_end_matches('/')));
            }
            y += 42.0;
            let site = Rect::from_min_size(pos2(right - 190.0, y), vec2(190.0, 34.0));
            if button(ui, &p, clip, site, "باز کردن ritrohub.ir", Some("external"), BtnStyle::Ghost, &pal, &self.icons, "acc_site") {
                open_url(&self.cfg.base_url);
            }
            y += 44.0;
            ft(&p, pos2(right, y), Align2::RIGHT_TOP, "حساب فقط برای قابلیت های حساب (کتابخانه، محبوب ها و دانلود سرور ریترو) استفاده می شود. رمز عبور ذخیره نمی شود.", 11.5, pal.faint);
            y += 28.0;
        }
        let _ = y;
    }

    // --- settings screen ---------------------------------------------------------------

    fn draw_settings(&mut self, ui: &mut egui::Ui, content: Rect) {
        let pal = self.pal.clone();
        let p = ui.painter().with_clip_rect(content);
        let left = content.left() + PAD + 40.0;
        let right = content.right() - PAD - 40.0;
        let clip = content;
        let fw = (right - left).min(520.0);
        let mut y = content.top() + PAD;

        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "تنظیمات", 20.0, pal.title);
        y += 40.0;

        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "آدرس سایت", 13.0, pal.muted);
        y += 22.0;
        ui.put(Rect::from_min_size(pos2(right - fw, y), vec2(fw, 34.0)), egui::TextEdit::singleline(&mut self.base_edit).desired_width(fw));
        y += 46.0;

        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "رنگ لهجه", 13.0, pal.muted);
        y += 22.0;
        let swatches: [(&str, &str); 5] = [
            ("پیش فرض", "#EAEAEA"),
            ("سفید", "#ffffff"),
            ("زیتونی", "#abad7c"),
            ("نارنجی", "#ff8a3d"),
            ("آبی", "#4da3ff"),
        ];
        let mut sx = right;
        for (name, hex) in swatches {
            let sw = Rect::from_min_size(pos2(sx - 34.0, y), vec2(34.0, 30.0));
            let [r, g, b] = parse_hex(hex);
            let active = self.cfg.accent.eq_ignore_ascii_case(hex);
            let resp = ui.interact(sw, egui::Id::new(("sw", hex)), Sense::click());
            p.rect_filled(sw, 0.0, Color32::from_rgb(r, g, b));
            if active {
                p.line_segment([pos2(sw.left(), sw.bottom() + 3.0), pos2(sw.right(), sw.bottom() + 3.0)], Stroke::new(2.0, pal.accent));
            }
            if resp.clicked() {
                self.accent_edit = hex.to_string();
                self.cfg.accent = hex.to_string();
                self.pal = Palette::from_accent(&self.cfg.accent);
                apply_style(&self.ctx, &self.pal);
                store::save_config(&self.cfg);
            }
            sx -= 42.0;
            let _ = name;
        }
        let hex_rect = Rect::from_min_size(pos2(sx - 130.0, y), vec2(120.0, 30.0));
        ui.put(hex_rect, egui::TextEdit::singleline(&mut self.accent_edit).desired_width(120.0));
        if button(ui, &p, clip, Rect::from_min_size(pos2(hex_rect.left() - 68.0, y), vec2(64.0, 30.0)), "اعمال", None, BtnStyle::Ghost, &pal, &self.icons, "acc_apply") {
            let text = self.accent_edit.clone();
            let digits_len = text.trim_start_matches('#').len();
            self.cfg.accent = if digits_len == 3 || digits_len == 6 {
                if text.starts_with('#') { text } else { format!("#{}", text) }
            } else {
                "#EAEAEA".to_string()
            };
            self.accent_edit = self.cfg.accent.clone();
            self.pal = Palette::from_accent(&self.cfg.accent);
            apply_style(&self.ctx, &self.pal);
            store::save_config(&self.cfg);
        }
        y += 46.0;

        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "پوشه دانلود", 13.0, pal.muted);
        y += 22.0;
        ui.put(Rect::from_min_size(pos2(right - fw, y), vec2(fw, 34.0)), egui::TextEdit::singleline(&mut self.dir_edit).desired_width(fw));
        y += 42.0;
        let ob = Rect::from_min_size(pos2(right - 130.0, y), vec2(130.0, 32.0));
        if button(ui, &p, clip, ob, "باز کردن پوشه", Some("folder"), BtnStyle::Ghost, &pal, &self.icons, "set_open_dir") {
            open_folder(Path::new(&self.cfg.download_dir));
        }
        let db = Rect::from_min_size(pos2(ob.left() - 118.0, y), vec2(112.0, 32.0));
        if button(ui, &p, clip, db, "پوشه پیش فرض", None, BtnStyle::Ghost, &pal, &self.icons, "set_def_dir") {
            self.dir_edit = store::default_download_dir();
        }
        y += 48.0;

        let chk_rect = Rect::from_min_size(pos2(right - fw, y), vec2(fw, 28.0));
        ui.put(
            chk_rect,
            egui::Checkbox::new(&mut self.cfg.auto_extract, fa("بعد از دانلود، فایل زیپ خودکار استخراج شود")),
        );
        y += 40.0;

        let save = Rect::from_min_size(pos2(right - 150.0, y), vec2(150.0, 36.0));
        if button(ui, &p, clip, save, "ذخیره تنظیمات", Some("check"), BtnStyle::Primary, &pal, &self.icons, "set_save") {
            self.cfg.base_url = self.base_edit.trim().trim_end_matches('/').to_string();
            if self.cfg.base_url.is_empty() {
                self.cfg.base_url = "https://ritrohub.ir".to_string();
            }
            if self.dir_edit.trim().is_empty() {
                self.dir_edit = store::default_download_dir();
            }
            self.cfg.download_dir = self.dir_edit.trim().to_string();
            store::save_config(&self.cfg);
            self.rebuild_api();
            self.feed = None;
            self.feed_loading = false;
            self.load_feed();
            self.say("تنظیمات ذخیره شد.");
        }
        y += 50.0;
        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "پریست AWNext و به‌روزرسانی", 13.0, pal.muted);
        y += 22.0;
        let pres = Rect::from_min_size(pos2(right - 230.0, y), vec2(230.0, 34.0));
        if button(ui, &p, clip, pres, "نصب پریست Ritro در AWNext", Some("download"), BtnStyle::Ghost, &pal, &self.icons, "set_preset") {
            self.install_aw_preset();
        }
        let upd = Rect::from_min_size(pos2(pres.left() - 176.0, y), vec2(168.0, 34.0));
        if button(ui, &p, clip, upd, "بررسی به‌روزرسانی", None, BtnStyle::Ghost, &pal, &self.icons, "set_upd") {
            self.update_dismissed = false;
            self.say("در حال بررسی به‌روزرسانی...");
            self.check_update();
        }
        y += 46.0;
        let ver_text = format!("Ritro Launcher {}  ·  RitroHub", APP_VERSION);
        ft(&p, pos2(right, y), Align2::RIGHT_TOP, &ver_text, 11.5, pal.faint);
        y += 24.0;
        ft(&p, pos2(right, y), Align2::RIGHT_TOP, "فایل تنظیمات: config.json در پوشه داده برنامه", 11.0, pal.faint);
        let _ = y;
    }

    // --- toast -------------------------------------------------------------------------

    fn draw_toast(&mut self, ui: &egui::Ui, content: Rect) {
        if self.toast.is_empty() || Instant::now() > self.toast_until {
            self.toast.clear();
            return;
        }
        let pal = self.pal.clone();
        let p = ui.painter().clone();
        let w = (content.width() - 64.0).min(560.0);
        let rect = Rect::from_min_size(pos2(content.center().x - w / 2.0, content.bottom() - 62.0), vec2(w, 42.0));
        p.rect_filled(rect, 0.0, pal.surface2);
        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0.0, pal.accent);
        ellipsis_line(&p, rect.shrink2(vec2(14.0, 10.0)), &self.toast, 12.5, pal.title, Align2::CENTER_CENTER);
        self.ctx.request_repaint_after(Duration::from_millis(400));
    }
}

fn speed_label(speed: f32) -> String {
    if speed <= 0.0 {
        "0 KB/s".to_string()
    } else if speed >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", speed / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB/s", speed / 1024.0)
    }
}

/// Paint one 2:3 portrait tile (cover filling the tile, title and meta below, plus a
/// pixel star rating) and return true when clicked. Square corners, no frame around the
/// tile, the site's own accent for kind and star.
#[allow(clippy::too_many_arguments)]
fn card_clicked(
    ui: &egui::Ui,
    p: &egui::Painter,
    clip: Rect,
    rect: Rect,
    card: &Card,
    cover_url: &str,
    cover_tex: Option<&egui::TextureHandle>,
    cover_uv: Rect,
    pal: &Palette,
    icons: &Icons,
    salt: &str,
) -> bool {
    let resp = ui.interact(rect, egui::Id::new(("card", salt, card.id)), Sense::click());
    let hovered = resp.hovered();
    let cp = p.with_clip_rect(rect.intersect(clip));
    // Site SteamCard look: a #121212 block, sharp corners, a 2:3 cover on top, title and
    // meta lines under it, no border or shadow.
    let bg = if hovered { mix(pal.surface2, pal.title, 0.055) } else { pal.surface2 };
    cp.rect_filled(rect, 8.0, bg);
    if hovered {
        cp.rect_stroke(rect, 8.0, Stroke::new(1.0, pal.line));
    }
    let cover_h = (rect.width() * 1.5).min(rect.height() - 44.0).max(40.0);
    let cover_rect = Rect::from_min_size(rect.min, vec2(rect.width(), cover_h));
    cp.rect_filled(cover_rect, 0.0, pal.bg);
    let cover_clip = cp.with_clip_rect(cover_rect);
    if card.is_adult {
        icons.draw(&cover_clip, "shield", Rect::from_center_size(cover_rect.center(), vec2(34.0, 34.0)), pal.faint);
        ellipsis_line(&cover_clip, Rect::from_min_size(pos2(cover_rect.left() + 6.0, cover_rect.bottom() - 22.0), vec2(68.0, 18.0)), "محتوای +۱۸", 10.5, pal.accent, Align2::LEFT_TOP);
    } else if cover_url.is_empty() || cover_tex.is_none() {
        // Site placeholder: the title's first letter in the accent colour on the dark tile.
        let letter = card.title.chars().find(|c| !c.is_whitespace()).map(|c| c.to_string()).unwrap_or_else(|| "?".to_string());
        let sz = (rect.width() * 0.30).clamp(26.0, 48.0);
        let g = cover_clip.layout_no_wrap(letter, font(sz), pal.accent);
        let pos = pos2(
            cover_rect.center().x - g.size().x / 2.0,
            cover_rect.center().y - g.size().y / 2.0,
        );
        cover_clip.galley(pos, g, pal.accent);
    } else if let Some(t) = cover_tex {
        let tint = if hovered { Color32::from_rgb(236, 236, 236) } else { Color32::WHITE };
        // Cover-fit: crop using the image's real size instead of stretching it.
        cover_clip.image(t.id(), cover_rect, cover_uv, tint);
    }
    // Kind badge (top start, like the site's card badge) and the hover veil.
    let badge = if card.kind_label.is_empty() { card.kind.clone() } else { card.kind_label.clone() };
    if !badge.is_empty() && !card.is_adult {
        let g = cover_clip.layout_no_wrap(fa(&badge), font(10.5), pal.accent);
        let bw = g.size().x + 12.0;
        let brect = Rect::from_min_size(pos2(cover_rect.right() - bw, cover_rect.top()), vec2(bw, 20.0));
        cover_clip.rect_filled(brect, 0.0, Color32::from_black_alpha(210));
        cover_clip.galley(pos2(brect.left() + 6.0, brect.center().y - g.size().y / 2.0), g, pal.accent);
    }
    if hovered {
        // Gradient over the lower 58% of the cover, like the site's hover overlay.
        let bands = 10;
        let zone = cover_rect.height() * 0.58;
        let bh = zone / bands as f32;
        for i in 0..bands {
            let fr = i as f32 / bands as f32;
            let alpha = (150.0 * (1.0 - fr)).round().clamp(0.0, 255.0) as u8;
            let top_y = cover_rect.bottom() - (i as f32 + 1.0) * bh;
            cover_clip.rect_filled(
                Rect::from_min_size(pos2(cover_rect.left(), top_y), vec2(cover_rect.width(), bh + 0.5)),
                0.0,
                Color32::from_black_alpha(alpha),
            );
        }
        let view = cover_clip.layout_no_wrap(fa("مشاهده"), font(10.5), pal.accent);
        let vw = view.size().x + 12.0;
        let vr = Rect::from_min_size(pos2(cover_rect.left(), cover_rect.top()), vec2(vw, 20.0));
        cover_clip.rect_filled(vr, 0.0, Color32::from_black_alpha(210));
        cover_clip.galley(pos2(vr.left() + 6.0, vr.center().y - view.size().y / 2.0), view, pal.accent);
        // Thin accent line under the cover on hover, like the site's active marks.
        cp.rect_filled(Rect::from_min_size(pos2(cover_rect.left(), cover_rect.bottom() - 3.0), vec2(cover_rect.width(), 3.0)), 0.0, pal.accent);
    }

    let inner_left = rect.left() + 8.0;
    let inner_right = rect.right() - 8.0;
    let inner_w = (inner_right - inner_left).max(20.0);
    // Title under the cover: one line, accent-coloured on hover.
    ellipsis_line(
        &cp,
        Rect::from_min_size(pos2(inner_left, cover_rect.bottom() + 9.0), vec2(inner_w, 19.0)),
        &card.title,
        13.0,
        if hovered { pal.accent } else { pal.title },
        Align2::RIGHT_TOP,
    );

    // Meta line: pixel star + rating on the right, version/size on the left.
    let meta_top = cover_rect.bottom() + 31.0;
    let mut cursor = inner_right;
    let star_sz = 12.0;
    let has_rating = card.rating_count > 0 && card.rating_avg > 0.0;
    let rating_txt = if has_rating { format!("{:.1}", card.rating_avg) } else { "—".to_string() };
    let g = cp.layout_no_wrap(fa(&rating_txt), font(11.5), if has_rating { pal.title } else { pal.muted });
    let tw = g.size().x;
    if cursor - tw - 4.0 - star_sz >= inner_left {
        cp.galley(pos2(cursor - tw, meta_top + 1.0), g, if has_rating { pal.title } else { pal.muted });
        let star_rect = Rect::from_min_size(pos2(cursor - tw - 4.0 - star_sz, meta_top + 1.5), vec2(star_sz, star_sz));
        icons.draw(&cp, "star", star_rect, if has_rating { pal.accent } else { pal.faint });
        cursor -= tw + 4.0 + star_sz + 6.0;
    }
    let mut tail = String::new();
    let ver = card.version.trim();
    if !ver.is_empty() {
        if ver.starts_with('v') || ver.starts_with('V') || ver.starts_with("نسخه") {
            tail.push_str(ver);
        } else {
            tail.push_str(&format!("v{}", ver));
        }
    }
    if !card.size_label.is_empty() {
        if !tail.is_empty() {
            tail.push(' ');
        }
        tail.push_str(&card.size_label);
    }
    if !tail.is_empty() && cursor - inner_left > 28.0 {
        ellipsis_line(
            &cp,
            Rect::from_min_size(pos2(inner_left, meta_top), vec2(cursor - inner_left - 4.0, 17.0)),
            tail.trim(),
            10.5,
            pal.faint,
            Align2::LEFT_TOP,
        );
    }

    resp.clicked()
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ctx = ctx.clone();
        self.poll();

        // wheel scrolling over content
        let screen_rect = ctx.screen_rect();
        let content = Rect::from_min_max(pos2(screen_rect.left(), screen_rect.top() + TOP_H), pos2(screen_rect.right() - DOCK_W, screen_rect.bottom()));
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        if let Some(pos) = pointer_pos {
            if content.contains(pos) {
                let delta = ctx.input(|i| i.smooth_scroll_delta.y);
                if delta.abs() > 0.0 {
                    let max_scroll = (self.content_height - content.height() + PAD).max(0.0);
                    self.scroll = (self.scroll - delta).clamp(0.0, max_scroll);
                }
            }
        }
        if self.screen != self.last_screen {
            self.last_screen = self.screen;
        }

        let pal = self.pal.clone();
        egui::CentralPanel::default()
            .frame(egui::Frame {
                fill: pal.bg,
                inner_margin: egui::Margin::ZERO,
                ..Default::default()
            })
            .show(ctx, |ui| {
                self.draw_top(ui);
                let area = ui.max_rect();
                self.draw_dock(ui, area);
                let content = self.draw_update_bar(ui, Rect::from_min_max(pos2(area.left(), area.top() + TOP_H), pos2(area.right() - DOCK_W, area.bottom())));
                match self.screen {
                    Screen::Store => self.draw_store(ui, content),
                    Screen::Detail => self.draw_detail(ui, content),
                    Screen::Library => self.draw_library(ui, content),
                    Screen::Account => self.draw_account(ui, content),
                    Screen::Settings => self.draw_settings(ui, content),
                }
                if let Some((id, _slug)) = self.pending_open.take() {
                    self.open_detail(id);
                }
                self.draw_toast(ui, content);
            });

        // keep repainting while a download is active
        let active = self.downloads.iter().any(|e| {
            e.status
                .lock()
                .map(|g| matches!(g.state, DlState::Running | DlState::Queued | DlState::Extracting))
                .unwrap_or(false)
        });
        let installing = self.install_jobs.iter().any(|j| j.phase <= 1);
        if active || installing || !self.running.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 840.0])
            .with_min_inner_size([1000.0, 660.0])
            .with_title("Ritro Launcher"),
        ..Default::default()
    };
    eframe::run_native(
        "Ritro Launcher",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
