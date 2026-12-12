-- comp dan estimate (4K Reform), estimate only. See Docs/comp/SPEC.md §7.
--
-- Pipeline:
--   chart dan  -> clear credit (accuracy against the Wife3 bar)
--   -> best attempt per chart -> four tiles (jack, tech, speed, stamina)
--   -> headline dan = mean of the tiles that have enough clears.
--
-- Chart dan source: the spec's source is mania-tracker's dan-calc library
-- (MinaCalc-based, MIT). Until that library is linked in, the chart dan comes
-- from Etterna's own MinaCalc MSD through CHART_DAN_ANCHORS below: a
-- provisional calibration. Replacing COMP.dans.chartDanFromMSD (or setting
-- COMP.dans.chartDanProvider) and bumping CHART_DAN_VERSION recalculates the
-- cache; nothing else changes.

COMP.dans = {}
local D = COMP.dans

local CHART_DAN_VERSION = 1

-- provisional: overall MSD (J4, at the played rate) at which each Reform
-- dan sits. Linear in between; below 1st is kyu (dan < 1).
local CHART_DAN_ANCHORS = {
    {msd = 5, dan = 0},
    {msd = 9, dan = 1},
    {msd = 11, dan = 2},
    {msd = 13, dan = 3},
    {msd = 15, dan = 4},
    {msd = 17, dan = 5},
    {msd = 19, dan = 6},
    {msd = 21, dan = 7},
    {msd = 23, dan = 8},
    {msd = 25, dan = 9},
    {msd = 27, dan = 10},
    {msd = 29, dan = 11},
    {msd = 31, dan = 12},
    {msd = 33, dan = 13},
    {msd = 35, dan = 14},
    {msd = 37, dan = 15},
}

-- names for whole dans; 11+ use the Greek tiers
local DAN_NAMES = {
    [1] = "1st", [2] = "2nd", [3] = "3rd", [4] = "4th", [5] = "5th",
    [6] = "6th", [7] = "7th", [8] = "8th", [9] = "9th", [10] = "10th",
    [11] = "Alpha", [12] = "Beta", [13] = "Gamma", [14] = "Delta", [15] = "Epsilon",
}

-- mania-tracker's 4K accuracy bar (96% osu! stable, 95% for kyu) converted
-- to Wife3 J4 with the timing simulation in the spec
D.OSU_TO_WIFE3 = {
    {osu = 0.95, wife = 0.922},
    {osu = 0.96, wife = 0.941},
    {osu = 0.97, wife = 0.956},
    {osu = 0.98, wife = 0.973},
    {osu = 0.99, wife = 0.984},
}
D.BAR_DAN = 0.941 -- 96% osu!
D.BAR_KYU = 0.922 -- 95% osu!

D.TILES = {"jack", "tech", "speed", "stamina"}
D.TILE_NAMES = {jack = "Jack", tech = "Tech", speed = "Speed", stamina = "Stamina"}
D.TILE_CLEARS = 20 -- best-first mean of up to this many clears
D.TILE_MIN_CLEARS = 4

-- Etterna skillset (GetMSD index) -> tile
local SKILL_TILE = {
    [2] = "speed", -- Stream
    [3] = "speed", -- Jumpstream
    [4] = "speed", -- Handstream
    [5] = "stamina",
    [6] = "jack", -- JackSpeed
    [7] = "jack", -- Chordjack
    [8] = "tech",
}

local function lerp(points, xKey, yKey, x)
    if x <= points[1][xKey] then
        local a, b = points[1], points[2]
        return a[yKey] + (x - a[xKey]) * (b[yKey] - a[yKey]) / (b[xKey] - a[xKey])
    end
    for i = 2, #points do
        local a, b = points[i - 1], points[i]
        if x <= b[xKey] then
            return a[yKey] + (x - a[xKey]) * (b[yKey] - a[yKey]) / (b[xKey] - a[xKey])
        end
    end
    local a, b = points[#points - 1], points[#points]
    return b[yKey] + (x - b[xKey]) * (b[yKey] - a[yKey]) / (b[xKey] - a[xKey])
end

function D.chartDanFromMSD(msd)
    return math.max(0, lerp(CHART_DAN_ANCHORS, "msd", "dan", msd))
end

-- chart dan and its tile for a chart at a rate: {dan, tile}, cached in the
-- stats store (chart_dan table)
local memo = {}
function D.chartDan(chartkey, rate)
    local key = chartkey .. "@" .. string.format("%.2f", rate)
    if memo[key] then return memo[key] end
    local cached = COMP.stats.query(
        "SELECT dan, skill FROM chart_dan WHERE chartkey = ? AND ABS(rate - ?) < 0.001 AND version = ?",
        {chartkey, rate, CHART_DAN_VERSION})[1]
    if cached then
        memo[key] = {dan = cached.dan, tile = cached.skill}
        return memo[key]
    end
    local steps = SONGMAN:GetStepsByChartKey(chartkey)
    if steps == nil then return nil end -- chart not loaded
    local result
    if D.chartDanProvider ~= nil then
        result = D.chartDanProvider(steps, rate)
    else
        local bestIndex, bestValue = 2, -1
        for i = 2, 8 do
            local v = steps:GetMSD(rate, i)
            if v > bestValue then bestIndex, bestValue = i, v end
        end
        result = {dan = D.chartDanFromMSD(steps:GetMSD(rate, 1)), tile = SKILL_TILE[bestIndex]}
    end
    if CompStatsSetChartDan then
        CompStatsSetChartDan(chartkey, rate, result.dan, result.tile, CHART_DAN_VERSION)
    end
    memo[key] = result
    return result
end

function D.barFor(chartDan)
    return chartDan < 1 and D.BAR_KYU or D.BAR_DAN
end

-- credit for one clear: the chart dan, adjusted by accuracy against the bar
--   above: +0.35 at half the headroom, +1.5 at 100% (jack tiles: half)
--   below: decays to -1.25 at 4 points under, -1.5 at 5; past that, nothing
function D.credit(chartDan, tile, wife)
    local bar = D.barFor(chartDan)
    if wife >= bar then
        local headroom = math.min(1, (wife - bar) / (1 - bar))
        local bonus
        if headroom <= 0.5 then
            bonus = headroom / 0.5 * 0.35
        else
            bonus = 0.35 + (headroom - 0.5) / 0.5 * (1.5 - 0.35)
        end
        if tile == "jack" then bonus = bonus / 2 end
        return chartDan + bonus
    end
    local under = (bar - wife) * 100 -- in Wife3 points
    if under > 5 then return nil end
    local penalty
    if under <= 4 then
        penalty = under / 4 * 1.25
    else
        penalty = 1.25 + (under - 4) * 0.25
    end
    return chartDan - penalty
end

-- the estimate from plays up to (and including) a time; nil = all plays
function D.estimate(untilUnix)
    local sql = [[SELECT scorekey, chartkey, rate, wife_j4, unix FROM plays
        WHERE keys = 4 AND failed = 0 AND valid = 1 AND cc = 0]]
    local params = {}
    if untilUnix ~= nil then
        sql = sql .. " AND unix <= ?"
        params[1] = untilUnix
    end
    local bestPerChart = {}
    for _, p in ipairs(COMP.stats.query(sql, params)) do
        local cd = D.chartDan(p.chartkey, p.rate)
        if cd ~= nil then
            local c = D.credit(cd.dan, cd.tile, p.wife_j4)
            if c ~= nil then
                local prev = bestPerChart[p.chartkey]
                if prev == nil or c > prev.credit then
                    bestPerChart[p.chartkey] = {credit = c, tile = cd.tile, play = p}
                end
            end
        end
    end
    local perTile = {}
    for _, tile in ipairs(D.TILES) do perTile[tile] = {} end
    for _, b in pairs(bestPerChart) do
        local list = perTile[b.tile]
        if list then list[#list + 1] = b end
    end
    local result = {tiles = {}, clears = 0}
    local sum, counted = 0, 0
    for _, tile in ipairs(D.TILES) do
        local list = perTile[tile]
        table.sort(list, function(a, b) return a.credit > b.credit end)
        local n = math.min(#list, D.TILE_CLEARS)
        local tileSum = 0
        for i = 1, n do tileSum = tileSum + list[i].credit end
        local entry = {clears = #list, value = n > 0 and tileSum / n or nil, top = list}
        entry.qualified = #list >= D.TILE_MIN_CLEARS
        result.tiles[tile] = entry
        result.clears = result.clears + #list
        if entry.qualified then
            sum = sum + entry.value
            counted = counted + 1
        end
    end
    if counted > 0 then
        result.dan = sum / counted
        result.tilesCounted = counted
    end
    -- the tile holding the headline back the most
    local weakest
    for _, tile in ipairs(D.TILES) do
        local e = result.tiles[tile]
        if e.qualified and (weakest == nil or e.value < result.tiles[weakest].value) then weakest = tile end
    end
    result.weakest = weakest
    return result
end

function D.name(dan)
    if dan == nil then return "-" end
    if dan < 1 then return string.format("kyu (%.2f)", dan) end
    local whole = math.floor(dan)
    local name = DAN_NAMES[math.min(whole, 15)] or "Epsilon"
    return string.format("%s +%.2f", name, dan - whole)
end

-- for the stats page
function D.summaryText()
    local e = D.estimate()
    if e.dan == nil then
        return string.format("Not enough clears yet (%d counted; each tile needs %d).", e.clears, D.TILE_MIN_CLEARS)
    end
    local parts = {}
    for _, tile in ipairs(D.TILES) do
        local t = e.tiles[tile]
        parts[#parts + 1] = string.format("%s %s", D.TILE_NAMES[tile], t.qualified and string.format("%.2f", t.value) or "-")
    end
    local nextDan = math.floor(e.dan) + 1
    return string.format("%s   (%.2f to %s)\n%s%s", D.name(e.dan), nextDan - e.dan, DAN_NAMES[math.min(nextDan, 15)] or "next",
        table.concat(parts, "   "), e.weakest and ("   held back by " .. D.TILE_NAMES[e.weakest]) or "")
end

-- for the results strip: did this play move the estimate?
function D.resultsText(play)
    if play.keys ~= 4 then return nil end
    local before = D.estimate(play.unix - 1)
    local after = D.estimate(play.unix)
    if after.dan == nil then return nil end
    if before.dan == nil then return "Dan " .. D.name(after.dan), true end
    local d = after.dan - before.dan
    if math.abs(d) < 0.005 then return "Dan " .. D.name(after.dan) .. " (no change)", false end
    return string.format("Dan %s (%+.2f)", D.name(after.dan), d), d > 0
end

-- for the HTML report
function D.htmlSection()
    local e = D.estimate()
    local out = {"<h2>Dan estimate (4K Reform)</h2>"}
    if e.dan == nil then
        out[#out + 1] = "<p class=dim>Not enough clears yet.</p>"
        return table.concat(out)
    end
    out[#out + 1] = string.format("<div class=tiles><div class=tile><b>%s</b>Estimate</div>", D.name(e.dan))
    for _, tile in ipairs(D.TILES) do
        local t = e.tiles[tile]
        out[#out + 1] = string.format("<div class=tile><b>%s</b>%s (%d clears)</div>",
            t.qualified and string.format("%.2f", t.value) or "-", D.TILE_NAMES[tile], t.clears)
    end
    out[#out + 1] = "</div><p class=dim>Estimate only. Chart dans are a provisional MSD calibration.</p>"
    return table.concat(out)
end
