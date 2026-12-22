//! RitroHub public API client and the small data models the launcher reads.
//! All endpoints are public reads plus the cookie/Bearer routes the site's own launcher
//! endpoints accept (auth, library, favourite, download request).

use serde_json::Value;
use std::time::Duration;

pub fn http() -> &'static reqwest::blocking::Client {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(30))
            .user_agent("RitroLauncher/0.1 (+https://ritrohub.ir)")
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    })
}

/// Client for long streaming downloads: no total timeout, only a connect timeout.
pub fn download_http() -> &'static reqwest::blocking::Client {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .user_agent("RitroLauncher/0.1 (+https://ritrohub.ir)")
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    })
}

#[derive(Clone, Default)]
pub struct ApiClient {
    pub base: String,
    pub cookie: String,
    pub token: String,
}

pub fn abs_url(base: &str, path: &str) -> String {
    let p = path.trim();
    if p.is_empty() {
        return String::new();
    }
    if p.starts_with("data:") {
        return p.to_string();
    }
    if p.starts_with("http://") || p.starts_with("https://") {
        return p.to_string();
    }
    if p.starts_with("//") {
        // Protocol-relative URL (Steam CDNs and old covers): the site is HTTPS.
        return format!("https:{}", p);
    }
    let mut base = base.trim().trim_end_matches('/').to_string();
    if base.is_empty() {
        base = "https://ritrohub.ir".to_string();
    }
    if !base.starts_with("http://") && !base.starts_with("https://") {
        base = format!("https://{}", base);
    }
    // Relative path: keep the site base so any /data/uploads/... cover loads over HTTPS.
    if p.starts_with('/') {
        format!("{}{}", base, p)
    } else {
        format!("{}/{}", base, p)
    }
}

pub fn vs(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}
pub fn vf(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32
}
pub fn vi(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64()).unwrap_or(0)
}
pub fn vb(v: &Value, k: &str) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
}

fn error_from(status: reqwest::StatusCode, val: &Value, body: &str) -> String {
    if let Some(d) = val.get("detail") {
        if let Some(s) = d.as_str() {
            if !s.is_empty() {
                return s.to_string();
            }
        }
        if let Some(s) = d.get("message").and_then(|m| m.as_str()) {
            if !s.is_empty() {
                return s.to_string();
            }
        }
    }
    if let Some(s) = val.get("message").and_then(|m| m.as_str()) {
        if !s.is_empty() {
            return s.to_string();
        }
    }
    let b = body.trim();
    if !b.is_empty() && b.len() < 180 && !b.starts_with('<') {
        return b.to_string();
    }
    format!("سرور پاسخ نداد ({})", status.as_u16())
}

impl ApiClient {
    pub fn new(base: &str, cookie: &str, token: &str) -> Self {
        Self {
            base: base.trim().trim_end_matches('/').to_string(),
            cookie: cookie.to_string(),
            token: token.to_string(),
        }
    }

    pub fn base(&self) -> &str {
        if self.base.is_empty() {
            "https://ritrohub.ir"
        } else {
            &self.base
        }
    }

    fn apply_auth(&self, rb: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
        if !self.token.is_empty() {
            rb.header(reqwest::header::AUTHORIZATION, format!("Bearer {}", self.token))
        } else if !self.cookie.is_empty() {
            rb.header(reqwest::header::COOKIE, &self.cookie)
        } else {
            rb
        }
    }

    pub fn get_value(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}{}", self.base(), path);
        let rb = self.apply_auth(http().get(&url));
        let resp = rb.send().map_err(|e| format!("اتصال به سرور برقرار نشد: {}", e))?;
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(error_from(status, &val, &text));
        }
        Ok(val)
    }

    pub fn get_query(&self, path: &str, params: &[(&str, String)]) -> Result<Value, String> {
        let url = format!("{}{}", self.base(), path);
        let rb = self.apply_auth(http().get(&url)).query(params);
        let resp = rb.send().map_err(|e| format!("اتصال به سرور برقرار نشد: {}", e))?;
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(error_from(status, &val, &text));
        }
        Ok(val)
    }

    pub fn post_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let url = format!("{}{}", self.base(), path);
        let rb = self.apply_auth(http().post(&url)).json(body);
        let resp = rb.send().map_err(|e| format!("اتصال به سرور برقرار نشد: {}", e))?;
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(error_from(status, &val, &text));
        }
        Ok(val)
    }

    /// POST /api/account/achievements/sync — upload the local achievements batch.
    pub fn sync_achievements(&self, body: &serde_json::Value) -> Result<Value, String> {
        self.post_json("/api/account/achievements/sync", body)
    }

    /// GET /api/account/me — some(user) when signed in, None when not (401).
    pub fn me(&self) -> Result<Option<Value>, String> {
        let url = format!("{}/api/account/me", self.base());
        let rb = self.apply_auth(http().get(&url));
        let resp = rb.send().map_err(|e| format!("اتصال به سرور برقرار نشد: {}", e))?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Ok(None);
        }
        let text = resp.text().unwrap_or_default();
        let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(error_from(status, &val, &text));
        }
        Ok(Some(val.get("user").cloned().unwrap_or(Value::Null)))
    }
}

/// Sign in with username/email + password. Returns (cookie pair list, user payload).
pub fn login(base: &str, identifier: &str, password: &str) -> Result<(String, Value), String> {
    let url = format!("{}/api/auth/login", base.trim().trim_end_matches('/'));
    let body = serde_json::json!({ "email": identifier, "password": password });
    let resp = http()
        .post(&url)
        .json(&body)
        .send()
        .map_err(|e| format!("اتصال به سرور برقرار نشد: {}", e))?;
    let status = resp.status();
    let mut pairs: Vec<String> = Vec::new();
    for value in resp.headers().get_all("set-cookie").iter() {
        if let Ok(raw) = value.to_str() {
            if let Some(pair) = raw.split(';').next() {
                let p = pair.trim();
                if !p.is_empty() {
                    pairs.push(p.to_string());
                }
            }
        }
    }
    let text = resp.text().unwrap_or_default();
    let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(error_from(status, &val, &text));
    }
    let user = val.get("user").cloned().unwrap_or(Value::Null);
    Ok((pairs.join("; "), user))
}

// --- models ---------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct Card {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub kind: String,
    pub kind_label: String,
    pub cover: String,
    pub summary: String,
    pub rating_avg: f32,
    pub rating_count: i64,
    pub version: String,
    pub size_label: String,
    pub format: String,
    pub tags: Vec<String>,
    pub download_count: i64,
    pub is_adult: bool,
}

impl Card {
    pub fn from_value(v: &Value) -> Card {
        let tags = v
            .get("tags")
            .and_then(|t| t.as_array())
            .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        // Fall back to the first gallery image when the card has no cover field,
        // the same rule the listing detail uses.
        let cover = {
            let c = vs(v, "cover");
            if !c.is_empty() {
                c
            } else {
                v.get("images")
                    .and_then(|x| x.as_array())
                    .and_then(|a| a.first())
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string()
            }
        };
        Card {
            id: vi(v, "id"),
            slug: vs(v, "slug"),
            title: vs(v, "title"),
            kind: vs(v, "kind"),
            kind_label: vs(v, "kind_label"),
            cover,
            summary: vs(v, "summary"),
            rating_avg: vf(v, "rating_avg"),
            rating_count: vi(v, "rating_count"),
            version: {
                let lv = vs(v, "latest_version");
                if lv.is_empty() { vs(v, "version") } else { lv }
            },
            size_label: vs(v, "file_size_label"),
            format: vs(v, "file_format"),
            tags,
            download_count: vi(v, "download_count"),
            is_adult: vb(v, "is_adult"),
        }
    }
}

#[derive(Clone, Default)]
pub struct FeedRow {
    pub key: String,
    pub title: String,
    pub eyebrow: String,
    pub items: Vec<Card>,
}

#[derive(Clone, Default)]
pub struct FeedData {
    pub top_picks: Vec<Card>,
    pub rows: Vec<FeedRow>,
}

pub fn parse_feed(v: &Value) -> FeedData {
    let top_picks = v
        .get("top_picks")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().map(Card::from_value).collect())
        .unwrap_or_default();
    let mut rows = Vec::new();
    if let Some(arr) = v.get("rows").and_then(|x| x.as_array()) {
        for row in arr {
            let items: Vec<Card> = row
                .get("items")
                .and_then(|x| x.as_array())
                .map(|a| a.iter().map(Card::from_value).collect())
                .unwrap_or_default();
            if items.is_empty() {
                continue;
            }
            rows.push(FeedRow {
                key: vs(row, "key"),
                title: vs(row, "title"),
                eyebrow: vs(row, "eyebrow"),
                items,
            });
        }
    }
    FeedData { top_picks, rows }
}

pub fn parse_cards(v: &Value) -> Vec<Card> {
    v.get("items")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().map(Card::from_value).collect())
        .unwrap_or_default()
}

pub fn parse_total(v: &Value) -> i64 {
    vi(v, "total")
}

#[derive(Clone, Default)]
pub struct Part {
    pub label: String,
    pub url: String,
    pub hosted: bool,
}

impl Part {
    pub fn from_value(v: &Value) -> Part {
        Part {
            label: vs(v, "label"),
            url: vs(v, "url"),
            hosted: vb(v, "hosted"),
        }
    }
}

#[derive(Clone, Default)]
pub struct Edition {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub platform_label: String,
    pub version: String,
    pub size_label: String,
    pub file_format: String,
    pub notes: String,
    pub archive_password: String,
    pub parts: Vec<Part>,
}

#[derive(Clone, Default)]
pub struct Detail {
    pub id: i64,
    pub slug: String,
    pub url_path: String,
    pub title: String,
    pub kind: String,
    pub kind_label: String,
    pub summary: String,
    pub description: String,
    pub body: String,
    pub cover: String,
    pub images: Vec<String>,
    pub tags: Vec<String>,
    pub version: String,
    pub size_label: String,
    pub format: String,
    pub publisher: String,
    /// Steam App ID when the listing came from Steam (release 117, Steam backup restore);
    /// 0 when none.
    pub steam_appid: i64,
    pub requirements_min: String,
    pub requirements_recommended: String,
    pub archive_password: String,
    pub parts: Vec<Part>,
    pub editions: Vec<Edition>,
    pub rating_avg: f32,
    pub rating_count: i64,
    pub download_count: i64,
    pub is_adult: bool,
}

pub fn parse_detail(v: &Value) -> Detail {
    let l = v.get("listing").unwrap_or(v);
    let str_list = |key: &str| -> Vec<String> {
        l.get(key)
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|s| s.as_str().map(|t| t.to_string())).collect())
            .unwrap_or_default()
    };
    let images = str_list("images");
    let mut parts: Vec<Part> = Vec::new();
    if let Some(arr) = l.get("download_parts").and_then(|x| x.as_array()) {
        for p in arr {
            parts.push(Part::from_value(p));
        }
    }
    let mut editions: Vec<Edition> = Vec::new();
    if let Some(arr) = l.get("editions").and_then(|x| x.as_array()) {
        for e in arr {
            let eparts = e
                .get("download_parts")
                .and_then(|x| x.as_array())
                .map(|a| a.iter().map(Part::from_value).collect())
                .unwrap_or_default();
            editions.push(Edition {
                id: vi(e, "id"),
                kind: vs(e, "kind"),
                title: vs(e, "title"),
                platform_label: {
                    let p = vs(e, "platform_label");
                    if p.is_empty() { vs(e, "platform_short") } else { p }
                },
                version: vs(e, "version"),
                size_label: vs(e, "size_label"),
                file_format: vs(e, "file_format"),
                notes: vs(e, "notes"),
                archive_password: vs(e, "archive_password"),
                parts: eparts,
            });
        }
    }
    let steam_appid = {
        let block = v.get("steam").or_else(|| l.get("steam"));
        let from_block = block
            .and_then(|s| s.get("appid"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0);
        if from_block > 0 {
            from_block
        } else {
            let raw = l.get("steam_appid").and_then(|x| x.as_i64()).unwrap_or(0);
            if raw > 0 { raw } else { 0 }
        }
    };
    Detail {
        id: vi(l, "id"),
        slug: vs(l, "slug"),
        url_path: vs(l, "url"),
        title: vs(l, "title"),
        kind: vs(l, "kind"),
        kind_label: vs(l, "kind_label"),
        summary: vs(l, "summary"),
        description: vs(l, "description"),
        body: vs(l, "body"),
        cover: {
            let c = vs(l, "cover");
            if c.is_empty() { images.first().cloned().unwrap_or_default() } else { c }
        },
        images,
        tags: str_list("tags"),
        version: {
            let lv = vs(l, "latest_version");
            if lv.is_empty() { vs(l, "version") } else { lv }
        },
        size_label: vs(l, "file_size_label"),
        format: vs(l, "file_format"),
        publisher: vs(l, "publisher"),
        steam_appid,
        requirements_min: vs(l, "requirements_min"),
        requirements_recommended: vs(l, "requirements_recommended"),
        archive_password: vs(l, "archive_password"),
        parts,
        editions,
        rating_avg: vf(l, "rating_avg"),
        rating_count: vi(l, "rating_count"),
        download_count: vi(l, "download_count"),
        is_adult: vb(l, "is_adult"),
    }
}

#[derive(Clone, Default)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub role: String,
    pub level: i64,
    pub is_pro: bool,
    pub pro_expires_at: String,
    pub github_linked: bool,
    pub github_username: String,
    pub steam_linked: bool,
    pub steam_persona: String,
    pub has_password: bool,
    pub sign_in_methods: Vec<String>,
}

impl UserInfo {
    pub fn from_value(v: &Value) -> UserInfo {
        let github = v.get("github").cloned().unwrap_or(Value::Null);
        let steam = v.get("steam").cloned().unwrap_or(Value::Null);
        let methods = v
            .get("sign_in_methods")
            .and_then(|m| m.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        UserInfo {
            id: vi(v, "id"),
            username: vs(v, "username"),
            display_name: vs(v, "display_name"),
            email: vs(v, "email"),
            role: vs(v, "role"),
            level: vi(v, "level"),
            is_pro: vb(v, "is_pro"),
            pro_expires_at: vs(v, "pro_expires_at"),
            github_linked: vb(&github, "linked"),
            github_username: vs(&github, "username"),
            steam_linked: vb(&steam, "linked"),
            steam_persona: vs(&steam, "persona"),
            has_password: vb(v, "has_password"),
            sign_in_methods: methods,
        }
    }
}
