-- comp Discord Rich Presence: the player's own templates.
--
-- The engine (GameState.cpp) calls CompDiscordPresence(info) whenever the
-- presence changes. info has the facts (context, title, artist, pack,
-- difficulty, rate, msd, skill, keys, chartkey, name, rating, wife) and the
-- built-in text as defaults; this returns {details, state, largeText, timer}.
--
-- Templates use {tokens}. A token with nothing to show (or switched off)
-- disappears, and so does the " · " next to it.

COMP.discord = {}
local DC = COMP.discord

DC.CONTEXTS = {
    {id = "gameplay", name = "Playing"},
    {id = "results", name = "Results"},
    {id = "select", name = "Song select"},
    {id = "menu", name = "Menus"},
}

-- the defaults live in compConfig's defaults (05 comp_core.lua)
DC.DEFAULTS = compConfig.default.Discord

-- switches that hide groups of tokens everywhere
DC.SWITCHES = {
    {key = "ShowMap", name = "Map name", tokens = {"title", "artist", "song", "pack", "diff"}},
    {key = "ShowRate", name = "Rate", tokens = {"rate"}},
    {key = "ShowMSD", name = "MSD", tokens = {"msd", "skill"}},
    {key = "ShowChartDan", name = "Chart dan", tokens = {"chartdan"}},
    {key = "ShowDan", name = "Your dan", tokens = {"dan"}},
    {key = "ShowRating", name = "Rating", tokens = {"rating"}},
    {key = "ShowScore", name = "Score", tokens = {"wife"}},
    {key = "Timer", name = "Elapsed / remaining time", tokens = {}},
}

DC.TOKENS = {
    {"title", "song title"}, {"artist", "artist"}, {"song", "title - artist"}, {"pack", "pack"},
    {"diff", "difficulty"}, {"rate", "rate (1.1x)"}, {"msd", "MSD at the rate"}, {"skill", "top skillset"},
    {"keys", "keymode (4K)"}, {"chartdan", "the chart's dan"}, {"dan", "your dan"}, {"rating", "your rating"},
    {"wife", "Wife3 score"}, {"name", "profile name"}, {"custom", "your custom text"},
    {"random", "a random line from your lines file"},
}

-- {random}: one line from a text file the player fills in. The file is
-- read again whenever a new line is picked, so edits show up without a
-- restart. A new line is picked when the situation changes (menus, song
-- select, playing, results).
DC.LINES_FILE = "/Save/comp_discord_lines.txt"
DC.LINES_START = [[
# comp: random lines for Discord Rich Presence.
# Put {random} in a Discord template (or pick the "Random thoughts" preset)
# and comp shows one of these lines, a new one each time you go somewhere
# else (menus, song select, playing, results).
# One line per line. Empty lines and lines starting with # are skipped.
# Discord shows at most 128 characters.

Thinking about going Extraterrestrial
Becoming a better player
Becoming a worse player
Considering unemployment
Who the hell is dan?
Blaming the keyboard
Blaming the chart
Blaming the offset
Fixing my offset for the 40th time
Rate skipping responsibly
Rate skipping irresponsibly
One more song, then sleep
It's 4am and I'm still here
Pretending jacks are fun
Losing to a 0.95x chart
Grinding stamina instead of homework
Hydrating (not really)
Arguing with the judge window
Wondering if an AA is enough
Chasing a 93% like it owes me money
Stretching my wrists between packs
Building character, one miss at a time
Downloading a pack I'll never play
Pressing keys professionally
Reading MSD like a horoscope
Coping with a 1 miss
Looking for the perfect noteskin (again)
Going for AAAA #5 today (I have 0)
Touching grass later
Until failure
]]

-- makes the lines file with the starter lines if it isn't there yet
function DC.ensureLinesFile()
    if FILEMAN:DoesFileExist(DC.LINES_FILE) then return end
    local f = RageFileUtil.CreateRageFile()
    if f:Open(DC.LINES_FILE, 2) then
        f:Write(DC.LINES_START)
        f:Close()
    end
    f:destroy()
end

function DC.readLines()
    DC.ensureLinesFile()
    local lines = {}
    local f = RageFileUtil.CreateRageFile()
    if f:Open(DC.LINES_FILE, 1) then
        local text = f:Read():gsub("^\239\187\191", "")
        f:Close()
        for line in (text .. "\n"):gmatch("([^\n]*)\n") do
            line = line:gsub("\r", ""):gsub("^%s+", ""):gsub("%s+$", "")
            if line ~= "" and line:sub(1, 1) ~= "#" then
                -- Discord's limit; don't cut a UTF-8 character in half
                if #line > 128 then line = line:sub(1, 128):gsub("[\128-\255]*$", "") end
                lines[#lines + 1] = line
            end
        end
    end
    f:destroy()
    return lines
end

-- opens the lines file in Notepad (or whatever opens .txt files)
function DC.openLinesFile()
    DC.ensureLinesFile()
    if CompOpenSaveFile == nil then return false end
    return CompOpenSaveFile(DC.LINES_FILE) and true or false
end

local randomPick = {context = nil, line = nil}
function DC.randomLine(context)
    if randomPick.context ~= context then
        local lines = DC.readLines()
        local line = nil
        if #lines == 1 then
            line = lines[1]
        elseif #lines > 1 then
            repeat line = lines[math.random(#lines)] until line ~= randomPick.line
        end
        randomPick.context, randomPick.line = context, line
    end
    return randomPick.line
end

-- forget the line, so the next presence picks a new one
function DC.rerollRandom()
    randomPick.context = nil
end

local function settings()
    return compConfig:get_data().Discord
end

function DC.template(context, line)
    local s = settings()
    if context == "largeText" then return s.largeText end
    return s[context] and s[context][line] or ""
end

function DC.largeTextTemplate()
    return settings().largeText
end

function DC.switch(key)
    local v = settings()[key]
    if v == nil then return true end
    return v
end

function DC.customText()
    return settings().CustomText or ""
end

-- the situation the editor is showing (its preview goes to Discord too)
DC.previewContext = nil

-- send the presence again, at most every half second (Discord itself
-- drops updates that come too fast)
local due = nil
function DC.refreshSoon()
    due = GetTimeSinceStart() + 0.5
end

-- called every frame by the system layer
function DC.tick()
    if due and GetTimeSinceStart() >= due then
        due = nil
        if GAMESTATE.RefreshDiscordPresence then GAMESTATE:RefreshDiscordPresence(DC.previewContext or "") end
    end
end

local function save()
    compConfig:set_dirty()
    compConfig:save()
    MESSAGEMAN:Broadcast("CompDiscordChanged")
    DC.refreshSoon()
end

function DC.setTemplate(context, line, text)
    compConfig:get_data().Discord.Preset = ""
    local s = settings()
    if context == "largeText" then
        s.largeText = text
    else
        s[context] = s[context] or {}
        s[context][line] = text
    end
    save()
end

function DC.setSwitch(key, on)
    compConfig:get_data().Discord.Preset = ""
    settings()[key] = on and true or false
    save()
end

function DC.setCustomText(text)
    compConfig:get_data().Discord.Preset = ""
    settings().CustomText = text
    save()
end

-- ready-made setups; picking one replaces the templates and switches
local SEP = " \194\183 "
DC.PRESETS = {
    {name = "Default", t = {}},
    {name = "Full stats", t = {
        gameplay = {details = "{song}", state = "{rate}" .. SEP .. "{msd} MSD" .. SEP .. "{chartdan}" .. SEP .. "{skill}"},
        results = {details = "{wife} on {title}", state = "{rate}" .. SEP .. "{msd} MSD" .. SEP .. "{chartdan}"},
        select = {details = "Picking: {song}", state = "{msd} MSD" .. SEP .. "{chartdan}"},
        menu = {details = "In the menus", state = "{dan}" .. SEP .. "{rating}"},
        largeText = "{name}" .. SEP .. "{rating}" .. SEP .. "{dan}"}},
    {name = "Minimal", t = {
        gameplay = {details = "{title}", state = "{rate}"},
        results = {details = "{title}", state = "{wife}"},
        select = {details = "Choosing a song", state = ""},
        menu = {details = "In the menus", state = ""},
        largeText = "comp"}},
    {name = "Dan grinder", t = {
        gameplay = {details = "{chartdan} chart" .. SEP .. "{rate}", state = "Me: {dan}" .. SEP .. "{rating}"},
        results = {details = "{wife} on a {chartdan} chart", state = "Me: {dan}"},
        select = {details = "Hunting {chartdan} charts", state = "Me: {dan}"},
        menu = {details = "Dan {dan}", state = "{rating} rating"},
        largeText = "{name}" .. SEP .. "{dan}"}},
    {name = "Private", t = {
        gameplay = {details = "Playing a {keys} chart", state = "{rate}"},
        results = {details = "Looking at results", state = ""},
        select = {details = "Choosing a song", state = ""},
        menu = {details = "In the menus", state = ""},
        largeText = "comp"}},
    {name = "Score chaser", t = {
        gameplay = {details = "{title}" .. SEP .. "{rate}", state = "Chasing a PB on {msd} MSD" .. SEP .. "{skill}"},
        results = {details = "{wife} on {title}", state = "{rate}" .. SEP .. "{msd} MSD" .. SEP .. "{chartdan}"},
        select = {details = "Looking for a PB to beat", state = "{rating} rating"},
        menu = {details = "Warming up", state = "{rating} rating" .. SEP .. "{dan}"},
        largeText = "{name}" .. SEP .. "{rating}"}},
    {name = "Skillset training", t = {
        gameplay = {details = "{skill} practice", state = "{msd} MSD" .. SEP .. "{rate}" .. SEP .. "{keys}"},
        results = {details = "{skill}: {wife}", state = "{msd} MSD" .. SEP .. "{rate}"},
        select = {details = "Picking a {skill} chart", state = "{msd} MSD"},
        menu = {details = "Between drills", state = "{dan}"},
        largeText = "{name}" .. SEP .. "{dan}"}},
    {name = "Pack tour", t = {
        gameplay = {details = "{pack}", state = "{title}" .. SEP .. "{rate}"},
        results = {details = "{wife} in {pack}", state = "{title}"},
        select = {details = "Exploring {pack}", state = "{song}"},
        menu = {details = "Between packs", state = "{custom}"},
        largeText = "{name}" .. SEP .. "{rating}"}},
    {name = "Until failure", t = {
        gameplay = {details = "Until failure: {title}", state = "{rate}" .. SEP .. "{msd} MSD" .. SEP .. "{chartdan}"},
        results = {details = "Survived with {wife}", state = "{title}" .. SEP .. "{rate}"},
        select = {details = "Picking the next fight", state = "Me: {dan}" .. SEP .. "{rating}"},
        menu = {details = "Catching my breath", state = "{custom}"},
        largeText = "{name}" .. SEP .. "until failure"}},
    {name = "Chill", t = {
        gameplay = {details = "Vibing to {song}", state = "{rate}"},
        results = {details = "Just finished {title}", state = ""},
        select = {details = "Browsing {pack}", state = ""},
        menu = {details = "Taking it easy", state = "{custom}"},
        largeText = "comp"}},
    {name = "Random thoughts", t = {
        gameplay = {details = "{song}", state = "{rate}" .. SEP .. "{msd} MSD"},
        results = {details = "{wife} on {title}", state = "{random}"},
        select = {details = "{random}", state = "{dan}" .. SEP .. "{rating}"},
        menu = {details = "{random}", state = "{rating} rating"},
        largeText = "{name}" .. SEP .. "{rating}"}},
    {name = "Streamer", t = {
        gameplay = {details = "{song}", state = "{diff}" .. SEP .. "{rate}" .. SEP .. "{pack}"},
        results = {details = "{wife} on {song}", state = "{rate}" .. SEP .. "{diff}"},
        select = {details = "Taking requests", state = "{custom}"},
        menu = {details = "Live: {custom}", state = "{rating} rating"},
        largeText = "{name}" .. SEP .. "{rating}" .. SEP .. "{dan}"}},
}

-- the player's own presets, saved in Save/comp_settings/compDiscordPresets.lua
-- (its own file, so picking a preset or resetting never touches them)
compDiscordPresets = create_setting("compDiscordPresets", "compDiscordPresets.lua", {List = {}}, 1)
compDiscordPresets:load()

local function userList()
    return compDiscordPresets:get_data().List
end

local function saveUserList()
    compDiscordPresets:set_dirty()
    compDiscordPresets:save()
end

local function builtinIndex(name)
    local lower = name:lower()
    for i, p in ipairs(DC.PRESETS) do
        if p.name:lower() == lower then return i end
    end
    return nil
end

local function userIndex(name)
    for i, p in ipairs(userList()) do
        if type(p) == "table" and p.name == name then return i end
    end
    return nil
end

-- the built-in presets, then the player's own ({name, t, mine})
function DC.allPresets()
    local all = {}
    for _, p in ipairs(DC.PRESETS) do all[#all + 1] = p end
    for _, p in ipairs(userList()) do
        if type(p) == "table" and type(p.name) == "string" and type(p.t) == "table" then
            all[#all + 1] = {name = p.name, t = p.t, mine = true}
        end
    end
    return all
end

-- a saved preset copied over the defaults, keeping only keys of the right type
local function sanitized(t)
    local d = DeepCopy(compConfig.default.Discord)
    for k, v in pairs(t) do
        if k ~= "Preset" and type(d[k]) == type(v) then d[k] = type(v) == "table" and DeepCopy(v) or v end
    end
    force_table_elements_to_match_type(d, compConfig.default.Discord, 1)
    return d
end

function DC.applyPreset(index)
    local preset = DC.allPresets()[index]
    if preset == nil then return end
    local d
    if preset.mine then
        d = sanitized(preset.t)
    else
        d = DeepCopy(compConfig.default.Discord)
        local keep = compConfig:get_data().Discord.CustomText
        for k, v in pairs(preset.t) do d[k] = type(v) == "table" and DeepCopy(v) or v end
        d.CustomText = keep or ""
    end
    d.Preset = preset.name
    compConfig:get_data().Discord = d
    save()
end

-- index of the preset in use in allPresets (0: none, edited by hand)
function DC.presetIndex()
    local name = DC.presetName()
    for i, p in ipairs(DC.allPresets()) do
        if p.name == name then return i end
    end
    return 0
end

-- step through the presets; dir is 1 or -1
function DC.cyclePreset(dir)
    local n = #DC.allPresets()
    local cur = DC.presetIndex()
    if cur == 0 then cur = dir > 0 and 0 or 1 end
    DC.applyPreset((cur - 1 + dir) % n + 1)
end

-- why a name can't be used for a new preset (nil: it can)
function DC.checkPresetName(name)
    name = (name or ""):gsub("^%s+", ""):gsub("%s+$", "")
    if name == "" then return "Give the preset a name." end
    if name:lower() == "custom" or builtinIndex(name) then return "That name belongs to a built-in preset." end
    return nil
end

function DC.isUserPreset(name)
    return name ~= nil and name ~= "" and userIndex(name) ~= nil
end

-- saves the current setup as the player's preset (same name: replaced)
function DC.savePreset(name)
    name = (name or ""):gsub("^%s+", ""):gsub("%s+$", "")
    if DC.checkPresetName(name) then return false end
    local t = DeepCopy(settings())
    t.Preset = nil
    local list = userList()
    local i = userIndex(name)
    if i then list[i].t = t else list[#list + 1] = {name = name, t = t} end
    saveUserList()
    compConfig:get_data().Discord.Preset = name
    save()
    return true
end

-- deletes one of the player's presets; the current setup stays as it is
function DC.deletePreset(name)
    local i = userIndex(name)
    if i == nil then return false end
    table.remove(userList(), i)
    saveUserList()
    if DC.presetName() == name then compConfig:get_data().Discord.Preset = "" end
    save()
    return true
end

function DC.presetName()
    return compConfig:get_data().Discord.Preset or ""
end

function DC.reset()
    compConfig:get_data().Discord = DeepCopy(compConfig.default.Discord)
    save()
end

-- the player's dan, recomputed at most once a minute (it's cached anyway)
local danCache, danCacheTime = nil, -1000
local function playerDan()
    if COMP.dans == nil then return nil end
    local now = GetTimeSinceStart()
    if now - danCacheTime > 60 then
        local ok, e = pcall(COMP.dans.estimate)
        danCache = ok and e or nil
        danCacheTime = now
    end
    if danCache and danCache.dan then
        return COMP.dans.name(danCache.dan, danCache.family) .. " dan"
    end
    return nil
end

local function rateText(rate)
    if rate == nil then return nil end
    local s = string.format("%.2f", rate):gsub("0$", "")
    return s .. "x"
end

-- token values for the facts in info
function DC.values(info)
    local v = {}
    v.title = info.title
    v.artist = info.artist
    if info.title and info.artist and info.artist ~= "" then
        v.song = info.title .. " - " .. info.artist
    else
        v.song = info.title
    end
    v.pack = info.pack
    v.diff = info.difficulty and info.difficulty:gsub("^Difficulty_", "") or nil
    v.rate = rateText(info.rate)
    v.msd = info.msd and info.msd > 0 and string.format("%.2f", info.msd) or nil
    v.skill = info.skill
    v.keys = info.keys and (math.floor(info.keys) .. "K") or nil
    if info.chartkey and info.keys == 4 and COMP.dans and COMP.dans.available() then
        local ok, cd = pcall(COMP.dans.chartDan, info.chartkey, info.rate or 1)
        if ok and cd then v.chartdan = COMP.dans.name(cd.dan, cd.family) .. " dan" end
    end
    v.dan = playerDan()
    v.rating = info.rating and info.rating > 0 and string.format("%.2f", info.rating) or nil
    v.wife = info.wife and string.format("%.2f%%", math.floor(info.wife * 10000) / 100) or nil
    v.name = info.name ~= "" and info.name or nil
    local custom = DC.customText()
    v.custom = custom ~= "" and custom or nil
    v.random = DC.randomLine(info.context)

    for _, sw in ipairs(DC.SWITCHES) do
        if not DC.switch(sw.key) then
            for _, token in ipairs(sw.tokens) do v[token] = nil end
        end
    end
    return v
end

-- fills a template; empty tokens disappear with their separators
function DC.fill(template, values)
    local parts = {}
    for part in (template .. " · "):gmatch("(.-) · ") do
        local tokens, missing = 0, 0
        local text = part:gsub("{(%w+)}", function(token)
            tokens = tokens + 1
            local value = values[token]
            if value == nil or value == "" then
                missing = missing + 1
                return ""
            end
            return tostring(value)
        end)
        -- a part whose tokens are all empty goes away with its words
        -- ("{msd} MSD"); otherwise trim what an empty token left behind
        if not (tokens > 0 and missing == tokens) then
            text = text:gsub("^[%s%-:|/]+", ""):gsub("[%s%-:|/]+$", "")
            if text ~= "" then parts[#parts + 1] = text end
        end
    end
    return table.concat(parts, " · ")
end

function DC.build(info)
    local context = info.context
    if context == "loading" then context = "menu" end
    if DC.DEFAULTS[context] == nil then context = "menu" end
    local values = DC.values(info)
    local details = DC.fill(DC.template(context, "details"), values)
    local state = DC.fill(DC.template(context, "state"), values)
    if details == "" then details = info.details or "comp" end
    return {
        details = details,
        state = state,
        largeText = DC.fill(DC.largeTextTemplate(), values),
        timer = DC.switch("Timer"),
    }
end

-- called by the engine
function CompDiscordPresence(info)
    return DC.build(info)
end

-- facts for the preview: the chart selected right now, else an example
function DC.previewInfo(context)
    local info = {context = context, name = "", rating = 0}
    local profile = PROFILEMAN:GetProfile(PLAYER_1)
    if profile then
        info.name = profile:GetDisplayName()
        info.rating = profile:GetPlayerRating()
    end
    local song, steps = GAMESTATE:GetCurrentSong(), GAMESTATE:GetCurrentSteps()
    local rate = getCurRateValue and getCurRateValue() or 1
    if song and steps then
        info.title = song:GetDisplayMainTitle()
        info.artist = song:GetDisplayArtist()
        info.pack = song:GetGroupName()
        info.difficulty = steps:GetDifficulty()
        info.rate = rate
        info.msd = steps:GetMSD(rate, 1)
        local best, bestValue = nil, -1
        for i = 2, 8 do
            local v = steps:GetMSD(rate, i)
            if v > bestValue then best, bestValue = i, v end
        end
        local names = {"Overall", "Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"}
        info.skill = best and names[best] or nil
        info.chartkey = steps:GetChartKey()
        info.keys = ({StepsType_Dance_Single = 4})[steps:GetStepsType()] or 4
    else
        info.title, info.artist, info.pack = "Example Song", "Some Artist", "Example Pack"
        info.difficulty, info.rate, info.msd, info.skill, info.keys = "Difficulty_Hard", 1.1, 24.5, "Stream", 4
    end
    if context == "results" then info.wife = 0.9612 end
    return info
end
