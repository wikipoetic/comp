-- comp dan search: find charts by dan, by skill tile, at the current rate
-- or at any rate (0.7x-2.0x, ranked 0.05 steps).
--
-- The engine keeps a dan index of the library (CompDanIndex.cpp): every 4K
-- chart rated once at a few rates in the background. A search estimates
-- each chart's dan between those rates and keeps the rate closest to the
-- dan asked for. Results filter the song wheel through Rebirth's wheel
-- engine (WHEELDATA.ActiveFilter.valid); picking a chart found at another
-- rate switches to that rate, where the song panel shows its exact dan.

COMP.danSearch = {}
local DS = COMP.danSearch

-- dan ranges for a level: the variant names follow COMP.dans.name
DS.VARIANTS = {
    {name = "Any", lo = -0.5, hi = 0.5},
    {name = "--", lo = -0.5, hi = -0.3},
    {name = "-", lo = -0.3, hi = -0.1},
    {name = "=", lo = -0.1, hi = 0.1},
    {name = "+", lo = 0.1, hi = 0.3},
    {name = "++", lo = 0.3, hi = 0.5},
}
DS.SKILLS = {
    {id = "any", name = "Any"},
    {id = "speed", name = "Speed", tiles = {"speed"}},
    {id = "stamina", name = "Stamina", tiles = {"stamina"}},
    {id = "tech", name = "Tech", tiles = {"tech"}},
    {id = "jack", name = "Jack", tiles = {"jack"}},
    {id = "ln", name = "LN", family = "ln"},
}
DS.ANY_RATE = {min = 0.7, max = 2.0, step = 0.05}

DS.state = {level = 7, variant = 1, skill = 1, anyRate = true}
DS.results = nil -- chartkey -> {rate, dan, tile} while a search is on
DS.count = 0
DS.songs = 0
DS.progress = nil -- {indexed, total, working, workers}
DS.indexedAtSearch = 0

function DS.available()
    return CompDanIndexSearch ~= nil and COMP.dans ~= nil and COMP.dans.available()
end

function DS.skill() return DS.SKILLS[DS.state.skill] or DS.SKILLS[1] end

function DS.maxLevel()
    return DS.skill().family == "ln" and 17 or 20
end

-- the dan range [lo, hi) of the current choice
function DS.range()
    local v = DS.VARIANTS[DS.state.variant] or DS.VARIANTS[1]
    local level = math.max(1, math.min(DS.maxLevel(), DS.state.level))
    return level + v.lo, level + v.hi
end

-- "7th+", "LN 12", ... for the current choice
function DS.danText()
    local family = DS.skill().family
    local level = math.max(1, math.min(DS.maxLevel(), DS.state.level))
    local name = COMP.dans.name(level, family)
    local v = DS.VARIANTS[DS.state.variant]
    if v and v.name ~= "Any" and v.name ~= "=" then name = name .. v.name end
    return name
end

function DS.label()
    local sk = DS.skill()
    return string.format("%s%s · %s", DS.danText(), sk.tiles and (" " .. sk.name) or "",
        DS.state.anyRate and "any rate" or COMP.rates.text(getCurRateValue()))
end

function DS.active() return DS.results ~= nil end

function DS.match(chartkey)
    return DS.results and chartkey and DS.results[chartkey] or nil
end

-- the rate a chart should be shown at: its found rate, else the current one
function DS.rateFor(chartkey)
    local m = DS.match(chartkey)
    if m and DS.state.anyRate then return m.rate end
    return getCurRateValue()
end

local function filter(x)
    local res = DS.results
    if res == nil then return true end
    if x.GetAllSteps then
        for _, s in ipairs(x:GetAllSteps()) do
            if res[s:GetChartKey()] then return true end
        end
        return false
    end
    return res[x:GetChartKey()] ~= nil
end

-- run the search and filter the wheel; returns the number of charts found
function DS.apply()
    if not DS.available() then return 0 end
    local sk = DS.skill()
    local lo, hi = DS.range()
    local rmin, rmax
    if DS.state.anyRate then
        rmin, rmax = DS.ANY_RATE.min, DS.ANY_RATE.max
    else
        rmin = getCurRateValue()
        rmax = rmin
    end
    local res, count = CompDanIndexSearch {
        lo = lo, hi = hi, tiles = sk.tiles or {}, family = sk.family or "rice",
        rmin = rmin, rmax = rmax, step = DS.ANY_RATE.step,
    }
    DS.results = res or {}
    DS.count = count or 0
    DS.indexedAtSearch = DS.progress and DS.progress.indexed or 0
    DS.lastAutoKey = nil -- the selected chart may switch rate again
    WHEELDATA.ActiveFilter.valid = filter
    DS.songs = #WHEELDATA:GetAllSongsPassingFilter()
    MESSAGEMAN:Broadcast("CompDanSearchChanged")
    return DS.count
end

function DS.clear()
    DS.results = nil
    DS.count, DS.songs = 0, 0
    if WHEELDATA.ActiveFilter.valid == filter then WHEELDATA.ActiveFilter.valid = nil end
    MESSAGEMAN:Broadcast("CompDanSearchChanged")
end

-- set the search from elsewhere (the stats tips) and run it on song select:
-- {skill = id, level = n, variant = i (default any), anyRate (default true)}
function DS.preset(o)
    for i, s in ipairs(DS.SKILLS) do
        if s.id == o.skill then DS.state.skill = i end
    end
    if o.level then DS.state.level = math.max(1, math.min(DS.maxLevel(), o.level)) end
    DS.state.variant = o.variant or 1
    DS.state.anyRate = o.anyRate ~= false
    DS.pendingApply = true
end

-- the system layer calls this a few times a second outside gameplay
function DS.step(budgetMs)
    if CompDanIndexStep == nil then return end
    local p = CompDanIndexStep(budgetMs or 4)
    if p then DS.progress = p end
end

-- "Index 4,210 / 9,876 charts" or nil when complete
function DS.progressText()
    local p = DS.progress
    if p == nil then return DS.available() and "Starting the dan index…" or "The dan calculator is missing" end
    if p.indexed >= p.total then
        return string.format("Dan index complete · %d charts", p.total)
    end
    return string.format("Dan index %d / %d charts (%d%%) · results grow while it fills",
        p.indexed, p.total, math.floor(p.indexed / math.max(1, p.total) * 100))
end
