-- comp stats: two pages (Tab switches).
-- Overview: Left/Right day/week/month   Up/Down skillset
-- Top plays & tips: Left/Right category (see 42 comp_insights.lua and
-- _comp stats insights.lua)
-- Both: 1/2/3 export CSV, JSON, HTML   F6 profile   Esc back

local U, P, S = COMP.ui, COMP.profile, COMP.stats
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local state = {period = 1, skill = 1, page = COMP.statsPage or 1}
COMP.insights.state = COMP.insights.state or {category = 1}

S.sync()
local summary = S.summary()
local header, headerH = U.header("Stats", "Tab page   Left/Right period or category   Up/Down skillset   1 CSV  2 JSON  3 HTML   F6 profile   Esc back")
local pad = px(28)
local gap = px(20)

local function notify(msg) SCREENMAN:SystemMessage(msg) end

local t = Def.ActorFrame {
    Name = "CompStats",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type ~= "InputEventType_FirstPress" then return end
            local b, key = event.button, event.DeviceInput.button
            if b == "Back" then
                SCREENMAN:GetTopScreen():Cancel()
            elseif key == "DeviceButton_tab" then
                state.page = 3 - state.page
                COMP.statsPage = state.page
                MESSAGEMAN:Broadcast("CompStatsPage", {page = state.page})
                return
            elseif state.page == 2 and (b == "MenuLeft" or b == "Left" or b == "MenuRight" or b == "Right") then
                local n = #COMP.insights.CATEGORIES
                local st = COMP.insights.state
                st.category = (b == "MenuLeft" or b == "Left") and ((st.category - 2) % n + 1) or (st.category % n + 1)
                MESSAGEMAN:Broadcast("CompInsightsCategory")
                return
            elseif state.page == 2 then
                if key == "DeviceButton_1" then notify("Saved " .. S.exportCSV())
                elseif key == "DeviceButton_2" then notify("Saved " .. S.exportJSON())
                elseif key == "DeviceButton_3" then notify("Saved " .. S.exportHTML())
                elseif key == "DeviceButton_F6" then COMP.openProfile() end
                return
            elseif b == "MenuLeft" or b == "Left" then
                state.period = state.period == 1 and #S.PERIODS or state.period - 1
            elseif b == "MenuRight" or b == "Right" then
                state.period = state.period % #S.PERIODS + 1
            elseif b == "MenuUp" or b == "Up" then
                state.skill = state.skill == 1 and #S.SKILLS or state.skill - 1
            elseif b == "MenuDown" or b == "Down" then
                state.skill = state.skill % #S.SKILLS + 1
            elseif key == "DeviceButton_1" then notify("Saved " .. S.exportCSV()) return
            elseif key == "DeviceButton_2" then notify("Saved " .. S.exportJSON()) return
            elseif key == "DeviceButton_3" then notify("Saved " .. S.exportHTML()) return
            elseif key == "DeviceButton_F6" then COMP.openProfile() return
            else return end
            self:playcommand("Graph")
        end)
        self:playcommand("Graph")
    end,
    -- chart dans arriving can move the estimate
    CompChartDanReadyMessageCommand = function(self)
        self:stoptweening():sleep(1):queuecommand("Dan")
    end,
}
t[#t + 1] = U.background()
t[#t + 1] = header

-- page tabs under the header
local tabNames = {"Overview", "Top plays & tips"}
for i, name in ipairs(tabNames) do
    local tw = px(210)
    t[#t + 1] = Def.ActorFrame {
        InitCommand = function(self) self:xy(px(320) + (i - 1) * (tw + px(8)), 0) self:playcommand("Look") end,
        CompStatsPageMessageCommand = function(self) self:playcommand("Look") end,
        LookCommand = function(self)
            local on = state.page == i
            self:GetChild("Label"):diffuse(on and U.TEXT or U.DIM)
            self:GetChild("Under"):diffusealpha(on and 1 or 0)
        end,
        U.text {name = "Label", x = tw / 2, y = headerH / 2, zoom = z(17), align = 0.5, color = U.DIM, text = name},
        U.rect(tw * 0.15, headerH - px(8), tw * 0.7, px(3), "accent", "Under"),
        UIElements.QuadButton(1) .. {
            InitCommand = function(self) self:halign(0):valign(0):zoomto(tw, headerH):diffusealpha(0) end,
            MouseDownCommand = function(self, p)
                if p.event ~= "DeviceButton_left mouse button" or state.page == i then return end
                state.page = i
                COMP.statsPage = i
                MESSAGEMAN:Broadcast("CompStatsPage", {page = i})
            end,
        },
    }
end

local p1 = Def.ActorFrame {
    Name = "Page1",
    InitCommand = function(self) self:visible(state.page == 1) end,
    CompStatsPageMessageCommand = function(self) self:visible(state.page == 1) end,
}

---------------------------------------------------------------- row 1
local y1 = headerH + pad
local h1 = px(200)
local cardW = W * 0.42
p1[#p1 + 1] = P.cardActor(cardW, h1, {badges = 5}) .. {OnCommand = function(self) self:xy(pad, y1) end}

-- the dan panel: big badge, name, the four tiles
local danX = pad + cardW + gap
local danW = W * 0.33
p1[#p1 + 1] = U.panel(danX, y1, danW, h1, "Dan estimate · 4K")
local badgeH = h1 * 0.56
local danPanel = Def.ActorFrame {
    Name = "DanPanel",
    InitCommand = function(self) self:xy(danX, y1) self:playcommand("Dan") end,
    DanCommand = function(self)
        local e = COMP.dans and COMP.dans.estimate() or {}
        local badge = self:GetChild("Badge")
        if e.dan then
            badge:visible(true):Load(COMP.dans.badgePath(e.dan, e.family))
            badge:zoom(badgeH / badge:GetHeight())
            self:GetChild("Name"):settext(COMP.dans.name(e.dan, e.family))
            self:GetChild("Raw"):settextf("%.2f · %d clears", e.dan, e.clears or 0)
        else
            badge:visible(false)
            self:GetChild("Name"):settext(e.available == false and "Unavailable" or "No dan yet")
            self:GetChild("Raw"):settextf("%d clears counted, 4 needed", e.clears or 0)
        end
        local values, weakest = {}, nil
        for i, tile in ipairs(COMP.dans.TILES) do
            local tt = e.tiles and e.tiles[tile]
            values[i] = tt and tt.value or nil
            if e.weakest == tile then weakest = i end
        end
        self:GetChild("Web"):playcommand("SetRadar", {values = values, weakest = weakest})
    end,
    Def.Sprite {Name = "Badge", InitCommand = function(self) self:halign(0.5):valign(0.5):xy(px(18) + badgeH * 0.55, h1 * 0.58) end},
    U.text {name = "Name", x = px(24) + badgeH * 1.15, y = h1 * 0.5, zoom = z(36), large = true, color = "accent", maxwidth = danW * 0.3},
    U.text {name = "Raw", x = px(24) + badgeH * 1.15, y = h1 * 0.72, zoom = z(13), color = U.DIM, maxwidth = danW * 0.3},
}
-- the four tiles as a web
do
    local labels = {}
    for i, tile in ipairs(COMP.dans.TILES) do labels[i] = COMP.dans.TILE_NAMES[tile] end
    danPanel[#danPanel + 1] = U.radar {name = "Web", r = h1 * 0.25, labels = labels, zoom = z(12),
        init = function(self) self:xy(danW * 0.8, h1 * 0.56) end}
end
p1[#p1 + 1] = danPanel

-- headline numbers
local numX = danX + danW + gap
local numW = W - numX - pad
p1[#p1 + 1] = U.panel(numX, y1, numW, h1, "Totals")
-- {label, value, live}: a live value is read again every second
local totals = {
    {"Plays", P.fmtCount(summary.plays or 0)},
    {"Time in songs", S.formatDuration(summary.seconds or 0)},
    {"Time in game", nil, function() return S.formatDuration(S.totalRuntime()) end},
    {"Mean Wife3", summary.mean_wife and string.format("%.2f%%", summary.mean_wife * 100) or "-"},
    {"Charts", P.fmtCount(summary.charts or 0)},
}
local TOTAL_COLS = 3
for i, item in ipairs(totals) do
    local col = (i - 1) % TOTAL_COLS
    local row = math.floor((i - 1) / TOTAL_COLS)
    local x = numX + px(18) + col * (numW / TOTAL_COLS)
    local y = y1 + px(72) + row * px(66)
    local live = item[3]
    p1[#p1 + 1] = U.text {x = x, y = y, zoom = z(26), large = true, color = U.TEXT, text = item[2] or live(),
        maxwidth = numW / TOTAL_COLS - px(24)} .. (live and {
        OnCommand = function(self)
            local acc = 0
            self:SetUpdateFunction(function(a, delta)
                acc = acc + delta
                if acc < 1 then return end
                acc = 0
                a:settext(live())
            end)
        end,
    } or {})
    p1[#p1 + 1] = U.text {x = x, y = y + px(28), zoom = z(13), color = U.DIM, text = item[1]}
end

---------------------------------------------------------------- row 2
local y2 = y1 + h1 + gap
local h2 = px(400)
local graphW = W * 0.64
p1[#p1 + 1] = U.panel(pad, y2, graphW, h2)
local gx, gy = pad + px(70), y2 + px(90)
local gw, gh = graphW - px(100), h2 - px(140)
local gridLines = 4
local graph = Def.ActorFrame {
    Name = "Graph",
    GraphCommand = function(self)
        local skill = S.SKILLS[state.skill]
        local series = S.ratingSeries(state.period, skill)
        self:GetChild("Title"):settext(S.SKILL_NAMES[skill] .. " rating")
        self:GetChild("Period"):settext("by " .. S.PERIODS[state.period].name:lower() .. "   (Left/Right)")
        local acc = U.accent()
        if #series == 0 then
            self:GetChild("Empty"):visible(true)
            self:GetChild("Line"):SetVertices({})
            self:GetChild("Area"):SetVertices({})
            return
        end
        self:GetChild("Empty"):visible(false)
        local lo, hi = math.huge, -math.huge
        for _, p in ipairs(series) do lo = math.min(lo, p.value) hi = math.max(hi, p.value) end
        local span = math.max(1, hi - lo)
        lo, hi = math.max(0, lo - span * 0.1), hi + span * 0.1
        local n = #series
        local line, area = {}, {}
        for i, p in ipairs(series) do
            local x = gx + (n == 1 and gw / 2 or (i - 1) / (n - 1) * gw)
            local y = gy + gh - (p.value - lo) / (hi - lo) * gh
            line[#line + 1] = {{x, y, 0}, acc}
            area[#area + 1] = {{x, y, 0}, U.alpha(acc, 0.25)}
            area[#area + 1] = {{x, gy + gh, 0}, U.alpha(acc, 0.02)}
        end
        if n == 1 then
            line[2] = {{gx + gw / 2 + 1, line[1][1][2], 0}, acc}
        end
        self:GetChild("Line"):SetVertices(line)
        self:GetChild("Area"):SetVertices(n > 1 and area or {})
        for i = 0, gridLines do
            self:GetChild("GridLabel" .. i):settextf("%.1f", lo + (hi - lo) * (gridLines - i) / gridLines)
        end
        self:GetChild("XFirst"):settext(series[1].label)
        self:GetChild("XLast"):settext(series[n].label)
        local first, last = series[1].value, series[n].value
        self:GetChild("Now"):settextf("%.2f", last)
        local d = last - first
        self:GetChild("Change"):settextf("%s%.2f since %s", d >= 0 and "+" or "", d, series[1].label)
        self:GetChild("Change"):diffuse(d >= 0 and U.GOOD or U.BAD)
    end,
    U.text {name = "Title", x = pad + px(18), y = y2 + px(36), zoom = z(22), color = U.TEXT},
    U.text {name = "Period", x = pad + px(18), y = y2 + px(64), zoom = z(14), color = U.DIM},
    U.text {name = "Now", x = pad + graphW - px(18), y = y2 + px(38), zoom = z(34), large = true, color = "accent", align = 1},
    U.text {name = "Change", x = pad + graphW - px(18), y = y2 + px(68), zoom = z(14), color = U.GOOD, align = 1},
    U.text {name = "Empty", x = gx + gw / 2, y = gy + gh / 2, zoom = z(16), color = U.DIM, align = 0.5,
        text = "Play a few charts to see your rating over time"},
}
for i = 0, gridLines do
    local y = gy + gh * i / gridLines
    graph[#graph + 1] = U.rect(gx, y, gw, 1, U.LINE)
    graph[#graph + 1] = U.text {name = "GridLabel" .. i, x = gx - px(10), y = y, zoom = z(12), color = U.FAINT, align = 1}
end
graph[#graph + 1] = Def.ActorMultiVertex {Name = "Area", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_QuadStrip"} end}
graph[#graph + 1] = Def.ActorMultiVertex {Name = "Line", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_LineStrip"} self:SetLineWidth(2) end}
graph[#graph + 1] = U.text {name = "XFirst", x = gx, y = gy + gh + px(20), zoom = z(12), color = U.FAINT}
graph[#graph + 1] = U.text {name = "XLast", x = gx + gw, y = gy + gh + px(20), zoom = z(12), color = U.FAINT, align = 1}
p1[#p1 + 1] = graph

-- skillsets: bars, the selected one marked
local skX = pad + graphW + gap
local skW = W - skX - pad
p1[#p1 + 1] = U.panel(skX, y2, skW, h2, "Skillsets")
local latest = summary.rating or {}
local topSkill = 0
for _, s in ipairs(S.SKILLS) do topSkill = math.max(topSkill, latest[s] or 0) end
local skStep = (h2 - px(80)) / #S.SKILLS
for i, s in ipairs(S.SKILLS) do
    local y = y2 + px(66) + (i - 1) * skStep
    p1[#p1 + 1] = Def.ActorFrame {
        InitCommand = function(self) self:xy(skX + px(18), y) end,
        U.text {x = 0, y = 0, zoom = z(16), color = U.TEXT, text = S.SKILL_NAMES[s]},
        U.text {x = skW - px(36), y = 0, zoom = z(16), color = U.TEXT, align = 1,
            text = latest[s] and string.format("%.2f", latest[s]) or "-"},
        U.bar(0, px(14), skW - px(36), px(6), "Bar", s ~= "overall") .. {
            OnCommand = function(self)
                self:playcommand("SetBar", {fraction = (latest[s] or 0) / math.max(1, topSkill * 1.05),
                    color = s == "overall" and U.TEXT or nil})
            end,
        },
    }
end
p1[#p1 + 1] = Def.Quad {
    InitCommand = function(self) self:halign(0):valign(0.5):zoomto(px(3), px(34)) U.paint(self, "fill") end,
    GraphMessageCommand = function(self) end,
    OnCommand = function(self) self:playcommand("Mark") end,
    MarkCommand = function(self)
        self:xy(skX, y2 + px(72) + (state.skill - 1) * skStep)
        self:sleep(0.05):queuecommand("Mark")
    end,
}

---------------------------------------------------------------- row 3
local y3 = y2 + h2 + gap
local h3 = H - y3 - pad
-- activity: plays per day over the last 26 weeks
local heatW = W * 0.34
p1[#p1 + 1] = U.panel(pad, y3, heatW, h3, "Activity · 26 weeks")
do
    local days = {}
    for _, r in ipairs(S.query([[SELECT CAST(julianday(date(unix, 'unixepoch', 'localtime')) AS INTEGER) AS d,
        COUNT(*) AS n FROM plays WHERE unix >= CAST(strftime('%s', 'now', '-190 days') AS INTEGER) GROUP BY d]])) do
        days[r.d] = r.n
    end
    local today = S.query([[SELECT CAST(julianday(date('now', 'localtime')) AS INTEGER) AS d,
        CAST(strftime('%w', 'now', 'localtime') AS INTEGER) AS w]])[1] or {d = 0, w = 0}
    local cols, rows = 26, 7
    local step = math.min((heatW - px(36)) / cols, (h3 - px(64)) / rows)
    local cell = step * 0.84
    local maxn = 1
    for _, n in pairs(days) do maxn = math.max(maxn, n) end
    local start = today.d - today.w - (cols - 1) * 7
    for c = 0, cols - 1 do
        for r = 0, rows - 1 do
            local d = start + c * 7 + r
            if d <= today.d then
                local n = days[d] or 0
                p1[#p1 + 1] = U.rect(pad + px(18) + c * step, y3 + px(50) + r * step, cell, cell,
                    n == 0 and U.SURFACE2 or U.alpha(U.accent(), 0.25 + 0.75 * math.min(1, n / maxn)))
            end
        end
    end
end

-- recent sessions
local sesX = pad + heatW + gap
local sesW = W * 0.34
p1[#p1 + 1] = U.panel(sesX, y3, sesW, h3, "Sessions")
do
    local sessions = S.sessions(6)
    local rowH = (h3 - px(56)) / 6
    for i, s in ipairs(sessions) do
        local y = y3 + px(48) + (i - 1) * rowH + rowH / 2
        p1[#p1 + 1] = U.text {x = sesX + px(18), y = y, zoom = z(14), color = U.TEXT, text = S.formatDate(s.start)}
        p1[#p1 + 1] = U.text {x = sesX + sesW * 0.45, y = y, zoom = z(14), color = U.DIM,
            text = string.format("%d plays · %s", s.plays, S.formatDuration(s.seconds))}
        local gain = s.ratingGain or 0
        p1[#p1 + 1] = U.text {x = sesX + sesW - px(18), y = y, zoom = z(15), align = 1,
            color = gain > 0.004 and U.GOOD or U.DIM, text = string.format("%+.2f", gain)}
    end
    if #sessions == 0 then
        p1[#p1 + 1] = U.text {x = sesX + px(18), y = y3 + px(70), zoom = z(14), color = U.DIM, text = "No sessions yet"}
    end
end

-- timing by column (4K): mean offset above (late) or below (early) the line
local colX = sesX + sesW + gap
local colW = W - colX - pad
p1[#p1 + 1] = U.panel(colX, y3, colW, h3, "Timing · 4K columns")
do
    local cols = S.columns(200)
    if #cols == 0 then
        p1[#p1 + 1] = U.text {x = colX + px(18), y = y3 + px(70), zoom = z(14), color = U.DIM,
            text = "Recorded from your next 4K plays", maxwidth = colW - px(36)}
    else
        local slot = (colW - px(36)) / 4
        local mid = y3 + px(52) + (h3 - px(100)) / 2
        local range = (h3 - px(100)) / 2
        p1[#p1 + 1] = U.rect(colX + px(18), mid, colW - px(36), 1, U.LINE)
        for _, c in ipairs(cols) do
            local m = c.mean or 0
            local hgt = math.min(range, math.abs(m) / 15 * range)
            local x = colX + px(18) + c.col * slot + slot * 0.25
            p1[#p1 + 1] = U.rect(x, m >= 0 and mid - hgt or mid, slot * 0.5, math.max(1, hgt), m >= 0 and U.accent() or U.DIM)
            p1[#p1 + 1] = U.text {x = x + slot * 0.25, y = y3 + h3 - px(30), zoom = z(13), color = U.TEXT, align = 0.5,
                text = string.format("%+.1f", m)}
        end
        p1[#p1 + 1] = U.text {x = colX + colW - px(18), y = y3 + px(26), zoom = z(12), color = U.FAINT, align = 1, text = "ms · up = late"}
    end
end

t[#t + 1] = p1
t[#t + 1] = LoadActor("_comp stats insights.lua") .. {
    InitCommand = function(self) self:visible(state.page == 2) end,
    CompStatsPageMessageCommand = function(self) self:visible(state.page == 2) end,
}
t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
