# Third-Party Notices

Ritro Launcher is released under the MIT License (see the repository root `LICENSE`).

This file lists third-party software and formats the launcher interacts with, with the license notices that apply. Full license texts are in `LICENSES/`.

## Achievement Watcher Next (AWNext)

- **Project:** Achievement Watcher Next ("AWNext")
- **Maintainer:** Shirowwww and contributors. It is a fork of Achievement Watcher by Xan105 and community contributors.
- **Source:** https://github.com/Shirowwww/Achievement-Watcher-Next
- **License:** GNU Lesser General Public License, version 3.0 (LGPL-3.0)
- **License text:** `LICENSES/LGPL-3.0.txt` (verbatim copy of AWNext's `LICENSE`). LGPL-3.0 incorporates the terms of GNU GPL version 3.0 (https://www.gnu.org/licenses/gpl-3.0.txt).
- **Upstream notice:** `LICENSES/AWNext-NOTICE.txt` (verbatim copy of AWNext's `NOTICE`), including the attribution term it asks redistributors to retain:
  `Achievement Watcher Next fork maintained by Shirowwww`
- **Copyright:** Copyright (c) 2026 Shirowwww and contributors.

### What the Ritro Launcher uses from / of AWNext

No source code, binary, font, sound, image or other asset from Achievement Watcher Next is bundled with, compiled into, or copied into the Ritro Launcher. The launcher interoperates with a separately installed AWNext in these places:

1. **Achievement cache reading - `src/achievements.rs`**
   The launcher scans the achievement cache files that AWNext (and the older Achievement Watcher release) writes under `%APPDATA%\Achievement Watcher Next` and `%LOCALAPPDATA%\Achievement Watcher Next`, and understands the JSON shapes AWNext writes (an `{"achievements": ...}` wrapper or a plain array/object of entries). Only the on-disk data format and folder locations are shared. The Rust parser in `src/achievements.rs` was written for the Ritro Launcher and does not copy AWNext code.
2. **Preset installation - `src/main.rs` (`install_aw_preset`)**
   The launcher downloads `/assets/Ritro.awpreset` from https://ritrohub.ir (the file is hosted and maintained in the RitroHub site repository at `Ritrohub/ritrohub/RitroHUB.ir/frontend/static/assets/Ritro.awpreset`) and copies it into AWNext's user presets folder as `%APPDATA%\Achievement Watcher Next\presets\Ritro.awpreset`. "Ritro" is RitroHub's own preset design, authored for AWNext's preset format (`"format": "aw-preset"`, `"formatVersion": 1`, created with AWNext 3.12.5). It is an add-on preset for AWNext, not AWNext code.
3. **UI labels**
   Text in the settings page names AWNext (the preset install section). This is plain text only.

### Modifications

None to Achievement Watcher Next itself. The launcher does not modify, patch, link against or redistribute AWNext. The user installs AWNext separately.

### Notes for future work

If any code, text or asset from Achievement Watcher Next is ever copied into the launcher:
- the file must keep a header stating that it is derived from Achievement Watcher Next (LGPL-3.0), the source URL, and the date of modification;
- this notice and `LICENSES/LGPL-3.0.txt` must stay in the distribution;
- the AWNext NOTICE attribution (`Achievement Watcher Next fork maintained by Shirowwww`) must be preserved.

## Other third-party components

- **Estedad font** (`assets/fonts/Estedad-*.ttf`): SIL Open Font License 1.1.
- **RitroHub brand images** (`assets/icon.ico`, `assets/brand/cat.png`, `assets/brand/logo.png`, `assets/icons/*.png`): RitroHub's own artwork, not third-party.
- Rust crates used by the launcher (`eframe`, `egui`, `reqwest`, `serde`, `serde_json`, `image`, `zip`, `winresource`) are listed in `Cargo.toml` with their own licenses.