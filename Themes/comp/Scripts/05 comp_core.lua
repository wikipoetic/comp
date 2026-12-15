-- comp core: shared helpers for the comp theme.
-- Loaded after all of Rebirth's scripts (Rebirth is comp's fallback theme).

COMP = COMP or {}

-- where comp keeps its own files, next to Rebirth-style settings
COMP.SETTINGS_DIR = "Save/" .. THEME:GetRealThemeDisplayName() .. "_settings/"
COMP.PRESET_DIR = COMP.SETTINGS_DIR .. "presets/"
COMP.IMPORT_DIR = COMP.SETTINGS_DIR .. "import/"
COMP.EXPORT_DIR = "Exports/"
COMP.PRESET_EXT = ".compreset"

COMP.DEFAULT_ACCENT = "#F4B6C8" -- pastel pink

---------------------------------------------------------------------------
-- files

function COMP.readFile(path)
    local f = RageFileUtil.CreateRageFile()
    local data = nil
    if f:Open(path, 1) then
        data = f:Read()
        f:Close()
    end
    f:destroy()
    return data
end

function COMP.writeFile(path, data)
    local f = RageFileUtil.CreateRageFile()
    local ok = false
    if f:Open(path, 2) then
        f:Write(data)
        f:Close()
        ok = true
    else
        Warn("comp: could not write " .. path)
    end
    f:destroy()
    return ok
end

-- file names (not paths) in a folder that end in ext
function COMP.listFiles(dir, ext)
    FILEMAN:FlushDirCache(dir)
    local out = {}
    for _, name in ipairs(FILEMAN:GetDirListing(dir)) do
        if ext == nil or name:lower():sub(-#ext) == ext:lower() then
            out[#out + 1] = name
        end
    end
    table.sort(out, function(a, b) return a:lower() < b:lower() end)
    return out
end

-- a name that is safe as a file name
function COMP.safeName(name)
    name = tostring(name or ""):gsub("^%s+", ""):gsub("%s+$", "")
    name = name:gsub("[\\/:%*%?\"<>|]", "_")
    return name
end

---------------------------------------------------------------------------
-- JSON (only what presets need: tables, strings, numbers, booleans)

local function jsonEscape(s)
    return s:gsub('[%c"\\]', function(c)
        local map = {['"'] = '\\"', ['\\'] = '\\\\', ['\n'] = '\\n', ['\r'] = '\\r', ['\t'] = '\\t'}
        return map[c] or string.format("\\u%04x", c:byte())
    end)
end

local function isArray(t)
    local n = 0
    for k, _ in pairs(t) do
        if type(k) ~= "number" then return false end
        n = n + 1
    end
    return n == #t
end

local function encode(v, indent, depth)
    local t = type(v)
    if t == "nil" then return "null" end
    if t == "boolean" then return tostring(v) end
    if t == "number" then
        if v ~= v or v == math.huge or v == -math.huge then return "0" end
        if v == math.floor(v) and math.abs(v) < 1e15 then return string.format("%d", v) end
        return string.format("%.6g", v)
    end
    if t == "string" then return '"' .. jsonEscape(v) .. '"' end
    if t ~= "table" then return "null" end

    local pad = string.rep(indent, depth + 1)
    local close = string.rep(indent, depth)
    local parts = {}
    if isArray(v) and #v > 0 then
        for _, item in ipairs(v) do
            parts[#parts + 1] = pad .. encode(item, indent, depth + 1)
        end
        return "[\n" .. table.concat(parts, ",\n") .. "\n" .. close .. "]"
    end
    local keys = {}
    for k, _ in pairs(v) do keys[#keys + 1] = tostring(k) end
    table.sort(keys)
    for _, k in ipairs(keys) do
        local item = v[k]
        if item == nil then item = v[tonumber(k)] end
        parts[#parts + 1] = pad .. '"' .. jsonEscape(k) .. '": ' .. encode(item, indent, depth + 1)
    end
    if #parts == 0 then return "{}" end
    return "{\n" .. table.concat(parts, ",\n") .. "\n" .. close .. "}"
end

function COMP.jsonEncode(v)
    return encode(v, "  ", 0)
end

-- returns value or nil, error
function COMP.jsonDecode(s)
    if type(s) ~= "string" then return nil, "no data" end
    local pos = 1
    local decodeValue

    local function skip()
        pos = s:find("[^ \t\r\n]", pos) or (#s + 1)
    end
    local function fail(msg)
        error({msg = msg .. " at " .. pos})
    end
    local function decodeString()
        pos = pos + 1
        local buf = {}
        while true do
            local c = s:sub(pos, pos)
            if c == "" then fail("unterminated string") end
            if c == '"' then pos = pos + 1 break end
            if c == "\\" then
                local e = s:sub(pos + 1, pos + 1)
                local map = {['"'] = '"', ['\\'] = '\\', ['/'] = '/', b = "\b", f = "\f", n = "\n", r = "\r", t = "\t"}
                if map[e] then
                    buf[#buf + 1] = map[e]
                    pos = pos + 2
                elseif e == "u" then
                    local code = tonumber(s:sub(pos + 2, pos + 5), 16) or 63
                    if code < 128 then
                        buf[#buf + 1] = string.char(code)
                    elseif code < 2048 then
                        buf[#buf + 1] = string.char(192 + math.floor(code / 64), 128 + code % 64)
                    else
                        buf[#buf + 1] = string.char(224 + math.floor(code / 4096), 128 + math.floor(code / 64) % 64, 128 + code % 64)
                    end
                    pos = pos + 6
                else
                    fail("bad escape")
                end
            else
                buf[#buf + 1] = c
                pos = pos + 1
            end
        end
        return table.concat(buf)
    end
    decodeValue = function()
        skip()
        local c = s:sub(pos, pos)
        if c == "{" then
            pos = pos + 1
            local obj = {}
            skip()
            if s:sub(pos, pos) == "}" then pos = pos + 1 return obj end
            while true do
                skip()
                if s:sub(pos, pos) ~= '"' then fail("expected key") end
                local k = decodeString()
                skip()
                if s:sub(pos, pos) ~= ":" then fail("expected ':'") end
                pos = pos + 1
                obj[k] = decodeValue()
                skip()
                local d = s:sub(pos, pos)
                pos = pos + 1
                if d == "}" then return obj end
                if d ~= "," then fail("expected ',' or '}'") end
            end
        elseif c == "[" then
            pos = pos + 1
            local arr = {}
            skip()
            if s:sub(pos, pos) == "]" then pos = pos + 1 return arr end
            while true do
                arr[#arr + 1] = decodeValue()
                skip()
                local d = s:sub(pos, pos)
                pos = pos + 1
                if d == "]" then return arr end
                if d ~= "," then fail("expected ',' or ']'") end
            end
        elseif c == '"' then
            return decodeString()
        elseif s:sub(pos, pos + 3) == "true" then
            pos = pos + 4 return true
        elseif s:sub(pos, pos + 4) == "false" then
            pos = pos + 5 return false
        elseif s:sub(pos, pos + 3) == "null" then
            pos = pos + 4 return nil
        else
            local num = s:match("^-?%d+%.?%d*[eE]?[-+]?%d*", pos)
            if num == nil or num == "" then fail("unexpected character") end
            pos = pos + #num
            return tonumber(num)
        end
    end

    local ok, result = pcall(decodeValue)
    if not ok then
        return nil, type(result) == "table" and result.msg or tostring(result)
    end
    return result
end

---------------------------------------------------------------------------
-- settings

-- global (all profiles): Save/comp_settings/compConfig.lua
-- every key must be listed here: the loader drops keys that aren't
compConfig = create_setting("compConfig", "compConfig.lua", {
    AccentColor = COMP.DEFAULT_ACCENT,
    Skin = "Default", -- see 07 comp_skin.lua
    SnowInGameplay = false,
    ChristmasInDecember = false,
    -- font family (see 38 comp_fonts.lua)
    Font = "inter",
    -- song select: chart preview (Preview tab, Space, click the graph)
    ChartPreview = true,
    -- theme: accent colours and animation (see 37 comp_theme.lua)
    Theme = {Colors = "#F4B6C8", Mode = "solid", Speed = 1, Preset = "Sakura"},
    -- Discord Rich Presence (see 32 comp_discord.lua); every key must be here
    Discord = {
        gameplay = {details = "{title} - {artist}", state = "{rate} · {msd} MSD · {chartdan} · {skill}"},
        results = {details = "Results: {title}", state = "{wife} · {rate} · {msd} MSD · {chartdan}"},
        select = {details = "Choosing a song", state = "{dan} · {rating}"},
        menu = {details = "In the menus", state = "{custom}"},
        largeText = "{name} · {rating} · {dan}",
        CustomText = "",
        ShowMap = true,
        ShowRate = true,
        ShowMSD = true,
        ShowChartDan = true,
        ShowDan = true,
        ShowRating = true,
        ShowScore = true,
        Timer = true,
        Preset = "Default",
    },
}, -1)
compConfig:load()

-- per profile: LocalProfiles/<id>/comp_settings/compProfile.lua
compProfile = create_setting("compProfile", "compProfile.lua", {
    ActivePreset = "",
    -- unlocked achievements, "id=unix;id=unix" (see 35 comp_profile.lua)
    Achievements = "",
    -- badges shown on the profile card, "id;id;id" (empty: the best ones)
    FeaturedBadges = "",
}, -1)

local function profileSlot()
    return pn_to_profile_slot(PLAYER_1)
end

function COMP.loadProfileSettings()
    compProfile:load(profileSlot())
end

function COMP.getProfileSetting(key)
    local data = compProfile:get_data(profileSlot())
    return data and data[key]
end

function COMP.setProfileSetting(key, value)
    local slot = profileSlot()
    compProfile:get_data(slot)[key] = value
    compProfile:set_dirty(slot)
    compProfile:save(slot)
end

-- run comp's per-profile setup right after Rebirth loads the profile
-- (TITLE.HandleFinalGameStart: profile joined, playerConfig loaded)
COMP.profileLoadedHooks = COMP.profileLoadedHooks or {}
function COMP.onProfileLoaded(fn)
    COMP.profileLoadedHooks[#COMP.profileLoadedHooks + 1] = fn
end

if TITLE ~= nil and TITLE.HandleFinalGameStart ~= nil and not COMP.wrappedTitle then
    COMP.wrappedTitle = true
    local original = TITLE.HandleFinalGameStart
    TITLE.HandleFinalGameStart = function(self, ...)
        local alreadyStarted = self.triggeredFadeOut
        local result = original(self, ...)
        if not alreadyStarted then
            COMP.loadProfileSettings()
            for _, fn in ipairs(COMP.profileLoadedHooks) do
                local ok, err = pcall(fn)
                if not ok then Warn("comp: profile hook failed: " .. tostring(err)) end
            end
        end
        return result
    end
end

-- imported maps (packs made by Import Maps) carry their osu!/Quaver
-- difficulty name as the chart name; show that instead of "Hard" etc.
COMP.IMPORT_PACKS = {["osu!lazer"] = true, ["osu!"] = true, ["Quaver"] = true}

function COMP.importedChartName(steps)
    if steps == nil then return nil end
    local song = SONGMAN:GetSongFromSteps(steps)
    if song == nil or not COMP.IMPORT_PACKS[song:GetGroupName()] then return nil end
    local name = steps:GetChartName()
    if name == nil or name == "" then return nil end
    return name
end

-- the difficulty text for a chart: its imported name, else Rebirth's
function COMP.difficultyLabel(steps, short)
    local name = COMP.importedChartName(steps)
    if name then return name end
    local diff = getDifficulty(steps:GetDifficulty())
    return short and getShortDifficulty(diff) or diff
end
