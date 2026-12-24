# Abyss Helper

**English** | [Русский](README.ru.md)

A free helper for Abyssal Deadspace in EVE Online, for Windows.

While you fly, a small overlay on top of the game shows the 20-minute timer, the room you are in, whether you will
make it out in time, and what the NPCs in the room are doing to you. When you are back, the main window shows your
runs, the loot from each one, your profit and ISK/hour, and statistics by spawn, weather, tier and fit.

It reads the game's own log files and, if you allow it, the official EVE API. It never sends keystrokes or clicks to
the game.

<p>
  <img src="docs/screenshots/overlay-run.png" width="340" alt="Overlay: run in progress, on time, room threats">
  <img src="docs/screenshots/overlay-danger.png" width="340" alt="Overlay: too slow">
</p>

![“Now” tab](docs/screenshots/main-now.png)
![“Runs”: an expanded run with rooms, enemies and loot](docs/screenshots/main-runs.png)
![“Statistics”: profit by day and what dropped](docs/screenshots/main-stats.png)

<p>
  <img src="docs/screenshots/overlay-after.png" width="340" alt="Overlay after a run: total and “missiles may run short”">
  <img src="docs/screenshots/overlay-mobs.png" width="340" alt="Overlay: room NPCs, damage to us">
</p>

[More screenshots](docs/screenshots/) — all taken on demo data.

## Download

- **[Releases](https://github.com/arilla-llc/abyss-helper/releases)** — pick one file:
  - `Abyss Helper_x.y.z_x64-setup.exe` — the installer (there is also an `.msi`);
  - `AbyssHelper-x.y.z-portable.exe` — portable, nothing to install, just run it.
- Website: **<https://abysshelper.com>**.

Windows 10/11. The files are not code-signed, so SmartScreen may warn you: “More info → Run anyway”.

## First steps

1. **Start the app.** The main window opens on the “Now” tab and the overlay appears on top of the screen. Game logs
   are found automatically in `Documents\EVE\logs`; if yours are elsewhere, set the folder in Settings.
2. **Set EVE to “Windowed” or “Fixed Window”** (graphics settings). Windows cannot draw anything over exclusive
   fullscreen, so the overlay would be invisible there.
3. **Log in with EVE** (the button on “Now” or in “Settings → EVE API”) — your browser opens the CCP website, you pick
   a character and confirm. This is what makes profit and loot work. It is optional: the timer, rooms and threats
   work from logs alone. You can connect several characters.
4. **Ctrl+C your cargo before and after a run.** Open the cargo hold, select everything (Ctrl+A), press Ctrl+C —
   once before you enter and once after you leave. The app sees what was added and shows the run's loot right away
   instead of waiting up to an hour for the EVE API. The overlay reminds you.

Handy keys: **Ctrl+Shift+A** makes the overlay click-through (and back), **Ctrl+Shift+O** hides or shows it. The
main window's close button only hides it to the tray; to quit, use the tray menu → “Exit”.

## What it does

### Overlay

- **Timer** of the run and a forecast: on time / tight / too slow, based on how long these rooms usually take you.
- **Rooms**: which of the three you are in, the spawn, your time in the room against the usual one
  (“3:53 of ~5:02”); a room that drags on turns yellow.
- **Threats**: who scrams and neuts you and who hits hardest — facts from the combat log. Webs, painters, damps and
  remote reps are not written to the log by EVE, so they come from a reference and are marked “ⓘ”. With the first enemy
  of a room a “possible” line shows who else appears in similar rooms (no history needed). Click the room
  line for the full NPC list.
- **Sound**: “10 / 5 / 2 / 1 minutes left” (you choose the thresholds), “too slow”, “room is running long”, “copy
  your cargo”, “charges may run short”. A signal plus a voice; with several characters the voice names the one.
  Pick the default rock stingers, a synthesized preset, any Windows voice, or your own WAV/MP3/OGG file per alert.
  The speaker button in the overlay mutes everything.
- **Tier**: tell the overlay which filament you burn (“T5 El” button); otherwise the app works it out from the EVE
  API or from the room and marks a guess with “?”. You can correct it later in “Runs”.

### “Now” and ready-to-go check

The screen between runs. For each character: is the cargo copied, which filament you burn and how many are left, is
the EVE API connected, the current fit, and **whether you have enough charges** — after a few runs the app knows how
much you use and warns “missiles: used up to 2,209 per run, 1,840 in cargo — may run short”. Below it is the result
of the run that just ended.

### Profit and loot

- With the EVE API connected, the app compares your items once an hour: abyss loot that appeared is income at Jita
  buy prices, burned filaments are cost. The EVE API updates hourly, so this arrives with up to an hour of delay.
- With cargo copies (Ctrl+C before and after) the loot of a run is exact and shows immediately; charges, paste and
  boosters you used are subtracted as “consumables”. When the API data arrives, nothing is counted twice.
- Each run remembers the ship and fit you entered with; “Copy EFT” puts the fit on the clipboard.
- Flying with friends or with several of your own windows: the app notices a group run and asks how the loot was
  split (1, 2 or 3 pilots), then counts your share.
- By default only exact tracking is shown. An estimate of the days before you connected (from your sales history)
  and “Count from today” are in “Statistics” / “Settings → Tracking”.

Known limits: loot handed over by contract or put on a sell order is not counted again when it comes back or sells;
filaments put on a sell order count as burned. Logs and cargo copies are understood for the English and Russian EVE
clients.

### Statistics

Profit by day, ISK/hour, what dropped, average time and results by spawn, weather, tier, ship and fit, consumables
per run (average, maximum), and a per-NPC table: where they appeared, how hard they hit and neut, how often they
scram. Runs can be exported to JSON.

### Multibox (several EVE windows)

Live previews of your EVE windows, like EVE-O Preview, on the “Multibox” tab: click a preview or press a hotkey to
jump to that window. Previews show the character name, a red frame when that character is being shot, scrammed or
neuted, the current target and how many seconds in a row it has been shot, and DPS. Hotkeys: one per character,
next / previous, and “the one taking the most damage”.

> **The rule: Abyss Helper never sends any input to the game.** No keystrokes, no clicks, no mouse movement, no
> repeating actions across windows. It only shows previews drawn by Windows and, when **you** press a key or click a
> preview, brings that one window to the front — like Alt+Tab. One press, at most one window switch.

Hotkeys are taken by Windows before the game sees them, so choose keys you do not use in EVE.

### Systems

The “Systems” tab finds quiet high-sec systems around your base: jumps per hour, ships and pods destroyed, NPC kills,
a calm score from 0 to 100, and “quiet hours” by time of day. Filters: radius in jumps, minimum security, NPC station,
route through high-sec only. A star marks systems you have already run the abyss from.

**“Route in game”** sets the autopilot destination in your EVE client with one click (the character must be in game).

The activity numbers are public EVE API data collected once an hour, so the history fills up over the first day. The
number of pilots in space, as on the in-game map, is not available to third-party apps — jumps are the guide.

### Sharing results

Optional and **off by default**. You can send your runs to the common database at <https://abysshelper.com> to build
shared statistics. In “Settings → Sharing” you choose:

- **when**: “Don't share” (you can still send a single run by hand from “Runs”), “Ask after every run”, or
  “Automatically”;
- **what**: combat, fit and loot are separate checkboxes.

| Always sent | Sent only if ticked | Never sent |
|---|---|---|
| start time rounded to the hour, duration, rooms and spawns, tier and weather, ship type, group size | combat (damage, threats, NPCs), fit (modules, drones), loot (items, ISK, consumables) | systems, stations, regions, character names (yours and other players'), corporations, fleet, exact time |

Before anything is sent you can see the exact packet. When you first connect, the EVE login token of one character
is sent to the server once to prove you are an EVE pilot; the server does not keep it. Publicly you appear under a
pseudonym such as “Pilot-7F3A” or a name you choose. “Delete my data on the server” removes everything.

### Languages and theme

English, Русский, Deutsch, Français, Español, 日本語, 한국어, 中文. English and Russian are complete; the others are
machine-translated, and corrections are welcome. The main window has dark, light and “system” themes; the overlay is
always dark.

## What the app asks from EVE and why

You log in on the CCP website, so the app never sees your password. This is the full list of permissions (ESI
scopes); the same list is shown in the app before you log in.

| Permission | What it lets the app see | What it is used for |
|---|---|---|
| `esi-assets.read_assets.v1` | your items: what is in hangars and ships | loot that appeared and filaments that were burned; the fit of the ship you entered with |
| `esi-wallet.read_character_wallet.v1` | your wallet; only market transactions are read | the price of filaments you bought; optionally, loot sales of the last ~30 days |
| `esi-killmails.read_killmails.v1` | recent kills and losses | marking a run where the ship was lost |
| `esi-location.read_ship_type.v1` | the ship you are sitting in | linking a run to its ship and fit |
| `esi-fleets.read_fleet.v1` | whether you are in a fleet | recognizing a group run and offering to split the loot |
| `esi-ui.open_window.v1` *(optional)* | nothing; it opens a window in your EVE client | only “Support with ISK → Open in game”; asked for separately on the first press |
| `esi-ui.write_waypoint.v1` *(optional)* | nothing; it sets an autopilot waypoint | only “Route in game” on the Systems tab; asked for separately on the first press |

Everything is **read-only**: the app does not move items, spend ISK or sell anything. The two optional permissions
are the only exceptions, they are not part of the normal login, and they act only when you press their button. If you
decline a permission, the related feature simply stays off. To revoke access completely, use
<https://community.eveonline.com/support/third-party-applications/>.

## Privacy and where your data lives

The app works on your computer. There is no telemetry and no analytics.

- **Read locally:** EVE log files (read-only) and, if the cargo option is on, clipboard text that looks like an EVE
  inventory copy — only while an EVE client is running. Other clipboard text is never stored.
- **Goes online** (HTTPS only): the CCP login site and the EVE API (`login.eveonline.com`, `esi.evetech.net`) for
  your connected characters and for public system activity; `market.fuzzwork.co.uk` for Jita prices (item type IDs
  only); and the sharing server — only if you turn sharing on.
- **Login tokens** are stored only on this PC, encrypted by Windows (DPAPI) under your Windows account.
- **Your data** is in `%APPDATA%\com.arilla.eveabyss\`: the run database `abyss.db`, `settings.json`, the overlay
  position, the connected characters, and your custom sounds. Delete the folder to start from scratch.

## Support the project

Abyss Helper is free. If it helps you, you can send ISK in game to the character **abysshelper** — the “Support with
ISK” link at the bottom of the main window shows the name and can open the character in game. Write `anon` in the
reason to stay anonymous. No pop-ups, no reminders.

---

Build it yourself, tests, how it works inside — [docs/BUILD.md](docs/BUILD.md), [SPEC.md](SPEC.md) (in Russian).
Reporting a vulnerability — [SECURITY.md](SECURITY.md). License: MIT, see [LICENSE](LICENSE).

EVE Online and all related materials are trademarks of CCP hf. This project is not affiliated with or endorsed by CCP.
