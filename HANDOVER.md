# Handover

## Last request
2026-12-19: "continue" after the upstream check. Ported upstream comp 0.4.0-0.6.1 into rust/ (read via `git show origin/master:<path>`), all of it except the skin editor. The git merge of origin/master into rust-port is still NOT done: waiting on the user's OK (no file overlap with the local changes).

## Done this round (`cargo check -j 2 --tests` clean, release built, game NOT run)
- **Discord 0.5.2/0.5.3** (`discord.rs`, `discord_screen.rs`): 7 new built-in presets (Score chaser ... Random thoughts, Streamer); own presets: Save as preset / Delete preset rows, Left/Right on Preset row cycles both ways; stored in `%LOCALAPPDATA%\etterna-rs\discord_presets.json` (falls back to reading comp's compDiscordPresets.lua). `{random}` token: lines from `%LOCALAPPDATA%\etterna-rs\comp_discord_lines.txt` (seeded from comp's Save/comp_discord_lines.txt or the starter lines), new line on situation change; "Random lines" row opens it via explorer. Tests added.
- **Time in game** (`stats.rs` `start_runtime`/`total_runtime`, started in `menu::run`): comp's Save/comp_runtime.txt (read only) + the port's own `comp_runtime.txt` written every 15 s on a thread. Stats Totals now 3 columns ("Time in songs", "Time in game"); HTML/JSON exports too.
- **Dan radar web** (`stats_screen::radar`, U.radar) on Stats and Lookup instead of tile bars.
- **Accuracy systems on results** (`accuracy.rs`, comp_accuracy.lua): Wife3/Wife2/DP/osu!mania V1/V2; Up/Down picks the system, -/= steps judge (Wife3 = the existing rejudge) or OD; row of every judge/OD under the score. Tests added.
- **Theme vs Christmas skin** (`comp_theme.rs`): skin accent only until `Theme.Chosen`; theme editor no longer blocked by the skin.
- **Old "comp X" noteskin names** map to the new names (`config/modifiers.rs`). Window title "comp — until failure".

## Earlier: comp themes, bat scripts
- `rust/build.bat`, `rust/run.bat`, `run-rust.bat`; comp_theme.rs (themes, theme screen, Christmas skin + snow).

## Earlier: .osu loader (`chart/osu.rs`), then (`cargo check -j 2 --tests` clean; unit tests for scores/keymaps/keybinds/ini pass; game not run)
- **SSRs at save** (`scores.rs` `set_ssrs`, called in game.rs): calc-527 SSRs at the play's rate with the J4 percent as goal, written as `<SkillsetSSRs>` + `SSRCalcVersion 527`; invalid plays get zeros. **PBs skip invalid scores** (`pb_at`, `best`, `add`, PBKey).
- **Target tracker PB modes** (game.rs `Tracker`): mode 1 = PB wife at the rate, mode 2 = PB replay row by row (`Replay::snapshots`); text now shows the target % like Rebirth.
- **comp gameplay elements** (game.rs `CompHud`, `comp_card`): CompChartDan (4K, badge + tile), CompPlayerStats (badge, MSD at the rate rather than the meter), CompLiveMSD (CompLiveMSD.cpp's 17-goal curve on a thread). `dans::badge_dir`/`badge_in` are free fns now.
- **Keybind editor** (`keybinds.rs`, Settings > Customize Keybinds, or `ETTERNA_RS_SCREEN=keybinds`): 3 slots per button, Enter/click to bind, Delete clears, F5 resets; a key leaves other buttons first. Saved in settings.ini `[Keymaps]` (`game.1_Left=...`), layered over comp's Keymaps.ini by `GameConfig::keymap_ini`.
- Skipped on purpose: favorites/playlists/goals (the comp theme shows none of them).

## Earlier (see git diff)
Settings pages + presets, Dans/Lookup/Stats/Profile tabs, keymodes (`style.rs`), replays + InputData + replay viewer (`etterna-rs replay check/sim` verified vs user's replays), NPS graphs, practice mode (F7), results rejudge, lane cover, measure lines + #TIMESIGNATURES, MinaCalc 527 (`minacalc/`, verified vs comp cache.db), timing AddSegment, CJK font fallback. `ETTERNA_RS_SCREEN=select|settings|downloads|dans|lookup|stats|profile` opens on that screen.

## Open / next
- Nothing from this round or the last few seen in a window (theme painting, snow, picker unchecked visually). Check foreground window before launching; ask the user to look if they're gaming.
- Dans: .osu text not compared with comp's `CompChartAsOsu`; results dan only if it finishes while on results. `stats.ensure` now runs each menu frame, so the stats/SSR build starts at launch; first index build is CPU-heavy.
- Mods: shuffles use own RNG; hold bodies don't bend with Drunk/Tornado; measure lines follow column 0's direction; Inert: 3D mods (tilt/Bumpy/Twirl/Roll), Tap Glow, wheel/theme options, menu/mine sounds, ScrollDebounceTime.
- Practice seeks reset stats; audio seek decodes from file start. `NoteKind::tap_note_type` maps AutoKeysound/Fake to 7/8 (Etterna 6/7).
- Keybinds: no joystick buttons; Escape can't be bound (cancels).
- Discord IPC untested against a real client (Discord wasn't running): check presence shows, timers, and that `recv` never blocks the thread.
- Upstream not ported: the skin editor (ScreenCompSkin overlay 697 lines, 44 comp_osk.lua 1346, CompOsk.cpp, NoteFieldPreview) incl. its long-note fixes (0.4.1-0.4.3, 0.5.1); new logo/icons/installer (come with the merge). Ask before starting the skin editor: it's big.
- `elements::tests::measure_runs` fails (pre-existing, not touched): the 20 NPS burst makes the 10 NPS run fall under 62.5% of peak, and the first fast measure is eaten. Check against Rebirth's measure counter Lua before changing test or code.
- Not ported: customize-playfield drag, favorites/playlists/goals, EO upload, .bms/.ksf loaders, multiplayer, BG videos; beat/popn/ez2 styles; pump whole-bar receptor. ~80% overall.

## Gotchas
- Never write into C:\Games\Etterna or comp's Save/Cache; port data lives in `%LOCALAPPDATA%\etterna-rs`. Never touch `extern/` (dan-calc used as path dep). Never print the EO token.
- Builds `-j 2`, one at a time. Player-space numbers × H/480; theme-space × H/720.
- Chart tests write temp .sm files with unique names (parallel). Pre-existing clippy lints in dwi.rs/game.rs.
