-- comp insights: the second stats page. Top plays per category (Etterna
-- skillsets, chart MSD, dan tiles) and tips on where to improve, each with
-- a dan search that finds charts to practise on.

COMP.insights = {}
local I = COMP.insights
local S, D = COMP.stats, COMP.dans

-- what a category ranks by: an SSR column, the chart's MSD, or dan credit
I.CATEGORIES = {
    {id = "overall", name = "Overall", kind = "ssr", col = "ssr_overall"},
    {id = "hardest", name = "Hardest", kind = "msd"},
    {id = "stream", name = "Stream", kind = "ssr", col = "ssr_stream"},
    {id = "jumpstream", name = "JS", kind = "ssr", col = "ssr_jumpstream"},
    {id = "handstream", name = "HS", kind = "ssr", col = "ssr_handstream"},
    {id = "stamina", name = "Stamina", kind = "ssr", col = "ssr_stamina"},
    {id = "jackspeed", name = "JackSpeed", kind = "ssr", col = "ssr_jackspeed"},
    {id = "chordjack", name = "CJ", kind = "ssr", col = "ssr_chordjack"},
    {id = "technical", name = "Tech", kind = "ssr", col = "ssr_technical"},
    {id = "dan_speed", name = "Dan Speed", kind = "dan", tile = "speed"},
    {id = "dan_stamina", name = "Dan Stamina", kind = "dan", tile = "stamina"},
    {id = "dan_tech", name = "Dan Tech", kind = "dan", tile = "tech"},
    {id = "dan_jack", name = "Dan Jack", kind = "dan", tile = "jack"},
}

-- Etterna skillsets -> the dan tile that trains them
local SKILL_TILE = {
    stream = "speed", jumpstream = "speed", handstream = "speed", stamina = "stamina",
    jackspeed = "jack", chordjack = "jack", technical = "tech",
}

-- the clear bar (96% osu! accuracy) as Wife3 J4
local function barWife()
    local bar = D.barFor("rice")
    for _, row in ipairs(D.OSU_TO_WIFE3) do
        if math.abs(row.osu - bar) < 1e-6 then return row.wife end
    end
    return 0.941
end

-- best play per chart by a column (SQLite takes the other columns from the
-- row with the MAX): {chartkey, title, difficulty, rate, wife, unix, value}
local function bestBy(expr, limit, where, params)
    params = params or {}
    params[#params + 1] = limit
    return S.query(string.format([[
        SELECT chartkey, title, difficulty, rate, wife_j4 AS wife, unix, MAX(%s) AS value
        FROM plays WHERE keys = 4 AND failed = 0 AND valid = 1 AND cc = 0 AND %s IS NOT NULL %s
        GROUP BY chartkey ORDER BY value DESC LIMIT ?]], expr, expr, where or ""), params)
end

-- the top plays of a category; e = a dan estimate (for dan categories)
function I.topPlays(cat, limit, e)
    limit = limit or 15
    if cat.kind == "ssr" then
        return bestBy(cat.col, limit)
    elseif cat.kind == "msd" then
        -- only plays that clear the bar: hardest charts you really cleared
        return bestBy("msd", limit, "AND wife_j4 >= ?", {barWife()})
    end
    -- dan tiles: credited clears that count toward the tile
    e = e or D.estimate()
    local out = {}
    for _, c in ipairs(e.list or {}) do
        if c.family == "rice" then
            for _, tile in ipairs(c.tiles) do
                if tile == cat.tile then
                    local p = c.play
                    out[#out + 1] = {chartkey = p.chartkey, title = p.title, difficulty = p.difficulty,
                        rate = p.rate, wife = p.wife_j4, unix = p.unix, value = c.credit, chartDan = c.chartDan}
                    break
                end
            end
        end
        if #out >= limit then break end
    end
    return out
end

-- how a category's value reads in the list
function I.valueText(cat, row)
    if cat.kind == "dan" then return D.name(row.value) end
    return string.format("%.2f", row.value or 0)
end

---------------------------------------------------------------- tips

-- each tip: {title, text, action = dan search preset or nil, weight}
function I.tips(e)
    e = e or D.estimate()
    local tips = {}
    local function add(weight, title, text, action)
        tips[#tips + 1] = {weight = weight, title = title, text = text, action = action}
    end
    local level = e.rice and math.floor(e.rice + 0.5) or nil

    -- 1. dan tiles: the one holding the headline back, ones without a verdict
    if e.rice then
        if e.weakest then
            local v = e.tiles[e.weakest].value
            local gap = e.rice - v
            if gap > 0.25 then
                local tile = D.TILE_NAMES[e.weakest]
                add(10 + gap * 10, tile .. " holds your dan back",
                    string.format("%s is at %.2f, %.2f under your %s (%.2f). Clear %s charts around %s at 96%%+ (osu!) to pull it up.",
                        tile, v, gap, D.name(e.rice), e.rice, tile:lower(), D.name(v + 0.5)),
                    {skill = e.weakest, level = math.floor(v + 1)})
            end
        end
        for _, tile in ipairs(D.TILES) do
            local t = e.tiles[tile]
            if not t.qualified then
                local name = D.TILE_NAMES[tile]
                add(8, "No " .. name .. " verdict yet",
                    string.format("%d clears count toward %s; a verdict needs 4 with %s as the chart's main skill. Play a few %s charts near %s.",
                        t.clears, name, name:lower(), name:lower(), D.name(e.rice)),
                    {skill = tile, level = level})
            end
        end
    elseif e.available then
        add(20, "Get a dan",
            string.format("%d of 4 clears counted so far. Clear 4K charts at 96%%+ (osu! accuracy, about %.1f%% Wife3 J4) to get your first dan.",
                e.clears or 0, barWife() * 100),
            {skill = "any", level = 3})
    end

    -- 2. Etterna skillsets: the lowest one against the best
    local rating = S.query("SELECT * FROM ratings ORDER BY unix DESC LIMIT 1")[1]
    if rating then
        local best, lowest = 0, nil
        for skill in pairs(SKILL_TILE) do
            local v = rating[skill] or 0
            best = math.max(best, v)
            if lowest == nil or v < (rating[lowest] or 0) then lowest = skill end
        end
        if lowest and best > 0 then
            local v = rating[lowest] or 0
            local share = v / best
            if share < 0.88 then
                add(6 + (1 - share) * 20, S.SKILL_NAMES[lowest] .. " is your lowest skillset",
                    string.format("%.2f, %d%% of your best skillset (%.2f). Charts with %s around %.0f-%.0f MSD raise it fastest.",
                        v, math.floor(share * 100 + 0.5), best, S.SKILL_NAMES[lowest]:lower(), v + 0.5, v + 1.5),
                    level and {skill = SKILL_TILE[lowest], level = level} or nil)
            end
        end
    end

    -- 3. accuracy on the hardest recent plays: under the bar, or far above it
    local recent = S.query([[
        SELECT wife_j4 AS wife, msd FROM plays
        WHERE keys = 4 AND failed = 0 AND valid = 1 AND unix >= CAST(strftime('%s', 'now', '-30 days') AS INTEGER)
        ORDER BY msd DESC LIMIT 20]])
    if #recent >= 8 then
        local sum = 0
        for _, r in ipairs(recent) do sum = sum + (r.wife or 0) end
        local mean = sum / #recent
        local bar = barWife()
        if mean < bar - 0.01 then
            add(12 + (bar - mean) * 200, "Accuracy is what's missing",
                string.format("Your 20 hardest plays this month average %.2f%%, under the %.1f%% clear bar, so they barely count. Play half a dan lower and go for clean scores.",
                    mean * 100, bar * 100),
                level and {skill = "any", level = math.max(1, level - 1)} or nil)
        elseif mean > bar + 0.025 then
            add(9, "Ready to push",
                string.format("Your hardest plays this month average %.2f%%, well over the %.1f%% bar. A dan higher will move your estimate more.",
                    mean * 100, bar * 100),
                level and {skill = "any", level = level + 1} or nil)
        end
    end

    -- 4. judgements over the last 100 plays: misses and greats
    local j = S.query([[
        SELECT SUM(marv) AS marv, SUM(perf) AS perf, SUM(great) AS great, SUM(good) AS good,
               SUM(bad) AS bad, SUM(miss) AS miss
        FROM (SELECT * FROM plays WHERE keys = 4 AND failed = 0 ORDER BY unix DESC LIMIT 100)]])[1]
    if j and (j.marv or 0) > 0 then
        local total = j.marv + j.perf + j.great + j.good + j.bad + j.miss
        local missShare = (j.miss + j.bad) / total
        local greatShare = (j.great + j.good) / total
        if missShare > 0.012 then
            add(7 + missShare * 300, "Too many misses",
                string.format("%.1f%% of your notes in the last 100 plays were misses or bads. A miss costs about as much as ten greats: try 0.05x-0.1x slower until runs stay clean.",
                    missShare * 100))
        elseif greatShare > 0.06 then
            add(5 + greatShare * 50, "Lots of greats",
                string.format("%.1f%% greats and goods in the last 100 plays. Timing, not reading, is the limit: play charts you can read easily and aim for marvelous.",
                    greatShare * 100))
        end
    end

    -- 5. timing: overall early/late and one column apart from the others
    local cols = S.columns(200)
    if #cols >= 4 then
        local sum, hits, lo, hi = 0, 0, nil, nil
        for _, c in ipairs(cols) do
            sum = sum + (c.mean or 0) * (c.hits or 0)
            hits = hits + (c.hits or 0)
            if lo == nil or c.mean < lo.mean then lo = c end
            if hi == nil or c.mean > hi.mean then hi = c end
        end
        local mean = hits > 0 and sum / hits or 0
        if math.abs(mean) > 3 then
            add(4 + math.abs(mean), mean > 0 and "You hit late" or "You hit early",
                string.format("On average %.1f ms %s over your last 200 plays. Moving the global offset by %+.0f ms puts you on the beat.",
                    math.abs(mean), mean > 0 and "late" or "early", -mean))
        end
        if hi.mean - lo.mean > 5 then
            add(4 + (hi.mean - lo.mean) / 2, "One column is off",
                string.format("Column %d is %.1f ms later than column %d. Usually a finger habit: slow, even-handed charts help.",
                    hi.col + 1, hi.mean - lo.mean, lo.col + 1))
        end
    end

    -- 6. playing regularly
    local days = S.query([[SELECT COUNT(DISTINCT date(unix, 'unixepoch', 'localtime')) AS n FROM plays
        WHERE unix >= CAST(strftime('%s', 'now', '-14 days') AS INTEGER)]])[1]
    if days and (days.n or 0) < 4 and (S.summary().plays or 0) > 0 then
        add(3, "Play more often",
            string.format("You played on %d of the last 14 days. Short sessions most days improve faster than long ones now and then.", days.n or 0))
    end

    table.sort(tips, function(a, b) return a.weight > b.weight end)
    return tips
end
