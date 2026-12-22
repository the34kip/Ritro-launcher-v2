//! Local settings, favourites and installed list. Plain JSON files under the user's
//! app-data folder (%APPDATA%\\RitroLauncher on Windows, ~/.config/ritro-launcher elsewhere).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_base")]
    pub base_url: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_download_dir")]
    pub download_dir: String,
    #[serde(default = "default_true")]
    pub auto_extract: bool,
    #[serde(default)]
    pub cookie: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub username: String,
    /// One-time bumps so an untouched old default follows the site's accent:
    /// 1 = release 105 (white -> mint green), 2 = release 112 (white/mint -> #EAEAEA,
    /// the site's current light accent with black ink on fills). Older config.json
    /// files have no field (0).
    #[serde(default)]
    pub accent_version: u8,
    /// How many parts download at the same time (default 3).
    #[serde(default = "default_parallel")]
    pub parallel_downloads: u8,
}

fn default_base() -> String {
    "https://ritrohub.ir".to_string()
}
fn default_accent() -> String {
    "#EAEAEA".to_string()
}
fn default_true() -> bool {
    true
}
fn default_parallel() -> u8 {
    3
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("RitroLauncher");
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join(".ritro-launcher");
            }
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("ritro-launcher");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".config").join("ritro-launcher");
        }
    }
    PathBuf::from(".ritro-launcher")
}

pub fn default_download_dir() -> String {
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile)
                    .join("Downloads")
                    .join("RitroHub")
                    .to_string_lossy()
                    .to_string();
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home)
                .join("Downloads")
                .join("RitroHub")
                .to_string_lossy()
                .to_string();
        }
    }
    "RitroHub".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            base_url: default_base(),
            accent: default_accent(),
            download_dir: default_download_dir(),
            auto_extract: true,
            cookie: String::new(),
            token: String::new(),
            username: String::new(),
            accent_version: 2,
            parallel_downloads: default_parallel(),
        }
    }
}

fn config_file() -> PathBuf {
    app_data_dir().join("config.json")
}
fn favs_file() -> PathBuf {
    app_data_dir().join("favourites.json")
}
fn installed_file() -> PathBuf {
    app_data_dir().join("installed.json")
}
fn queue_file() -> PathBuf {
    app_data_dir().join("queue.json")
}
fn wish_file() -> PathBuf {
    app_data_dir().join("wishlist.json")
}

fn read_json<T: for<'de> Deserialize<'de>>(path: PathBuf) -> Option<T> {
    let text = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json<T: Serialize>(path: PathBuf, value: &T) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = fs::write(&path, text);
    }
}

pub fn load_config() -> Config {
    let mut cfg = read_json::<Config>(config_file()).unwrap_or_default();
    if cfg.accent_version < 2 {
        // An untouched old default (white from before 105, or the old mint #3ddc97)
        // follows the site to #EAEAEA; a colour the user picked stays.
        if cfg.accent.eq_ignore_ascii_case("#ffffff") || cfg.accent.eq_ignore_ascii_case("#3ddc97") {
            cfg.accent = default_accent();
        }
        cfg.accent_version = 2;
        save_config(&cfg);
    }
    cfg
}

pub fn save_config(cfg: &Config) {
    write_json(config_file(), cfg);
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct FavItem {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind_label: String,
    #[serde(default)]
    pub cover: String,
}

pub fn load_favs() -> Vec<FavItem> {
    read_json::<Vec<FavItem>>(favs_file()).unwrap_or_default()
}
pub fn save_favs(items: &[FavItem]) {
    write_json(favs_file(), &items.to_vec());
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct InstalledItem {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind_label: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub file: String,
    /// Release name version found in the folder/file name, e.g. v1.2.3, Update 5
    /// or نسخه ۱.۰. Empty for plain catalog downloads.
    #[serde(default)]
    pub version: String,
    /// Release group / crack name found in the folder/file name, e.g. RUNE, CODEX,
    /// Goldberg, OnlineFix, ElAmigos, FitGirl. Empty when none shows in the name.
    #[serde(default)]
    pub crack: String,
    /// Listing kind (game / mod / localization / tool).
    #[serde(default)]
    pub kind: String,
    /// Backup folder for a mod/فارسی‌ساز install, empty for game installs.
    #[serde(default)]
    pub backup: String,
    /// Steam App ID when the game was installed into Steam from a Steam Backup edition
    /// (release 117); 0 otherwise.
    #[serde(default)]
    pub steam_appid: i64,
}

pub fn load_installed() -> Vec<InstalledItem> {
    read_json::<Vec<InstalledItem>>(installed_file()).unwrap_or_default()
}
pub fn save_installed(items: &[InstalledItem]) {
    write_json(installed_file(), &items.to_vec());
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct WishItem {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind_label: String,
    #[serde(default)]
    pub cover: String,
}

pub fn load_wishlist() -> Vec<WishItem> {
    read_json::<Vec<WishItem>>(wish_file()).unwrap_or_default()
}
pub fn save_wishlist(items: &[WishItem]) {
    write_json(wish_file(), &items.to_vec());
}

pub fn load_queue<T: for<'de> Deserialize<'de>>() -> Vec<T> {
    read_json::<Vec<T>>(queue_file()).unwrap_or_default()
}
pub fn save_queue<T: Serialize>(items: &[T]) {
    write_json(queue_file(), &items);
}
