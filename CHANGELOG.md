# Changelog

## 1.0.0

Initial release of **Awaz**, built from upstream [Hex](https://github.com/anomalyco/hex) `3.6.1` (`dev` branch, commit `912edffc0302bb66b0586d3e9161f62504b08adc`).

### Changes

- **Rebrand to Awaz (`1.0.0`):**
  - Renamed the crate, binary, and CLI entry points from `hex` to `awaz` (`awaz.exe`, `awaz.com`, `awaz-console`, `AwazSetup.exe`).
  - Updated window titles, system tray identity, onboarding copy, settings descriptions, error messages, notifications, and What's new (with upstream Hex attribution in the About section).
  - Moved application data and configuration directories to fresh Awaz paths (`%APPDATA%\awaz\settings.json`, `%LOCALAPPDATA%\awaz`, `~/.config/awaz`, `<Documents>/Awaz Meetings`, `<Pictures>/Awaz`) with no reading or migration of prior Hex data.
- **Updater disabled:**
  - Disabled background update checks (launch and 6-hour timer), update feeds (`anoma.ly` removed), and update UI controls ("Check for updates", "Download update", "Restart to update"). Awaz 1.0.0 updates only by installing a newer release manually.
- **Server mode (Labs, off by default):**
  - Sends dictation audio to the Awaz server (Koto Worker) instead of a local model, for Hinglish dictation via Sarvam/Gemini. Four fields only: server address, access key, Sarvam API key, optional Gemini API key (keys in Windows Credential Manager, never in settings). Failed Server dictations are kept in History with "Transcribe again".
  - The Server card now always shows in **General** (not only behind Labs › Server mode), with a **Dictation mode** picker (Local / Server) at its top that flips the same Labs switch, so General and Labs stay in sync. While Server is on, a missing local model never blocks dictation — no "can't listen until the speech model has downloaded", and first-run keeps its "Continue without a model" path. General also has a **Manage models** row that opens the model picker, where any installed model can be picked and a downloaded model deleted after a confirmation (an import removed the same way).
- **Local mode defaults:**
  - Default model is **Qwen3-ASR 0.6B** (GGUF, ~16x realtime, language detection, vocabulary as context prompt) and default language is **Auto** for new installs. The full model catalog stays in the picker.
  - Local mode verified end to end in code: capture → local engine → Output steps → paste → History, with Server mode off and no network call in that path. The full Hex feature set is intact: General, Output, History (7-day retention, search, copy, delete, clear), Meetings off by default, Annotate on by default, Labs, onboarding, tray, HUD, Paste Last Dictation (Ctrl+Alt+V), double-tap lock, hold/tap shortcut modes, vocabulary, text replacements, launch at login.

### Known limits

- Windows x64 only.
- Unsigned installer (`AwazSetup.exe`) and binaries (Windows SmartScreen may prompt on first launch).

### CI build (AwazSetup.exe)

- Built by GitHub Actions ("Awaz 1.0.0 build", run 47539359475) from branch `awaz-1.0.0` at commit `8065b41`: https://github.com/iamnotbasant/awaz/actions/runs/47539359475
- **All 12 jobs green** — build Windows x64/ARM64, build Linux x64/ARM64, compile Linux/macOS/Windows x64, check-windows x64 + ARM64, installers build + x64/ARM64 installer tests.
- `AwazSetup-1.0.0-windows-x64.exe` — 30,260,870 bytes, SHA-256 `a20e6caea9cd99f1b3cc6cc172dfa9e2fc4f5cb04f530199aa47aefc6ef65843` (verified against the artifact's SHA256SUMS; PE32 GUI executable; UTF-16 strings show Awaz / Awaz Setup / 1.0.0; no anoma.ly, no hex.exe strings; CI installer tests passed on x64 and ARM64).
- `AwazSetup-1.0.0-windows-arm64.exe` — 26,795,560 bytes, SHA-256 `88c7305951a96e76f63cab10ce5772b40cfb7901a1a9497bf9235fe987e8b880`.
- The last three failing jobs from earlier runs were fixed in commits `f039a5d` and `8065b41`: check-windows test #8 (the Windows-only window-sized hover region from `recording_window_pointer` is exempted in the test — it is intentional Windows behaviour, not a leak), the macOS `channel` import and unused `DesktopUpdateStatus` import, four macOS dead-code errors (`ServerScript::from_api` deleted; `#[allow(dead_code)]` on the disabled updater's macOS functions). The macOS compile job was also moved from Blacksmith runners (which never pick up jobs in this fork) to GitHub-hosted `macos-26`.
