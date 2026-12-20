# Handover

## Since then
2026-12-20: this branch became `master` (a merge: the C++ version's history is in it, its code is on `cpp-backup`). Added: plugins (`plugins.rs`, `docs/plugins/`), NoteSkin.lua support, bringing over skins made in comp, comp's other fonts, and looks in the style of Til Death and Rebirth (`look.rs`: each look's colours, as a map from comp's, applied in `Ui`'s drawing functions, so drawing that bypasses `Ui` needs `ui.color()`; `looks.rs`: their title screen, top bar and wheel rows; picked with the Theme preference). The notes below are from before that.

## Last request
2026-12-19: "customisation is big, mods eh, fix things, find things". Earlier the same day: Rust port pushed to origin/rust-port (only that branch; the user said leave other branches alone). origin/master's 13 commits still NOT merged. Then: "delete all the trash we don't need in the port and commit it": done and committed (not pushed).

## Cleanup (committed)
- Removed the blanket `#![allow(dead_code)]` (main.rs, arrow_effects.rs, transform.rs) and every unused fn/const/field it hid (about 50: arrow_effects 3D getters, dans/upload pending helpers, menu online_summary/draw_leaderboard, stats credit/wife_to_osu, unused JSON fields, osk import_folder...). `Fetch::Failed` no longer carries the message: it is printed to stderr. Only MinaCalc's pm/dv index tables keep `#[allow(dead_code)]` (whole enums). `cargo check` and `--tests`: 0 warnings; 92 tests pass.
- Deleted stale build dirs rust/target-a and rust/target-b (2.9 GB, untracked).

## Skin editor round (`cargo test -j 2` pass; release built; seen in a window)
- **Skin editor** (`skin_editor.rs`, Settings > comp extras > Skin Editor, or `ETTERNA_RS_SCREEN=skin`): port of ScreenCompSkin. Rows: skin, "edit one of your noteskins" (shows it as installed; Enter + type a name saves a copy), key count, receptor feedback/shown/size, LN width, hit lighting, playfield width (writes `GameplaySizes.<k>K.NoteFieldWidth/Spacing`), colours by lane/by snap + picker, reset, save as, delete (Enter twice). Live demo preview (`game::draw_preview`, comp's DEMO pattern) clipped with a scissor; skins list on the right.
- **comp skins** (`osk.rs`): data in `%LOCALAPPDATA%\etterna-rs\skins\<name>\` (comp-skin.json, serde, same field names as comp; `raw\` pictures; `backups\` json, last 10). comp's own skin from `Themes/comp/Skins/Default` (include_bytes; brought over from origin/master with `git checkout origin/master -- Themes/comp/Skins/Default`). osu! skin.ini import (`import_raw`; folder import removed as unused), copies of noteskins (`from_noteskin`, built on NoteSkinSpec: frame 0, rotation, 8 snap copies). Colours painted in memory at load (`build_data`), not strip files. Mines/lifts come from dance/default.
- **Renderer** (game.rs `Skin`): `Skin::for_cfg` picks a comp skin by name; `look` adds note scale + osu anchor, key picture on the hit line (key_v, flipped in upscroll), hit-line picture, lane colour, LN body width, tail centred unless attached, lighting sizes. comp skins are listed first in `cfg.noteskins` (config/mod.rs), so the Noteskin option cycles them too.
- **Picker** extracted from ThemeView into `comp_theme::Picker` (theme editor checked, looks the same).
- **Bugs fixed**: noteskin tap/hold explosions were never loaded (missing from Skin::load's list) so the hit flash never showed; note colour index now clamps like NoteDisplay (192nds no longer wrap to the 4th colour); `elements::tests::measure_runs` was wrong, the code matches Rebirth's measurecounter.lua (test now expects run 6..12).
- Checked in windows (scratch LOCALAPPDATA copy, real data untouched): editor on comp / FROGLETT-YAY as installed / copies; autoplay up- and downscroll with comp's skin. `osk::disk_tests::copies_noteskins` (ignored; needs OSK_TEST_GAME_DIR + throwaway LOCALAPPDATA) copied all 13 installed noteskins.

## Open / next
- Skin editor not driven by keyboard/mouse in a window (no key sending): name typing, picker drags, delete untested by hand.
- Not ported from comp skins: judgment sheets from osu! skins (hit300 etc.), "skin judgments" option, additive blend on lighting, comp's skins already made by comp in its NoteSkins folder (none on this PC), .osk import UI. Explosions now draw for ordinary noteskins: check they look right in play.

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
- Gameplay/results not seen in a window (can't send keys). Check the foreground window before launching; capture only the game's HWND (scratchpad shot.ps1 pattern: PrintWindow flag 3).
- Dans: .osu text not compared with comp's `CompChartAsOsu`; results dan only if it finishes while on results. `stats.ensure` now runs each menu frame, so the stats/SSR build starts at launch; first index build is CPU-heavy.
- Mods: shuffles use own RNG; hold bodies don't bend with Drunk/Tornado; measure lines follow column 0's direction; Inert: 3D mods (tilt/Bumpy/Twirl/Roll), Tap Glow, wheel/theme options, menu/mine sounds, ScrollDebounceTime.
- Practice seeks reset stats; audio seek decodes from file start. `NoteKind::tap_note_type` maps AutoKeysound/Fake to 7/8 (Etterna 6/7).
- Keybinds: no joystick buttons; Escape can't be bound (cancels).
- Discord IPC untested against a real client (Discord wasn't running): check presence shows, timers, and that `recv` never blocks the thread.
- Upstream not ported: new logo/icons/installer (come with the merge).
- **Customize Playfield** (`customize.rs`, `ETTERNA_RS_SCREEN=customize`): runs `gameplay` on autoplay with an `Editor`; parts are lines in `PARTS`, plugins add theirs (`elements`/`edit`). Saved per keymode in settings.ini. Pictures, GIFs and videos: `media.rs` (Media Foundation); file dialog: `files.rs`.
- Not ported: favorites/playlists/goals, EO upload, .bms/.ksf loaders, multiplayer, BG videos; beat/popn/ez2 styles; pump whole-bar receptor. ~80% overall.

## Gotchas
- Never write into C:\Games\Etterna or comp's Save/Cache; port data lives in `%LOCALAPPDATA%\etterna-rs`. Never touch `extern/` (dan-calc used as path dep). Never print the EO token.
- Builds `-j 2`, one at a time. Player-space numbers × H/480; theme-space × H/720.
- Chart tests write temp .sm files with unique names (parallel). Pre-existing clippy lints in dwi.rs/game.rs.
