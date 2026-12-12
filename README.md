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
- **Discord Rich Presence** with the chart, rate, MSD and skillset.

comp is fully offline: no accounts, no online leaderboards, no multiplayer,
no uploads. Pack and chart downloads still work.

## Install

1. Download `comp-<version>-win64.zip` from the
   [releases](https://github.com/wikipoetic/comp/releases) and unzip it
   anywhere, for example `C:\Games\comp`.
2. Run `Program\comp.exe`. On the first launch you name your profile.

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
| Song select, settings icon, **Presets** page | Playfield presets, accent colour, skin (Default/Christmas), snow in gameplay, auto Christmas in December. |
| Results screen, bottom strip | Rating change, the skillset that moved most, your best on this chart and rate, dan change. |

Your stats live in `Save/LocalProfiles/<profile>/comp_stats.db` (SQLite).
Scores you already have are added to it the first time you open the stats
page.

### How the dan estimate works

Each 4K clear gets credit: the chart's dan, adjusted by your accuracy
against a Wife3 bar of 94.1% (92.2% below 1st dan), which is mania-tracker's
96% osu! bar converted to Wife3 J4. Only your best attempt per chart counts.
Clears are filed into jack, tech, speed or stamina by the chart's strongest
skillset, each tile averages its best 20 (it needs at least 4), and the
estimate is the mean of the tiles. See [Docs/comp/SPEC.md](Docs/comp/SPEC.md) §7.

Chart dans currently come from MinaCalc MSD through a provisional
calibration; mania-tracker's own chart estimator will replace it.

## Building

Like Etterna: Windows, Visual Studio 2022 or newer with C++, CMake, the
DirectX SDK and OpenSSL. See [Docs/Building.md](Docs/Building.md).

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
