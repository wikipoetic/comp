# Handover

## Last request
Rewrite Etterna gameplay in Rust on its own branch: launched from the CLI for testing, menus after that, reading the original config 1:1. Paused because the user is gaming: do not start builds or heavy jobs until they say so.

## Done (branch `rust-port`, crate in `rust/`)
- `config/`: Preferences.ini (all timing windows, judge scale, offsets, volumes, display, song folders), Keymaps.ini (RageInputDevice names → keys), profile Etterna.xml (DefaultModifiers, LastDifficulty, rating), comp `playerConfig.lua` (ReceptorSize, 4K NoteFieldX/Y, ScreenFilter...), modifiers (C/X/M, Reverse, Mini, Mirror, noteskin).
- `chart/`: MsdFile parser, .sm/.ssc loader, TimingData port (bpm/stop/delay/warp/fake, f32 like the C++), chartkey port. The chartkeys of all 3 scores in the user's Etterna.xml match exactly.
- `judge.rs`: Wife3, erf approximation, windows, grades (copied from the C++). `play.rs`: headless judging (taps, holds/rolls, mines, lifts, misses, autoplay). 17 unit tests pass.
- `noteskin.rs`: loads noteskins without Lua (redirs, GetPath/Texture refs, frame grids, Rotate/PartsToRotate/ButtonRedir).
- `game.rs`: macroquad gameplay plus a results screen; `audio.rs`: rodio with a silent lead-in. Built OK, but NOT yet run in a window.
- CLI: `etterna-rs config | search Q | info SONG | play SONG [-d diff -r rate -m mods --autoplay --windowed --start s] | simulate SONG`.

## Open / next
- `dump` command was just added (hidden); not built yet. Plan: diff its output against `C:\Games\comp\Cache\cache.db` table `steps` (CHARTKEY, FIRSTSECOND, LASTSECOND), opened read-only, to check the whole library.
- First real `play --windowed` test: sync (GlobalOffset vs rodio latency), noteskin look, hold caps.
- Then: score saving (Etterna.xml + replays), song select menu, other keymodes.
- Old commits on friend-branch carry `Co-Authored-By: Claude` lines; removing them needs a history rewrite plus force push. Ask the user first.

## Gotchas
- Read-only toward C:\Games\comp and C:\Games\Etterna. playerConfig.lua holds an EO PasswordToken: never print or commit it.
- Gameplay music volume = SoundVolumeMaster only (BGM is menu-only in Etterna).
- No Claude attribution in commits or PRs (global rule).
