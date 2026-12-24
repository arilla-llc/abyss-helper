# Abyss Helper — building, tests, internals

**English** | [Русский](BUILD.ru.md)

This document is for people who build the app themselves, maintain a fork or send patches. The player guide is the
[README](../README.md); the detailed behaviour specification is [SPEC.md](../SPEC.md) (in Russian).

Contents: [repository layout](#repository-layout) · [local build](#local-build-on-windows) ·
[fork build in GitHub Actions](#your-own-build-in-github-actions-fork) · [build-time values](#build-time-values) ·
[tests](#tests) · [manual checks on Windows](#manual-checks-on-windows) · [built-in map](#built-in-system-map) ·
[translations and sounds](#translations-and-sounds) · [technical details](#technical-details)

## Repository layout

Built with Tauri 2: a Rust core, a Tauri shell, and a React + Vite + TypeScript UI.

```
crates/abyss-core/     Rust core, no Tauri: log parsing (parse, tracker), rooms and forecast (report), tiers,
                       ESI and profit (esi, profit, ledger, run_loot, price), cargo copies (cargo), consumables
                       (supplies), fits (fit), groups (group), sharing (share), multibox logic (multibox),
                       Systems (systems), SQLite (store)
crates/abyss-core/data/map.json   built-in k-space map for the Systems tab
crates/abyss-core/tests/          core integration tests and log fixtures
src-tauri/             Tauri 2 app: windows, tray, log polling, commands and events, EVE SSO login (src/esi),
                       clipboard (clipboard.rs), sounds (sounds.rs), sharing (share.rs),
                       multibox: src/multibox/{mod,win32,stub}.rs
src-tauri/*.txt        values embedded at build time (see below)
src-tauri/tests/       win32-check.sh and the end-to-end sharing test
ui/                    front end: src/overlay, src/main (main window), src/multibox (previews),
                       src/i18n/locales (languages), src/sound, src/mock.ts and src/mockMap.ts (mock data)
ui/e2e/                Playwright tests and the screenshot run
ui/public/sounds/      Abyss Rock fragments and CREDITS.md
tools/gen_map.py       generator of the built-in map
docs/                  this document and docs/screenshots/
.github/workflows/     ci.yml (tests on Ubuntu), build-windows.yml (installers and the portable exe)
```

## Local build on Windows

You need:
- [Rust](https://rustup.rs) (stable, `x86_64-pc-windows-msvc` toolchain);
- Visual Studio Build Tools with “Desktop development with C++”;
- Node.js 22.

```powershell
npm install                 # Tauri CLI
npm install --prefix ui     # UI dependencies
npm run dev                 # dev mode (Vite + hot reload)
npm run build               # installers in target\release\bundle\{nsis,msi}
```

The portable version is the same `target\release\abyss-helper.exe` without an installer. WebView2 is usually already
present on Windows 10/11; the installer adds it if it is missing.

## Your own build in GitHub Actions (fork)

1. In your fork push a tag like `v0.6.7` (`git tag v0.6.7 && git push origin v0.6.7`) **or** open
   **Actions → Build Windows → Run workflow**.
2. A tag creates a draft release (**Releases**, draft) with the NSIS installer (`*-setup.exe`), the MSI and
   `AbyssHelper-<version>-portable.exe`. On a manual run the same files are in the `abyss-helper-windows` artifact on
   the run page.
3. The EVE application Client ID and the contact come from the repository variables (**Settings → Secrets and
   variables → Actions → Variables**) `EVE_CLIENT_ID` and `EVE_CONTACT`; if those are empty, from the
   `src-tauri/*.txt` files. See below.

The installers are not signed (SmartScreen: “More info → Run anyway”).

## Build-time values

`src-tauri/build.rs` takes each value from an environment variable at build time and, if it is empty, from the first
non-empty line of the file next to it (lines starting with `#` are comments).

| Variable | File | What it is |
|---|---|---|
| `EVE_CLIENT_ID` | `src-tauri/esi_client_id.txt` | Client ID of the EVE SSO application. Not a secret (PKCE; no secret key is used). Empty — the user enters a Client ID in “Settings → Advanced” |
| `EVE_CONTACT` | `src-tauri/esi_contact.txt` | contact for the `User-Agent` header of ESI requests (`Abyss Helper/<version> (contact: …)`), as CCP asks |
| `SHARE_SERVER_URL` | `src-tauri/share_server_url.txt` | address of the common-database server for sharing. Only `https://` (plain `http://` only for `127.0.0.1`/`localhost`). It cannot be changed in the app, because the login token goes there. Empty — sharing is unavailable in the build |
| `DONATION_CHARACTER_NAME` | `src-tauri/donation_character.txt` | character name for “Support with ISK”. Empty — the name is taken from the common-database server (`GET /v1/site`); if it is not there either, the link is hidden |

**A fork should replace all four with its own** — otherwise your build talks to ESI as someone else's application
and contact.

### Your own EVE application (Client ID)

[developers.eveonline.com](https://developers.eveonline.com) → **Create Application** → **Authentication & API Access**:

- Callback URL: `http://localhost:8765/callback`;
- scopes: `esi-assets.read_assets.v1`, `esi-wallet.read_character_wallet.v1`, `esi-killmails.read_killmails.v1`,
  `esi-location.read_ship_type.v1`, `esi-fleets.read_fleet.v1` and the optional `esi-ui.open_window.v1` (for
  “Support with ISK → Open in game”) and `esi-ui.write_waypoint.v1` (for “Route in game”);
- no secret key is needed (PKCE).

The scope lists in code are `SCOPES` and `OPTIONAL_SCOPES` in `crates/abyss-core/src/esi.rs`. Optional scopes are not
part of the main login: they are requested by a separate login the first time the related button is pressed.
`esi-fittings.read_fittings.v1` and `esi-location.read_location.v1` are not requested (the run fit comes from assets).

The same Client ID can be set without rebuilding: “Settings → Advanced (your own Client ID)”; empty means the
built-in one.

## Tests

```bash
cargo test -p abyss-core          # core: log parsing, rooms, forecast, loot accounting, multibox, Systems (no Tauri)
cargo check -p abyss-helper       # the shell (on Linux/macOS multibox is a “not supported” stub)
sh src-tauri/tests/win32-check.sh # types of the multibox Win32 code without a Windows target
cd ui && npm ci && npm run build  # UI: tsc + vite
npx playwright install chromium   # once
npm run test:e2e                  # UI e2e (Playwright, Chromium)
npm run screenshots               # retake docs/screenshots/ (separate from test:e2e)
```

CI (`.github/workflows/ci.yml`, on every push and pull request, Ubuntu) runs `cargo test -p abyss-core --locked`, the
UI build and e2e. To use your own Chrome/Chromium instead of the Playwright download — `PW_CHROMIUM_PATH=/path/to/chrome`.

### Core tests worth knowing

- **`tests/request_budget.rs` — the ESI request budget.** A synthetic “fat” character (3000 items, 600 types, 3500
  transactions, a ship with mutated modules); the test counts requests at every step and fails above the limits:
  first sync and a backfill portion — up to 180, a regular sync — up to 40, a repeat with the same cache and a second
  run — up to 3, the fit screen — up to 2. `request_budget_systems`: 6 hours of polling once a minute → exactly 12
  requests (2 per hour), unauthenticated; the built-in map — 0 requests. Run it whenever you touch ESI code.
- **`tests/multibox_no_input.rs` — the “no input is sent to EVE” rule.** It reads the shell sources and fails if
  functions that inject input into other windows appear there.
- **`tests/esi_scopes_ui.rs`** — the scope lists in the UI (`ui/src/main/EsiScopes.tsx`) match the core's `SCOPES` /
  `OPTIONAL_SCOPES`, and unused scopes are not requested. When you change scopes, update the core, the UI, the table
  in the README and SPEC “EVE ESI”.
- `tests/route_waypoint.rs` — “Route in game”: the URL, exactly one request, error codes, character choice.
- `tests/real_logs.rs`, `cargo_flow.rs`, `esi_profit.rs`, `tiers.rs`, `settings.rs`, `share.rs` — real log parsing,
  cargo copies, profit, tiers, settings, the sharing packet.

### Win32 code check

`src-tauri/src/multibox/win32.rs` is written without Tauri types, so it can be checked without Windows:
`sh src-tauri/tests/win32-check.sh` builds a tiny crate with `windows-sys` in a temporary folder (it compiles on
Linux too; `cargo check` does not link) and includes `win32.rs` and `stub.rs` in it. Type and signature errors show
up, and the script also checks that `win32.rs` and `stub.rs` expose the same functions. Code tied to Tauri
(`WebviewWindow::hwnd()`) cannot be checked this way — that is covered by the Windows build and by hand.

### What the e2e tests cover

The UI in a regular browser on mock data: outside Tauri the app switches to `ui/src/mock.ts` automatically. Modes are
URL parameters:

| Parameter | What it turns on |
|---|---|
| `?mock=danger\|idle\|after\|nologs\|start\|group\|multi` | overlay state: too slow / nobody in the abyss / after a run / no logs / just entered / group of windows / two windows in different abysses |
| `?ask=split\|party` | loot-sharing questions |
| `?toast=run\|baseline\|no_before\|in_run` | cargo-copy toasts |
| `?esi=none\|expired\|two` | EVE API not connected / login expired / two characters with a valid login |
| `?builtin=0`, `?login=fail` | no built-in Client ID; login error |
| `?lang=en\|ru\|de\|…`, `?theme=dark\|light\|system` | language and theme |
| `?first=1` | the very first launch |
| `?mb=on\|calm\|unsupported`, `#/thumb?label=mbthumb-1a2b02` | multibox and a preview window |
| `?sys=fresh\|none` | Systems: 3 h of history / no history (the mock map is a piece of the real one around Dodixie, `ui/src/mockMap.ts`) |
| `?route=fail\|net\|noscope` | “Route in game”: character not in game / no network / permission not granted |
| `?share=on\|fail`, `?sharemode=off\|always`, `?server=none` | sharing |
| `?donate=none\|fail` | “Support with ISK” |

Covered:

- **overlay** — the timer runs, room segments, forecast and margin, threats and the NPC list, filament menu, “too
  slow” / nobody in the abyss / no logs / just entered / group of windows, cargo-copy toasts, loot-sharing questions,
  the “EVE API not connected” line, the after-run total, “waiting for the cargo copy”, ⚠ charges, NPC damage to us;
- **main window** — “Now”: the in-abyss line, the “Ready to go in?” checklist (cargo, filament, API, fit, ⚠ charges,
  “not enough data”), the last run review, the EVE login card (waiting, error, “expired”); “Runs”: expanding a run
  and its rooms, tier edit, 1/3 share, “Loot shared between” limited to 1, 2, 3; “Statistics”: toggles and blocks,
  the “Today” breakdown, “Used per run”; “Settings”: ESI, clipboard toggle, JSON export; the “First launch” block;
- **theme** — dark by default, light, “system” following the OS live, overlay always dark;
- **language** — main screens in English contain no Cyrillic, switching without reload, “Auto” from the system
  language, all 8 languages open with no untranslated keys;
- **sound** — “N minutes left” thresholds fire once (and not again after reload), “too slow”, the character name
  when multiboxing, one event per group of windows, “copy your cargo”, the mute button, thresholds / “Test” / status
  in Settings. What was played is recorded in `window.__abyssSounds`. Abyss Rock by default, “Test” plays the file
  (`source: 'file:rock-danger'`), the voice over the fragment ~1.2 s in, mute cuts it, a load/decode failure →
  synthesis, settings migration; presets and per-alert sounds, the voice list (stubbed `speechSynthesis`; headless
  has no voices — “Signal only”), a custom sound with mocked `pick_sound_file`/`read_sound`;
- **multibox** — the “no input is sent to EVE” rule, the window list, showing/hiding previews, “Switch” (one switch),
  cycle order, hotkey recording (modifier only, Esc, Backspace, keys taken by the overlay, duplicates, “taken by
  another program”), options are saved; preview captions — name, active window, red frame (hit/scram), target and
  seconds in a row, “other target”, DPS, name only without logs, the login screen; a click is one switch, a drag is
  no switch, locked and without captions; English without Cyrillic;
- **Systems** — base autocomplete (mouse and Enter), base and radius are remembered, high-sec only by default,
  minimum sec, station, route through high-sec only, radius, sorting by column, the star for your own runs, the calm
  score and its formula, “quiet hours” in local time, the honest “3 h of 24” / “no history yet”, turning collection
  off; “Route in game” — the question about the separate permission on the first press, one request per press,
  choosing and remembering the character, clear errors;
- **sharing** (against a mock server) — the three modes as radio cards, connecting with the “what happens” text,
  name taken, “what goes into a packet”, “What is stored”, the after-run question and its answers (including
  auto-hide after 2 min), badges and “Share” in Runs, sending one run by hand with per-run blocks and a preview
  (summary + packet JSON), deleting data with confirmation; “Support with ISK”.

Every test fails on any browser console error or HTTP ≥ 400.

### What e2e does not cover

The native part: Tauri windows (transparency, always-on-top, click-through, height fitting, dragging), the tray,
global hotkeys, multibox on Windows (finding EVE windows, DWM previews, switching the active window), reading the
Windows clipboard, EVE SSO login (browser, port 8765, DPAPI), real EVE logs and ESI/Fuzzwork requests, installers,
actual audio output and Windows voices. Core logic is checked by `cargo test`; the rest by hand.

### Screenshots

`cd ui && npm run screenshots` retakes `docs/screenshots/*.png` (`ui/e2e/screenshots.spec.ts`) on mock data —
characters `Main Pilot` / `Alt Pilot`, English interface — and compresses the PNGs. It is not part of `test:e2e`.

## Manual checks on Windows

By hand before a release; Linux CI cannot check this.

### General checklist

1. The installer (NSIS) installs and starts; starting it again does not open a second copy but shows the stats window.
   The portable version starts without installing.
2. The overlay is visible over EVE in “Windowed” / “Fixed window” mode, can be dragged, the position survives restart.
3. **Ctrl+Shift+A** toggles click-through (also while the game is active), the overlay button stays in sync.
4. **Ctrl+Shift+O**, the “×” button and the tray item hide/show the overlay; the state is remembered.
5. Tray: left click opens statistics, “Show overlay”, “Exit”; the main window's close button only hides it.
   Launch shows the main window on “Now” (unless “Start minimized to tray”); the very first launch shows the “First
   launch” block.
6. Entering the abyss with real logs: the timer starts, rooms switch, spawn and threats are detected.
7. “Settings → Log in with EVE” (and the button on “Now”): the browser opens, after confirming the character appears,
   the login card on “Now” and the overlay line disappear; clicking the overlay line opens “Now”.
8. Restart — the character stays connected (token decrypted with DPAPI), syncing continues.
9. Ctrl+C in the cargo hold before and after a run: overlay toast, ✓ on the run in “Runs”; the setting toggle works.
10. The overlay height follows its content (two characters, loot question, filament menu).
11. The opacity slider changes the overlay within a second; changing the logs folder is picked up.
12. “Export runs to JSON” saves a file; the theme in Settings changes the main window and its Windows title bar.
13. Sound: “Test” in Settings plays from the overlay (also when the overlay is hidden); a Windows voice for the
    interface language; the overlay sound button; a “5 minutes left” alert arrives while the game is focused. Every
    preset sounds right and does not clip at 100 %; the voice list shows installed voices, “Test voice” uses the
    chosen voice/rate/pitch; “Custom file…” opens the dialog, a 2 MB+ file is rejected, the file plays. Abyss Rock
    fragments play in the app (CSP `connect-src 'self'`), the voice ducks the music, the overlay speaker button cuts
    a fragment; an upgrade from 0.2.1 with “Soft” switches to Abyss Rock, other presets stay.

### Multibox

1. Start 2–3 EVE clients in windowed mode and log characters in. “Multibox” lists all windows; characters with logs
   show “logs found”; a login-screen window shows “Login screen”.
2. Turn on “Show previews” — live previews appear (the picture moves) without taking focus from the game.
3. Click a preview — that EVE window becomes active (one). Drag it, pull the corner, restart the app — same place and
   size. “Lock layout” — they do not move; “Reset layout” — a row at the top.
   Restart an EVE client: no preview on the login screen; after choosing a character it appears right at its place
   (not at the top with a jump afterwards). With 5–10 windows previews wrap to the next row and stay on screen.
   Toggle “Always on top”, “Lock”, captions, opacity, aspect ratio — previews stay in place and visible.
   Arrows ↑↓ — the numbers on previews change at once and previews swap places; “next window” follows the numbers.
   Minimize/close the main window, open the tray and its menu, Alt+Tab — previews stay on top and do not flicker.
4. Switch to a browser — previews hide (the default option); back to EVE — visible again.
5. Assign F1/F2/F3 to characters and to “next window” — presses in game switch windows one per press, and the keys do
   not act in the game. Take a key with another program — the section shows an error.
6. In the abyss: shooting a target — “⌖ target · N s” at the bottom of the preview grows, a new target starts from
   zero; damage to the ship — red frame; “the one being hit” switches to it.
7. A minimized EVE window — an empty preview labelled “minimized”; a click or hotkey restores it.

The hard rule that code must never break: the app **sends no input to EVE clients** — no
`SendInput`/`PostMessage`/`SendMessage` with input into EVE windows and no repeating actions across windows; one user
press is at most one window switch (see SPEC “Мультибокс” and the `multibox_no_input.rs` test).

### Systems

1. Systems tab: type the start of a base name (e.g. “Jit”) — autocomplete, pick with the mouse and with Enter; base
   and radius survive a restart.
2. The table fills with systems in the radius; “high-sec only”, minimum sec, “NPC station only” and “route through
   high-sec only” change the list; every column sorts; security and colors match the in-game map.
3. Right after the first launch the UI honestly says history is short (“History: N h of 24”); an hour later a new
   snapshot is added. Turn collection off on the tab — requests stop.
4. Click a row — “quiet hours” in local time. ★N marks systems you entered the abyss from.
5. “Route in game” with a running client: the first press explains and opens a separate EVE login with the
   `esi-ui.write_waypoint.v1` permission; afterwards the route to the system appears in game and previous waypoints
   are cleared. A second press — no questions, one request.
6. Two connected characters — the “Set route for” choice, by default the one whose EVE window is active; the choice
   is remembered.
7. EVE client closed — a clear message that the character is not in game (when ESI reports it); no network — a
   network message; permission declined on the EVE website — no route is set and the app keeps working.

## Built-in system map

The map for the Systems tab is built into the app and needs no network: `crates/abyss-core/data/map.json` (~400 KB,
5202 k-space systems without wormholes and abyss) — systems, security, region, constellation, gate neighbors, NPC
station. Gate-less Jove regions are dropped; Pochven is flagged and never listed.

The source is CCP's static data export (SDE “Uprising V21.03”); a convenient copy is the npm package
[`eve-online-sde@126.6.18`](https://www.npmjs.com/package/eve-online-sde). The generator is `tools/gen_map.py` (file
format and details are at the top of the script):

```bash
npm pack eve-online-sde@126.6.18
mkdir sde && tar xzf eve-online-sde-126.6.18.tgz -C sde
python3 -I tools/gen_map.py sde/package/sde crates/abyss-core/data/map.json
```

The map rarely changes; systems added after that SDE (e.g. Zarzakh) and later security changes are not in it.

## Translations and sounds

- **Languages** — `ui/src/i18n/locales/<code>.ts`. English and Russian are complete; de/fr/es/ja/ko/zh are
  machine-translated, and corrections by pull request are welcome. Adding a language is **one file**: copy `en.ts`
  to `<code>.ts`, change `code`/`name`, translate the strings — it shows up in Settings automatically. Ship, item and
  faction names, ISK, T5 are not translated. The interface language is unrelated to the log language: logs and cargo
  copies are parsed for the English and Russian EVE clients.
- **Sounds** — `ui/public/sounds/rock-{info,warning,danger}.ogg` (OGG Vorbis, any length; the app reads the length
  from the file). The fragments were created by the project author in Suno (Pro plan) and are distributed under the
  project license (MIT), see [ui/public/sounds/CREDITS.md](../ui/public/sounds/CREDITS.md). In your own build you can
  simply replace them. The synthesized presets use no third-party or EVE sounds. A user's custom sounds are copied
  to `%APPDATA%\com.arilla.eveabyss\sounds` (WAV/MP3/OGG up to 2 MB).

## Technical details

A short version of what the player README says in plain words. The full story is in [SPEC.md](../SPEC.md).

### Data files

`%APPDATA%\com.arilla.eveabyss\`:
- `abyss.db` — the run database (SQLite): runs, asset snapshots, transactions, prices, the sharing queue
  (`share_queue`), hourly system activity snapshots (`sys_hours`, 30 days, high- and low-sec only);
- `settings.json` — settings (logs folder, opacity, theme, language, sound, Systems base and filters, etc.);
- `overlay.json` — overlay position; `multibox_layout.json` — preview places and sizes per character;
- `esi_accounts.json` — connected characters; refresh tokens are encrypted with DPAPI and can only be decrypted
  under the same Windows account; access tokens live in memory only; tokens are never logged or passed to the UI;
- `share_key.json` — the common-database server API key (DPAPI) and the pseudonym (only if sharing is connected);
- `sounds\` — custom sounds.

EVE logs default to `Documents\EVE\logs` (`Chatlogs` — only local chat files, `Gamelogs`), read-only.

### What goes online

HTTPS only; no telemetry.

- `login.eveonline.com` — EVE SSO login (OAuth2 + PKCE, no app secret) and token refresh. During login (up to 5
  minutes) the app listens on `127.0.0.1:8765` and `[::1]:8765` only for the SSO response; then the port is closed;
- `esi.evetech.net` — data of connected characters (assets, wallet, ship, killmails, fleet), item type info and
  market prices. To recognize a cargo copy, **line names** of the copied inventory that look like item names are sent
  to `/universe/ids/` — not the whole clipboard;
- `esi.evetech.net` without login — Systems: `/universe/system_jumps/` and `/universe/system_kills/` once an hour by
  `Expires` (2 requests per hour; the same `Last-Modified` is not stored twice);
- `market.fuzzwork.co.uk` — Jita 4-4 prices in batches (type IDs only);
- the common-database server — only if the user connected sharing: the EVE login token once (verification), then run
  packets with the server's own key; `GET /v1/site` for the donation name;
- on “Open in game” — ESI `/ui/openwindow/information/` (the `esi-ui.open_window.v1` permission);
- on “Route in game” — ESI `POST /ui/autopilot/waypoint/`, one request per press (the `esi-ui.write_waypoint.v1`
  permission). It is the only request that changes anything in the game — the autopilot route.

Clipboard (if “Read the cargo hold from the clipboard” is on): once a second only the clipboard change number is
checked; the text is read when the clipboard changed and an EVE client is running (its logs were updated in the last
2 hours), “text” format only, up to 256k characters. Only what looks like an EVE inventory copy (tab-separated lines)
is parsed; the database gets the abyss items found (type, name, quantity) and the line count.

### Sharing

- The packet is built by `crates/abyss-core/src/share.rs`: systems, names, corporations, fleet and exact time never
  get into it; player ships seen in the combat log are cut out on the client (and again on the server).
- The queue is `share_queue` in `abyss.db`; a background thread runs every 30 s: 429/5xx/network — retry with
  backoff, 422 — an error without retry, 401 — “reconnect”. If loot arrives later (ESI sync / cargo copy), the whole
  run is re-sent and the server replaces it. A single run cannot be withdrawn (the server API has no such request) —
  only all of your data can be deleted.
- “What is stored” is the server's `GET /v1/me`; “Disconnect from server” revokes the key; a key only works for the
  server that issued it.

### Loot accounting: thresholds

- The “before” cargo copy is at most 60 minutes before entry, the “after” copy within 5 minutes after exit. Without
  a “before” copy the previous copy is used if exactly one run lies between them, otherwise ESI.
- Growth of charges, paste and boosters counts as loot only if the “before” copy was taken at most 15 minutes before
  entry and one run lies between the copies; otherwise it is a refill. Their decrease is always “consumables”.
- Exactly one burned filament is counted per run.
- A group of your own windows — entry within 90 s from the same system; sharing with other players — 1, 2 or 3
  (values 4–5 saved by older versions are read as 3).
- The run fit comes from the latest asset snapshot; if the ship is not in it or the snapshot is older than 6 hours,
  the fit is refined at the next sync.

## License

MIT — see [LICENSE](../LICENSE). Reporting a vulnerability — [SECURITY.md](../SECURITY.md).
