-- comp: a score's accuracy in other systems, like Etterna's results screen
-- does: Wife3 and Wife2 at any judge, StepMania dance points, and osu!mania
-- accuracy (ScoreV1 and ScoreV2) at any OD. Worked out from the play's tap
-- offsets, so it is exact for Wife and DP and close for osu! (osu! also
-- judges long note releases, which Etterna doesn't record).
--
-- A measure is one entry in A.MEASURES: a name, the setting it takes (judge
-- or OD), and compute(play, setting) -> percent. Adding one is one entry.

COMP.accuracy = {}
local A = COMP.accuracy

local MISS_MS = 180

local function judgeLabel(j) return j == 9 and "Justice" or ("J" .. j) end
local function scale(j) return (ms and ms.JudgeScalers and ms.JudgeScalers[j]) or 1 end

-- points over the play's taps, holds and mines
local function wifeLike(play, perTap, holdMiss, mineHit)
    if play.taps == 0 then return 0 end
    local p = 0
    for _, off in ipairs(play.offsets) do p = p + perTap(off) end
    p = p + play.unrecorded * perTap(1000)
    p = p + play.holdsMissed * holdMiss + play.minesHit * mineHit
    return p / (play.taps * 2) * 100
end

-- counts per window: windows = upper bounds (ms), last one catches misses
local function countWindows(play, windows)
    local counts = {}
    for i = 1, #windows + 1 do counts[i] = 0 end
    for _, off in ipairs(play.offsets) do
        local a = math.abs(off)
        local i = #windows + 1
        for w, bound in ipairs(windows) do
            if a <= bound then i = w break end
        end
        counts[i] = counts[i] + 1
    end
    counts[#windows + 1] = counts[#windows + 1] + play.unrecorded
    return counts
end

local function osuWindows(od)
    return {16, 64 - 3 * od, 97 - 3 * od, 127 - 3 * od, 151 - 3 * od}
end

local function osuAcc(play, od, v2)
    if play.taps == 0 then return 0 end
    local c = countWindows(play, osuWindows(od))
    local max = v2 and 305 or 300
    local pts = max * c[1] + 300 * c[2] + 200 * c[3] + 100 * c[4] + 50 * c[5]
    return pts / (max * play.taps) * 100
end

local JUDGES = {4, 5, 6, 7, 8, 9}
local ODS = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10}

A.MEASURES = {
    {
        name = "Wife3", settings = JUDGES, label = judgeLabel,
        compute = function(play, j)
            local ts = scale(j)
            return wifeLike(play, function(off) return wife3(math.abs(off), ts) end, -4.5, -7)
        end,
    },
    {
        name = "Wife2", settings = JUDGES, label = judgeLabel,
        compute = function(play, j)
            local ts = scale(j)
            return wifeLike(play, function(off) return wife2(math.min(math.abs(off), 1000), ts) end, -6, -8)
        end,
    },
    {
        name = "DP", settings = JUDGES, label = judgeLabel,
        compute = function(play, j)
            local ts = scale(j)
            local w = {22.5 * ts, 45 * ts, 90 * ts, 135 * ts, math.max(180 * ts, 180)}
            local c = countWindows(play, w)
            local pts = 2 * (c[1] + c[2]) + c[3] - 4 * c[5] - 8 * c[6]
                + 6 * play.holdsHit - 8 * play.minesHit
            local max = 2 * play.taps + 6 * play.holds
            return max > 0 and pts / max * 100 or 0
        end,
    },
    {
        name = "osu!mania", settings = ODS, label = function(od) return "OD" .. od end,
        compute = function(play, od) return osuAcc(play, od, false) end,
    },
    {
        name = "osu!mania V2", settings = ODS, label = function(od) return "OD" .. od end,
        compute = function(play, od) return osuAcc(play, od, true) end,
    },
}

local TAPS = {TapNoteType_Tap = true, TapNoteType_HoldHead = true, TapNoteType_Lift = true}
local JUDGE_TNS = {"TapNoteScore_W1", "TapNoteScore_W2", "TapNoteScore_W3", "TapNoteScore_W4", "TapNoteScore_W5", "TapNoteScore_Miss"}

local function radar(rv, cat)
    local ok, v = pcall(function() return rv:GetValue(cat) end)
    return ok and v or 0
end

-- what the measures need from a play: tap offsets (taps only), and holds
-- and mines from the player's stage stats. score: the HighScore (for its
-- replay), pss: PlayerStageStats
function A.playData(score, pss)
    local offsets, types
    if score then
        local ok = pcall(function()
            local r = score:GetReplay()
            r:LoadAllData()
            offsets = r:GetOffsetVector()
            types = r:GetTapNoteTypeVector()
        end)
        if not ok then offsets = nil end
    end
    if (offsets == nil or #offsets == 0) and pss then
        offsets = pss:GetOffsetVector()
        types = pss.GetTapNoteTypeVector and pss:GetTapNoteTypeVector() or nil
    end
    offsets = offsets or {}
    local taps = {}
    local useTypes = types ~= nil and #types == #offsets
    for i, off in ipairs(offsets) do
        if not useTypes or TAPS[types[i]] then
            taps[#taps + 1] = math.abs(off) >= MISS_MS and 1000 or off
        end
    end
    local total = 0
    for _, tns in ipairs(JUDGE_TNS) do total = total + (pss and pss:GetTapNoteScores(tns) or 0) end
    total = math.max(total, #taps)
    local possible, actual = pss and pss:GetRadarPossible(), pss and pss:GetRadarActual()
    local holds = possible and (radar(possible, "RadarCategory_Holds") + radar(possible, "RadarCategory_Rolls")) or 0
    local held = actual and (radar(actual, "RadarCategory_Holds") + radar(actual, "RadarCategory_Rolls")) or 0
    local mines = possible and radar(possible, "RadarCategory_Mines") or 0
    local avoided = actual and radar(actual, "RadarCategory_Mines") or 0
    return {
        offsets = taps,
        taps = total,
        -- misses the replay has no offset for
        unrecorded = total - #taps,
        holds = holds,
        holdsHit = math.min(held, holds),
        holdsMissed = math.max(0, holds - held),
        minesHit = math.max(0, mines - avoided),
    }
end

function A.compute(play, measure, setting)
    local ok, v = pcall(measure.compute, play, setting)
    return ok and v or 0
end

-- the player's pick, kept while the game runs
A.state = A.state or {measure = 1, setting = {}}

function A.current()
    local m = A.MEASURES[A.state.measure] or A.MEASURES[1]
    local s = A.state.setting[m.name]
    if s == nil then
        s = m.settings == JUDGES and math.max(4, math.min(9, GetTimingDifficulty and GetTimingDifficulty() or 4)) or 8
    end
    return m, s
end

function A.step(dMeasure, dSetting)
    local n = #A.MEASURES
    A.state.measure = ((A.state.measure - 1 + dMeasure) % n) + 1
    local m, s = A.current()
    if dSetting ~= 0 then
        local idx = 1
        for i, v in ipairs(m.settings) do if v == s then idx = i end end
        idx = math.max(1, math.min(#m.settings, idx + dSetting))
        A.state.setting[m.name] = m.settings[idx]
    end
end
