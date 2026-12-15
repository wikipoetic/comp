<p align="center">
    <img src="Docs/comp/assets/comp_logo_c_512.png" width=160px>
</p>

# comp

comp is an offline fork of [Etterna](https://github.com/etternagame/etterna)
(v0.75.1) for 4K keyboard players. It keeps Etterna's gameplay, scoring
(Wife3) and difficulty calculator (MinaCalc), and adds:

- **Stats**: rating over time (overall and every skillset, by day, week or
  month), sessions, accuracy and timing per column. Exports to CSV, JSON and
  a self-contained HTML report.
- **Dan estimate**: an osu!mania 4K Reform dan estimate built from your
  Etterna scores (jack, tech, speed and stamina tiles). It's an estimate only.
- **A new look**: matte black, one accent colour you pick (pastel pink by
  default), and a Christmas skin with snow.
- **Playfield presets**: save, switch, export and import your whole
  playfield layout (positions are stored as screen fractions, so they work at
  any resolution).
- **Responsive**: 4:3 to 32:9, and a resizable window that lays the menus out
  again when you drag its edge.
- **Discord Rich Presence you design**: pick what Discord shows (map name,
  rate, MSD, the chart's dan, your dan, rating, score, your own text) for
  playing, results, song select and menus, with a live preview.
- **Map import**: one button finds the mania maps of osu!lazer, osu! and
  Quaver on your PC and adds them as packs named after each game. The other
  games' files are only read.
- **Dan badges**: your dan shows with its real badge on the stats page, and
  optional playfield elements show the chart's dan and your dan, rating and
  the chart's MSD during play.
- **Etterna profiles**: import them with their scores, settings and
  avatar; your dan is estimated from all of their plays.
- **Player lookup**: type an EtternaOnline username to see that player's
  dan estimate from their online scores.
- **Avatars from anywhere**: "+ Add from file" on the avatar page picks an
  image with the normal file dialog.

- **Etterna Online, if you want it**: turn it on and log in with your
  EtternaOnline account; every score you set uploads with its replay, like
  in Etterna, and your online rank and the chart leaderboards come back.
  While you're logged in, comp shows your online profile (name, online
  rating, rank and EtternaOnline avatar) instead of the local one.
- **No freeze on new songs**: downloaded packs unzip and load in the
  background; the game keeps running and the songs join the wheel when
  they're ready (after gameplay, if you started a song meanwhile).
- **Find a pack by song**: the pack downloader searches by pack name or by
  the name of a song in the pack (Tab switches).
- **Chart preview**: watch the chart scroll with the music in song select
  (Preview tab, Space, or click the density graph). It can be turned off.

comp is offline until you turn Etterna Online on (it's off by default): no
account, no uploads, no account requests. Multiplayer isn't there either way.
Pack and chart downloads always work.

## Install

1. Unzip `comp-<version>-win64.zip` anywhere, for example `C:\Games\comp`.
2. Run `Program\comp.exe`. On the first launch you name your profile.
3. To bring over your Etterna profiles (scores, settings, avatar), use
   Options > comp Extras > Import Etterna Profiles.

**Using your Etterna songs and noteskins:** comp can share your Etterna
song folder instead of copying it, and copy your custom noteskins:

```powershell
.\tools\install-comp.ps1 -Destination C:\Games\comp -EtternaPath C:\Games\Etterna
```

The script only reads the Etterna install. It never copies Etterna profiles
or scores.

**Bringing an Etterna playfield layout over:**

```powershell
.\tools\import-etterna-layout.ps1 -EtternaProfile <profile id> -PresetName MyLayout
```

It turns the layout into a comp playfield preset. Login details are never
copied.

## Using comp

| Where | What |
| --- | --- |
| Song select, stats icon or **Ctrl+6** | Stats page. Left/Right: day/week/month. Up/Down: skillset. **1** CSV, **2** JSON, **3** HTML report (saved to `Save/comp_exports`). |
| Song select, settings icon, **Presets** page | Playfield presets, the Chart Dan and Player Stats playfield elements, accent colour, skin (Default/Christmas), snow in gameplay, auto Christmas in December, **Discord Rich Presence** and **Import Maps**. |
| Song select, your avatar, **Avatar** page | **+ Add from file** copies a picture of your choice into `Assets/Avatars` and uses it. |
| Results screen, bottom strip | Rating change, the skillset that moved most, your best on this chart and rate, dan change. |
| Settings, **Presets** page, **comp Online** | **Etterna Online** on/off, **Account** (log in with your EtternaOnline email and password, or Ctrl+L in song select; the login is saved per profile), **Upload Scores** (sends the personal bests EtternaOnline doesn't have yet). |
| Song select, **Downloads** | Type a search and press Enter. The switch next to the search box (or Tab) picks **Pack name** or **Song name**; with a song search, hover a pack to see which of its songs matched. |
| Song select, **Preview** tab, **Space** or a click on the density graph | Chart preview with the music from the start of the song, your rate and your mods. Settings > Presets > comp Song Select > Chart Preview turns it off. |

Your stats live in `Save/LocalProfiles/<profile>/comp_stats.db` (SQLite).
Scores you already have are added to it the first time you open the stats
page.

### How the dan estimate works

Chart dans come from [mania-tracker](https://github.com/aleju03/mania-tracker)'s
`dan-calc` (built into `Program\comp_native.dll`, with Etterna's MinaCalc
running natively). Each 4K clear gets credit: the chart's dan, adjusted by
your accuracy against mania-tracker's bar (96% osu! accuracy for rice, 97%
for LN). comp converts your Wife3 J4 to osu! accuracy with a timing-simulation
table (96% osu! is about 94.1% Wife3). Only your best clear per chart counts.
Clears are filed into dan-calc's tiles (jack, tech, speed, stamina); each tile
averages its best 20 credited clears (it needs at least 4), and the estimate
is the mean of the tiles. Charts are rated in the background the first time
(about 0.15 s each) and cached. See [Docs/comp/SPEC.md](Docs/comp/SPEC.md) §7.

## Building

Like Etterna: Windows, Visual Studio 2022 or newer with C++, CMake, the
DirectX SDK and OpenSSL. See [Docs/Building.md](Docs/Building.md). For the dan
estimate, also Rust with the MSVC toolchain
(`rustup toolchain install stable-x86_64-pc-windows-msvc`); CMake builds
`comp_native.dll` when it finds `cargo`.

```powershell
cmake -S . -B build -G "Visual Studio 18 2026" -A x64 -DWITH_CRASHPAD=OFF
cmake --build build --config Release --target Etterna
```

The game builds to `Program\comp.exe`. `tools\make-release.ps1` packs a
release zip.

## Licence and credits

comp is MIT licensed, like Etterna (see [LICENSE](LICENSE)). It is based on
Etterna by the Etterna contributors, which is based on StepMania. The dan
rules follow [mania-tracker](https://github.com/aleju03/mania-tracker) (MIT).
Third-party code and fonts are listed in [THIRD_PARTY.md](THIRD_PARTY.md).
Etterna's original README is in [Docs/Etterna-README.md](Docs/Etterna-README.md).

comp is not affiliated with Etterna, Etterna Online, osu! or Discord.
