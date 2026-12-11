# Changelog

## 1.3.9

Bite-style versioning: `1.3.8 + 1` change = `1.3.9` (single digit per field, carry at 10; failed CI retries never consume a version).

- **Streaming server transcription (§1):** Server-mode dictations no longer wait for key release to start transcribing — while speaking, each pause-sealed chunk (max 28 s, the Worker limit) goes to the Awaz server at once on its own thread (parallel jobs, same 0.8 s / 2.5 s retries and Worker timeout), and release only transcribes the unsealed tail before joining everything in seal order into one transcript. Silence-only pieces are never sent (Koto's `holdsSpeech` rule, ported). History's "Transcription done" time now covers release onward only, so a long dictation's timeline shows how little was left to do. No accuracy tradeoff is hidden: chunks are cut at the same pauses and joined with the same joiner as the existing server path, so no words are lost, duplicated, or reordered — and any failed streamed chunk falls back to transcribing the whole clip. Known limit: speech with no pause for 28 s+ still streams nothing mid-capture (it is re-split at the cap after release, as before); the same holds for the short single-sentence dictation, whose only segment exists at release — its wait is the one server call, unchanged from Koto's behaviour for short clips.

## 1.3.8

Bite-style versioning: `1.3.1 + 7` changes = `1.3.8` (single digit per field, carry at 10; failed CI retries never consume a version). (1.3.7 was never released: a 7th change joined the batch before it shipped, so the version moved straight to 1.3.8.)

- **History declutter (§1):** every History row now shows the first two lines of text, kind · app · model on one meta line, and the cleanup one-liner as a muted note — no badge pile-up, nothing removed; the full text, Before/After diff, and all actions stay in the detail view.
- **Cleanup time per History entry (§2):** every new entry records the real measured cleanup duration and shows it as "Cleanup: Gemini · 2.3s" (in the row, the detail view, and TXT/Markdown exports); entries stored before 1.3.8 show "—", never a fake number, and cleanup time stays separate from dictation latency.
- **Cleanup result per History entry (§3):** every new entry records how many words cleanup changed (word-level diff of raw vs cleaned) and shows it in the one-liner ("6 word changes") or plainly says "No changes" when cleanup left the text alone; the detail view keeps the Before (raw) vs After (cleaned) texts side by side.
- **Cleanup prompt per History entry (§4):** every new entry records which prompt cleanup used — label "Default cleanup prompt" plus the full prompt text in the expanded detail view (and the label in TXT exports); entries stored before 1.3.8 show "—". The prompt never carries a key or secret.
- **Faster detection (§5):** the voice-activity detector now warms up when the Windows listener starts (as it already did on Linux), so the first dictation no longer pays for loading it after the hotkey; and long dictations seal a finished chunk after 500 ms of silence instead of 650 ms (400 ms past 18 s instead of 480 ms), so the first chunk starts decoding ~160 ms sooner. Measured on synthetic audio: end-of-speech seal 660 ms → 500 ms. Hotkey → Listening was already immediate (the state is emitted before the record loop), so nothing changed there. No accuracy tradeoff is hidden: chunks are joined back into one transcript, so an earlier cut loses no words, and 500 ms still clears ordinary inter-word gaps.
- **Start with Windows, minimized in the tray (§6):** a fresh install enables Start with Windows once on first launch (Windows Run key, launching `app --hidden`, so the app opens minimized in the tray with no main window); Settings › General has the "Start with Windows" toggle to turn it off (turning it off stays off across upgrades), closing the window still drops to the tray, and Quit stays in the tray menu only.
- **Animated vertical lifecycle timeline in transcription detail (§7):** opening a History entry now shows its whole lifecycle as a vertical timeline on an accent line — Recording started, Speech captured, Transcription done (provider + inference time), AI cleanup done (provider + measured time + what changed + prompt, expandable to the full Before/After diff and prompt text), Saved (and Exported, when exported in this session). Done steps get a check node, skipped/failed/missing steps a grey pending node with "—", never a fake value. The line draws top to bottom, nodes pop in one after another, and entries fade/slide in; the theme is Awaz's own accent, not Rocket Lab red.

## 1.3.1

Bite-style versioning: `1.1.7 + 14` changes = `1.3.1` (single digit per field, carry at 10; failed CI retries never consume a version).

- **Selected model card visual clarity & responsive buttons (§1):** the active model card now stands out at a glance with a 2 px accent border, subtle accent fill tint, and a **Selected** checkmark pill; General › Speech model shows a green active status dot beside the model name, disabled actions grey cleanly while busy, and custom/built-in card Delete buttons ask to confirm cleanly with zero dead controls.
- **Post-dictation AI cleanup indicator (§2):** every dictation records its exact cleanup outcome (`Cleaned with Gemini`, `Cleaned with Groq`, `Cleanup off`, or fail-open `Cleanup failed — raw text shown`), surfacing it in the HUD notice, General's AI Cleanup status row, and the AI Cleanup pane.
- **Cleanup Before/After diff in History (§3):** every History row displays its cleanup badge, and the detail view shows **Before (raw)** vs **After (cleaned)** transcripts with a `"N words → M words"` summary (or exact fail-open error notice if cleanup failed).
- **Expandable full History details + TXT export (§4):** tapping **Expand details** / **Collapse details** reveals full transcription metadata (exact local `YYYY-MM-DD · HH:MM:SS` timestamp, model/provider, audio length, inference/total timing) and adds **Export TXT** beside **Copy** and **Delete**.
- **Settings › Storage & per-type retention (§5):** added separate **Save transcripts** and **Save audio recordings** switches (OFF stores nothing), separate retention selectors for transcripts (`7 / 30 / 90 / 365 days / Forever`) and recordings (`7 / 30 / 90 days / Forever`), live disk usage breakdown, and explicit confirmation (`Delete expired` / `Keep for now`) instead of silent startup pruning.
- **In-app GitHub Releases checker & Updates page replacing Quit (§6):** wired `updater` to GitHub Releases (`iamnotbasant/awaz`), surfaced sidebar update availability banners/release notes, and replaced the footer **Quit Awaz** button with **Updates** opening the bundled offline changelog (`1.3.1` down to `1.0.0`) with **Download** and **Check for updates**.
- **Local crash reports & token-free GitHub issue reporting (§7):** panic handler saves owner-only `crash-latest.json` locally and displays a next-launch recovery banner (`Last time crash hua / unexpected error`) with one-click **Dismiss** or prefilled GitHub issue URL (`Crash` / `Dictation` / `Cleanup` / `UI` / `Other` labels, zero stored tokens).
- **Local Profile pane (§8):** added **Profile** to the sidebar with an editable local name persisted to `settings.json`, Awaz version identity, live status dots for Sarvam / Grok / Gemini / custom connectors, About/repo links, and integrated issue reporting — no login or account required.
- **Theme-matched Statistics pane (§9):** added **Statistics** showing strictly real local History metrics (total dictations, today/week/month counts, total audio minutes, average words/dictation, most used model breakdown bars, AI cleanups applied, and active day streak; displays `"—"` when unrecorded).
- **History animations, audio pace bar & pipeline timeline (§10):** added smooth row insert/remove transitions and animated collapsible detail folds without delaying hover/selection, a visual dictation duration/WPM progress bar, and a 3-step `1. Dictated → 2. AI Cleanup → 3. Saved` timeline.
- **History export in TXT, SRT & Markdown, single or multi-select (§14.1):** the detail view and the multi-select card now export in all three formats — TXT (metadata + transcript + raw), SRT (one timed cue per dictation, sequential for several), and Markdown (one section per dictation) — through the save dialog, oldest first for several entries.
- **Floating mic HUD (§14.2):** a Settings toggle shows a small always-on-top mic button over every app; tapping it starts or stops dictation (same as the hotkey toggle), dragging moves it anywhere and it stays there, its close button hides it, and the tray menu brings it back. The button shows a live recording state while dictating.
- **Silence auto-stop (§14.3):** while dictating, a silence of 3 s / 5 s / 10 s after speech ends the recording and transcribes at once; **OFF by default**, so mid-sentence pauses never cut a dictation. It watches the live microphone level, never the saved audio.
- **Settings backup Export / Import (§14.4):** Settings › Backup exports every setting to one JSON file and imports it back; API keys are **never** in the backup — they stay in the Credential Manager, so after a reinstall the settings return at once and only the keys need re-entering.

## 1.1.7

Bite-style versioning: `1.1.1 + 6` changes = `1.1.7` (single digit per field, carry at 10; failed CI retries never consume a version).

- **Server card renamed to "Sarvam":** the Models card is now **Sarvam — Saaras v4** (subtitle shows the Worker address, or "Remote Sarvam transcription via your Awaz server" until one is set) in the pane, the General Speech model row, and the picker Online section. Settings keys, Credential Manager slots, and the Worker URL are unchanged, so saved setups keep working.
- **Groq card renamed to "Grok":** the Models card is now **Grok** (subtitle "Groq Whisper · groq.com"). "Grok" is a display name only — the provider, endpoint (`api.groq.com`), key, and Whisper models stay Groq's; xAI Grok has no speech-to-text API.
- **Every model gets its own card:** Models is now a flat list of cards — **Sarvam**, **Grok**, **Gemini** (new: dictation via the Gemini API, `gemini-2.5-flash`), **Whisper** (new: Groq Whisper engine, labelled on the card), **Local**, and custom connectors. **Add model** creates a new separate card; no model hides inside another card. Sarvam does not run Whisper, so the Whisper card routes to Groq Whisper and says so.
- **AI Cleanup always shows the Gemini key:** the Gemini API key field is visible in AI Cleanup even while the provider is Off (with a hint to select Gemini), and a saved Gemini key auto-selects the Gemini provider once. The Groq key follows the same pattern. The key still lives only in AI Cleanup, not on the Server card.
- **Custom connectors (SayIt-style):** build your own providers in Models — display name, kind (Transcription / Cleanup / Both), base URL, API key (Credential Manager), model id, OpenAI-compatible style — with Test connection, a green/grey/red status dot, and edit/delete (delete asks first). A transcription connector appears as its own Models card and in the General/picker selectors; a cleanup connector appears in AI Cleanup's provider list.
- **New black-and-white logo:** a simple, modern three-bar soundwave mark (black bars on white) replaces the old Hex mark everywhere — app icon (`.ico`, 16–256), installer icon, tray mark, and the animated in-app logo on the ready screen.

CI build run `47657434114` (head `593c611`): **12/12 green**. Installers: `AwazSetup-1.1.7-windows-x64.exe` (28,679,698 bytes, SHA-256 `e3392627e6c1f8da51ac05286ab52ad4af24406ed8c3ca48af6880b60e473cc8`), `AwazSetup-1.1.7-windows-arm64.exe` (25,422,934 bytes, SHA-256 `d49f679119152a597e0cbf6fbd30e038d417d609c3a04c1d881123839d25c14d`), verified against the artifact `SHA256SUMS`, both PE32 GUI. Two failed runs (`47654029758`, `47655115172`) did not consume a version: a clippy `too_many_arguments` in the custom card header, the release workflow still stamping 1.1.1, dead enum helpers, and `models_pane.rs` over the 1,500-line code-shape cap.

## 1.1.1

Bite-style versioning: `1.0.3 + 8` changes = `1.1.1` (single digit per field, carry at 10; failed CI retries never consume a version). Vocabulary (General › Vocabulary) and History search (History search bar) remain in place as before.

- **Sidebar Models section:** added a dedicated **Models** pane (`Local`, `Server — Sarvam Saaras v4`, and `Groq — Whisper` cards with **Select** / **Edit** actions) replacing the General Offline/Online toggle; General now keeps a compact **Speech model** row that opens **Models**, and `DictationProvider` (`Local` | `Server` | `Groq`) persists across restarts while keeping Labs › Server mode synced.
- **Server card edit, copy/paste, and Check connection:** clicking **Edit** or **Select** on the Server card expands its three connection fields (**Server address**, **Access key**, **Sarvam API key** — with the Gemini field moved to AI Cleanup), each paired with a one-click clipboard copy button alongside normal paste, plus **Check connection** (`GET /v1/status`).
- **Add Model sheet + Groq Whisper dictation:** added the top-right **Add model** button opening a provider modal (currently **Groq — Whisper**, with a note for future providers), Groq model selection (`whisper-large-v3-turbo` default / `whisper-large-v3`), Credential Manager key storage, Online picker integration, ~28 s pause-aware WAV chunking (`POST /openai/v1/audio/transcriptions`), `429 Retry-After` handling, and free-tier rate-limit hints.
- **AI Cleanup sidebar pane:** added a dedicated **AI Cleanup** pane below **Models** with a **Tidy transcripts** toggle, **Off / Gemini / Groq** provider selector, Credential Manager API key inputs with copy buttons (reusing the Groq key when set), and automatic migration from legacy `tidy_with_gemini`.
- **Provider-routed AI Cleanup polish:** post-dictation cleanup now routes through the selected provider — **Gemini** via the Awaz Worker (`POST /v1/polish`) or **Groq** directly (`POST /openai/v1/chat/completions`, `openai/gpt-oss-120b`) — failing open to raw transcript text on error, missing key, or Off.
- **Live session-only status dots on model cards:** each model card shows a green (**Ready**), grey (**Not checked**), or red (**Needs attention**) dot backed by in-memory session probes (local model presence, `GET /v1/status`, `GET /openai/v1/models`) triggered when opening/checking a card rather than trusting saved keys alone.
- **Honest per-provider daily usage counters:** tracks daily in-app usage locally in settings (resetting each day, with no fake remaining-balance bars) — Sarvam audio minutes & estimated ₹ cost (`₹0.50/min`) plus `402` exhausted banner, Groq `x-ratelimit-remaining-requests` header + audio minutes against the 2 h/day limit, and Gemini `usageMetadata` token counts, each with a dashboard/console link.
- **Removed Annotate from Windows builds:** restricted `hex_capture` in `build.rs` to macOS and Linux (`macos | linux`) and gated Windows dictation/input/rune integration cleanly so Windows builds ship without unused Scrawl capture code while keeping `screenshot_thumbnail` intact.

## 1.0.3

- **Bite-style versioning:** the version now advances by the count of user-requested changes in the batch (1.0.0 + 3 changes = 1.0.3), single digit per field with carry at 10; a failed CI retry never consumes a version, and every version ships with a bullet changelog on GitHub.
- **Online models in the model picker:** the picker now shows an **Online** section above the local models — "Server — Sarvam Saaras v4" (no download; dictation runs on your Awaz server). Choosing it flips Dictation mode to Server and closes the picker; while Server is on, no local model reads "In use". Local models are unchanged.
- **Offline / Online toggle in General:** a persisted **Dictation mode** segmented toggle at the top of General (Offline | Online) drives the same Labs › Server mode switch as the Server card's own picker. Offline shows only the offline system (Speech model row, Manage models, downloads) and hides the Server card; Online shows only the online system (Server card with its 4 fields and Check connection) and hides the local-model rows. Nothing is deleted — only shown or hidden — so flipping back to Online finds the saved Server fields untouched, and all previously existing options stay.

### CI build (AwazSetup.exe)

- Built by GitHub Actions ("Awaz 1.0.3 build", run 47624252920) from branch `awaz-1.0.0` at commit `ccb3208`: https://github.com/iamnotbasant/awaz/actions/runs/47624252920
- **All 12 jobs green** — build Windows x64/ARM64, build Linux x64/ARM64, compile Linux/macOS/Windows x64, check-windows x64 + ARM64, installers build + x64/ARM64 installer tests.
- `AwazSetup-1.0.3-windows-x64.exe` — 30,254,943 bytes, SHA-256 `66dbdc795d40d9b8243f5c9b8559bdb3285872f84ebdc2a002973f86a84a1e4e` (verified against the artifact's SHA256SUMS; PE32 GUI executable; CI installer tests passed on x64 and ARM64).
- `AwazSetup-1.0.3-windows-arm64.exe` — 26,802,424 bytes, SHA-256 `b0acf7ff408c31473a7aeb08374763731f7330c517b41b9593adf827794237bf`.
- Two failed runs preceded this one and consumed no version: run 47618152964 (clippy `collapsible_if`, fixed by `da5cf51`) and run 47619508107 (two nextest failures — the find popover focusing the toggle's segment pill instead of the Dictation HUD row, fixed by renaming the row key to `dictation-hud` in `bd916dc`, and the updater test helper staging a stale literal `1.0.0` directory, fixed by staging `crate::VERSION` in `ccb3208`).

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

- Built by GitHub Actions ("Awaz 1.0.0 build", run 47607839689) from branch `awaz-1.0.0` at commit `355e4a7`: https://github.com/iamnotbasant/awaz/actions/runs/47607839689
- **All 12 jobs green** — build Windows x64/ARM64, build Linux x64/ARM64, compile Linux/macOS/Windows x64, check-windows x64 + ARM64, installers build + x64/ARM64 installer tests.
- `AwazSetup-1.0.0-windows-x64.exe` — 30,276,500 bytes, SHA-256 `cdcd20a8e5ad65b33a55a778da9588de79bc8a6be26bf5d309017b3308456a67` (verified against the artifact's SHA256SUMS; PE32 GUI executable; CI installer tests passed on x64 and ARM64).
- `AwazSetup-1.0.0-windows-arm64.exe` — 26,832,316 bytes, SHA-256 `6b3fd9b846bcbfa8f9a95e96eede271763061b5fd7debd072e1d384ba8b73224`.
- This build adds the Server card to General (commit `e87c50f`), the Manage models row (commit `372e684`), and the Advanced-options test scroll fix (commit `355e4a7`). The previous build (run 47539359475, commit `8065b41`) had `AwazSetup-1.0.0-windows-x64.exe` — 30,260,870 bytes, SHA-256 `a20e6caea9cd99f1b3cc6cc172dfa9e2fc4f5cb04f530199aa47aefc6ef65843`.
