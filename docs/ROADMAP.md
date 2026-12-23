# SparkClip Roadmap

SparkClip's guiding principle is staying **ultra-fast, native, and lightweight** (~4–6 MB idle RAM, 0.00% idle CPU, zero telemetry) while growing into a complete drop-in replacement for Windows 11's `Win + V` and `Win + .` / `Win + ;` input experience.

> Have a feature you want prioritized (e.g. GIF picker, HTML/RTF paste, or snippets)? Open or upvote a [Feature Request](https://github.com/rostikowb/sparkclip/issues) — since SparkClip collects zero telemetry, community votes directly decide what ships next.

---

## v0.1.4 — Stability, Privacy & Full `Win+.` / `Win+;` Replacement *(in progress on `dev`)*

- [x] Intercept `Win + .` and `Win + ;` for SparkClip Emoji picker (with Settings toggle for users who still want Windows' built-in GIF panel)
- [x] Local privacy-safe `crash.log` + prefilled "Report a bug" button in Settings + GitHub Issue Templates
- [ ] Fix UTF-8 slicing panic in CSS hex color classifier (`#кіт`, `#я1`, etc.)
- [ ] Fix destructive history limit / retention cycle clicks (avoid immediate `prune()` on intermediate clicks)
- [ ] Replace `IGNORE_UNTIL_MS` startup race with `GetClipboardSequenceNumber()`
- [ ] Verify target window focus right before `SendInput` paste
- [ ] Preserve full paths when copying files from multiple folders
- [ ] Resolve PNG Undo / clear race condition + bounded screenshot worker channel
- [ ] Use `GetClipboardOwner()` fallback + reliable pause state + stale OCR cancellation
- [ ] Fix virtualized right-click context menu & keyboard leak on `update` page
- [ ] Full Unicode Cyrillic deep search + avoid disk scans on every search keystroke
- [ ] Atomic `config.toml` writes, 24h recurring update timer, MSI vs Portable detection fix, Inno uninstall clipboard restore fix
- [ ] Track `Cargo.lock`, strict CI checks, bundle `assets/flags/LICENSE`, and explicit Slint attribution

---

## v0.2.0 — Productivity & Complete `Win+.` / `Win+V` Replacement

- [ ] **Opt-in GIF Picker Tab** *(if requested by users)*:
  - 100% opt-in (zero network requests unless explicitly enabled on the GIF tab; clipboard history remains strictly offline)
  - Static 1st-frame grid previews with **hover-only animation playback**
  - Full GIF decode cache purge on popup hide so background tray stays at ~4–6 MB RAM
  - Smart paste (`CF_HDROP` / URL depending on target app)
- [ ] **Rich-text (`HTML` / `RTF`) capture & paste** so `Enter` preserves formatting while `Shift + Enter` pastes plain text
- [ ] **Custom hotkey recorder** with conflict detection
- [ ] **Timed Pause** (pause recording for 5 / 15 / 30 / 60 minutes)
- [ ] **Enhanced Pinned Snippets** (custom titles, inline editing, JSON import/export)
- [ ] **Quick Screen-Region OCR hotkey** (capture screen region -> offline WinRT OCR -> clipboard)
- [ ] **Extra Text Transforms** (deduplicate lines, sort lines, URL encode/decode, `camelCase` / `snake_case`)
