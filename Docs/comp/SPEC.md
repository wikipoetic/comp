# comp — spec and milestone plan

comp is a fork of Etterna v0.75.1: offline, minimal, matte black, and focused on 4K stats and dan tracking.
Status: **draft for approval**, 2026-12-12.

---

## 1. Fixed decisions

| Area | Decision |
| --- | --- |
| Base | `etternagame/etterna` tag **v0.75.1** (latest stable; your installed Etterna is 0.74.4) |
| Repo | Public GitHub fork under `wikipoetic`, renamed `comp`. Etterna's MIT license and credits stay. All commits authored by wikipoetic. |
| Keymodes | 4K only for MSD, stats and dans. Other keymodes still play, but aren't rated or tracked. |
| Install | Portable: `C:\Games\comp\` next to `C:\Games\Etterna\`, with all data in `comp\Save\` |
| Profiles | Multiple local profiles. First launch asks the player to name a profile. Nothing is imported from Etterna profiles. |
| Old scores | None. comp starts at zero. |
| Rating | Etterna's overall/skillset formula, unchanged |

## 2. Offline scope

**Removed from source:** EtternaOnline login and tokens, score upload (single, bulk, PB force-upload, initial sync), chart leaderboards, online replays, skillset ranks, multiplayer (`NetworkSyncManager`, `ScreenNetSelect*`, `ScreenSMOnlineLogin`, `ScreenNetworkOptions`, `RoomWheel`), online favorites/goals/playlists sync, and site/user/score page links.

**Kept:** pack search and pack/core-bundle downloads (`SearchForPacks`, `DownloadCoreBundle`, `Download`/`Install`), plus their thumbnail downloads. These are comp's only network calls.

- Downloaded packs go into **`C:\Games\Etterna\Songs`**.
- Favorites, goals and playlists stay local-only (kept in the profile).
- Code involved: `DownloadManager` is split into `PackDownloader` (kept) and the online-account half (deleted). The `curl` and `jwt-cpp` dependencies stay only as far as pack downloads need them.

## 3. Songs and skins

- **Songs:** comp's `Preferences.ini` sets `AdditionalSongFolders=C:\Games\Etterna\Songs`. comp reads that folder and never copies it. comp keeps its own `Cache\`, so it never writes into Etterna's.
- **Noteskins:** your custom 4K (dance) noteskins, found by comparing against the stock v0.74.4 and v0.75.1 lists. These five get copied (about 0.3 MB):
  - `- ost blue`
  - `- ost pink`
  - `Eliminate294-updated`
  - `Midare v2`
  - `aSKINg-chordxx`

  Your other game types (beat, kb7, popn, pump) only have stock skins, so nothing else is copied.
- The copy is a local install step, not part of the repo. These skins aren't ours to redistribute.

## 4. Playfield presets

A preset is one named, per-keymode bundle containing:
- **HUD layout:** position and size of every gameplay element (judgment, combo, error bar, NPS display/graph, progress bars, judge counter, percent/mean/EWMA/SD displays, target tracker, BPM, rate, player info, life bar, lane cover)
- **Playfield:** notefield X/Y, column spacing, receptor size, Reverse, lane cover
- **Noteskin and scroll speed:** e.g. C935
- **HUD on/off toggles:** which elements are shown

Behaviour:
- **Switching:** a dropdown in Options. Presets can also be exported and imported as files (`*.compreset`, a JSON file).
- **Scaling:** positions are stored as fractions of the screen and sizes relative to screen height. The same preset looks identical at 720p, 1080p, 1440p or 21:9. A config made at 1280×720 is converted once on import.
- **New profiles** get a built-in `Default` preset.

### 4.1 "Seth" preset (local to your PC only)

Built from Etterna profile folder `Save\LocalProfiles\00000003` (now named "horse", formerly "et sethy"). This is the one exception to "don't copy profiles": only layout and settings come over, never scores.

- **Source files**
  - `00000003\Rebirth_settings\playerConfig.lua`: layout and toggles (made at 1280×720)
  - noteskin and mods: **aSKINg-chordxx, C935, Reverse, Overhead**
- **4K values carried over:**
  - notefield offset +13 / −22, column spacing 26, receptor size 100
  - judgment zoom 0.2, combo zoom 0.3
  - percent display at 0.7, moved to (691, 378)
  - NPS display and target tracker hidden
  - NPS graph, mini and full progress bar, judge counter, error bar (30 ticks) on
  - target goal 93%
- **Your global game settings:**
  - 1920×1080 fullscreen, frame limit 1000, vsync off
  - BG brightness 0.2, global offset 0, visual delay 0
  - judge scale 0.84 (J5)
- **How it's applied:** `tools/import-seth.ps1` runs **only on your machine** after the first build. It reads those files and writes `comp\Save\...\presets\Seth.compreset` plus the matching prefs. Nothing is changed in Etterna. `Save\` is git-ignored, so Seth never reaches the public repo. Anyone else gets defaults and the first-launch profile naming.

## 5. UI (new theme `comp`, replaces Til Death / Rebirth)

- **Look:**
  - matte black (#0b0b0c base, #141416 / #1c1c1f surfaces)
  - grey text
  - **one accent colour, changeable in Options, default pastel pink #F4B6C8**
  - dan badges and skillset graphs keep their own fixed colours
- **Fonts:** a clean sans-serif (Inter or similar, licence-checked) everywhere. The Dan-style "c" logo is only used for branding and dan badges.
- **Screens:**
  - title
  - first-launch profile creation and profile select
  - song select: wheel plus a side panel with MSD breakdown, your bests, chart preview, filters by MSD/skillset/rate, playlists and goals
  - options
  - gameplay HUD
  - results
  - stats
  - practice mode
  - replays
- **Gameplay HUD:** live Wife3 % plus target ±, judgment counter, error bar, progress bar plus NPS graph. Every element can be toggled and is placed by the active preset.
- **Results screen:**
  - offset plot and judgments
  - rating change (overall and per skillset)
  - dan impact (did the estimate move, and by how much)
  - comparison with your PB on that chart and rate
- **Responsive:**
  - any aspect ratio from 4:3 to 32:9
  - any resolution
  - fast menus: no long tweens, instant input
  - **live window resize:** the engine already notices size changes (`GraphicsWindow.cpp` WM_WINDOWPOSCHANGED → `DISPLAY->ResolutionChanged()`). comp adds a resizable window style, a `ScreenResized` Lua broadcast, and a theme layout pass that reacts to it.

### 5.1 Christmas skin

A seasonal UI skin, picked in **Options → Appearance → Skin** (`Default` / `Christmas`).

- **Snow:** snowflakes fall gently behind the UI on menu screens. They are drawn as an Actor layer above the matte black background and below every panel and text.
  - The flakes are soft white dots with a few sizes and speeds, some slight sideways drift, and a little depth: smaller flakes fall slower and fainter.
  - Density scales with screen area, so a 4K or ultrawide screen isn't sparse and 720p isn't crowded. The flake count is capped so it never costs frame time.
  - The snow layer reflows with live window resize like everything else.
  - Gameplay has no snow by default, so it never competes with notes. An option (`Snow in gameplay`, off by default) puts it behind the notefield and HUD, using the same dimming as backgrounds.
- **Accents:** while the skin is on, the accent colour is pure white (#FFFFFF) everywhere it normally shows pink: focus, highlights, selected wheel item, sliders, the progress bar, and accent text.
  - Dan badges and skillset graph colours stay unchanged, as in §5.
  - Your chosen accent is remembered and comes back when you switch to `Default`.
- **Off by default.** There's an optional setting, `Auto-enable in December` (off by default), that turns it on from 1 December to 6 January.
- **Implementation:** a skin is a small table of overrides (accent colour plus extra background layers) on top of the base theme. Adding more seasonal skins later doesn't touch the layout code.

## 6. Stats

New local stats store using SQLite (the `SQLiteCpp` library already in `extern/`), written after every play:
- **Rating over time:** overall and seven skillsets, per day, week and month
- **Dan progress:** current Reform dan, the gap to the next one, and which tiles hold it back
- **Sessions:** a session ends after a 30-minute idle gap. Each one records plays, time played, mean Wife3, rating gained and best score.
- **Accuracy detail:** judgments, offset spread, early/late bias per column, and consistency (SD) over time
- **Export:** CSV and JSON of scores, plus a self-contained offline HTML report

## 7. Dan tracking (4K Reform, estimate only)

Built on **mania-tracker** (`aleju03/mania-tracker`, MIT; LeoBlack estimators MIT). Credit is given in `THIRD_PARTY.md`.

1. **Chart dan:**
   - Built from `algorithms/dan-calc` as a Rust static library with the `native` feature, which uses MinaCalc C++ (no wasmtime) and is called through a small C ABI.
   - comp turns each 4K chart's note data into minimal `.osu` text (OD 8) and calls `estimate(osu, rate)`.
   - Results are cached per (chartkey, rate) in the stats database.
2. **Clear credit:** ported from `algorithms/player/dan-credit.ts` and `dan-clears.ts`.
   - The bar is a full chart dan.
   - Bonus above the bar: +0.35 at half the headroom, +1.5 at 100%.
   - Below the bar: credit decays over 5 points, reaching −1.25 at four points under and −1.5 at five.
   - Jack tiles get half the bonus.
3. **Accuracy bar converted to Wife3:**
   - mania-tracker's 4K rice bar is **96% osu! stable accuracy** (95% for kyu levels).
   - A timing simulation scoring the same hits both ways gives:

     | osu! OD8 | Wife3 J4 |
     | --- | --- |
     | 95% | 92.2% |
     | 96% | **94.1%** |
     | 97% | 95.6% |
     | 98% | 97.3% |
     | 99% | 98.4% |

   - comp uses this table as the starting point, then re-fits it from your own replay offsets after you have about 100 plays (the code keeps that refit step).
   - Scores are always judged at J4 for dan and rating purposes, like Etterna does, whatever judge you play on.
4. **Player dan:**
   - Tiles are jack, tech, speed and stamina. Each clear files under its strongest skillset, with mania-tracker's jack and speed/tech rules.
   - Each tile is the best-first mean of up to 20 credited clears, and needs at least 4 clears.
   - The headline dan is the mean of the tiles.
   - Only your best attempt per chart counts, so playing the same chart at different rates can't stack.

## 8. Discord Rich Presence

- Uses the Discord Social SDK already in Etterna. Etterna's hard-coded Application ID (`GameState.cpp:51`) becomes the setting `DiscordApplicationId`, defaulting to comp's app: **`1581297563666092185`**. While the setting is empty, Rich Presence is off.
- **Shown:**
  - song, artist and rate
  - MSD and top skillset, e.g. `28.41 Stream`
  - menu states
- **Large image key:** `comp_c`.
- **Logo:** made from your "6" (the Dan ~REFORM~ course art): the 6's top hook and stem with the bowl opened up. Same bronze fill, grey-brown and dark-brown outline rings, black edge.
  - `Docs/comp/assets/comp_logo_c_1024.png` (transparent; upload this to Discord)
  - `Docs/comp/assets/comp_logo_c_512.png`
  - `Docs/comp/assets/comp_logo_c_1024_black.png` (matte black background, for in-game and icon use)

**Discord app:** `comp`, Application ID `1581297563666092185` (created). The ID is built in as the default.
- **To do:** in the Developer Portal → Rich Presence → Art Assets, upload `Docs/comp/assets/comp_c.png` (its file name gives the key `comp_c`).

## 9. Milestones (each ends in something playable)

| # | Milestone | Done when |
| --- | --- | --- |
| M0 | **Toolchain + fork.** Install VS 2022 Build Tools (C++), fork, then build stock Etterna v0.75.1 unchanged. | Stock build launches from `C:\Games\comp-dev` |
| M1 | **Rebrand + offline.** comp.exe, window title, portable Save, online code removed (§2), songs linked, 5 noteskins copied, Discord ID setting plus presence text. | comp launches, plays your songs, and makes no network calls except pack downloads |
| M2 | **Theme foundation + presets → first build.** Layout system (fractions and resize), accent colour, gameplay HUD, presets (§4), first-launch profile naming, Seth import script. | **First build:** you play with your Seth layout in comp |
| M3 | **Menus.** Title, song select, options, profile select, plus the Christmas skin (§5.1). | All navigation is in the new UI, and the Christmas skin shows snow with white accents |
| M4 | **Results + stats.** SQLite store, results screen, stats page, export. | Stats fill in as you play |
| M5 | **Dans.** dan-calc library, chart-dan cache, credit and aggregation, Wife3 bar table, dan badges. | Dan estimate shows and updates after plays |
| M6 | **Live resize + polish.** ScreenResized broadcast, reflow on every screen, performance pass. | Dragging the window edge reflows cleanly |
| M7 | **Release.** Zip build, README, THIRD_PARTY notices, GitHub release. | Public release on the fork |

## 10. Risks and open items

- **Live window resize (M6):** the engine already handles the display side, but every screen must lay itself out again. It's scheduled late so it can't block the first build.
- **dan-calc size and build:** the `native` feature needs C++20 (VS 2022 has it). The Companella ONNX model is about 0.3 MB. If linking Rust into Etterna's CMake build is a problem, a fallback is a separate small `comp-dan.exe` that comp calls.
- **Chart → .osu conversion:** osu! mania hit timing and LN ends must match closely. This is verified against charts in your osu! install (`Dan ~ REFORM ~ 1st/2nd Pack`) that also exist as Etterna packs, by comparing comp's dan with mania-tracker's.
- **Fonts:** the "c" is derived from your Reform "6" image, which is course art, not a font file I could identify. The repo's README will credit the source. If you'd rather not publish course-derived art in a public repo, I can redraw the logo from scratch in the same style.
- **Disk:** 28 GB free on C:. The build needs about 15 GB.
