# Ritro Launcher

Windows desktop client for [RitroHub](https://ritrohub.ir) — mods, فارسی‌سازها, games and tools in one app (Rust + eframe/egui).

Releases are published here automatically by `.github/workflows/build-launcher.yml`:

- Installer: [RitroLauncher-Setup.exe](https://github.com/the34kip/Ritro-launcher-v2/releases/latest/download/RitroLauncher-Setup.exe)
- Standalone exe: [ritro-launcher.exe](https://github.com/the34kip/Ritro-launcher-v2/releases/latest/download/ritro-launcher.exe)
- Latest release page: https://github.com/the34kip/Ritro-launcher-v2/releases/latest

The launcher checks the public repo's releases (`https://api.github.com/repos/the34kip/Ritro-launcher-v2/releases`) and picks the newest `launcher-v*` tag for updates.

Developer notes (Persian): [README-RS-FA.md](README-RS-FA.md) — design notes: [LAUNCHER-DESIGN-FA.md](LAUNCHER-DESIGN-FA.md).

## Build

```bat
build-windows.bat
```

or push to `src/` and let GitHub Actions build and publish a `launcher-vX.Y.Z` release.
