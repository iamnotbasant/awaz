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

### Known limits

- Windows x64 only.
- Unsigned installer (`AwazSetup.exe`) and binaries (Windows SmartScreen may prompt on first launch).
