-- comp rates: any rate from 0.05x to 3x in 0.01 steps (hold Ctrl), but
-- only rates on 0.05 steps are ranked, and scores under 0.5x aren't saved
-- (both enforced by the engine in StageStats.cpp; this is for the UI).

COMP.rates = {}
local R = COMP.rates

function R.round(rate)
    return math.floor(rate * 100 + 0.5) / 100
end

function R.ranked(rate)
    local steps = rate / 0.05
    return rate >= 0.5 - 0.0001 and math.abs(steps - math.floor(steps + 0.5)) < 0.002
end

function R.saved(rate)
    return rate >= 0.5 - 0.0001
end

-- "1.05x"; "1.0x" keeps one decimal
function R.text(rate)
    local s = string.format("%.2f", R.round(rate))
    if s:sub(-1) == "0" then s = s:sub(1, -2) end
    return s .. "x"
end

-- a short note for rates that don't count fully
function R.note(rate)
    if not R.saved(rate) then return "not saved under 0.5x" end
    if not R.ranked(rate) then return "unranked rate" end
    return nil
end

-- Rebirth's rate keys: 0.1 / 0.05 steps, plus 0.01 with Ctrl held
function changeMusicRate(direction, useSmallIncrement)
    local inc = useSmallIncrement and 0.05 or 0.1
    if INPUTFILTER:IsControlPressed() then inc = 0.01 end
    setMusicRate(R.round(getCurRateValue() + inc * (direction or 1)))
end
