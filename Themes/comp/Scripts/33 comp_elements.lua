-- comp gameplay elements, added to Rebirth's playfield (see
-- BGAnimations/ScreenGameplay overlay/elements/_gameplayelements.lua):
--
--   CompChartDan     the chart's dan badge, dan name and skill tile (4K)
--   CompPlayerStats  your dan, your rating and the chart's MSD at this rate
--   CompLiveMSD      what the play is worth right now: the overall SSR at
--                    the current wife% (live MSD ticker)
--
-- Each is switched on/off in Options (Presets page, comp Playfield) and moved
-- or resized in Customize Playfield like Rebirth's own elements: positions
-- live in playerConfig's GameplayXYCoordinates / GameplaySizes per keymode.

COMP.elements = {}
local E = COMP.elements

E.LIST = {
    {name = "CompChartDan", display = "Chart Dan", x = 0.86, y = 0.16, zoom = 1,
     explanation = "Show the chart's dan (badge and skill tile) during gameplay. 4K only."},
    {name = "CompPlayerStats", display = "Player Stats", x = 0.86, y = 0.27, zoom = 1,
     explanation = "Show your dan and rating and the chart's MSD at this rate during gameplay."},
    {name = "CompLiveMSD", display = "Live MSD", x = 0.86, y = 0.37, zoom = 1,
     explanation = "Show what the play is worth right now: the MSD (overall SSR) your current wife% would give."},
}

-- defaults: off, and a spot on the right for every keymode. Added to
-- playerConfig's defaults, so profiles get them when they load.
if playerConfig ~= nil and playerConfig.default ~= nil then
    local d = playerConfig.default
    for _, el in ipairs(E.LIST) do
        if d[el.name] == nil then d[el.name] = false end
        for _, coords in pairs(d.GameplayXYCoordinates or {}) do
            coords[el.name .. "X"] = coords[el.name .. "X"] or SCREEN_WIDTH * el.x
            coords[el.name .. "Y"] = coords[el.name .. "Y"] or SCREEN_HEIGHT * el.y
        end
        for _, sizes in pairs(d.GameplaySizes or {}) do
            sizes[el.name .. "Zoom"] = sizes[el.name .. "Zoom"] or el.zoom
        end
    end
end

function E.enabled(name)
    return playerConfig:get_data()[name] == true
end

function E.setEnabled(name, on)
    playerConfig:get_data()[name] = on and true or false
    playerConfig:set_dirty()
    playerConfig:save()
end

local function keymode()
    local steps = GAMESTATE:GetCurrentSteps()
    local style = GAMESTATE:GetCurrentStyle()
    if style then return style:ColumnsPerPlayer() .. "K" end
    return "4K"
end

-- position, zoom and Customize Playfield support for one element frame
local function movable(name)
    return {
        InitCommand = function(self)
            local km = keymode()
            local coords = playerConfig:get_data().GameplayXYCoordinates[km] or {}
            local sizes = playerConfig:get_data().GameplaySizes[km] or {}
            MovableValues[name .. "X"] = coords[name .. "X"] or SCREEN_CENTER_X
            MovableValues[name .. "Y"] = coords[name .. "Y"] or SCREEN_CENTER_Y
            MovableValues[name .. "Zoom"] = sizes[name .. "Zoom"] or 1
            self:playcommand("SetUpMovableValues")
            registerActorToCustomizeGameplayUI({
                actor = self,
                coordInc = {5, 1},
                zoomInc = {0.1, 0.05},
            })
        end,
        SetUpMovableValuesMessageCommand = function(self)
            self:xy(MovableValues[name .. "X"], MovableValues[name .. "Y"])
            self:zoom(MovableValues[name .. "Zoom"])
        end,
    }
end

local BADGE = 44
local GAP = 8
local PAD = 8

-- badge + two lines of text, laid out once the texture and text sizes are
-- known
local function card(name, badgePath, faded, line1, line2)
    local frame = Def.ActorFrame(movable(name))
    frame.Name = name
    frame.OnCommand = function(self)
        local badge = self:GetChild("Badge")
        local t1, t2 = self:GetChild("Line1"), self:GetChild("Line2")
        local bw = badge:GetZoomedWidth()
        local tw = math.max(t1:GetZoomedWidth(), t2:GetZoomedWidth())
        local w = PAD + bw + GAP + tw + PAD
        local left = -w / 2
        badge:x(left + PAD + bw / 2)
        t1:x(left + PAD + bw + GAP)
        t2:x(left + PAD + bw + GAP)
    end
    frame[#frame + 1] = Def.Sprite {
        Name = "Badge",
        Texture = badgePath or THEME:GetPathG("", "comp logo"),
        InitCommand = function(self)
            self:zoom(BADGE / self:GetHeight())
            if faded or badgePath == nil then self:diffusealpha(0.3) end
        end,
    }
    frame[#frame + 1] = LoadFont("Common Normal") .. {
        Name = "Line1",
        InitCommand = function(self)
            self:halign(0):valign(1):y(-1):zoom(0.62):settext(line1):diffuse(COMP.getAccentColor())
        end,
    }
    frame[#frame + 1] = LoadFont("Common Normal") .. {
        Name = "Line2",
        InitCommand = function(self)
            self:halign(0):valign(0):y(2):zoom(0.46):settext(line2):diffuse(color("#c8c8ce"))
        end,
    }
    return frame
end

local function rateText(rate)
    return (string.format("%.2f", rate):gsub("0$", "")) .. "x"
end

local function chartDanElement()
    local steps = GAMESTATE:GetCurrentSteps()
    local rate = getCurRateValue and getCurRateValue() or 1
    local cd
    if steps and GAMESTATE:GetCurrentStyle():ColumnsPerPlayer() == 4 and COMP.dans and COMP.dans.available() then
        local ok, r = pcall(COMP.dans.chartDan, steps:GetChartKey(), rate, true)
        if ok then cd = r end
    end
    local tile = cd and cd.tiles and cd.tiles[1] or nil
    local line1 = cd and (COMP.dans.name(cd.dan, cd.family) .. " dan") or "No dan"
    local line2 = string.format("%s%s", tile and (tile:sub(1, 1):upper() .. tile:sub(2) .. " · ") or "", rateText(rate))
    return card("CompChartDan", cd and COMP.dans.badgePath(cd.dan, cd.family) or nil, false, line1, line2)
end

local function playerStatsElement()
    local steps = GAMESTATE:GetCurrentSteps()
    local rate = getCurRateValue and getCurRateValue() or 1
    local profile = PROFILEMAN:GetProfile(PLAYER_1)
    local e = (COMP.dans and COMP.dans.available()) and COMP.dans.estimate() or {}
    local dan = e.dan and (COMP.dans.name(e.dan, e.family) .. " dan") or "No dan yet"
    local rating = profile and profile:GetPlayerRating() or 0
    if COMP.online and COMP.online.loggedIn() then rating = COMP.online.identity().rating end
    local line1 = string.format("%s · %.2f", dan, rating)
    local line2 = steps and string.format("Chart %.2f MSD at %s", steps:GetMSD(rate, 1), rateText(rate)) or ""
    return card("CompPlayerStats", e.dan and COMP.dans.badgePath(e.dan, e.family) or nil, false, line1, line2)
end

-- SSR at a wife% (0-1) on the curve from CompLiveMSDCurve: linear between
-- samples, the top sample above the calc's cap, falling to 0 at 0%
local function ssrAt(curve, w)
    local g, v = curve.goals, curve.ssr
    local n = #v
    if n == 0 then return 0 end
    if w >= g[n] then return v[n] end
    if w <= 0 then return 0 end
    if w <= g[1] then return v[1] * w / g[1] end
    local lo, hi = 1, n
    while hi - lo > 1 do -- binary search for the bracketing samples
        local mid = math.floor((lo + hi) / 2)
        if g[mid] <= w then lo = mid else hi = mid end
    end
    return v[lo] + (v[hi] - v[lo]) * (w - g[lo]) / (g[hi] - g[lo])
end

local function liveMSDElement()
    local steps = GAMESTATE:GetCurrentSteps()
    local rate = getCurRateValue and getCurRateValue() or 1
    local curve -- set once the worker is done
    local wife = 1 -- 100% until the first judgment
    local started = steps ~= nil and CompLiveMSDStart ~= nil and CompLiveMSDStart(steps, rate)

    local frame = Def.ActorFrame(movable("CompLiveMSD"))
    frame.Name = "CompLiveMSD"
    local init = frame.InitCommand
    frame.InitCommand = function(self)
        init(self)
        if started then
            -- poll for the curve, then stop polling
            self:SetUpdateFunction(function(s)
                curve = CompLiveMSDCurve()
                if curve then
                    s:SetUpdateFunction(nil)
                    s:playcommand("Refresh")
                end
            end)
        end
    end
    frame.JudgmentMessageCommand = function(self, msg)
        if msg.WifePercent == nil then return end
        wife = msg.WifePercent / 100
        if curve then self:playcommand("Refresh") end
    end

    frame[#frame + 1] = LoadFont("Common Large") .. {
        Name = "Value",
        InitCommand = function(self)
            self:zoom(0.42):settext(started and "..." or "--"):diffuse(COMP.getAccentColor())
        end,
        RefreshCommand = function(self)
            local v = ssrAt(curve, wife)
            self:settextf("%.2f", v):diffuse(colorByMSD and colorByMSD(v) or COMP.getAccentColor())
        end,
    }
    return frame
end

-- called by Rebirth's _gameplayelements.lua
function COMP.gameplayElements(t)
    if E.enabled("CompChartDan") then t[#t + 1] = chartDanElement() end
    if E.enabled("CompPlayerStats") then t[#t + 1] = playerStatsElement() end
    if E.enabled("CompLiveMSD") then t[#t + 1] = liveMSDElement() end
end
