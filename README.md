<p align="center">
    <img src="docs/assets/comp_logo_red.webp" alt="comp" width="320">
</p>

# comp

**Website: [homicidal.cc](https://homicidal.cc)**

comp is a rhythm game for 4K keyboard players: a rewrite in Rust of the comp
that was a fork of [Etterna](https://github.com/etternagame/etterna) 0.75.1.
It keeps Etterna's gameplay, scoring (Wife3) and difficulty calculator
(MinaCalc), and has:

- **Stats and dans**: rating over time, accuracy and timing per column, and an
  osu!mania 4K dan estimate from your scores.
- **A look you pick**: colours, gradients, fonts and a Christmas skin.
- **Skin editor**: note and lane colours, receptor and long note sizes, on
  comp's skin or a copy of any noteskin you have.
- **Customize Playfield**: drag and resize everything on the gameplay screen
  with the mouse while a song plays.
- **Playfield presets** to save, switch and share.
- **Map import** from osu!lazer, osu! and Quaver, and pack downloads.
- **Discord Rich Presence** you design.
- **[Plugins](docs/plugins/README.md)**: Lua scripts that draw on the menus, a
  play and its results.

It plays from an existing comp or Etterna install: songs, noteskins, profiles,
keymaps and settings are read from the game folder and never written to. Its
own data is in `%LOCALAPPDATA%\etterna-rs`.

It is offline unless you turn on Etterna Online in the settings.

## Themes

Settings > Presets > comp Appearance > Theme switches between comp's own look
and ones in the style of Etterna's themes Til Death and Rebirth. They are
built in: everything comp adds works in each, and the themes' own files aren't
used. Each comes with its theme's highlight colour; turn off "Theme's Own
Colour" to keep yours.

## Not there yet

The rewrite doesn't have all of the C++ version: no multiplayer, favorites,
playlists or goals, no `.bms` or `.ksf`
files, no background videos, no 3D mods, no joysticks, no installer. Etterna's
Lua themes don't run in it (see Themes above).

The C++ version is complete, on the
[`cpp-backup`](https://github.com/wikipoetic/comp/tree/cpp-backup) branch; the
releases up to 0.6 are built from it.

## Build

Needs [Rust](https://rustup.rs) and a C++ compiler (MSVC on Windows) for
MinaCalc.

    rust\build.bat            release build, 2 jobs
    rust\build.bat test       unit tests
    run-rust.bat              build if needed, then run
    run-rust.bat --game-dir C:\Games\comp

`ETTERNA_RS_SCREEN=select|settings|theme|skin|dans|stats|...` opens on that
screen.

## What's here

- `rust/`: the game.
- `docs/plugins/`: how to use and write plugins, with an example.
- `extern/mania-tracker/`: the dan calculator (vendored, MIT).
- `Themes/comp/Graphics`, `Themes/comp/Skins/Default`, `tools/fonts`: pictures
  and fonts built into the game.

## Licence and credits

comp is MIT licensed, like Etterna (see [LICENSE](LICENSE)). It is based on
Etterna by the Etterna contributors, which is based on StepMania. The dan rules
follow [mania-tracker](https://github.com/aleju03/mania-tracker) (MIT).
Third-party code and fonts are listed in [THIRD_PARTY.md](THIRD_PARTY.md).

comp is not affiliated with Etterna, Etterna Online, osu! or Discord.
