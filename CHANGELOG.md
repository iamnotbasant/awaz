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
- **Local mode defaults:**
  - Default model is **Qwen3-ASR 0.6B** (GGUF, ~16x realtime, language detection, vocabulary as context prompt) and default language is **Auto** for new installs. The full model catalog stays in the picker.
  - Local mode verified end to end in code: capture → local engine → Output steps → paste → History, with Server mode off and no network call in that path. The full Hex feature set is intact: General, Output, History (7-day retention, search, copy, delete, clear), Meetings off by default, Annotate on by default, Labs, onboarding, tray, HUD, Paste Last Dictation (Ctrl+Alt+V), double-tap lock, hold/tap shortcut modes, vocabulary, text replacements, launch at login.

### Known limits

- Windows x64 only.
- Unsigned installer (`AwazSetup.exe`) and binaries (Windows SmartScreen may prompt on first launch).

### CI build (AwazSetup.exe)

- Built by GitHub Actions ("Awaz 1.0.0 build", run 47519691422) from branch `awaz-1.0.0` at commit `140d67b`: https://github.com/iamnotbasant/awaz/actions/runs/47519691422
- `AwazSetup-1.0.0-windows-x64.exe` — 30,253,182 bytes, SHA-256 `c7215fdd27c68addff24712ac0a6b17dd9cf6f868440b8fb273ad2a4b79d0076` (verified against the artifact's SHA256SUMS; PE32 GUI executable; CI installer tests passed on x64 and ARM64).
- `AwazSetup-1.0.0-windows-arm64.exe` — 26,781,011 bytes, SHA-256 `a340edd0d1c838864bfb3a860de8791580a516ee5b28330222df5f591cdbcd4a`.
- That run's check-windows test failures (17 tests asserting old Hex defaults / disabled-updater behaviour) were fixed afterwards in commit `ece9516`; the macOS compile job was also moved from Blacksmith runners (which never pick up jobs in this fork) to GitHub-hosted `macos-26`.
