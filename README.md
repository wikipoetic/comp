# comp (Rust port)

A port of [comp](https://github.com/wikipoetic/comp) (itself a fork of
[Etterna](https://github.com/etternagame/etterna) 0.75.1) to Rust. It plays
from an existing comp or Etterna install: songs, noteskins, profiles,
keymaps and settings are read from the game folder and never written to;
the port keeps its own data in `%LOCALAPPDATA%\etterna-rs`.

## Build and run

Needs Rust (https://rustup.rs) and a C++ compiler (MSVC on Windows) for
MinaCalc.

    rust\build.bat            release build, 2 jobs
    rust\build.bat test       unit tests
    run-rust.bat              build if needed, then run
    run-rust.bat --game-dir C:\Games\comp

`ETTERNA_RS_SCREEN=select|settings|theme|skin|dans|stats|...` opens on that
screen.

## What's here

- `rust/`: the port.
- `extern/mania-tracker/`: the dan calculator (vendored, MIT).
- `Themes/comp/Graphics`, `Themes/comp/Skins/Default`, `tools/fonts/inter`:
  pictures and fonts the port embeds.

See `THIRD_PARTY.md` for licences.
