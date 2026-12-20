# Plugins

A plugin is a Lua script that watches the menus, your play and its results,
and draws on top of them.

## Use one

1. Settings > Presets > Plugins > **Open Plugins Folder**. It is the `plugins`
   folder of your comp install.
2. Put the plugin in: a single `.lua` file, or a folder with a `main.lua`.
3. **Reload Plugins**. New plugins are on; each has a switch there, and its own
   options under it.

Git ignores `plugins/`, so the ones you use never end up in a commit.
[examples/session.lua](examples/session.lua) is one to try or start from.

## What a plugin can't do

It has tables, strings and maths, and nothing else: no files outside its own
folder, no network, no keyboard, no way to change a play or a score. One that
fails or takes too long is switched off until you reload, and its line in the
settings says why.

## Write one

The script returns a table. Everything in it is optional.

```lua
return {
    name = "Combo", about = "A big combo number", version = "1.0", author = "you",
    options = {
        { key = "size", title = "Size", explain = "Shown under the list.", choices = { 40, 60, 80 }, default = 60 },
        { key = "shadow", title = "Shadow", default = false },   -- no choices: on/off
    },
    play = function(c)
        draw.text(tostring(c.combo), c.w / 2, 300, options.size, { align = "center", color = "accent" })
    end,
}
```

`options` (global) holds what the player chose, by `key`.

### Functions comp calls

| Function | When | Can draw |
| --- | --- | --- |
| `menu(c)` | every frame of a menu | yes |
| `start(c)` | a play begins (also after a restart or a practice seek) | no |
| `play(c)` | every frame of a play | yes |
| `judge(e)` | a note was judged | no |
| `finish(c)` | a play ended or was given up | no |
| `results(c)` | every frame of the results | yes |

`menu` gets:

- `screen`: `title`, `select`, `downloads`, `settings`, `dans`, `lookup`,
  `stats`, `profile`, `keybinds`, `theme`, `import`, `discord` or `skin`
- `time` (seconds since comp started), `rate`, `player`
- `chart`: the selected chart, only on `select`

`start`, `play`, `finish` and `results` get:

- `chart`, `player`, `rate`
- `kind`: `play`, `autoplay`, `practice` or `replay`
- `time`, `first`, `last`: now, the first note and the last note, in real
  seconds at this rate
- `wife` (percent: so far during a play, the final score after it), `grade`
- `combo`, `max_combo`, `life` (0 to 1), `nps`, `held`, `dropped`
- `judgments`: counts by `marvelous`, `perfect`, `great`, `good`, `bad`,
  `miss`, `mine`
- `gave_up`

`judge` gets `column` (from 1), `judgment` (a name from that list) and
`offset` in ms, negative when early. A miss or a mine has no `offset`.

`chart` holds `title`, `artist`, `pack`, `difficulty`, `key`, `columns` and
`msd` at the current rate: `overall`, `stream`, `jumpstream`, `handstream`,
`stamina`, `jackspeed`, `chordjack`, `technical`.

Functions that can draw also get `w` and `h`, the size of the screen.

### Drawing

The screen is always 1080 high; `c.w` depends on its shape (1920 at 16:9).

| Call | |
| --- | --- |
| `draw.rect(x, y, w, h, color, alpha)` | |
| `draw.line(x1, y1, x2, y2, thickness, color, alpha)` | |
| `draw.text(text, x, y, size, { color, alpha, align, max, bold })` | `y` is the middle of the line. `align`: `left`, `center`, `right`. Text wider than `max` is squeezed. |
| `draw.image(file, x, y, w, h, alpha)` | a PNG, JPEG, BMP or GIF in the plugin's folder |

A colour is `0xRRGGBB`, `"#RRGGBB"`, or one of the theme's: `"accent"`,
`"text"`, `"dim"`, `"good"`, `"bad"`.

### More than one file

`include("other.lua")` runs another file of the plugin and returns what it
returns.

## Adding to the plugin system

It lives in `rust/src/plugins.rs`. A new function for plugins is a `Hook` and
its name in `HOOKS`; a new fact is a line in `play_facts` (`game.rs`) or
`plugins_tick` (`menu.rs`); a new drawing call is a `Drawn` and its function
in `draw_functions`.
