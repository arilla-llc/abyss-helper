# Abyss Helper

[Русский](README.ru.md) · **English**

A helper for Abyssal Deadspace in EVE Online (formerly “EVE Abyss Tracker”).

A Windows desktop app that reads EVE Online logs in real time and shows, on top of the game, the abyss timer
(20:00), the current room, the spawn, an “on time / tight / too slow” forecast and what the NPCs in the room are
doing — and, in a separate window, your run history, loot, profit and statistics (by spawn, weather, tier, fit, day).

Built with Tauri 2: Rust core (`crates/abyss-core`), shell `src-tauri/`, React UI (`ui/`).

Repository: <https://github.com/arilla-llc/abyss-helper> · installers — [Releases](https://github.com/arilla-llc/abyss-helper/releases).

## What it looks like

The overlay over the game — timer, exit forecast, rooms and who does what in the current room:

<p>
  <img src="docs/screenshots/overlay-run.png" width="340" alt="Overlay: run in progress, on time, room threats">
  <img src="docs/screenshots/overlay-danger.png" width="340" alt="Overlay: too slow">
</p>

The main window — the screen between runs, run history with loot per run, profit and statistics:

![“Now” tab](docs/screenshots/main-now.png)
![“Runs”: an expanded run with rooms, enemies and loot](docs/screenshots/main-runs.png)
![“Statistics”: profit by day and what dropped](docs/screenshots/main-stats.png)

Between runs — “Ready to go in?” (cargo copied, filament, EVE API, fit, enough charges) and the result of the run
that just ended, right in the overlay:

<p>
  <img src="docs/screenshots/overlay-after.png" width="340" alt="Overlay after a run: total and “missiles may run short”">
  <img src="docs/screenshots/overlay-mobs.png" width="340" alt="Overlay: room NPCs, damage to us">
</p>

More — [stats by fit, NPC and ammo use, EVE API connection, sound and language settings, etc.](docs/screenshots/)
All screenshots are taken on demo data (`Main Pilot` / `Alt Pilot`); to retake them — `cd ui && npm run screenshots`.

## Language, theme, sound

- **Interface language** — “Settings → Appearance and language”: “Auto” (the system language if supported,
  otherwise English), English, Русский, Deutsch, Français, Español, 日本語, 한국어, 中文 — the languages the EVE client
  ships in. English and Russian are complete; **de/fr/es/ja/ko/zh are machine-translated — corrections are welcome**
  (a pull request to `ui/src/i18n/locales/<code>.ts`). Ship, item and faction names, ISK, T5 are not translated.
  Adding a language is **one file**: copy `ui/src/i18n/locales/en.ts` to `<code>.ts`, change `code`/`name`,
  translate the strings — it shows up in Settings automatically.
- **Interface language ≠ log language.** Logs and cargo copies are parsed for the **English and Russian** EVE
  clients, whatever interface language you pick.
- **Theme** of the main window: dark (default), light or “system”. The overlay is always dark.
- **Sound**: “10 / 5 / 2 / 1 minutes left” (thresholds are configurable), “forecast: too slow”, “room is running long”,
  “copy your cargo” after leaving, “charges may run short” before entering. A signal + a voice. Each event plays once;
  with several characters in the abyss the voice names the character. Quick mute — the speaker button in the overlay header.
  - **Abyss Rock** (default): short rock fragments, one per severity — info / warning / danger (1 minute and
    “too slow” are danger). The fragment plays once; the voice starts ~1.2 s in and the music is ducked to 35 % while
    it speaks. The overlay speaker button cuts a fragment short. If a fragment fails to load, the synthesized “Soft”
    signal of the same level plays instead.
  - **Synthesized presets** (no third-party or EVE sounds): Soft (the 0.2.0 chime), Alarm (two-tone general
    quarters), Siren, Klaxon, Radar — one for all alerts or per alert; danger is longer and louder. Everything goes
    through a compressor/limiter, so it never clips.
  - **Voice**: any installed Windows voice (filtered by interface language or “all languages”), rate and pitch,
    “Test voice”, or “Signal only”. Better voices: *Settings → Time & language → Speech → Add voices* (for Russian —
    Microsoft Irina / Pavel); Narrator’s “natural” voices are usually not available to apps.
  - **Custom sound** for any alert: WAV/MP3/OGG up to 2 MB (e.g. “Cap, warp out!” recorded by a friend) — it replaces
    the signal and the voice of that alert. Files are copied to `%APPDATA%\com.arilla.eveabyss\sounds`.
  - **Where the music comes from**: the music fragments were created by the project author in Suno (Pro plan) and are
    distributed with the program under the project license (MIT) — see [ui/public/sounds/CREDITS.md](ui/public/sounds/CREDITS.md).
    To use your own instead: *Settings → Sound → Custom file…* (in an alert’s row or under “Custom sounds”), or pick a
    synthesized preset. When building from source you can also replace `ui/public/sounds/rock-{info,warning,danger}.ogg`
    (any length; OGG Vorbis).
- **Startup**: the main window opens on “Now” at launch (first launch — with a short “getting started” block);
  “Start minimized to tray” in Settings keeps only the overlay and the tray icon.

## Install (recommended): build in GitHub Actions

1. Push a tag like `v0.2.0` (`git tag v0.2.0 && git push origin v0.2.0`) **or** open
   **Actions → Build Windows → Run workflow**.
2. A tag creates a draft release (**Releases**, draft) with the installers.
   On a manual run the installers are in the `abyss-helper-windows` artifact on the run page.
3. Download `Abyss Helper_x.y.z_x64-setup.exe` (NSIS) or the `.msi` on your gaming PC and install it.
   WebView2 is usually already present on Windows 10/11; if not, the installer will add it.

The installer is not signed, so SmartScreen may warn you: “More info → Run anyway”.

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

## Tests

```bash
cargo test -p abyss-core          # core: log parsing, rooms, forecast, loot accounting, settings (no Tauri)
cd ui && npm ci && npm run build  # UI: tsc + vite
npx playwright install chromium   # once
npm run test:e2e                  # UI e2e (Playwright, Chromium)
npm run screenshots               # retake docs/screenshots/ (separate from test:e2e)
```

CI (`.github/workflows/ci.yml`, on every push and pull request) runs the same on Ubuntu.
To use your own Chrome/Chromium instead of the Playwright download — `PW_CHROMIUM_PATH=/path/to/chrome`.

**What the e2e tests cover.** The UI in a regular browser on mock data (`ui/src/mock.ts` — outside Tauri the app
switches to it automatically; modes are URL parameters: `?mock=danger|idle|after|nologs|start|group|multi`,
`?ask=split|party`, `?toast=run|baseline|no_before|in_run`, `?esi=none|expired`, `?builtin=0`, `?login=fail`,
`?lang=en|ru|de|…`, `?theme=dark|light|system`, `?first=1` — the very first launch; sharing: `?share=on|fail`,
`?server=none`; support: `?donate=none|fail`).
Covered: the overlay (timer, room segments, forecast and margin, threats and NPC list, filament menu, “too slow” /
nobody in the abyss / no logs / just entered / group of windows, cargo-copy toasts, loot-sharing questions,
“EVE API not connected”); the main window — all four tabs: “Now” (in-abyss line, “Ready to go in?” checklist, last
run review, EVE login card), “Runs” (expand run and rooms, tier edit, 1/3 share), “Statistics” (toggles, blocks,
“Today” breakdown), “Settings” (ESI, clipboard toggle, JSON export); theme (dark by default, light, “system”
following the OS live, overlay always dark); language (main screens in English contain no Cyrillic, switching
without reload, “Auto” from the system language, all 8 languages open with no untranslated keys); sound
(“N minutes left” thresholds fire once and not again after reload, “too slow”, character name when multiboxing,
one event per group of windows, “copy your cargo”, mute button, thresholds/“Test”/status in Settings — what was
played is recorded in `window.__abyssSounds`; 0.2.2: Abyss Rock by default, “Test” plays the file (`source: 'file:rock-danger'`),
voice over the fragment ~1.2 s in, mute cuts it, load/decode failure → synthesis, settings migration; 0.2.1: presets and per-alert sounds, the voice list (stubbed
`speechSynthesis`; headless has no voices — “Signal only”), custom sound with mocked `pick_sound_file`/`read_sound`), the “First launch” block; 0.3.0: sharing (enable, name taken,
modes and blocks, “What is stored”, the after-run question and its answers incl. auto-hide after 2 min, badges and
“Share” in Runs, deleting data with confirmation) against a mock server, and “Support with ISK”. Every test fails on any browser console error or HTTP ≥ 400.

**What e2e does not cover.** The native part: Tauri windows (transparency, always-on-top, click-through, height
fitting, dragging), tray, global hotkeys, reading the Windows clipboard, EVE SSO login (browser, port 8765, DPAPI),
real EVE logs and ESI/Fuzzwork requests, installers, actual audio output and Windows voices. Core logic is checked by
`cargo test`; the rest — by hand on Windows before a release:

1. The installer (NSIS) installs and starts; starting it again doesn’t open a second copy but shows the stats window.
2. The overlay is visible over EVE in “Windowed” / “Fixed window” mode, can be dragged, the position survives restart.
3. **Ctrl+Shift+A** toggles click-through (also while the game is active), the overlay button stays in sync.
4. **Ctrl+Shift+O**, the “×” button and the tray item hide/show the overlay; the state is remembered.
5. Tray: left click opens statistics, “Show overlay”, “Exit”; the main window’s close button only hides it.
   Launch shows the main window on “Now” (unless “Start minimized to tray”); the very first launch shows the “First launch” block.
6. Entering the abyss with real logs: the timer starts, rooms switch, spawn and threats are detected.
7. “Settings → Log in with EVE” (and the button on “Now”): the browser opens, after confirming the character appears,
   the login card on “Now” and the overlay line disappear; clicking the overlay line opens “Now”.
8. Restart — the character stays connected (token decrypted with DPAPI), syncing continues.
9. Ctrl+C in the cargo hold before and after a run: overlay toast, ✓ on the run in “Runs”; the setting toggle works.
10. The overlay height follows its content (two characters, loot question, filament menu).
11. The opacity slider changes the overlay within a second; changing the logs folder is picked up.
12. “Export runs to JSON” saves a file; the theme in Settings changes the main window and its Windows title bar.
13. Sound: “Test” in Settings plays from the overlay (also when the overlay is hidden); a Windows voice for the
    interface language; the overlay sound button; a “5 minutes left” alert arrives while the game is focused.
    0.2.1: every preset sounds right and doesn’t clip at 100 %; the voice list shows installed voices, “Test voice”
    uses the chosen voice/rate/pitch; “Custom file…” opens the dialog, a 2 MB+ file is rejected, the file plays.
    0.2.2: Abyss Rock fragments play in the app (CSP `connect-src 'self'`), the voice ducks the music, the overlay
    speaker button cuts a fragment; an upgrade from 0.2.1 with “Soft” switches to Abyss Rock, other presets stay.

## Systems: where to run the abyss in peace (0.5.0)

The **Systems** tab of the main window lists quiet high-sec systems around your base: few people, no gankers.

- **Base** — your reference system, picked by name with autocomplete (not set by default). **Radius** — 1–15 jumps
  (5 by default). Filters: high-sec only (default; high-sec = displayed security ≥ 0.5, i.e. true ≥ 0.45), minimum
  security, NPC station only, “route through high-sec only” (gate distance without entering low/null). Security is
  rounded like the game does: to 0.1, with 0.0 < sec < 0.05 shown as 0.1; colors as on the EVE map.
- **Table** (sort by any column): system, sec, region, jumps from base, station, jumps/h (last hour and 24 h average;
  7-day average in the tooltip), ships destroyed in 1 h / 24 h / 7 days, pods in 1 h / 24 h, NPCs (pirates and police)
  in 1 h / 24 h and the **calm score** 0–100:
  `100 − jumps/h (24 h avg) ÷ 2 − 5 × ships destroyed in 24 h − 2 × pods in 24 h`, clamped to 0–100; NPC kills are not
  penalized. ★N — you entered the abyss from this system N times (entry system from your logs). Click a row for
  **quiet hours**: jumps and kills by hour of day (your local time) from the collected history.
- **Honest about the data.** Activity comes from public ESI routes, no login: `/universe/system_jumps/` (jumps in the
  last hour) and `/universe/system_kills/` (ships, pods, NPCs in the last hour) — all systems in one response. The app
  asks once an hour by `Expires` (**2 requests per hour** in total; the same `Last-Modified` is not stored twice) and
  keeps hourly snapshots in `abyss.db` (30 days, high- and low-sec only). So history is short at first and the UI says
  so: “History: 3 h of 24”. Collecting can be turned off on the tab.
  **How many pilots are in space or docked (as on the in-game map) is not available through the API** — jumps are the guide.
- **The map is built in**: systems, security, region, constellation, gate neighbors, NPC station —
  `crates/abyss-core/data/map.json` (~400 KB, 5202 k-space systems without wormholes and abyss; gate-less Jove regions
  dropped, Pochven flagged and never listed). Source — CCP’s static data export (SDE “Uprising V21.03”, npm package
  [`eve-online-sde@126.6.18`](https://www.npmjs.com/package/eve-online-sde)), generator — `tools/gen_map.py` (how to
  rebuild is at the top of the file). The map rarely changes; systems added after that SDE (e.g. Zarzakh) and later
  security changes are not in it. No network is used for the map.
- **Privacy.** Base, filters (`settings.json`), activity snapshots and your history stay on this computer; systems are
  never sent with shared results (the run packet strips the entry system, as before).

## Multibox: several EVE windows (0.4.0, Windows only)

A built-in EVE-O Preview–style tool for flying the abyss with several clients on one PC (e.g. three Nergals):
the **Multibox** tab of the main window.

> **Hard rule (CCP bans input automation).** Abyss Helper **never** sends keystrokes, clicks or mouse movement to EVE
> clients, never uses `SendInput`/`PostMessage`/`SendMessage` with input into EVE windows and never repeats actions
> across windows. It only shows live window previews (drawn by Windows DWM) and, when **you** press a hotkey or click a
> preview, brings that window to the front — a focus change like Alt+Tab, not game input.
> **One press — at most one window switch.**

- EVE windows are found by the title “EVE - Character name” (login screen — “EVE”) and the client class/process;
  each is linked to the character's logs by name. Cycle order (↑↓), per-window “show preview” and hotkey, “Switch”.
- Previews: click — switch to that window, drag — move, corner — resize (optionally keeping the EVE aspect ratio);
  position and size are remembered per character. Options: lock layout, opacity, always on top, hide the active
  client's preview, hide all previews when neither EVE nor Abyss Helper is in focus (default on), reset layout.
- Captions (from logs only): name; frame for the active window; **red frame** when the character is being hit (last
  ~5 s), scrammed or neuted; current target and **seconds on that target in a row** (switching resets disintegrator
  spool-up); own DPS over 10 s; **“other target”** when two of the group shoot one target and this one another.
- Global hotkeys: per character, next/previous in order, “the one taking the most damage now”. Windows hands the key
  to Abyss Helper — it does not reach the game, so pick keys you don't use in EVE.

## Important: EVE window mode

The overlay is a regular always-on-top window. Windows won’t show it over **exclusive fullscreen**. In EVE’s graphics
settings choose **Windowed** or **Fixed Window / Borderless**.

## Controls

| Action | How |
| --- | --- |
| Click-through on/off | **Ctrl+Shift+A** (global, works while the game is active) |
| Show / hide overlay | **Ctrl+Shift+O**, “×” in the overlay, tray, “Overlay” button in the main window (remembered) |
| Which filament I burn (tier) | “T5 El” button in the overlay header or “filament?” chips in the first 60 s of a run |
| Mute alert sounds | speaker button in the overlay header (same switch as “Settings → Sound”) |
| Open statistics | double click / button in the overlay, left click on the tray icon, “Statistics” item |
| Exit | tray menu → “Exit” (the window’s close button only hides it) |

## Run tier

Each run gets a tier (T0–T6) and weather type: the filament you picked (“Burning now” in the overlay — for all new
runs until you change it), filaments burned according to ESI, or the Overmind in the room (Photic T1 … Benthic T5,
marked “?” — please check). You can fix the tier by clicking the chip in “Runs”. The forecast uses average room
times of your tier; “Statistics” has a tier filter and a by-tier table.

## Ready to go in, and ammo use

The “Now” tab is the screen between runs: a checklist per character — cargo copied since the last run, which
filament you’re burning and how many are in cargo, EVE API connected, the current fit and whether you have enough
charges. Charges, paste and boosters used are counted from cargo copies before and after the run and subtracted from
the run total at Jita prices (“consumables −X”). After 3 such runs the app warns: “⚠ missiles: used up to 2,209 per
run, 1,840 in cargo (+80 loaded) — may run short” — in the checklist and as one line in the overlay. Stats are taken
for the fit, otherwise the ship, otherwise any ship of this tier, otherwise all runs. What’s loaded in weapons isn’t
visible in a cargo copy — it comes from the fit. “Statistics → Used per run” shows the average, maximum and p90.

## Who does what in the room

Under the room line the overlay shows a short threat list: who scrams and neuts you (and how many GJ per room), who
hits hardest — facts from the combat log. Webs, painters, damps, disruptors and remote reps aren’t written to the log
by EVE — they come from a reference and are shown in italics with “ⓘ”. Click the room line — all NPCs in the room
with their abilities. “Statistics → By NPC”: where they appeared, average damage and neut per room, scram rate.

Exactly one burned filament is counted per run; other filaments that left the cargo between copies (moved to the
station) are ignored. “3:53 of ~5:02” in the overlay is your time in the room vs its usual duration (from your runs of
this tier and spawn; it doesn’t grow); a long room shows “5:40 · 0:38 longer than usual” in yellow. At the bottom:
“Today: N runs · avg 10:31 · +37.1M · 41M/h”.

## Connecting the EVE API (profit)

Profit is computed from the character’s assets and transactions: abyss loot that appeared (Triglavian Survey
Database, mutaplasmids, abyssal materials, filaments, blueprints from caches) counts as income at Jita 4-4 buy
prices, burned filaments as cost. ESI updates hourly, so profit appears with up to an hour delay.

**Login:** **Settings → EVE API (ESI) → Log in with EVE** (while nobody is connected — the same button at the top of
“Now”, and the overlay line “EVE API not connected — open”); confirm in the browser (the app waits up to 5 minutes).
You don’t need to register your own EVE application — the Client ID is built in. Several characters can be connected.
Port 8765 must be free during login. If a scope wasn’t granted, the related feature simply stays off.

### Which ESI scopes the app requests and why

The same list is shown in the app **before login** (first run, the “Connect a character” card on “Now”,
“Settings → EVE API” with no characters) and, after login, as the collapsed block “What data we read and why”.

| Scope | What it gives (in plain words) | Why the app needs it |
|---|---|---|
| `esi-assets.read_assets.v1` | the character’s item list: what is in hangars and inside ships | compare hourly snapshots: what appeared after the abyss is loot, filaments that disappeared are cost; the ship’s fit at abyss entry |
| `esi-wallet.read_character_wallet.v1` | wallet access; only market transactions are read (what was bought/sold, how many, at what price) | prices of bought filaments (run cost); on first connection — ~30 days of loot sales for the optional “before connection” estimate |
| `esi-killmails.read_killmails.v1` | recent killmails — kills and losses | mark a run where the ship died in the abyss |
| `esi-location.read_ship_type.v1` | type and name of the ship the character is sitting in | link a run to its ship and fit (“Now”, history, statistics by fit) |
| `esi-fleets.read_fleet.v1` | whether the character is in a fleet and its role; for the commander — the member count | recognize a group run and offer to split the loot |
| `esi-ui.open_window.v1` *(optional)* | open a window in the EVE client (character info) | only the “Support with ISK → Open in game” button; not part of the main login, EVE asks separately on the first press |

- **Read-only:** the app changes nothing in the game — it doesn’t move items, spend ISK, sell or write anything (the
  only exception is the optional “open a window”, and only when you press the button).
- The app never sees your EVE **password** — you log in on the CCP website. **Tokens** are stored only on this PC,
  encrypted (Windows DPAPI), see “Privacy”.
- Character data goes to **no third parties** — except “Sharing”, and only if you turn it on yourself (the login token
  once for verification, then run data without systems, names or corporations — see “Sharing”). For prices, only item
  type IDs go to Fuzzwork.
- Saved in-game fittings (`esi-fittings.read_fittings.v1`) and location (`esi-location.read_location.v1`) are **not
  requested** — the app doesn’t need them (the run fit comes from assets). Characters connected earlier still have them
  in their old token; log in again or revoke on the EVE website to drop them.

**Exact tracking only.** By default reports show only exact tracking (asset snapshots after connecting and cargo
copies). The “before connection” estimate from sales history and stock can be enabled in “Statistics” /
“Settings → Tracking”. There is also “Count from today” — statistics, profit and ISK/h from that date (nothing is
deleted, “Reset — all time” brings everything back). ISK/h = exact total / time of runs with known loot.

**First connection.** The asset snapshot becomes the starting point of exact tracking. Additionally (with the
estimate enabled):
- from wallet history (ESI keeps ~30 days), abyss loot sales before the starting point count as income at the sale
  price, filament purchases as cost (except those still in the hangar); in “Statistics” such days are hatched
  (“from sales history”), in Settings — “Sales history loaded: N transactions over D days”;
- loot in the hangar is valued at Jita separately (“Loot in stock” — not income) and re-valued on every sync;
  mutated modules and filaments — by count.

Reconnecting doesn’t duplicate history. Prices are fetched in batches via Fuzzwork (Jita 4-4), type info with one
names request; the request count of the last sync is shown in Settings.

Limitations: loot handed over by contract or put on a sell order isn’t counted again when it comes back or sells;
filaments put on a sell order are counted as burned.

**Loot per run.** Events between two asset snapshots are attributed to runs: loot — to runs that ended in that
window, filaments — to runs that started in it. One run — everything goes to it (“from ESI”); several — loot is split
by duration, one filament per run (“≈”, “split across N runs”). If a run ended right before a snapshot and the loot
showed up an hour later, it still goes to that run. A run after the last snapshot — “waiting for ESI sync (next in
mm:ss)”. The run total is in “Runs” (right column) and in the last-run card on “Now”; hover/click “Today +X ISK” for
the breakdown: dropped / burned / history estimate / attributed to runs.

**Exact — from the cargo hold (Ctrl+C).** Before entering and after leaving, select everything in the cargo hold and
press Ctrl+C: the run loot is whatever was added to the cargo (✓ in “Runs”), and the total appears immediately.
Filament — exactly one burned; if the same one dropped — +1 loot, a different kind — also loot. Mutated modules,
blueprints, skillbooks are priced at Jita, no price — “no price” (0 in the total). Growth of charges/paste/boosters
isn’t loot (reloading), their decrease is “consumables −X”. The “before” copy is at most 60 min before entry, the
“after” copy within 5 min after exit; the overlay reminds you of both. Without a “before” copy the previous copy is
used if exactly one run lies between them, otherwise ESI. Works with the English and Russian clients; only the
clipboard text is read and only while the app runs. Can be turned off in Settings.

**Run fit.** On entering the abyss the app remembers the ship and its current fit — from the latest asset snapshot
(modules by slot, charges, drones, mutated modules with key attributes). If the ship isn’t in the snapshot yet or the
snapshot is older than 6 hours, the fit is refined at the next sync (up to an hour). The fit is shown on “Now” and in
the run details (“Ishtar · fit A3F2”), “Copy EFT” — for “Import from clipboard” in game; “Statistics → By fit” —
time, ISK/hour, differences from the main fit of the same ship.

### Your own Client ID (optional)

In “Settings → Advanced (your own Client ID)” you can set your own EVE application (empty — the built-in one):
[developers.eveonline.com](https://developers.eveonline.com) → **Create Application** → **Authentication & API Access**,
Callback URL `http://localhost:8765/callback`, scopes `esi-assets.read_assets.v1`, `esi-wallet.read_character_wallet.v1`,
`esi-killmails.read_killmails.v1`, `esi-location.read_ship_type.v1`, `esi-fleets.read_fleet.v1` and (for “Support with ISK”)
`esi-ui.open_window.v1`. No secret key is needed (PKCE).

### For the build author: built-in Client ID and contact

A PKCE Client ID is not a secret; it can live in the repository. At build time (`src-tauri/build.rs`) it is taken from:
1. the `EVE_CLIENT_ID` environment variable (in GitHub Actions — repository variable
   **Settings → Secrets and variables → Actions → Variables → `EVE_CLIENT_ID`**, the workflow passes `${{ vars.EVE_CLIENT_ID }}`);
2. otherwise the first non-empty line (not `#`) of `src-tauri/esi_client_id.txt`;
3. otherwise empty — then users must set their own Client ID in Settings.

The User-Agent contact (`Abyss Helper/<version> (contact: …)`) works the same way: `EVE_CONTACT` or `src-tauri/esi_contact.txt`.

## Cargo-copy loot and group runs

- Copied your cargo before and after a run (Ctrl+C) — the run loot goes into “Today”, ISK/h and statistics right
  away. When the ESI sync arrives, the same items aren’t counted twice — only what the copy didn’t have is added.
- Several of your own windows entered the abyss together (within 90 s from the same system) — that’s one group: one
  card in the overlay, one run in statistics. After leaving, the overlay asks whether to split the loot evenly
  (the choice is remembered).
- If the log shows reps from other players, fleet chat, or ESI says you’re in a fleet, the overlay asks how many
  people shared the loot; profit is counted with your share (changeable in “Runs”). For fleet detection via ESI add
  the `esi-fleets.read_fleet.v1` scope to your application at developers.eveonline.com and log in again.

## Sharing

Optional, off by default: **Settings → Sharing → Enable sharing**. Pick one of your EVE-connected characters; its
EVE login token is sent to the common-database server **once** to prove you are an EVE pilot, and the server returns
its own API key (stored encrypted with DPAPI next to the ESI tokens, in `share_key.json`; it only works for the server
that issued it). Publicly you appear as the server pseudonym (“Pilot-7F3A”) or a display name you set.

- **Modes:** “Ask after a run” (default — the overlay asks “Share this run? All / No loot / No / Always” for 2 minutes
  after you leave the abyss, then hides itself = “No”), “Always”, “Only manually” (the “Share” button in Runs).
- **Blocks:** combat (damage per room, threats, NPCs), fit (modules, drones, EFT without the fit name), loot (items,
  ISK, filament and supplies). Each run shows a badge in Runs: shared / queued / error / not shared.
- **Sent:** run start rounded to the hour, duration and rooms, tier and weather, ship type. **Never sent:** solar
  systems, stations and regions, your or other players’ character names, corporations and alliances (player ships seen
  in the combat log are cut out on the client, and again on the server).
- The queue lives in `abyss.db` (`share_queue`); a background thread sends every 30 s, retries 429/5xx/network errors
  with backoff, marks 422 as an error, and asks to reconnect on 401. If loot arrives later (ESI sync / cargo copy), the
  whole run is re-sent — the server replaces it.
- **What is stored** shows the server’s `GET /v1/me`; **Disconnect** revokes the key; **Delete my data on the server**
  (with confirmation) removes your account, runs, fits and keys there. “View common statistics” opens the site.
- Build: the server address is built in from `SHARE_SERVER_URL` (or `src-tauri/share_server_url.txt`); otherwise set it
  in “Advanced”. Only `https://` (plain `http://` only for `127.0.0.1`/`localhost`).
- End-to-end check against a real local server: `src-tauri/tests/share-e2e.sh` (needs the closed server repository
  next to this one; signs test JWTs with the server’s test RSA key).

## Where data lives

`%APPDATA%\com.arilla.eveabyss\`:
- `abyss.db` — run database (SQLite); since 0.5.0 also hourly system activity snapshots (`sys_hours`, 30 days);
- `settings.json` — settings (logs folder, opacity, theme, language, sound, etc.);
- `overlay.json` — overlay position;
- `esi_accounts.json` — connected EVE characters; refresh tokens are encrypted with Windows (DPAPI) and can only be
  decrypted under your Windows account. Asset snapshots, transactions and prices are in `abyss.db`;
- `share_key.json` — sharing: the server API key (DPAPI) and your pseudonym (only if sharing is enabled).

EVE logs are read from `Documents\EVE\logs` by default (the `Chatlogs` and `Gamelogs` folders).
If yours are elsewhere, set the folder in Settings.

## Privacy: what is read and what goes online

The app works locally; nothing is sent anywhere except what’s listed below, and there is no telemetry or analytics.
Sharing results with the common-database server is opt-in (see “Sharing”).

**Read on your computer**
- EVE logs (`Chatlogs` — only local chat files, `Gamelogs`) in the chosen folder — read-only;
- the clipboard (only if “Read the cargo hold from the clipboard” is on): once a second only the clipboard change
  number is checked; the text is read only when the clipboard changed, the EVE client is running (its logs were
  updated in the last 2 hours), and only in “text” format (up to 256k characters). Only what looks like an EVE
  inventory copy (tab-separated lines) is parsed; the clipboard text is never stored or logged — only the found abyss
  items (type, name, quantity) and the line count go into the database.

**Sent online** (HTTPS only)
- `login.eveonline.com` — EVE SSO login (OAuth2 + PKCE, no app secret) and token refresh;
- `esi.evetech.net` — data of connected characters (assets, wallet, ship, killmails, fleet — see “Which ESI scopes the app requests and why”), item
  type info and market prices. To recognize a cargo copy, **line names** of the copied inventory that look like item
  names are sent to ESI (`/universe/ids/`) — not the whole clipboard;
- `market.fuzzwork.co.uk` — Jita prices (type IDs only);
- `esi.evetech.net` without login — Systems: `/universe/system_jumps/` and `/universe/system_kills/` once an hour
  (2 requests per hour, nothing about you in the request; can be turned off on the Systems tab). The system map is
  built in and never requested;
- only if you enable sharing — the common-database server: the EVE login token once (verification), then run packets
  (see “Sharing” — no systems, names or corporations) with the server’s own key; `GET /v1/site` for the donation name;
- only when you press “Support with ISK → Open in game” — ESI `/ui/openwindow/information/` with the optional
  `esi-ui.open_window.v1` permission (asked for by a separate EVE login the first time, not part of the main login).

All ESI requests carry `User-Agent: Abyss Helper/<version> (contact: …)`, as CCP asks.

**Local login server.** During login (up to 5 minutes) the app listens on `127.0.0.1:8765` (and `[::1]:8765`) only
to receive the EVE SSO response; the port is closed after login.

**Tokens.** Refresh tokens are stored in `esi_accounts.json` encrypted with DPAPI (your Windows account key), access
tokens — in memory only. Tokens are never logged or passed to the UI. Disconnect a character — “Settings → EVE API →
Disconnect”; revoke access completely — at https://community.eveonline.com/support/third-party-applications/.

## Support the project

Abyss Helper is free. If it helps you, **Support with ISK** (a small link at the bottom of the main window sidebar,
and at the bottom of Settings) shows the character to send ISK to in game (write `anon` in the reason to stay
anonymous), “Open in game” and “Copy name”. No pop-ups or reminders. The donation character is built in
(`DONATION_CHARACTER_NAME` / `src-tauri/donation_character.txt`) or taken from the sharing server; without it the link
is hidden. `BOOSTY_URL` / `GITHUB_SPONSORS_URL` at build time add links.

## License

MIT — see [LICENSE](LICENSE). Reporting a vulnerability — see [SECURITY.md](SECURITY.md).

EVE Online and all related materials are trademarks of CCP hf. This project is not affiliated with or endorsed by CCP.
