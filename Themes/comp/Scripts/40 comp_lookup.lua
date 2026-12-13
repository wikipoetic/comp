-- comp: an EtternaOnline player's dan estimate (Options > comp Extras >
-- Look Up a Player, or the Lookup button in song select).
--
-- Their valid 4K scores come from EtternaOnline's public API. A chart that
-- is also in your library is rated exactly with dan-calc (chartkeys are the
-- same everywhere). One you don't have is rated from its MSD, using how
-- MSD lines up with dan-calc's dans on the charts comp has already rated.
-- Then the usual credit and tile rules make the estimate.

COMP.lookup = {}
local L = COMP.lookup

-- EtternaOnline's skillset order -> comp's dan tiles
local TILE_OF = {nil, "speed", "speed", "speed", "stamina", "jack", "jack", "tech"}

-- MSD at a rate -> dan, learned from charts comp has rated (nearest MSDs)
local calibration = nil
function L.calibration()
    if calibration then return calibration end
    local pts = {}
    local rows = COMP.stats.query([[SELECT chartkey, rate, dan FROM chart_dan
        WHERE skill LIKE 'rice|%' AND dan > 0 LIMIT 1500]])
    for _, r in ipairs(rows) do
        local steps = SONGMAN:GetStepsByChartKey(r.chartkey)
        if steps then pts[#pts + 1] = {steps:GetMSD(r.rate, 1), r.dan} end
    end
    table.sort(pts, function(a, b) return a[1] < b[1] end)
    calibration = pts
    return pts
end

function L.danForMSD(msd)
    local pts = L.calibration()
    if #pts < 30 then
        -- too few rated charts yet: a rough line through dan-calc's results
        return math.max(0.5, (msd - 9) / 2.05 + 1)
    end
    -- mean dan of the 25 charts closest in MSD
    local lo, hi = 1, #pts
    while lo < hi do
        local mid = math.floor((lo + hi) / 2)
        if pts[mid][1] < msd then lo = mid + 1 else hi = mid end
    end
    local a, b, n, sum = lo - 1, lo, 0, 0
    while n < 25 and (a >= 1 or b <= #pts) do
        local useA = a >= 1 and (b > #pts or math.abs(pts[a][1] - msd) <= math.abs(pts[b][1] - msd))
        if useA then sum = sum + pts[a][2] a = a - 1 else sum = sum + pts[b][2] b = b + 1 end
        n = n + 1
    end
    -- beyond the rated range, keep the slope going
    local d = sum / n
    if msd > pts[#pts][1] then d = d + (msd - pts[#pts][1]) / 2.05 end
    if msd < pts[1][1] then d = d - (pts[1][1] - msd) / 2.05 end
    return math.max(0.5, d)
end

function L.start(name)
    calibration = nil
    return CompEOLookup ~= nil and CompEOLookup(name)
end

-- the estimate from a finished lookup
function L.estimate(status)
    local plays, exact, approx = {}, 0, 0
    for _, s in ipairs(status.scores or {}) do
        if s.keys == 4 and s.valid and not s.cc and s.rate >= 0.5 then
            plays[#plays + 1] = {chartkey = s.chartkey, rate = s.rate, wife_j4 = s.wife, eo = s}
        end
    end
    local function chartDanOf(p)
        if SONGMAN:GetStepsByChartKey(p.chartkey) then
            local cd, why = COMP.dans.chartDan(p.chartkey, p.rate)
            if cd then exact = exact + 1 end
            return cd, why
        end
        -- not in your library: from its MSD at the rate (MSD scales with rate)
        local msd = p.eo.msd * p.rate
        local top, best = 2, -1
        for i = 2, 8 do
            if (p.eo.ssr[i] or 0) > best then top, best = i, p.eo.ssr[i] end
        end
        approx = approx + 1
        return {dan = L.danForMSD(msd), family = "rice", tiles = {TILE_OF[top]}, approx = true}
    end
    local e = COMP.dans.estimateFrom(plays, chartDanOf)
    e.scores4k = #plays
    e.exact, e.approx = exact, approx
    return e
end
