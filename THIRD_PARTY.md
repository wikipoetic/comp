# Third-party notices

comp is a fork of **Etterna** and ships code and assets from other projects.
Each keeps its own licence. The full licence texts are in the folders named
below (and in the release zip under `Licenses/`).

## The game

| Component | Licence | Where |
| --- | --- | --- |
| Etterna (game, themes Rebirth and _fallback, stock noteskins) | MIT, © Etterna contributors | `LICENSE` |
| StepMania 5 (the base Etterna started from) | MIT, © the StepMania team | `STEPMANIA.TXT` |
| MinaCalc (difficulty calculator, part of Etterna) | MIT, © Etterna contributors | `src/Etterna/MinaCalc` |

## comp's own ideas and algorithms

| Component | Licence | Notes |
| --- | --- | --- |
| mania-tracker (`aleju03/mania-tracker`) | MIT | comp's dan clear credit, tile and aggregation rules follow mania-tracker's `dan-credit` and `dan-clears` design (Docs/comp/SPEC.md §7). The `dan-calc` chart estimator is not bundled yet; until it is, chart dans use a provisional MSD calibration. |
| LeoBlack's dan estimators (used by mania-tracker) | MIT | Credited through mania-tracker. |

## Libraries linked into comp.exe

| Library | Licence | Where |
| --- | --- | --- |
| LuaJIT | MIT | `extern/luajit/COPYRIGHT` |
| SQLiteCpp | MIT | `extern/SQLiteCpp/LICENSE.txt` |
| SQLite | Public domain | bundled with SQLiteCpp |
| {fmt} | MIT | `extern/fmt/LICENSE` |
| plog | MPL 2.0 | `extern/plog/LICENSE` |
| ghc::filesystem | MIT | `extern/filesystem/LICENSE` |
| RapidJSON | MIT (parts BSD and JSON licence) | `extern/rapidjson/license.txt` |
| jwt-cpp | MIT | `extern/jwt-cpp-0.6.0/LICENSE` |
| libcurl | curl licence (MIT-style) | `extern/curl/COPYING` |
| zlib | zlib licence | `extern/zlib/README` |
| miniz | MIT | `extern/miniz` |
| stb | MIT / public domain | `extern/stb` |
| PCRE | BSD | `extern/pcre/COPYING` |
| libogg, libvorbis | BSD (Xiph.org) | `extern/newogg/COPYING`, `extern/newvorbis/COPYING` |
| **libmad** | **GPL 2.0** | `extern/mad-0.15.1b/COPYING` |
| muFFT | MIT | `extern/muFFT/COPYING` |
| GLEW | Modified BSD / MIT | `extern/glew-1.5.8/LICENSE.txt` |
| Boost (headers) | Boost Software Licence 1.0 | `extern/boost` |

**About libmad:** comp.exe links libmad (MP3 decoding), which is GPL 2.0, as
Etterna does. Because of that, a comp binary is distributed together with its
complete source code: the comp repository on GitHub holds all of it, including
every change comp makes.

## Files shipped next to comp.exe

| File | Licence |
| --- | --- |
| FFmpeg (`avcodec`, `avformat`, `avutil`, `swscale` DLLs) | LGPL 2.1+ (see ffmpeg.org/legal.html) |
| Discord Social SDK (`discord_partner_sdk.dll`) | Discord's SDK terms; see `extern/discord/License-Notices.txt` |

## Fonts

| Font | Licence | Notes |
| --- | --- | --- |
| Open Sans (Menu fonts) | Apache 2.0 / OFL | from Etterna's Rebirth theme |
| Darker Grotesque (Common fonts) | SIL Open Font Licence 1.1 | from Etterna's Rebirth theme, combined with other glyph sets as described in `Themes/Rebirth/Fonts/FONTNOTES.txt` |
| Roboto | Apache 2.0 | `Data/Roboto-Light.ttf` |

## Not included

comp does not ship songs, Etterna profiles, or custom noteskins. The install
script links an existing Etterna song folder and copies custom noteskins from
the player's own Etterna install on their own PC.
