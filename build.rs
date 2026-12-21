fn main() {
    let raw = std::env::var("RITRO_BUILD_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
    let ver = raw.trim().trim_start_matches('v').to_string();
    println!("cargo:rustc-env=RITRO_BUILD_VERSION={}", if ver.is_empty() { "1.0.0".to_string() } else { ver.clone() });
    println!("cargo:rerun-if-env-changed=RITRO_BUILD_VERSION");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Ritro Launcher");
        res.set("FileDescription", "RitroHub desktop launcher");
        res.set("CompanyName", "RitroHub");
        let mut parts: Vec<String> = ver.split('.').map(|s| s.to_string()).collect();
        while parts.len() < 4 {
            parts.push("0".to_string());
        }
        parts.truncate(4);
        let file_ver = parts.join(".");
        res.set("FileVersion", &file_ver);
        res.set("ProductVersion", &file_ver);
        if let Err(e) = res.compile() {
            eprintln!("cargo:warning=winresource could not embed icon: {e}");
        }
    }
}
