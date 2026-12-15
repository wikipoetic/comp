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
}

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
}

function DC.applyPreset(index)
    local preset = DC.PRESETS[index]
    if preset == nil then return end
    local d = DeepCopy(compConfig.default.Discord)
    local keep = compConfig:get_data().Discord.CustomText
    for k, v in pairs(preset.t) do d[k] = DeepCopy(v) end
    d.CustomText = keep or ""
    d.Preset = preset.name
    compConfig:get_data().Discord = d
    save()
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
    -- the online name and rating while Etterna Online is on and logged in
    if COMP.online and COMP.online.loggedIn() then
        local ok, id = pcall(COMP.online.identity)
        if ok and id then
            info.name = id.name
            info.rating = id.rating
        end
    end
    return DC.build(info)
end

-- facts for the preview: the chart selected right now, else an example
function DC.previewInfo(context)
    local info = {context = context, name = "", rating = 0}
    local profile = PROFILEMAN:GetProfile(PLAYER_1)
    if profile then
        -- the online profile while Etterna Online is on and logged in
        local id = COMP.online and COMP.online.identity() or
            {name = profile:GetDisplayName(), rating = profile:GetPlayerRating()}
        info.name = id.name
        info.rating = id.rating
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
