-- comp stats page: rating over time, sessions, timing detail, dan progress
-- and exports. Opened from song select (stats icon or Ctrl+6).
--
-- Keys: Left/Right period, Up/Down skillset, 1 CSV, 2 JSON, 3 HTML, Back exits.

local S = COMP.stats
S.sync()

local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local pad = H * 0.035
local headerH = H * 0.09
local leftW = W * 0.58
local rightX = leftW + pad * 2
local rightW = W - rightX - pad
local graphH = H * 0.36
local textZoom = 0.5
local smallZoom = 0.38

local state = {period = 1, skill = 1}
local sessions = S.sessions(14)
local columns = S.columns(200)
local summary = S.summary()

local function accent() return COMP.getAccentColor() end
local function surface() return color("#141416") end
local function dim() return color("#9a9aa2") end
local function text() return color("#e6e6e8") end

local function label(params)
    return LoadFont(params.font or "Common Normal") .. {
        Name = params.name,
        InitCommand = function(self)
            self:halign(params.halign or 0):valign(params.valign or 0.5)
            self:xy(params.x or 0, params.y or 0)
            self:zoom(params.zoom or textZoom)
            if params.maxwidth then self:maxwidth(params.maxwidth / (params.zoom or textZoom)) end
            self:diffuse(params.dim and dim() or text())
            if params.text then self:settext(params.text) end
            if params.init then params.init(self) end
        end,
        SetCommand = params.set,
        ColorConfigUpdatedMessageCommand = params.accent and function(self) self:diffuse(accent()) end or nil,
    }
end

local function box(x, y, w, h, c, alpha)
    return Def.Quad {
        InitCommand = function(self)
            self:halign(0):valign(0):xy(x, y):zoomto(w, h)
            self:diffuse(c or surface()):diffusealpha(alpha or 1)
        end,
    }
end

local t = Def.ActorFrame {
    Name = "CompStats",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type ~= "InputEventType_FirstPress" then return end
            local b = event.button
            local ch = event.char
            if b == "Back" then
                SCREENMAN:GetTopScreen():Cancel()
            elseif b == "MenuLeft" or b == "Left" then
                state.period = state.period == 1 and #S.PERIODS or state.period - 1
                MESSAGEMAN:Broadcast("CompStatsChanged")
            elseif b == "MenuRight" or b == "Right" then
                state.period = state.period % #S.PERIODS + 1
                MESSAGEMAN:Broadcast("CompStatsChanged")
            elseif b == "MenuUp" or b == "Up" then
                state.skill = state.skill == 1 and #S.SKILLS or state.skill - 1
                MESSAGEMAN:Broadcast("CompStatsChanged")
            elseif b == "MenuDown" or b == "Down" then
                state.skill = state.skill % #S.SKILLS + 1
                MESSAGEMAN:Broadcast("CompStatsChanged")
            elseif ch == "1" or ch == "2" or ch == "3" then
                local path
                if ch == "1" then path = S.exportCSV()
                elseif ch == "2" then path = S.exportJSON()
                else path = S.exportHTML() end
                if path then
                    SCREENMAN:SystemMessage("Exported to " .. path)
                else
                    SCREENMAN:SystemMessage("Export failed")
                end
            end
        end)
        self:playcommand("Set")
    end,
    CompStatsChangedMessageCommand = function(self) self:playcommand("Set") end,
}

t[#t + 1] = box(0, 0, W, H, color("#0b0b0c"), 1)
t[#t + 1] = COMP.snowLayer()

-- header
t[#t + 1] = box(0, 0, W, headerH, surface(), 1)
t[#t + 1] = Def.Quad {
    InitCommand = function(self)
        self:halign(0):valign(0):xy(0, headerH - 2):zoomto(W, 2)
        self:playcommand("ColorConfigUpdated")
    end,
    ColorConfigUpdatedMessageCommand = function(self) self:diffuse(accent()) end,
}
t[#t + 1] = label {
    font = "Common Large", x = pad, y = headerH / 2, zoom = 0.7,
    text = "Stats", accent = true,
    init = function(self) self:diffuse(accent()) end,
}
t[#t + 1] = label {
    x = pad + 130, y = headerH / 2, dim = true,
    text = PROFILEMAN:GetProfile(PLAYER_1):GetDisplayName(),
}
t[#t + 1] = label {
    halign = 1, x = W - pad, y = headerH / 2, zoom = smallZoom, dim = true,
    text = "Left/Right period   Up/Down skillset   1 CSV   2 JSON   3 HTML report   Esc back",
}

-- summary tiles
local tiles = {
    {"Rating", function() return string.format("%.2f", summary.rating and summary.rating.overall or 0) end},
    {"Plays", function() return tostring(summary.plays or 0) end},
    {"Time played", function() return S.formatDuration(summary.seconds) end},
    {"Mean Wife3 (J4)", function() return S.formatPercent(summary.mean_wife) end},
    {"Charts", function() return tostring(summary.charts or 0) end},
    {"Offset SD", function() return summary.sd and string.format("%.1f ms", summary.sd) or "-" end},
}
local tileY = headerH + pad
local tileH = H * 0.09
local tileGap = pad * 0.4
local tileW = (leftW - pad - tileGap * (#tiles - 1)) / #tiles
for i, tile in ipairs(tiles) do
    local x = pad + (i - 1) * (tileW + tileGap)
    t[#t + 1] = box(x, tileY, tileW, tileH)
    t[#t + 1] = label {
        font = "Common Large", x = x + tileW * 0.08, y = tileY + tileH * 0.38, zoom = 0.42,
        maxwidth = tileW * 0.84, text = tile[2](),
        init = function(self) self:diffuse(accent()) end, accent = true,
    }
    t[#t + 1] = label {
        x = x + tileW * 0.08, y = tileY + tileH * 0.76, zoom = smallZoom * 0.9, dim = true,
        maxwidth = tileW * 0.84, text = tile[1],
    }
end

-- rating graph
local graphY = tileY + tileH + pad
local graphX = pad
local graphW = leftW - pad
t[#t + 1] = box(graphX, graphY, graphW, graphH)
t[#t + 1] = label {
    x = graphX + pad * 0.5, y = graphY + pad * 0.6,
    set = function(self)
        self:settextf("%s rating by %s", S.SKILL_NAMES[S.SKILLS[state.skill]], S.PERIODS[state.period].name:lower())
    end,
}
local plotX, plotY = graphX + pad * 2.2, graphY + pad * 1.4
local plotW, plotH = graphW - pad * 3, graphH - pad * 2.4
t[#t + 1] = label {
    name = "GraphMax", halign = 1, x = plotX - 6, y = plotY, zoom = smallZoom, dim = true,
}
t[#t + 1] = label {
    name = "GraphMin", halign = 1, x = plotX - 6, y = plotY + plotH, zoom = smallZoom, dim = true,
}
t[#t + 1] = label {
    name = "GraphEmpty", halign = 0.5, x = plotX + plotW / 2, y = plotY + plotH / 2, dim = true,
}
t[#t + 1] = Def.ActorMultiVertex {
    Name = "Line",
    InitCommand = function(self)
        self:SetDrawState {Mode = "DrawMode_LineStrip"}
        self:SetLineWidth(2)
    end,
    SetCommand = function(self)
        local series = S.ratingSeries(state.period, S.SKILLS[state.skill])
        local frame = self:GetParent()
        local maxText, minText, empty = frame:GetChild("GraphMax"), frame:GetChild("GraphMin"), frame:GetChild("GraphEmpty")
        if #series < 2 then
            self:SetVertices({})
            self:SetDrawState {First = 1, Num = 0}
            empty:settext(#series == 0 and "No plays yet" or "Play on another day to see a trend")
            maxText:settext("") minText:settext("")
            return
        end
        empty:settext("")
        local lo, hi = math.huge, -math.huge
        for _, p in ipairs(series) do lo = math.min(lo, p.value) hi = math.max(hi, p.value) end
        if hi - lo < 0.5 then hi = lo + 0.5 end
        maxText:settextf("%.2f", hi)
        minText:settextf("%.2f", lo)
        local c = accent()
        local verts = {}
        for i, p in ipairs(series) do
            local x = plotX + (i - 1) / (#series - 1) * plotW
            local y = plotY + plotH - (p.value - lo) / (hi - lo) * plotH
            verts[#verts + 1] = {{x, y, 0}, c}
        end
        self:SetVertices(verts)
        self:SetDrawState {First = 1, Num = #verts}
    end,
    ColorConfigUpdatedMessageCommand = function(self) self:playcommand("Set") end,
}

-- skillset ratings column under the graph
local skillY = graphY + graphH + pad
local skillH = H - skillY - pad
t[#t + 1] = box(pad, skillY, graphW, skillH)
local half = math.ceil(#S.SKILLS / 2)
for i, skill in ipairs(S.SKILLS) do
    local col = i <= half and 0 or 1
    local row = (i - 1) % half
    local x = pad + pad * 0.6 + col * graphW / 2
    local y = skillY + pad * 0.8 + row * (skillH - pad * 1.2) / half
    t[#t + 1] = label {
        x = x, y = y, zoom = textZoom * 0.9, text = S.SKILL_NAMES[skill],
        set = function(self)
            self:diffuse(i == state.skill and accent() or text())
        end,
    }
    t[#t + 1] = label {
        halign = 1, x = x + graphW / 2 - pad * 1.4, y = y, zoom = textZoom * 0.9,
        text = string.format("%.2f", summary.rating and summary.rating[skill] or 0),
    }
end

-- right column: dan, sessions, timing
local ry = headerH + pad
local danH = H * 0.13
t[#t + 1] = box(rightX, ry, rightW, danH)
t[#t + 1] = label {x = rightX + pad * 0.5, y = ry + pad * 0.6, text = "Dan estimate (4K Reform)"}
-- dan badge: the badge art for the player's dan (comp logo until there is one)
local badge = danH * 0.62
-- room for the widest badge (tier marks widen it to about 1.3x)
local badgeSlot = badge * 1.35
local danEstimate = COMP.dans and COMP.dans.estimate() or {}
local badgeFile = danEstimate.dan and COMP.dans.badgePath(danEstimate.dan, danEstimate.family) or nil
t[#t + 1] = Def.Sprite {
    Texture = badgeFile or THEME:GetPathG("", "comp logo"),
    InitCommand = function(self)
        self:halign(0):valign(0.5):xy(rightX + pad * 0.5, ry + danH * 0.6)
        -- badges keep their height; tier marks make some of them wider
        self:zoom(badge / self:GetHeight())
        self:diffusealpha(badgeFile and 1 or 0.25)
    end,
}
t[#t + 1] = label {
    font = "Common Large", x = rightX + pad * 0.8 + badgeSlot, y = ry + danH * 0.45, zoom = 0.4,
    text = danEstimate.dan and COMP.dans.name(danEstimate.dan) or "",
    init = function(self) self:diffuse(accent()) end, accent = true,
}
t[#t + 1] = label {
    x = rightX + pad * 0.8 + badgeSlot, y = ry + danH * 0.75, zoom = textZoom * 0.75, dim = true,
    maxwidth = rightW - pad * 1.3 - badgeSlot,
    init = function(self)
        if COMP.dans ~= nil and COMP.dans.summaryText ~= nil then
            local summary = COMP.dans.summaryText()
            -- the badge shows the dan itself; keep the detail line
            self:settext(danEstimate.dan and summary:gsub("^[^\n]*\n", "") or summary)
            self:diffuse(text())
        else
            self:settext("Shows after your first scored 4K plays.")
        end
    end,
}

local sy = ry + danH + pad
local sessionsH = H * 0.42
t[#t + 1] = box(rightX, sy, rightW, sessionsH)
t[#t + 1] = label {x = rightX + pad * 0.5, y = sy + pad * 0.6, text = "Sessions"}
local cols = {
    {"Date", 0.03, 0}, {"Plays", 0.40, 1}, {"Time", 0.56, 1}, {"Wife3", 0.76, 1}, {"Rating", 0.97, 1},
}
for _, c in ipairs(cols) do
    t[#t + 1] = label {
        halign = c[3], x = rightX + rightW * c[2], y = sy + pad * 1.5, zoom = smallZoom, dim = true, text = c[1],
    }
end
local rowH = (sessionsH - pad * 2.2) / 14
if #sessions == 0 then
    t[#t + 1] = label {x = rightX + rightW * 0.03, y = sy + pad * 2.4, zoom = smallZoom, dim = true, text = "No sessions yet"}
end
for i, s in ipairs(sessions) do
    local y = sy + pad * 2.2 + (i - 0.5) * rowH
    local values = {
        S.formatDate(s.start), tostring(s.plays), S.formatDuration(s.seconds), S.formatPercent(s.meanWife),
        s.ratingGain and string.format("%+.2f", s.ratingGain) or "-",
    }
    for j, c in ipairs(cols) do
        t[#t + 1] = label {
            halign = c[3], x = rightX + rightW * c[2], y = y, zoom = smallZoom, text = values[j],
            init = (j == 5 and s.ratingGain and s.ratingGain > 0.005) and function(self) self:diffuse(accent()) end or nil,
            accent = j == 5 and s.ratingGain ~= nil and s.ratingGain > 0.005,
        }
    end
end

local cy = sy + sessionsH + pad
local timingH = H - cy - pad
t[#t + 1] = box(rightX, cy, rightW, timingH)
t[#t + 1] = label {x = rightX + pad * 0.5, y = cy + pad * 0.6, text = "Timing by column (last 200 4K plays)"}
if #columns == 0 then
    t[#t + 1] = label {
        x = rightX + pad * 0.5, y = cy + pad * 1.8, zoom = smallZoom, dim = true, maxwidth = rightW - pad,
        text = "Recorded for plays from now on (older scores have no offsets stored).",
    }
end
local colW = (rightW - pad) / math.max(#columns, 1)
for i, c in ipairs(columns) do
    local x = rightX + pad * 0.5 + (i - 0.5) * colW
    local total = (c.early or 0) + (c.late or 0)
    local earlyShare = total > 0 and c.early / total or 0.5
    t[#t + 1] = label {halign = 0.5, x = x, y = cy + pad * 1.6, zoom = smallZoom, dim = true, text = "Col " .. (c.col + 1)}
    t[#t + 1] = label {halign = 0.5, x = x, y = cy + pad * 2.4, zoom = smallZoom, text = string.format("%+.1f ms", c.mean or 0)}
    t[#t + 1] = label {
        halign = 0.5, x = x, y = cy + pad * 3.1, zoom = smallZoom * 0.9, dim = true,
        text = string.format("%d%% early  SD %.1f", math.floor(earlyShare * 100 + 0.5), c.sd or 0),
    }
end

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")

return t
