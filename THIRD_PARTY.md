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

## Dan estimate

| Component | Licence | Where |
| --- | --- | --- |
| mania-tracker `dan-calc` and `prism` crates (`aleju03/mania-tracker`) | MIT | `extern/mania-tracker` (vendored unchanged, see `VENDORED.md`); built into `comp_native.dll` |
| LeoBlack's dan estimators (part of dan-calc) | MIT | `extern/mania-tracker/algorithms/dan-calc/LICENSE-LEOBLACK` |
| MinaCalc sources inside dan-calc's `native` build | MIT (Etterna) | `extern/mania-tracker/algorithms/dan-calc/crates/leoblack-ett/native/LICENSE-ETTERNA` |
| `cc` (Rust build dependency, build time only) | MIT / Apache 2.0 | crates.io |

| mania-tracker dan badge art (`public/images/dans/reform`, `ln`) | MIT | rendered to PNG by `tools/dans/render-dan-badges.py` into `Themes/comp/Graphics/dans` |

comp's clear credit, tile and headline rules are a port of mania-tracker's
`algorithms/player/dan-credit.ts` and `dan-clears.ts` (MIT).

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
| `comp_native.dll` | MIT (comp, mania-tracker, Etterna's MinaCalc) |

## Fonts

| Font | Licence | Notes |
| --- | --- | --- |
| **Inter** 4.1 (comp's Common and Menu fonts) | SIL Open Font Licence 1.1 | `tools/fonts/inter` (Medium and SemiBold TTFs and licence); bitmap pages made by `tools/fonts/make-comp-fonts.py` into `Themes/comp/Fonts` (licence copy `Inter-OFL.txt`) |
| Manrope, Montserrat, Plus Jakarta Sans (comp's optional fonts) | SIL Open Font Licence 1.1 | `tools/fonts/<family>` (variable TTFs from github.com/google/fonts and their `OFL.txt`); bitmap pages in `Themes/comp/Fonts` |
| Open Sans (Rebirth's menu fonts, still shipped with Rebirth) | Apache 2.0 / OFL | from Etterna's Rebirth theme |
| Darker Grotesque (Rebirth's common fonts) | SIL Open Font Licence 1.1 | from Etterna's Rebirth theme; comp's fonts reuse Rebirth's symbol pages, combined with other glyph sets as described in `Themes/Rebirth/Fonts/FONTNOTES.txt` |
| Roboto | Apache 2.0 | `Data/Roboto-Light.ttf` |

## Not included

comp does not ship songs, Etterna profiles, or custom noteskins. The install
script links an existing Etterna song folder and copies custom noteskins from
the player's own Etterna install on their own PC.
