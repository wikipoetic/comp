-- comp: comp skins, the skins the skin editor works on.
--
-- Making one from a noteskin you have installed (O.fromNoteskin):
--   1. The noteskin's folder (and the noteskins it falls back on) is
--      searched for the pictures of its notes, long note heads, bodies and
--      ends, and receptors, per column. Sprite sheets give their first
--      frame; notes that change colour by snap give one picture per snap.
--      Arrows drawn for "Down" only are turned for the other columns as
--      the noteskin's NoteSkin.lua turns them (its Rotate table).
--   2. They are saved in Save/comp_osk/<name>/ with a skin.ini in osu!'s
--      format, the same as comp's own skin. The original noteskin is never
--      changed.
--   3. Every picture is copied into NoteSkins/<game>/comp <name>/img/ with
--      "(res 64xH)" in its name, so the game draws it one column (64 units)
--      wide. The noteskin's own drawn sizes (its "(res WxH)" and
--      "(doubleres)" names: notes, receptors and long note bodies 90 units
--      wide, say) are kept as data.sizes and drawn at that size, so the copy
--      lines up with the playfield exactly like the noteskin.
--      A comp skin is only made when you save a copy in the skin editor.
--   4. A tiny NoteSkin.lua calls O.noteskin(), which builds each part of
--      the noteskin from comp-skin.json. The skin editor changes that file;
--      the next play (and the editor's preview) uses the new look at once.
--      Before a skin is first changed in the editor, it is backed up to
--      Save/comp_skin_backups/<name>/<time>/ (the last O.BACKUPS are kept).
--   5. O.rebuild() paints the note colours: every note picture becomes a
--      strip of 8 copies, one per snap (4th .. 64th+), each repainted in its
--      colour (or left as it is). The engine picks the copy for each note
--      (metrics: NoteColorTextureCoordSpacingY = 1/8), so "by lane" and "by
--      snap" colours are the same mechanism with different strips.
--
-- comp's own skin (Themes/comp/Skins/Default) is made the same way, so the
-- editor always has a skin to work on.
--
-- Key counts: 4K/6K/8K in dance, 7K in kb7. 8K (dance double) uses the 4K
-- look on both pads.

COMP.osk = {}
local O = COMP.osk

-- comp skins are plain noteskins: a folder holding comp-skin.json is one.
-- comp 0.5.1 and older called them "comp <name>"; those are renamed once
local LEGACY_PREFIX = "comp "
O.UNIT = 64 -- one column in noteskin units
O.RAW_DIR = "/Save/comp_osk/"
O.BACKUP_DIR = "/Save/comp_skin_backups/"
O.BACKUPS = 10 -- backups kept per skin
O.KEYMODES = {4, 6, 7}
O.GAME_OF_KEYS = {[4] = "dance", [6] = "dance", [7] = "kb7"}
O.GAMES = {"dance", "kb7"}
O.JUDGES = {"hit300g", "hit300", "hit200", "hit100", "hit50", "hit0"}
O.BUILTIN = {name = "comp", path = "/Themes/comp/Skins/Default"}
-- comp-skin.json / noteskin files version; older skins are rebuilt at start
-- (3: long notes the right way round in Reverse; 4: body starts behind
-- the head; 7: copies of noteskins keep the noteskin's drawn sizes)
O.DATA_VERSION = 7

-- note colour copies, in the engine's order (NoteType); 64th and finer
-- share the last
O.SNAPS = {"4th", "8th", "12th", "16th", "24th", "32nd", "48th", "64th+"}
O.SNAP_COLORS = {"#FF4A4A", "#4A7DFF", "#B45CFF", "#FFE04A", "#FF6FD8", "#FF9F40", "#4AE3FF", "#6BFF7A"}
O.COLOR_MODES = {"lane", "snap"}
O.COLOR_MODE_NAMES = {lane = "By lane", snap = "By snap"}

local BUTTON_COLUMNS = {
    [4] = {Left = 1, Down = 2, Up = 3, Right = 4},
    [6] = {Left = 1, UpLeft = 2, Down = 3, Up = 4, UpRight = 5, Right = 6},
}

-- the parts of a column a player can change, in editor order
O.ROLES = {
    {key = "note", label = "Note", width = true},
    {key = "head", label = "Long note head", width = true},
    {key = "body", label = "Long note body", width = true},
    {key = "tail", label = "Long note tail", width = true},
    {key = "key", label = "Key", width = true},
    {key = "keyDown", label = "Key (pressed)", width = true},
    {key = "hint", label = "Hit line", width = true},
}

-- what the editor can tune for a whole skin; defaults
O.PARAMS = {
    noteScale = 1,
    keyScale = 1,
    keyOffset = 0,
    showKeys = true,
    receptorFeedback = true, -- pressed look while a key is held
    bodyScale = 1, -- long note body (and tail) width, of the column
    colorMode = "lane", -- see O.COLOR_MODES; a lane without a colour keeps the skin's own
    anchor = "osu", -- "osu": notes land with their edge on the line; "center"
    explosions = true,
    explosionScale = 1,
    laneAlpha = 0,
    laneColor = "#000000",
    hitPosition = false, -- false: skin.ini's
    tailAttached = false, -- long note end after the body (noteskins' bottom caps), not centred on its end
    skinJudgments = true,
}

---------------------------------------------------------------------------
-- small helpers

local function trim(s) return (s:gsub("^%s+", ""):gsub("%s+$", "")) end

local function dirOf(name) return "/NoteSkins/dance/" .. name .. "/" end
local function dataPath(name) return dirOf(name) .. "comp-skin.json" end

function O.isOskNoteskin(skin)
    return type(skin) == "string" and skin ~= "" and O.load(skin) ~= nil
end

-- the skin's name as it was imported (the engine lists noteskins in lower
-- case; file names don't care, the cache and the screen do)
function O.nameOfNoteskin(skin)
    local d = type(skin) == "string" and skin ~= "" and O.load(skin)
    if not d then return nil end
    return d.name and d.name:lower() == skin:lower() and d.name or skin
end

function O.sameSkin(a, b)
    return a ~= nil and b ~= nil and a:lower() == b:lower()
end

-- every file under dir, as lower-case relative paths -> true
local function walk(dir, prefix, out, depth)
    FILEMAN:FlushDirCache(dir)
    for _, n in ipairs(FILEMAN:GetDirListing(dir, false, false)) do
        out[(prefix .. n):lower()] = true
    end
    if depth < 4 then
        for _, d in ipairs(FILEMAN:GetDirListing(dir, true, false)) do
            walk(dir .. d .. "/", prefix .. d .. "/", out, depth + 1)
        end
    end
    return out
end

-- skin.ini -> list of sections {name, values (lower-case keys)}
local function parseIni(text)
    local sections = {}
    local cur
    text = (text or ""):gsub("^\239\187\191", "")
    for line in (text .. "\n"):gmatch("([^\n]*)\n") do
        line = trim(line:gsub("\r$", ""):gsub("^%s*//.*$", ""))
        local sec = line:match("^%[(.-)%]$")
        if sec then
            cur = {name = trim(sec):lower(), values = {}}
            sections[#sections + 1] = cur
        elseif cur and line ~= "" then
            local k, v = line:match("^([^:]+):(.*)$")
            if k then cur.values[trim(k):lower()] = trim(v:gsub("%s//.*$", "")) end
        end
    end
    return sections
end

-- osu!'s default note picture per column: "1"/"2" from the outside in,
-- "S" in the middle of odd key counts (4K: 1 2 2 1, 7K: 1 2 1 S 1 2 1)
local function defaultSuffix(col, keys)
    if keys % 2 == 1 and col == (keys + 1) / 2 then return "S" end
    local fromOutside = math.min(col, keys + 1 - col)
    return fromOutside % 2 == 1 and "1" or "2"
end

local function numbers(s)
    local out = {}
    for n in tostring(s or ""):gmatch("[%d%.]+") do out[#out + 1] = tonumber(n) end
    return out
end

local cache = {} -- lower-case name -> comp-skin.json data (false: none)

---------------------------------------------------------------------------
-- import

-- find a picture the way osu! does: @2x first, then animation frame 0
local function resolver(files)
    return function(name)
        if name == nil or name == "" then return nil end
        name = name:gsub("\\", "/"):gsub("^/+", ""):lower():gsub("%.png$", ""):gsub("%.jpe?g$", "")
        for _, ext in ipairs({".png", ".jpg", ".jpeg"}) do
            for _, cand in ipairs({name .. "@2x" .. ext, name .. ext, name .. "-0@2x" .. ext, name .. "-0" .. ext}) do
                if files[cand] then return cand, cand:find("@2x", 1, true) ~= nil end
            end
        end
        return nil
    end
end

-- turns the pictures a skin uses into game-ready copies, each once
local function converter(rawDir, outDir)
    local done = {}
    return function(rel, width)
        if rel == nil then return nil end
        local id = rel .. "|" .. width
        if done[id] == nil then
            local base = outDir .. "img/" .. rel:gsub("%.[^%.]+$", ""):gsub("[/@]", "_")
            local file, w, h = CompOskImage(rawDir .. rel, base, width)
            done[id] = file and {src = rel, file = "img/" .. file, w = w, h = h,
                x2 = rel:find("@2x", 1, true) ~= nil} or false
        end
        return done[id] or nil
    end
end

-- "note1-s" -> {"note1-s1.png", ... "note1-s8.png"} (those that exist)
local function snapFiles(prefix, find)
    local out = {}
    for i = 1, 8 do out[i] = find(prefix .. i) end
    return out[1] and out or nil
end

local function maniaSection(sections, keys)
    for _, s in ipairs(sections) do
        if s.name == "mania" and tonumber(s.values.keys) == keys then return s.values end
    end
    return {}
end

local function buildKeymode(sections, keys, find, convert)
    local m = maniaSection(sections, keys)
    local widths = numbers(m.columnwidth)
    local km = {
        hitPosition = tonumber(m.hitposition) or 402,
        columnWidth = {},
        columns = {},
        lightN = convert(find(m.lightingn) or find("lightingN"), 0),
        lightL = convert(find(m.lightingl) or find("lightingL"), 0),
        lightScale = numbers(m.lightingnwidth)[1],
    }
    local hint = find(m.stagehint) or find("mania-stage-hint")
    for c = 1, keys do
        local i = c - 1
        local sfx = defaultSuffix(c, keys)
        km.columnWidth[c] = widths[c] or widths[1] or 30
        local note = find(m["noteimage" .. i]) or find("mania-note" .. sfx)
        local col = {
            note = convert(note, O.UNIT),
            head = convert(find(m["noteimage" .. i .. "h"]) or find("mania-note" .. sfx .. "H") or note, O.UNIT),
            body = convert(find(m["noteimage" .. i .. "l"]) or find("mania-note" .. sfx .. "L"), O.UNIT),
            tail = convert(find(m["noteimage" .. i .. "t"]) or find("mania-note" .. sfx .. "T"), O.UNIT),
            key = convert(find(m["keyimage" .. i]) or find("mania-key" .. sfx), O.UNIT),
            keyDown = convert(find(m["keyimage" .. i .. "d"]) or find("mania-key" .. sfx .. "D"), O.UNIT),
            hint = convert(hint, O.UNIT),
            -- a noteskin's own picture per snap (raw files, for the strips)
            noteSnaps = m["compnotesnaps" .. i] and snapFiles(m["compnotesnaps" .. i], find) or nil,
            headSnaps = m["compheadsnaps" .. i] and snapFiles(m["compheadsnaps" .. i], find) or nil,
        }
        km.columns[c] = col
    end
    return km, m
end

local NOTESKIN_LUA = [[
-- made by comp from an osu! skin; comp's theme builds the look
-- (Themes/comp/Scripts/44 comp_osk.lua) from comp-skin.json
local ret = ... or {}
if COMP and COMP.osk and COMP.osk.noteskin then
    return COMP.osk.noteskin(%q, ret)
end
return ret
]]

local METRICS = [[
[Global]
FallbackNoteSkin=default

[NoteDisplay]
TapNoteAnimationIsVivid=0
DrawHoldHeadForTapsOnSameRow=1
StartDrawingHoldBodyOffsetFromHead=%d
StopDrawingHoldBodyOffsetFromTail=0
HoldLetGoGrayPercent=.25
HoldHeadIsAboveWavyParts=1
HoldTailIsAboveWavyParts=1
ReverseDrawOrder=1101
FlipHeadAndTailWhenReverse=1
FlipHoldBodyWhenReverse=1
TapNoteAdditionTextureCoordOffsetX=0
TapNoteAdditionTextureCoordOffsetY=0
TapNoteNoteColorTextureCoordSpacingX=0
TapNoteNoteColorTextureCoordSpacingY=0.125
TapNoteNoteColorCount=8
TapNoteNoteColorType=Denominator
TapFakeNoteColorTextureCoordSpacingX=0
TapFakeNoteColorTextureCoordSpacingY=0.125
TapFakeNoteColorCount=8
TapFakeNoteColorType=Denominator
HoldHeadNoteColorTextureCoordSpacingX=0
HoldHeadNoteColorTextureCoordSpacingY=0.125
HoldHeadNoteColorCount=8
HoldHeadNoteColorType=Denominator
]]

-- how far past the hold's start the body begins: from the middle of the
-- head (the head is drawn over it), as in osu! and Etterna skins. Notes sit
-- with their edge on the hit line ("osu" anchor), so that is half a head
-- past the hold's start; centred notes need no offset.
local function bodyOffset(data)
    local km = data and data.keys and (data.keys["4"] or select(2, next(data.keys)))
    local c = km and km.columns and km.columns[1]
    local head = c and (c.head or c.note)
    if not head or not head.w or head.w <= 0 then return 0 end
    if O.param(data, "anchor") == "center" then return 0 end
    local h = O.UNIT * head.h / head.w * (O.param(data, "noteScale") or 1) * (data.sizes and data.sizes.note or 1)
    return math.floor(h / 2 + 0.5)
end

local function writeNoteskinFiles(name, data)
    for _, game in ipairs(O.GAMES) do
        local dir = "/NoteSkins/" .. game .. "/" .. name .. "/"
        COMP.writeFile(dir .. "NoteSkin.lua", NOTESKIN_LUA:format(name))
        COMP.writeFile(dir .. "metrics.ini", METRICS:format(bodyOffset(data)))
    end
end

-- import a .osk / skin folder at path (a path on disk).
-- Returns the noteskin name or nil, error.
-- replace: import over the skin of the same name (comp's own skin);
-- otherwise an existing skin is never overwritten: the new one gets "(2)"
function O.import(path, replace)
    if CompOskUnpack == nil then return nil, "this build of comp can't make skins" end
    local rawDir, name = CompOskUnpack(path, replace)
    if rawDir == nil then return nil, name end
    return O.importRaw(rawDir, name, replace)
end

-- builds the comp skin from the pictures and skin.ini in rawDir
-- (/Save/comp_osk/<rawName>/)
function O.importRaw(rawDir, name, replace)
    local files = walk(rawDir, "", {}, 0)
    local find = resolver(files)
    local iniName
    for f in pairs(files) do if f == "skin.ini" then iniName = f end end
    local sections = parseIni(iniName and COMP.readFile(rawDir .. iniName) or "")
    local general = {}
    for _, s in ipairs(sections) do if s.name == "general" then general = s.values break end end

    -- the noteskin is named after the skin (skin.ini's Name), not its file
    local title = general.name ~= nil and general.name ~= "" and general.name or name
    local rawName = name
    name = COMP.safeName(title)
    if name == "" then name = rawName end
    if not replace then name = O.freeName(name) end
    local outDir = dirOf(name)
    local convert = converter(rawDir, outDir)
    local data = {
        format = "comp-osk", version = O.DATA_VERSION,
        name = name,
        raw = rawName,
        title = title,
        author = general.author or "",
        keys = {},
        params = {},
    }
    local judgeSrc
    for _, k in ipairs(O.KEYMODES) do
        local km, m = buildKeymode(sections, k, find, convert)
        data.keys[tostring(k)] = km
        if k == 4 then
            judgeSrc = {}
            for i, j in ipairs(O.JUDGES) do
                judgeSrc[i] = find(m[j]) or find("mania-" .. j)
            end
        end
    end

    -- the hit judgements as a judgment sheet
    if judgeSrc and judgeSrc[1] or (judgeSrc and judgeSrc[2]) then
        local x2 = (judgeSrc[2] or judgeSrc[1]):find("@2x", 1, true) ~= nil
        local paths = {}
        for i = 1, #O.JUDGES do paths[i] = judgeSrc[i] and (rawDir .. judgeSrc[i]) or "" end
        local file = "Assets/Judgments/" .. name .. " 1x6" .. (x2 and " (doubleres)" or "") .. ".png"
        if CompOskSheet("/" .. file, paths) then data.judgment = file end
    end

    -- a skin's own settings (skin.ini [comp] section; comp's skin uses it)
    for _, s in ipairs(sections) do
        if s.name == "comp" then
            if s.values.colormode then data.params.colorMode = s.values.colormode end
            if s.values.anchor then data.params.anchor = s.values.anchor end
            if s.values.tail == "attached" then data.params.tailAttached = true end
            if s.values.base then data.base = s.values.base end
            if s.values.sizes then data.sizes = O.parseSizes(s.values.sizes) end
        end
    end
    cache[name:lower()] = data
    O.rebuild(name)
    for _, game in ipairs(O.GAMES) do FILEMAN:FlushDirCache("/NoteSkins/" .. game .. "/") end
    GAMESTATE:RefreshNoteSkinData()
    return name
end

---------------------------------------------------------------------------
-- data

function O.load(name)
    local key = name:lower()
    if cache[key] == nil then
        local text = COMP.readFile(dataPath(name))
        local data = text and COMP.jsonDecode(text)
        cache[key] = type(data) == "table" and data or false
    end
    return cache[key] or nil
end

function O.save(name, data)
    cache[name:lower()] = data
    COMP.writeFile(dataPath(name), COMP.jsonEncode(data))
    MESSAGEMAN:Broadcast("CompOskChanged", {name = name})
end

function O.param(data, key)
    local v = data and data.params and data.params[key]
    if v == nil then return O.PARAMS[key] end
    return v
end

function O.setParam(name, key, value)
    local data = O.load(name)
    if not data then return end
    data.params = data.params or {}
    data.params[key] = value
    O.save(name, data)
end

function O.keymode(data, keys)
    return data and data.keys and (data.keys[tostring(keys)] or data.keys["4"])
end

-- the osu! skins comp has made into noteskins
function O.installed()
    local out = {}
    for _, n in ipairs(NOTESKIN:GetNoteSkinNames()) do
        local name = O.nameOfNoteskin(n)
        if name then out[#out + 1] = name end
    end
    table.sort(out, function(a, b) return a:lower() < b:lower() end)
    return out
end

-- pictures in a skin's raw files, for the editor's picture choices
local function rawDirOf(name)
    local data = O.load(name)
    return O.RAW_DIR .. ((data and data.raw) or name) .. "/"
end

function O.rawImages(name)
    local out = {}
    for f in pairs(walk(rawDirOf(name), "", {}, 0)) do
        if f:match("%.png$") or f:match("%.jpe?g$") then out[#out + 1] = f end
    end
    table.sort(out)
    return out
end

-- use another raw picture for one part of a column
function O.setImage(name, keys, col, role, rel)
    local data = O.load(name)
    local km = O.keymode(data, keys)
    if not km or not km.columns[col] then return end
    if rel == nil then
        km.columns[col][role] = nil
    else
        local convert = converter(rawDirOf(name), dirOf(name))
        km.columns[col][role] = convert(rel, O.UNIT)
    end
    O.save(name, data)
end

-- note colours ------------------------------------------------------------

function O.colorMode(data)
    local m = O.param(data, "colorMode")
    return O.COLOR_MODE_NAMES[m] and m or "lane" -- "original" (0.4.0) = lanes left as they are
end

function O.snapColor(data, i)
    local list = data and data.params and data.params.snapColors
    local v = list and list[i]
    if v == nil then return O.SNAP_COLORS[i] end
    return v ~= "" and v or nil
end

function O.laneColor(data, keys, col)
    local km = O.keymode(data, keys)
    local c = km and km.columns[col]
    return c and c.color or nil
end

-- the 8 colours (one per snap) a column's notes are painted in; "" keeps
-- the picture as it is
local function noteColors(data, km, col)
    local mode, out = O.colorMode(data), {}
    for i = 1, #O.SNAPS do
        if mode == "snap" then out[i] = O.snapColor(data, i) or ""
        else out[i] = km.columns[col].color or "" end
    end
    return out
end

-- long note bodies follow the lane colour (they have no snap)
local function bodyColor(data, km, col)
    return O.colorMode(data) == "lane" and km.columns[col].color or ""
end

function O.setColorMode(name, mode)
    if O.COLOR_MODE_NAMES[mode] == nil then return end
    O.setParam(name, "colorMode", mode)
end

-- hex nil: the skin's own colour
function O.setLaneColor(name, keys, col, hex)
    local data = O.load(name)
    local km = O.keymode(data, keys)
    if not km or not km.columns[col] then return end
    km.columns[col].color = hex
    O.save(name, data)
end

-- hex nil: the default snap colour; "" the skin's own
function O.setSnapColor(name, i, hex)
    local data = O.load(name)
    if not data then return end
    data.params = data.params or {}
    local list = data.params.snapColors or {}
    for k = 1, #O.SNAPS do if list[k] == nil then list[k] = O.SNAP_COLORS[k] end end
    list[i] = hex or O.SNAP_COLORS[i]
    data.params.snapColors = list
    O.save(name, data)
end

function O.resetColors(name)
    local data = O.load(name)
    if not data then return end
    if data.params then data.params.snapColors = nil end
    for _, km in pairs(data.keys or {}) do
        for _, c in ipairs(km.columns or {}) do c.color = nil end
    end
    O.save(name, data)
end

-- small stable hash for file names (djb2)
local function hash(s)
    local h = 5381
    for i = 1, #s do h = (h * 33 + s:byte(i)) % 4294967296 end
    return string.format("%08x", h)
end

-- makes (or reuses) the strip of pic painted in colors; returns its record
local function strip(name, data, pic, colors, width, snaps)
    if pic == nil then return nil end
    local sources
    if snaps then
        sources = {}
        for i = 1, #colors do sources[i] = snaps[i] and (rawDirOf(name) .. snaps[i]) or "" end
    end
    local key = pic.src .. "|" .. width .. "|" .. table.concat(colors, ",") .. (sources and "|" .. table.concat(snaps, ",") or "")
    local id = hash(key)
    data.strips = data.strips or {}
    local rec = data.strips[id]
    if rec and FILEMAN:DoesFileExist(dirOf(name) .. rec.file) then return rec end
    local file, w, h, sw, sh = CompOskStrip(rawDirOf(name) .. pic.src, dirOf(name) .. "img/strip_" .. id, colors, width, sources)
    if not file then return nil end
    rec = {file = "img/" .. file, w = w, h = h, sw = sw, sh = sh, n = #colors}
    data.strips[id] = rec
    return rec
end

-- paints every column's notes in the chosen colours, writes the noteskin's
-- files and removes strips nothing uses any more
function O.rebuild(name)
    local data = O.load(name)
    if not data or CompOskStrip == nil then return end
    writeNoteskinFiles(name, data)
    local used = {}
    for _, km in pairs(data.keys or {}) do
        for col, c in ipairs(km.columns or {}) do
            local colors = noteColors(data, km, col)
            local body = {bodyColor(data, km, col)}
            c.strips = {
                note = strip(name, data, c.note, colors, 0, c.noteSnaps),
                head = strip(name, data, c.head or c.note, colors, 0, c.head and c.headSnaps or c.noteSnaps),
                body = body[1] ~= "" and strip(name, data, c.body, body, O.UNIT) or nil,
                tail = body[1] ~= "" and strip(name, data, c.tail, body, O.UNIT) or nil,
            }
            for _, r in pairs(c.strips) do used[r.file] = true end
        end
    end
    local imgDir = dirOf(name) .. "img/"
    FILEMAN:FlushDirCache(imgDir)
    for _, f in ipairs(FILEMAN:GetDirListing(imgDir, false, false)) do
        if f:sub(1, 6) == "strip_" and not used["img/" .. f] then CompOskRemove(imgDir .. f) end
    end
    for id, r in pairs(data.strips or {}) do
        if not used[r.file] then data.strips[id] = nil end
    end
    data.version = O.DATA_VERSION
    O.save(name, data)
end

-- name, or "name (2)", "name (3)"... so no installed skin is overwritten
function O.freeName(name)
    -- comp writes the skin into every game's noteskins, so no game may
    -- have a noteskin of that name
    local function taken(n)
        if O.load(n) ~= nil then return true end
        for _, game in ipairs(O.GAMES) do
            local dir = "/NoteSkins/" .. game .. "/" .. n .. "/"
            if FILEMAN:DoesFileExist(dir .. "NoteSkin.lua") or FILEMAN:DoesFileExist(dir .. "metrics.ini") then
                return true
            end
        end
        return false
    end
    if not taken(name) then return name end
    for i = 2, 999 do
        local n = name .. " (" .. i .. ")"
        if not taken(n) then return n end
    end
    return name
end

-- saves skin name, with all its edits, as a new skin called newName (the
-- old one is left as it is). Returns the new noteskin name or nil, error.
function O.saveAs(name, newName)
    local data = O.load(name)
    if not data then return nil, "no such skin" end
    if CompOskCopyDir == nil then return nil, "this build of comp can't copy skins" end
    newName = COMP.safeName(newName or "")
    if newName == "" then return nil, "the name is empty" end
    if O.freeName(newName) ~= newName then return nil, "a skin called " .. newName .. " already exists" end
    local copy = COMP.jsonDecode(COMP.jsonEncode(data))
    local rawFrom = O.RAW_DIR .. (data.raw or name) .. "/"
    local rawTo = O.RAW_DIR .. newName .. "/"
    if not CompOskCopyDir(rawFrom, rawTo) then return nil, "could not copy the skin's pictures" end
    CompOskCopyDir(dirOf(name) .. "img/", dirOf(newName) .. "img/")
    copy.name, copy.raw, copy.title, copy.builtin = newName, newName, newName, nil
    cache[newName:lower()] = copy
    O.rebuild(newName)
    for _, game in ipairs(O.GAMES) do FILEMAN:FlushDirCache("/NoteSkins/" .. game .. "/") end
    GAMESTATE:RefreshNoteSkinData()
    return newName
end

-- deletes an imported skin: its noteskin folders, and its raw pictures
-- unless another skin was made from the same ones. comp's own skin stays.
-- If it was the skin in use, comp's own skin is used instead.
function O.delete(name)
    local data = O.load(name)
    if not data then return nil, "no such skin" end
    name = data.name or name
    if data.builtin or name:lower() == O.BUILTIN.name:lower() then
        return nil, "comp's own skin can't be deleted"
    end
    if CompOskRemoveDir == nil then return nil, "this build of comp can't delete skins" end
    local raw = (data.raw or name):lower()
    local shared = false
    for _, s in ipairs(O.installed()) do
        local n = O.nameOfNoteskin(s)
        local d = n and n:lower() ~= name:lower() and O.load(n)
        if d and (d.raw or n):lower() == raw then shared = true end
    end
    if O.sameSkin(O.currentNoteskin(), name) then
        O.apply(O.ensureBuiltin() or O.BUILTIN.name)
    end
    local removed = false
    -- the dance folder last: removing another game's folder needs its
    -- comp-skin.json
    for i = #O.GAMES, 1, -1 do
        local game = O.GAMES[i]
        if CompOskRemoveDir("/NoteSkins/" .. game .. "/" .. name) then removed = true end
        FILEMAN:FlushDirCache("/NoteSkins/" .. game .. "/")
    end
    if not removed then return nil, "could not delete the skin's folder" end
    if not shared then CompOskRemoveDir(O.RAW_DIR .. (data.raw or name)) end
    cache[name:lower()] = nil
    GAMESTATE:RefreshNoteSkinData()
    return true
end

-- makes sure comp's own skin is installed (and up to date with this
-- version's pictures)
function O.ensureBuiltin()
    local name = O.BUILTIN.name
    local data = O.load(name)
    local ver = THEMEINFO and THEMEINFO.Version or "?"
    if data and data.builtin == ver then return name end
    local old = data
    local skin = O.import(O.BUILTIN.path, true)
    data = O.load(name)
    if data then
        -- keep the player's edits when the pictures are refreshed
        if old then
            data.params = old.params or data.params
            for k, km in pairs(old.keys or {}) do
                local nk = data.keys[k]
                for c, oc in ipairs(km.columns or {}) do
                    if nk and nk.columns[c] then nk.columns[c].color = oc.color end
                end
            end
        end
        data.builtin = ver
        cache[name:lower()] = data
        O.rebuild(name)
    end
    return skin
end

---------------------------------------------------------------------------
-- making a comp skin from an installed noteskin

local NS_DIR = "/NoteSkins/dance/"

-- the noteskins you have that a comp skin can be made from
function O.noteskinsToEdit()
    local out = {}
    FILEMAN:FlushDirCache(NS_DIR)
    for _, n in ipairs(FILEMAN:GetDirListing(NS_DIR, true, false)) do
        if not O.isOskNoteskin(n) and n:lower() ~= "common"
            and (FILEMAN:DoesFileExist(NS_DIR .. n .. "/metrics.ini") or FILEMAN:DoesFileExist(NS_DIR .. n .. "/NoteSkin.lua")) then
            out[#out + 1] = n
        end
    end
    table.sort(out, function(a, b) return a:lower() < b:lower() end)
    return out
end

-- "_Down Tap Note 1x8 (doubleres).png" -> "down tap note", 1, 8, hints;
-- hints: the drawn size the name asks for ({resW = 90} for "(res 90x90)",
-- {double = true} for "(doubleres)")
local function pictureName(file)
    local base = file:lower():match("^(.*)%.png$") or file:lower():match("^(.*)%.jpe?g$")
    if base == nil then return nil end
    local hints = {resW = tonumber(base:match("%(res%s*([%d%.]+)x[%d%.]+%)")), double = base:find("(doubleres)", 1, true) ~= nil}
    base = base:gsub("%b()", "")
    local cols, rows = 1, 1
    local rest, c, r = base:match("^(.-)%s+(%d+)x(%d+)%s*$")
    if rest then base, cols, rows = rest, tonumber(c), tonumber(r) end
    base = trim(base:gsub("^_+", ""):gsub("%s+", " "))
    return base, cols, rows, hints
end

-- metrics.ini values (first one wins) and the noteskins it falls back on
local function noteskinChain(skin)
    local chain, metrics, rotate = {}, {}, nil
    local seen = {}
    local cur = skin
    while cur and not seen[cur:lower()] and cur:lower() ~= "common" and #chain < 6 do
        seen[cur:lower()] = true
        local dir = NS_DIR .. cur .. "/"
        FILEMAN:FlushDirCache(dir)
        if #FILEMAN:GetDirListing(dir, false, false) == 0 then break end
        chain[#chain + 1] = dir
        for line in ((COMP.readFile(dir .. "metrics.ini") or "") .. "\n"):gmatch("([^\n]*)\n") do
            local k, v = line:gsub("\r$", ""):match("^%s*([%w]+)%s*=%s*(.-)%s*$")
            if k and metrics[k:lower()] == nil then metrics[k:lower()] = v end
        end
        if rotate == nil then
            local lua = COMP.readFile(dir .. "NoteSkin.lua") or ""
            local tbl = lua:match("[%.%s]Rotate%s*=%s*(%b{})")
            if tbl then
                rotate = {}
                for b, deg in tbl:gmatch("(%w+)%s*=%s*(%-?[%d%.]+)") do rotate[b:lower()] = tonumber(deg) end
            end
        end
        cur = metrics.fallbacknoteskin
        metrics.fallbacknoteskin = nil
    end
    return chain, metrics, rotate or {}
end

-- which picture names a part may have, most specific first
local PART_NAMES = {
    note = {"tap note", "note", "arrow"},
    head = {"hold head active", "hold head", "hold active"},
    body = {"hold body active", "hold body"},
    tail = {"hold bottomcap active", "hold bottomcap"},
    key = {"receptor", "go receptor", "go receptor go"},
}
local TURNS = {note = true, head = true, key = true}
-- the dance buttons of each key count (7K reuses them)
local NS_BUTTONS = {
    [4] = {"Left", "Down", "Up", "Right"},
    [6] = {"Left", "UpLeft", "Down", "Up", "UpRight", "Right"},
    [7] = {"Left", "Down", "Up", "Down", "Up", "Down", "Right"},
}

-- the pictures of noteskin skin (and the noteskins it falls back on):
-- picture name -> {path, cols, rows, hints}; plus its metrics and Rotate table.
-- nil if the noteskin isn't there.
local function scanNoteskin(skin)
    local chain, metrics, rotate = noteskinChain(skin)
    if #chain == 0 then return nil end
    local files = {}
    for _, dir in ipairs(chain) do
        FILEMAN:FlushDirCache(dir)
        for _, f in ipairs(FILEMAN:GetDirListing(dir, false, false)) do
            local n, c, r, hints = pictureName(f)
            if n and files[n] == nil then files[n] = {path = dir .. f, cols = c, rows = r, hints = hints} end
        end
    end
    -- the picture of part for button (the "Down" one, turned, if the
    -- noteskin draws only that); second value: it was borrowed
    local function findPart(button, part)
        for _, b in ipairs({button:lower(), "down", ""}) do
            for _, e in ipairs(PART_NAMES[part]) do
                local pic = files[b == "" and e or (b .. " " .. e)]
                if pic then return pic, b ~= button:lower() end
            end
        end
        return nil
    end
    return {files = files, metrics = metrics, rotate = rotate, find = findPart}
end

-- how wide the game draws one frame of pic, w x h pixels after turning deg:
-- "(res WxH)" names the size of the whole picture, "(doubleres)" halves it
local function drawnWidth(pic, w, h, deg)
    local frameW = (deg % 180 ~= 0) and h or w
    local factor = 1
    if pic.hints and pic.hints.resW and frameW > 0 then
        factor = pic.hints.resW / (frameW * pic.cols)
    elseif pic.hints and pic.hints.double then
        factor = 0.5
    end
    return w * factor
end

-- the parts whose drawn size a copy keeps (data.sizes: 1 = one column)
local SIZE_PARTS = {note = "note", key = "key", body = "body"}

function O.parseSizes(text)
    local out = {}
    for k, v in tostring(text):gmatch("(%a+)%s*=%s*([%d%.]+)") do
        if SIZE_PARTS[k] and tonumber(v) and tonumber(v) > 0 then out[k] = tonumber(v) end
    end
    return next(out) and out or nil
end

local function formatSizes(sizes)
    local out = {}
    for _, k in ipairs({"note", "key", "body"}) do
        if sizes[k] then out[#out + 1] = string.format("%s=%.4f", k, sizes[k]) end
    end
    return table.concat(out, ",")
end

-- the drawn sizes of noteskin skin's notes, receptors and long note bodies
-- (its first 4K column), measured from its pictures; nil if it isn't there
function O.noteskinSizes(skin)
    if CompOskCut == nil then return nil end
    local ns = scanNoteskin(skin)
    if ns == nil then return nil end
    local tmp = O.RAW_DIR .. "_measure.png"
    local sizes = {}
    for part in pairs(SIZE_PARTS) do
        local pic = ns.find("Left", part)
        if pic then
            local w, h = CompOskCut(pic.path, tmp, pic.cols, pic.rows, 0, 0)
            if w and w > 0 then sizes[part] = drawnWidth(pic, w, h, 0) / O.UNIT end
        end
    end
    if CompOskRemove then CompOskRemove(tmp) end
    return next(sizes) and sizes or nil
end

-- makes a comp skin called newName (an editable copy) from installed
-- noteskin skin. The noteskin itself is left as it is. Only the skin
-- editor's "save a copy" calls this. Returns the noteskin name or nil, error.
function O.fromNoteskin(skin, newName)
    if CompOskCut == nil then return nil, "this build of comp can't read noteskins" end
    local name = COMP.safeName(newName or skin)
    if name == "" then return nil, "the name is empty" end
    if O.freeName(name) ~= name then return nil, "a skin called " .. name .. " already exists" end
    local ns = scanNoteskin(skin)
    if ns == nil then return nil, "noteskin not found" end
    local metrics, rotate = ns.metrics, ns.rotate
    local snapsOf = {
        note = (tonumber(metrics.tapnotenotecolortexturecoordspacingy) or 0) > 0,
        head = (tonumber(metrics.holdheadnotecolortexturecoordspacingy) or 0) > 0,
    }

    local rawDir = O.RAW_DIR .. name .. "/"
    if CompOskRemoveDir then CompOskRemoveDir(O.RAW_DIR .. name) end

    local made, n = {}, 0
    local sizes = {}
    -- saves frame of a picture, turned; returns its raw name and size
    local function cut(pic, frame, deg)
        local id = pic.path .. "|" .. frame .. "|" .. deg
        if made[id] == nil then
            n = n + 1
            local rel = "p" .. n
            local w, h = CompOskCut(pic.path, rawDir .. rel .. ".png", pic.cols, pic.rows, frame, deg)
            made[id] = w and {rel = rel, w = w, h = h, drawn = drawnWidth(pic, w, h, deg)} or false
        end
        return made[id] or nil
    end

    local ini = {"[General]", "Name: " .. name, "", "[comp]", "Anchor: center", "Tail: attached", "Base: " .. skin}
    local sizesAt = #ini + 1
    ini[sizesAt] = ""
    ini[#ini + 1] = ""
    for _, keys in ipairs(O.KEYMODES) do
        local widths, sec, keyH = {}, {}, nil
        for c, button in ipairs(NS_BUTTONS[keys]) do
            local i = c - 1
            widths[c] = O.UNIT
            local tags = {note = "NoteImage" .. i, head = "NoteImage" .. i .. "H", body = "NoteImage" .. i .. "L",
                tail = "NoteImage" .. i .. "T", key = "KeyImage" .. i}
            for _, part in ipairs({"note", "head", "body", "tail", "key"}) do
                local pic, borrowed = ns.find(button, part)
                if pic then
                    local deg = (TURNS[part] and borrowed) and (rotate[button:lower()] or 0) or 0
                    local one = cut(pic, 0, deg)
                    if one then
                        sec[#sec + 1] = tags[part] .. ": " .. one.rel
                        if SIZE_PARTS[part] and sizes[part] == nil and one.drawn > 0 then
                            sizes[part] = one.drawn / O.UNIT
                        end
                        if part == "key" and keyH == nil then keyH = O.UNIT * one.h / one.w end
                        local frames = pic.cols * pic.rows
                        if snapsOf[part] and frames > 1 then
                            local list = {}
                            for k = 1, 8 do
                                local f = cut(pic, math.min(k, frames) - 1, deg)
                                list[k] = f and f.rel or one.rel
                            end
                            -- the snap pictures go by a name of their own
                            local prefix = "s" .. one.rel .. "-"
                            for k = 1, 8 do
                                CompOskCut(rawDir .. list[k] .. ".png", rawDir .. prefix .. k .. ".png", 1, 1, 0, 0)
                            end
                            sec[#sec + 1] = "Comp" .. (part == "note" and "Note" or "Head") .. "Snaps" .. i .. ": " .. prefix
                        end
                    end
                end
            end
        end
        -- receptors sit centred on the hit line, as in Etterna
        local hp = math.floor(480 - (keyH or O.UNIT) / 2 + 0.5)
        ini[#ini + 1] = "[Mania]"
        ini[#ini + 1] = "Keys: " .. keys
        ini[#ini + 1] = "ColumnWidth: " .. table.concat(widths, ",")
        ini[#ini + 1] = "HitPosition: " .. hp
        for _, l in ipairs(sec) do ini[#ini + 1] = l end
        ini[#ini + 1] = ""
    end
    if n == 0 then return nil, "no note pictures found in " .. skin end
    ini[sizesAt] = "Sizes: " .. formatSizes(sizes)
    COMP.writeFile(rawDir .. "skin.ini", table.concat(ini, "\n"))
    FILEMAN:FlushDirCache(rawDir)
    return O.importRaw(rawDir, name, false)
end

---------------------------------------------------------------------------
-- backups: a copy of a skin before the editor first changes it

local function stamp()
    return string.format("%04d-%02d-%02d %02d%02d%02d", Year(), MonthOfYear() + 1, DayOfMonth(), Hour(), Minute(), Second())
end

-- copies skin name (its comp-skin.json, pictures and raw pictures) to
-- Save/comp_skin_backups/<name>/<time>/ and keeps the last O.BACKUPS.
-- Returns the backup's folder or nil.
function O.backup(name)
    local data = O.load(name)
    if not data or CompOskCopyDir == nil then return nil end
    local root = O.BACKUP_DIR .. name .. "/"
    local dir = root .. stamp() .. "/"
    if not CompOskCopyDir(dirOf(name), dir .. "noteskin/") then return nil end
    CompOskCopyDir(rawDirOf(name), dir .. "raw/")
    FILEMAN:FlushDirCache(root)
    local all = FILEMAN:GetDirListing(root, true, false)
    table.sort(all)
    for i = 1, #all - O.BACKUPS do CompOskRemoveDir(root .. all[i]) end
    return dir
end

---------------------------------------------------------------------------
-- applying a skin

local LEVELS = {"ModsLevel_Preferred", "ModsLevel_Stage", "ModsLevel_Song", "ModsLevel_Current"}

function O.setNoteskin(skin)
    local ps = GAMESTATE:GetPlayerState()
    for _, lv in ipairs(LEVELS) do
        local po = ps:GetPlayerOptions(lv)
        po:NoteSkin(skin)
    end
    MESSAGEMAN:Broadcast("UpdateVisibleSkin", {name = skin})
    MESSAGEMAN:Broadcast("CompSkinEdited")
end

function O.currentNoteskin()
    return GAMESTATE:GetPlayerState():GetPlayerOptions("ModsLevel_Preferred"):NoteSkin()
end

-- the judgment picture for this profile
function O.setJudgment(file)
    local profile = PROFILEMAN:GetProfile(PLAYER_1)
    if profile == nil or setAssetsByType == nil then return end
    setAssetsByType("judgment", profile:GetGUID(), file)
end

-- make an imported skin the one in use (noteskin and, if it has them and
-- the player wants them, its judgements)
function O.apply(skin)
    O.setNoteskin(skin)
    local data = O.load(O.nameOfNoteskin(skin) or "")
    if data and data.judgment and O.param(data, "skinJudgments") then
        O.setJudgment(data.judgment)
    end
end

---------------------------------------------------------------------------
-- building the noteskin

local BLANK = "/NoteSkins/common/common/_blank.png"

local function isReverse()
    local ok, r = pcall(function()
        return GAMESTATE:GetPlayerState():GetCurrentPlayerOptions():UsingReverse()
    end)
    return ok and r or false
end

local function stylesKeys()
    local style = GAMESTATE:GetCurrentStyle()
    return style and style:ColumnsPerPlayer() or 4
end

-- column and key count of a noteskin button
local function columnOf(button)
    local n = tonumber(tostring(button):match("^Key(%d+)$"))
    if n then return n, 7 end
    local keys = stylesKeys()
    local map = BUTTON_COLUMNS[keys] or BUTTON_COLUMNS[4]
    local c = map[button]
    if c and keys == 6 then return c, 6 end
    return c, 4
end

function O.pathOf(name, pic)
    return pic and (dirOf(name) .. pic.file) or nil
end
local pathOf = O.pathOf

local function sprite(path, init)
    return Def.Sprite {
        Texture = path or BLANK,
        InitCommand = init,
    }
end

-- osu! units -> noteskin units for a column
local function unitScale(km, col)
    return O.UNIT / ((km.columnWidth and km.columnWidth[col]) or 30)
end

function O.hitPosition(data, km)
    local hp = O.param(data, "hitPosition")
    return type(hp) == "number" and hp or km.hitPosition or 402
end

-- how to draw a picture: a plain one, or a colour strip (rect: the first
-- copy; the engine moves to the others by snap)
local function drawable(name, pic, rec)
    if rec then
        local d = {path = dirOf(name) .. rec.file}
        if rec.n > 1 then
            d.rect = {0, 0, rec.w / rec.sw, rec.h / rec.sh}
            d.step = 1 / rec.n
            d.size = {O.UNIT, O.UNIT * rec.h / rec.w}
        end
        return d
    end
    return pic and {path = pathOf(name, pic)} or nil
end

-- shows drawable d on a sprite; frame (0-based) picks a colour copy, for
-- previews (in play the engine does it)
function O.showOn(self, d, frame)
    if d == nil then self:visible(false) return end
    self:visible(true):Load(d.path)
    if d.rect then
        local off = (frame or 0) * d.step
        self:customtexturerect(d.rect[1], d.rect[2] + off, d.rect[3], d.rect[4] + off)
        self:setsize(d.size[1], d.size[2])
    end
end

local function drawn(d, init)
    return Def.Sprite {
        Texture = d and d.path or BLANK,
        InitCommand = function(self)
            if d and d.rect then
                self:customtexturerect(unpack(d.rect)):setsize(d.size[1], d.size[2])
            end
            if init then init(self) end
        end,
    }
end
O.drawn = drawn

-- everything about how one column looks, worked out once: the noteskin
-- and the skin editor's preview both draw from this.
-- down: notes fall (Etterna's Reverse, osu!'s usual direction)
function O.look(name, data, keys, col, down)
    local km = O.keymode(data, keys)
    local c = km and km.columns[col]
    if c == nil then return nil end
    local scale = unitScale(km, col)
    local bottom = (480 - O.hitPosition(data, km)) * scale
    local keyZoom = O.param(data, "keyScale")
    local keyOffset = O.param(data, "keyOffset")
    local st = c.strips or {}
    local size = data.sizes or {}
    keyZoom = keyZoom * (size.key or 1)
    -- receptors grow and shrink around the hit line: the point of the key
    -- picture that sits on it
    local keyV = 1
    local kp = c.key or c.keyDown
    if kp and kp.w and kp.w > 0 then
        local kh = O.UNIT * kp.h / kp.w
        if kh > 0 then keyV = math.max(0, math.min(1, (kh - bottom) / kh)) end
    end
    local light = function(pic)
        return pic and {path = pathOf(name, pic), zoom = scale * O.param(data, "explosionScale") * (pic.x2 and 0.5 or 1)} or nil
    end
    return {
        note = drawable(name, c.note, st.note), head = drawable(name, c.head or c.note, st.head),
        body = drawable(name, c.body, st.body), tail = drawable(name, c.tail, st.tail),
        key = pathOf(name, c.key), keyDown = pathOf(name, c.keyDown), hint = pathOf(name, c.hint),
        noteV = O.param(data, "anchor") == "center" and 0.5 or (down and 1 or 0),
        noteZoom = O.param(data, "noteScale") * (size.note or 1),
        bodyScale = O.param(data, "bodyScale") * (size.body or 1),
        keyV = keyV,
        keyY = down and keyOffset or -keyOffset,
        keyZoom = keyZoom,
        keyZoomY = down and keyZoom or -keyZoom,
        showKeys = O.param(data, "showKeys"),
        feedback = O.param(data, "receptorFeedback"),
        laneAlpha = O.param(data, "laneAlpha"),
        laneColor = color(O.param(data, "laneColor") or "#000000"),
        explosions = O.param(data, "explosions"),
        tailAttached = O.param(data, "tailAttached"),
        lightN = light(km.lightN), lightL = light(km.lightL),
    }
end

-- one part of the notefield for column col. opts.reverse overrides the
-- player's scroll direction
function O.part(name, data, keys, col, element, opts)
    opts = opts or {}
    local down = opts.reverse
    if down == nil then down = isReverse() end
    local L = O.look(name, data, keys, col, down)
    if L == nil then return nil end

    -- sized, not zoomed: the engine sets the zoom of the notes it draws
    local function notePic(d)
        return drawn(d, function(self)
            self:valign(L.noteV)
            if L.noteZoom ~= 1 then self:setsize(self:GetWidth() * L.noteZoom, self:GetHeight() * L.noteZoom) end
        end)
    end

    local el = element:lower()
    if element == "Tap Note" then
        return notePic(L.note)
    elseif element:find("Head") then
        return notePic(L.head)
    elseif element:find("Body") then
        -- the engine draws the body at the sprite's own width
        return Def.Sprite {
            Texture = L.body and L.body.path or BLANK,
            InitCommand = function(self)
                if L.bodyScale ~= 1 then self:setsize(self:GetWidth() * L.bodyScale, self:GetHeight()) end
            end,
        }
    elseif el:find("bottomcap") or el:find("topcap") then
        return Def.Sprite {Texture = BLANK}
    elseif el:find("tail") then
        -- the tail picture sits centred on the end of the long note, over
        -- the body, pointing away from it: turned over when notes fall
        -- (downscroll), as drawn when they rise
        if L.tail == nil then return Def.Sprite {Texture = BLANK} end
        -- in a frame: the engine sets the zoom of the actor it draws, which
        -- would undo the flip on the picture itself
        return Def.ActorFrame {
            drawn(L.tail, function(self)
                self:zoomx(L.bodyScale):zoomy(down and -1 or 1)
                -- a noteskin's bottom cap starts at the end, past the body
                if L.tailAttached then self:valign(0) end
            end),
        }
    elseif element == "Receptor" then
        local function keyPic(path, pressed)
            return sprite(path, function(self)
                self:valign(L.keyV):zoomx(L.keyZoom):zoomy(L.keyZoomY):y(L.keyY)
                self:visible(L.showKeys and path ~= nil and not pressed)
            end) .. {Name = pressed and "KeyDown" or "Key"}
        end
        local pressable = L.showKeys and L.feedback and L.keyDown ~= nil
        return Def.ActorFrame {
            PressCommand = function(self)
                if not pressable then return end
                self:GetChild("Key"):visible(false)
                self:GetChild("KeyDown"):visible(true)
            end,
            LiftCommand = function(self)
                if not pressable then return end
                self:GetChild("Key"):visible(L.key ~= nil)
                self:GetChild("KeyDown"):visible(false)
            end,
            Def.Quad {
                InitCommand = function(self)
                    self:zoomto(O.UNIT, 4000):diffuse(L.laneColor):diffusealpha(L.laneAlpha):visible(L.laneAlpha > 0)
                end,
            },
            keyPic(L.key, false),
            keyPic(L.keyDown, true),
            sprite(L.hint, function(self) self:visible(L.showKeys and L.hint ~= nil) end),
        }
    elseif element == "Explosion" then
        if not L.explosions then return Def.Actor {} end
        local function light(l)
            if l == nil then return Def.Actor {} end
            return sprite(l.path, function(self)
                self:blend("BlendMode_Add"):zoom(l.zoom):diffusealpha(0)
            end)
        end
        local flash = function(self)
            if L.lightN == nil then return end
            local z = L.lightN.zoom
            self:finishtweening():diffusealpha(1):zoom(z * 1.05):decelerate(0.22):diffusealpha(0):zoom(z)
        end
        local on = function(self) self:finishtweening():diffusealpha(1) end
        local off = function(self) self:finishtweening():diffusealpha(0) end
        return Def.ActorFrame {
            light(L.lightN) .. {W1Command = flash, W2Command = flash, W3Command = flash, W4Command = flash, W5Command = flash},
            light(L.lightL) .. {HoldingOnCommand = on, HoldingOffCommand = off, RollOnCommand = on, RollOffCommand = off},
        }
    end
    return nil
end

-- called by every imported skin's NoteSkin.lua
function O.noteskin(name, ret)
    local fallbackLoad = ret.Load
    ret.Load = function()
        local button, element = Var "Button", Var "Element"
        local data = O.load(name)
        local col, keys = columnOf(button)
        local actor = data and col and O.part(name, data, keys, col, element)
        if actor then return actor end
        return fallbackLoad()
    end
    return ret
end

---------------------------------------------------------------------------
-- playfield width (any noteskin): Rebirth's per-keymode notefield size.
-- Columns are widened (NoteFieldWidth) and moved apart by the same amount
-- (NoteFieldSpacing), so they stay side by side.

COMP.playfield = {}
local P = COMP.playfield

local function sizesOf(keys)
    local pc = playerConfig and playerConfig:get_data()
    return pc and pc.GameplaySizes and pc.GameplaySizes[keys .. "K"]
end

function P.width(keys)
    local s = sizesOf(keys)
    return s and tonumber(s.NoteFieldWidth) or 1
end

function P.setWidth(keys, w)
    local s = sizesOf(keys)
    if s == nil then return end
    w = math.max(0.5, math.min(2, math.floor(w * 100 + 0.5) / 100))
    s.NoteFieldWidth = w
    s.NoteFieldSpacing = O.UNIT * (w - 1)
    playerConfig:set_dirty()
    playerConfig:save()
end

---------------------------------------------------------------------------
-- skins made by an older comp get this version's noteskin files once

-- skins made by comp 0.5.1 or older are in "comp <name>" folders: they
-- move to "<name>" (comp's own "comp Default" becomes "comp"). A profile
-- that still names the old noteskin gets the new one (PlayerOptions.cpp).
local function unprefix()
    if CompOskCopyDir == nil or CompOskRemoveDir == nil or CompOskStrip == nil then return false end
    local root = "/NoteSkins/dance/"
    FILEMAN:FlushDirCache(root)
    local moved = false
    for _, old in ipairs(FILEMAN:GetDirListing(root, true, false)) do
        local text = old:sub(1, #LEGACY_PREFIX):lower() == LEGACY_PREFIX
            and COMP.readFile(root .. old .. "/comp-skin.json")
        local data = text and COMP.jsonDecode(text)
        if type(data) == "table" then
            local new = data.builtin and O.BUILTIN.name or O.freeName(COMP.safeName(old:sub(#LEGACY_PREFIX + 1)))
            if new ~= "" and O.load(new) == nil and CompOskCopyDir(root .. old .. "/", dirOf(new)) then
                cache[new:lower()] = nil
                if O.load(new) then
                    -- the other games' folders first: removing one needs
                    -- the dance folder's comp-skin.json
                    for i = #O.GAMES, 1, -1 do
                        CompOskRemoveDir("/NoteSkins/" .. O.GAMES[i] .. "/" .. old)
                    end
                    local d = O.load(new)
                    if d.builtin or (d.title or "") == (d.name or "") then d.title = new end
                    d.name = new
                    O.rebuild(new)
                    moved = true
                end
            end
        end
    end
    return moved
end

local function migrate()
    if CompOskStrip == nil then return end
    local changed = unprefix()
    for _, n in ipairs(NOTESKIN:GetNoteSkinNames()) do
        local name = O.isOskNoteskin(n) and O.nameOfNoteskin(n)
        local data = name and O.load(name)
        if data and (data.version or 0) < O.DATA_VERSION then
            -- copies made before version 7 were drawn one column wide
            if data.base and data.sizes == nil and (data.version or 0) < 7 then
                data.sizes = O.noteskinSizes(data.base)
            end
            O.rebuild(name)
            changed = true
        end
    end
    if changed then GAMESTATE:RefreshNoteSkinData() end
end
local ok, err = pcall(migrate)
if not ok then Warn("comp skins: " .. tostring(err)) end
