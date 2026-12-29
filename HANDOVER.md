# Handover

## Last request (2026-12-29)
Fix broken arrow skins, volume, play counts, search and dan load; song search in Downloads; then keep 8K out of searches, a subtle noteskin preview, push to master. All done, built and installed to `C:\Games\comp\etterna-rs.exe`.

## Done
- **Skins:** files found by name prefix (`pick`, noteskin.rs); MilkShape notes (`note_model.rs`); animation frames (`SpriteSpec::frame`); skin copies upright (`osk::save_png`).
- **Volume:** `Audio::set_volume` every menu frame (not on Calibrate Audio Sync).
- **Scores:** Etterna's scores load when both profiles have the same EtternaOnline login (`logins`, scores.rs). Header plays/arrows/time come from the stats summary.
- **Results:** Rating (saved SSR) and Chart rating.
- **Search:** `Filters` has `top_skill`, `keys` (4K by default; `listed_types` in tabs.rs), AND by default, rates follow the song's until picked. The wheel row and selected chart are ones that match (`filtered`, `picked_for`).
- **Downloads:** Packs | Songs switch (Tab), `downloads::search_songs`; 4K songs only unless a key tag is ticked (the index can't filter by keys, so it's done here).
- **Dans:** index workers = cores/4 (max 6), background jobs wait during play, WAL, failures not saved.
- **Noteskin preview:** `skin_preview.rs`, beside Settings' Noteskin row and the title options' DefaultNoteSkin.
- 139 unit tests pass; `installed_skins_are_whole` passes. Settings, Search and Downloads seen in a window.

## Open / next
- Not seen in a window: results, song results in Downloads, the DefaultNoteSkin preview, gameplay (can't send keys).
- `default`'s pulsing circles on notes aren't drawn.
- Skin editor untested by hand: name typing, picker drags, delete. Not ported: osu! judgment sheets, additive lighting, .osk import UI.
- Mods: shuffles use their own RNG; hold bodies don't bend with Drunk/Tornado; 3D mods and Tap Glow do nothing.
- Not ported: .bms/.ksf loaders, multiplayer, background videos, beat/popn/ez2 styles, joystick binds.
- Dans: .osu text not compared with comp's `CompChartAsOsu`. Discord presence untested against a real client.

## Gotchas
- Never write into `C:\Games\Etterna` or comp's Save/Cache; port data is in `%LOCALAPPDATA%\etterna-rs` (test with a copy). Never touch `extern/`. Never print the EO token.
- Builds `-j 2`, one at a time; other projects' cargo builds may be running. A running comp locks the exe.
- `master` is the Rust port; the C++ version's code is on `cpp-backup`.
- Player-space numbers x H/480; theme-space x H/720. Drawing that bypasses `Ui` needs `ui.color()` (looks.rs/look.rs).
- Checks: `ETTERNA_RS_SCREEN=<screen>`, `ETTERNA_RS_ROW=<settings row>`, `ETTERNA_RS_SHOTS=<dir>` (write a name into `<dir>/take`). Look at the foreground window before launching.
- Ignored tests need `OSK_TEST_GAME_DIR=C:/Games/comp` and a throwaway LOCALAPPDATA. Source files are mostly CRLF.
