-- comp dan estimate (osu!mania 4K Reform scale), estimate only.
--
-- Chart dans come from mania-tracker's dan-calc (extern/comp-native, MIT) via
-- CompDanEstimate. The player side is a port of mania-tracker's
-- algorithms/player/dan-credit.ts and dan-clears.ts for 4K:
--
--   clear credit  chart dan + an offset from accuracy against the bar
--                 (above: headroom anchors; below: a 5-point window; jack
--                 tiles get half the bonus; 4K LN has its own anchors)
--   clears        best clear per chart; a clear files into dan-calc's tiles
--                 for the chart (primary first)
--   a verdict     best 20 credited clears, minus strays far below the top 5,
--                 averaged; needs at least 4 clears
--   headline      rice: the mean of the tiles with a verdict (at least 2),
--                 else the verdict over all clears; LN: over all clears
--
-- comp scores are Wife3 J4; the bar is osu! accuracy. Wife3 is converted to
-- osu! accuracy with the timing-simulation table from the spec (§7.3).

COMP.dans = {}
local D = COMP.dans

-- bump when chart dans would come out differently (dan-calc update)
local CHART_DAN_VERSION = 2


-- osu! stable accuracy (OD 8) and the Wife3 J4 the same hits score
D.OSU_TO_WIFE3 = {
    {osu = 0.95, wife = 0.922},
    {osu = 0.96, wife = 0.941},
    {osu = 0.97, wife = 0.956},
    {osu = 0.98, wife = 0.973},
    {osu = 0.99, wife = 0.984},
    {osu = 1.00, wife = 1.000},
}

D.TILES = {"jack", "tech", "speed", "stamina"}
D.TILE_NAMES = {jack = "Jack", tech = "Tech", speed = "Speed", stamina = "Stamina"}
D.LN_TILES = {"lnhybrid", "lntechnical", "lnwalls", "lnspeed"}
D.LN_TILE_NAMES = {lnhybrid = "LN Hybrid", lntechnical = "LN Tech", lnwalls = "LN Walls", lnspeed = "LN Speed"}

local QUORUM = 4 -- DAN_CLEAR_QUORUM
local WINDOW = 20 -- DAN_CLEAR_AVERAGE_WINDOW
local STRAY_REFERENCE = 5
local STRAY_GAP = 5
local MIN_TILES_FOR_HEADLINE = 2 -- DAN_SKILLSET_AVERAGE_MIN_BUCKETS
local FLOOR_4K = 0.5
local LN_CEILING_4K = 17.5 -- LN_LADDER_TOP + 0.5
local EDGE = 1e-9

-- dan-credit.ts
local ABOVE_BAR = {{0, 0}, {0.25, 0}, {0.675, 0.2}, {0.75, 0.7}, {0.875, 1.1}, {1, 1.5}}
local BELOW_BAR = {{0, 0}, {0.2, -0.5075}, {0.8, -1.25}, {1, -1.5}}
local LN4K_ABOVE_BAR = {{0, 0}, {0.01, 0}, {0.015, 0.15}, {0.02, 0.3}, {0.025, 0.5}, {0.027, 0.7}}
local LN4K_BELOW_BAR = {{0, 0}, {1 / 6, -0.5075}, {4 / 6, -1.25}, {5 / 6, -1.5}, {1, -1.75}}
local BONUS_MIN_SPAN = 0.04
local JACK_BONUS_SCALE = 0.5

local function interpolate(anchors, at)
    if at <= anchors[1][1] then return anchors[1][2] end
    for i = 2, #anchors do
        local upper = anchors[i]
        if at <= upper[1] then
            local lower = anchors[i - 1]
            local span = upper[1] - lower[1]
            local t = span > 0 and (at - lower[1]) / span or 1
            return lower[2] + (upper[2] - lower[2]) * t
        end
    end
    return anchors[#anchors][2]
end

-- Wife3 J4 -> osu! accuracy (linear between rows, extended past the ends)
function D.wifeToOsu(wife)
    local t = D.OSU_TO_WIFE3
    local a, b
    if wife <= t[1].wife then
        a, b = t[1], t[2]
    elseif wife >= t[#t].wife then
        return 1
    else
        for i = 2, #t do
            if wife <= t[i].wife then a, b = t[i - 1], t[i] break end
        end
    end
    local osu = a.osu + (wife - a.wife) * (b.osu - a.osu) / (b.wife - a.wife)
    return math.max(0, math.min(1, osu))
end

-- the clear bar in osu! accuracy: 4K rice 96% stable, 4K LN 97% (score v2)
function D.barFor(family)
    return family == "ln" and 0.97 or 0.96
end

-- creditedDanFor for 4K: nil when the play is too far under the bar
function D.credit(chartDan, family, primaryTile, wife)
    local accuracy = D.wifeToOsu(wife)
    local bar = D.barFor(family)
    local window = family == "ln" and 0.06 or 0.05
    local delta = accuracy - bar
    if not (delta >= -window - EDGE) then return nil end
    local offset
    if delta < -EDGE then
        local s = math.min(1, -delta / window)
        offset = interpolate(family == "ln" and LN4K_BELOW_BAR or BELOW_BAR, s)
        offset = math.min(offset, 0)
    elseif family == "ln" then
        offset = interpolate(LN4K_ABOVE_BAR, math.max(0, delta))
    else
        local headroom = math.max(1 - bar, BONUS_MIN_SPAN)
        local t = math.min(1, math.max(0, delta) / headroom)
        offset = interpolate(ABOVE_BAR, t)
        if primaryTile == "jack" then offset = offset * JACK_BONUS_SCALE end
    end
    local credited = chartDan + offset
    if family == "ln" then credited = math.min(credited, LN_CEILING_4K) end
    return math.max(credited, FLOOR_4K)
end

local function splitTiles(s)
    local out = {}
    for tile in tostring(s or ""):gmatch("[^,]+") do out[#out + 1] = tile end
    return out
end

-- chart dan at a rate: {dan, name, family, tiles}, cached in the stats store
-- (chart_dan.skill holds "family|tile,tile")
local memo = {}
function D.available()
    return CompDanAvailable ~= nil and CompDanAvailable()
end

-- rates are kept to 0.01 for chart dans
local function rateKey(rate)
    return math.floor((rate or 1) * 100 + 0.5) / 100
end

local pending = {} -- key -> true while dan-calc works on it

local function store(chartkey, rate, r)
    local key = chartkey .. "@" .. string.format("%.2f", rate)
    if r == nil then
        memo[key] = false
        if CompStatsSetChartDan then CompStatsSetChartDan(chartkey, rate, 0, "none|", CHART_DAN_VERSION) end
        return nil
    end
    local result = {dan = r.dan, family = r.family, tiles = splitTiles(r.tiles)}
    if CompStatsSetChartDan then
        CompStatsSetChartDan(chartkey, rate, r.dan, r.family .. "|" .. r.tiles, CHART_DAN_VERSION)
    end
    memo[key] = result
    return result
end

-- A chart's dan at a rate: {dan, family, tiles} or nil. Cached ones come
-- back at once; others are worked out in the background (the result is
-- announced with CompChartDanReady {chartkey, rate}) unless `sync` asks
-- to wait for it.
function D.chartDan(chartkey, rate, sync)
    if chartkey == nil then return nil end
    rate = rateKey(rate)
    local key = chartkey .. "@" .. string.format("%.2f", rate)
    if memo[key] ~= nil then return memo[key] or nil end
    local cached = COMP.stats.query(
        "SELECT dan, skill FROM chart_dan WHERE chartkey = ? AND ABS(rate - ?) < 0.0005 AND version = ?",
        {chartkey, rate, CHART_DAN_VERSION})[1]
    if cached then
        local family, tiles = tostring(cached.skill):match("^(%a+)|(.*)$")
        if family == "none" then memo[key] = false return nil end
        memo[key] = {dan = cached.dan, family = family, tiles = splitTiles(tiles)}
        return memo[key]
    end
    if sync and CompDanEstimate then
        local r, reason = CompDanEstimate(chartkey, rate)
        if r == nil and (reason == "dan-calc not available" or reason == "chart not loaded") then return nil end
        return store(chartkey, rate, r)
    end
    if CompDanRequest == nil then return nil end
    if not pending[key] and CompDanRequest(chartkey, rate) then pending[key] = true end
    return nil, "pending"
end

-- the system layer calls this every frame: take in finished estimates
function D.poll()
    if CompDanPoll == nil then return end
    local done = CompDanPoll()
    if #done == 0 then return end
    for _, r in ipairs(done) do
        local rate = rateKey(r.rate)
        pending[r.chartkey .. "@" .. string.format("%.2f", rate)] = nil
        store(r.chartkey, rate, r.ok and r or nil)
        MESSAGEMAN:Broadcast("CompChartDanReady", {chartkey = r.chartkey, rate = rate})
    end
end

-- danFromClears: credited clears sorted best first -> verdict or nil
local function verdict(clears)
    if #clears < QUORUM then return nil end
    table.sort(clears, function(a, b) return a.credit > b.credit end)
    local window = {}
    for i = 1, math.min(WINDOW, #clears) do window[i] = clears[i] end
    -- strays: the tail more than 5 below the top-5 mean, keeping a quorum
    local ref = 0
    local nref = math.min(STRAY_REFERENCE, #window)
    for i = 1, nref do ref = ref + window[i].credit end
    local cut = ref / nref - STRAY_GAP
    local ignored = 0
    while ignored < #window - QUORUM and window[#window - ignored].credit < cut do ignored = ignored + 1 end
    local sum, n = 0, #window - ignored
    for i = 1, n do sum = sum + window[i].credit end
    local raw = math.floor(sum / n * 100 + 0.5) / 100
    return {dan = raw, clears = #clears, counted = n}
end

-- the estimate from plays up to (and including) a time; nil = all plays
function D.estimate(untilUnix)
    if not D.available() then
        return {tiles = {}, lnTiles = {}, clears = 0, available = false}
    end
    local sql = [[SELECT chartkey, rate, wife_j4, unix, title, difficulty FROM plays
        WHERE keys = 4 AND failed = 0 AND valid = 1 AND cc = 0]]
    local params = {}
    if untilUnix ~= nil then
        sql = sql .. " AND unix <= ?"
        params[1] = untilUnix
    end
    return D.estimateFrom(COMP.stats.query(sql, params))
end

-- The estimate over any list of 4K plays {chartkey, rate, wife_j4}.
-- chartDanOf(play) gives the chart's dan (default: dan-calc, cached).
function D.estimateFrom(plays, chartDanOf)
    chartDanOf = chartDanOf or function(p) return D.chartDan(p.chartkey, p.rate) end
    local result = {tiles = {}, lnTiles = {}, clears = 0, available = true}
    -- best clear per chart and side (selectDanRatingClears)
    local best = {}
    result.pending = 0
    for _, p in ipairs(plays) do
        local cd, why = chartDanOf(p)
        if why == "pending" then result.pending = result.pending + 1 end
        if cd ~= nil then
            local c = D.credit(cd.dan, cd.family, cd.tiles[1], p.wife_j4)
            if c ~= nil then
                local slot = cd.family .. ":" .. p.chartkey
                if best[slot] == nil or c > best[slot].credit then
                    best[slot] = {credit = c, family = cd.family, tiles = cd.tiles, play = p, chartDan = cd.dan, approx = cd.approx}
                end
            end
        end
    end
    local sides = {rice = {}, ln = {}}
    for _, b in pairs(best) do
        local list = sides[b.family]
        if list then list[#list + 1] = b end
    end
    result.clears = #sides.rice + #sides.ln
    -- the clears, best credit first (for showing what the estimate rests on)
    result.list = {}
    for _, c in ipairs(sides.rice) do result.list[#result.list + 1] = c end
    for _, c in ipairs(sides.ln) do result.list[#result.list + 1] = c end
    table.sort(result.list, function(a, b) return a.credit > b.credit end)

    local function side(list, tileIds, tilesOut, headlineFromTiles)
        local byTile, primaryCount = {}, {}
        for _, id in ipairs(tileIds) do byTile[id] = {} primaryCount[id] = 0 end
        for _, c in ipairs(list) do
            for i, tile in ipairs(c.tiles) do
                if byTile[tile] then
                    table.insert(byTile[tile], c)
                    if i == 1 then primaryCount[tile] = primaryCount[tile] + 1 end
                end
            end
        end
        local tileDans, rated = {}, 0
        for _, id in ipairs(tileIds) do
            local v = primaryCount[id] >= QUORUM and verdict({unpack(byTile[id])}) or nil
            tilesOut[id] = {clears = #byTile[id], value = v and v.dan or nil, qualified = v ~= nil}
            if v then tileDans[#tileDans + 1] = v.dan rated = rated + 1 end
        end
        local all = {}
        for i, c in ipairs(list) do all[i] = c end
        local quorum = verdict(all)
        if quorum == nil then return nil end
        if headlineFromTiles and rated >= MIN_TILES_FOR_HEADLINE then
            local s = 0
            for _, v in ipairs(tileDans) do s = s + v end
            return math.floor(s / rated * 100 + 0.5) / 100
        end
        return quorum.dan
    end

    result.rice = side(sides.rice, D.TILES, result.tiles, true)
    result.ln = side(sides.ln, D.LN_TILES, result.lnTiles, false)
    result.dan = result.rice or result.ln
    result.family = result.rice and "rice" or (result.ln and "ln" or nil)

    -- the rated tile holding the headline back the most
    local weakest
    for _, tile in ipairs(D.TILES) do
        local e = result.tiles[tile]
        if e.qualified and (weakest == nil or e.value < result.tiles[weakest].value) then weakest = tile end
    end
    result.weakest = weakest
    return result
end

-- dan-core parse_dan: round to a level (1-10, then alpha to kappa) and a
-- variant from the remainder (-- - (none) + ++)
local LABELS = {"1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th", "10th",
    "Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta", "Eta", "Theta", "Iota", "Kappa"}
function D.name(dan, family)
    if dan == nil then return "-" end
    local maxLevel = family == "ln" and 17 or #LABELS
    local level = math.min(maxLevel, math.max(1, math.floor(dan + 0.5)))
    local offset = math.floor((dan - level) * 1e6 + 0.5) / 1e6
    local variant
    if offset < -0.3 then variant = "--"
    elseif offset < -0.1 then variant = "-"
    elseif offset < 0.1 then variant = ""
    elseif offset < 0.3 then variant = "+"
    else variant = "++" end
    if family == "ln" then return "LN " .. level .. variant end
    return LABELS[level] .. variant
end

-- for the stats page
function D.summaryText()
    local e = D.estimate()
    if not e.available then
        return "The dan calculator (comp_native.dll) is missing from the Program folder."
    end
    local pending = (e.pending or 0) > 0 and string.format("   (%d plays waiting for chart dans)", e.pending) or ""
    if e.dan == nil then
        return string.format("Not enough clears yet (%d counted; a verdict needs %d).%s", e.clears, QUORUM, pending)
    end
    local parts = {}
    for _, tile in ipairs(D.TILES) do
        local t = e.tiles[tile]
        parts[#parts + 1] = string.format("%s %s", D.TILE_NAMES[tile], t.qualified and string.format("%.2f", t.value) or "-")
    end
    local head = string.format("%s (%.2f)", D.name(e.dan), e.dan)
    if e.rice and e.ln then head = head .. string.format("   %s", D.name(e.ln, "ln")) end
    return string.format("%s\n%s%s%s", head, table.concat(parts, "   "),
        e.weakest and ("   held back by " .. D.TILE_NAMES[e.weakest]) or "", pending)
end

-- for the results strip: did this play move the estimate?
function D.resultsText(play)
    if play.keys ~= 4 or not D.available() then return nil end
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
    local out = {"<h2>Dan estimate (4K)</h2>"}
    if e.dan == nil then
        out[#out + 1] = "<p class=dim>Not enough clears yet.</p>"
        return table.concat(out)
    end
    out[#out + 1] = string.format("<div class=tiles><div class=tile><b>%s</b>Estimate (%.2f)</div>", D.name(e.dan), e.dan)
    for _, tile in ipairs(D.TILES) do
        local t = e.tiles[tile]
        out[#out + 1] = string.format("<div class=tile><b>%s</b>%s (%d clears)</div>",
            t.qualified and string.format("%.2f", t.value) or "-", D.TILE_NAMES[tile], t.clears)
    end
    if e.ln then
        out[#out + 1] = string.format("<div class=tile><b>%s</b>LN (%.2f)</div>", D.name(e.ln, "ln"), e.ln)
    end
    out[#out + 1] = "</div><p class=dim>Estimate only. Chart dans by mania-tracker's dan-calc; Wife3 converted to osu! accuracy.</p>"
    return table.concat(out)
end

-- background warm-up: asks for the dans of the profile's played charts
-- that aren't cached yet, a few at a time (the system layer calls it)
local queue = {}
function D.warmupStep()
    if not D.available() or COMP.stats == nil then return end
    if #queue == 0 then
        if queue.done then return end
        queue = COMP.stats.query([[
            SELECT DISTINCT p.chartkey AS chartkey, p.rate AS rate FROM plays p
            WHERE p.keys = 4 AND p.failed = 0 AND NOT EXISTS (
                SELECT 1 FROM chart_dan d WHERE d.chartkey = p.chartkey
                  AND ABS(d.rate - p.rate) < 0.0005 AND d.version = ?)
            LIMIT 40]], {CHART_DAN_VERSION})
        if #queue == 0 then queue = {done = true} return end
    end
    for _ = 1, 4 do
        local item = table.remove(queue)
        if item then D.chartDan(item.chartkey, item.rate) end
    end
end

-- new plays can need new chart dans: look again
function D.resetWarmup() queue = {} end

-- the dan badge picture (mania-tracker's art, Graphics/dans): "7+" ->
-- reform/7-mid-high.png, LN 12 -> ln/12.png
local BADGE_LEVELS = {"1", "2", "3", "4", "5", "6", "7", "8", "9", "10",
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa"}
local BADGE_TIERS = {["--"] = "-low", ["-"] = "-mid-low", [""] = "", ["+"] = "-mid-high", ["++"] = "-high"}
function D.badgePath(dan, family)
    if dan == nil then return nil end
    local maxLevel = family == "ln" and 17 or #BADGE_LEVELS
    local level = math.min(maxLevel, math.max(1, math.floor(dan + 0.5)))
    local variant = D.name(dan, family):match("([+-]*)$") or ""
    local file
    if family == "ln" then
        file = "dans/ln/" .. level .. BADGE_TIERS[variant]
    else
        file = "dans/reform/" .. BADGE_LEVELS[level] .. BADGE_TIERS[variant]
    end
    -- an exact file path: GetPathG("", "dans/reform/7") would also match
    -- 7-low, 7-mid-high, ... and stop the game with a dialog
    return "/" .. THEME:GetCurrentThemeDirectory() .. "Graphics/" .. file .. ".png"
end
