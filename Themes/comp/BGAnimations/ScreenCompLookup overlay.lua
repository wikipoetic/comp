-- comp: look up an EtternaOnline player and estimate their dan.
-- Enter: search for a player   Esc: back

local U, P, D, LK = COMP.ui, COMP.profile, COMP.dans, COMP.lookup
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local header, headerH = U.header("Player lookup", "Enter search a player   ·   Esc back")
local pad, gap = px(28), px(20)
local lastName = ""
local estimate = nil
local dirty = false

local function ask(self)
    SCREENMAN:AddNewScreenToTop("ScreenTextEntry")
    SCREENMAN:GetTopScreen():Load({
        Question = "EtternaOnline username (as in etternaonline.com/users/NAME)",
        MaxInputLength = 64,
        InitialAnswer = lastName,
        OnOK = function(answer)
            answer = answer:gsub("^%s+", ""):gsub("%s+$", "")
            if answer == "" then return end
            lastName = answer
            estimate = nil
            LK.start(answer)
        end,
        Validate = function() return true, "" end,
        OnCancel = function() end,
    })
end

local t = Def.ActorFrame {
    Name = "CompLookup",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type ~= "InputEventType_FirstPress" then return end
            if event.button == "Back" then SCREENMAN:GetTopScreen():Cancel()
            elseif event.button == "Start" then ask(self) end
        end)
        local acc = 0
        self:SetUpdateFunction(function(s, delta)
            acc = acc + delta
            if acc < 0.25 then return end
            acc = 0
            local st = CompEOStatus and CompEOStatus() or nil
            if st == nil then return end
            if st.done and (estimate == nil or dirty) then
                dirty = false
                estimate = st.error == "" and LK.estimate(st) or nil
                s:playcommand("Show", {status = st})
            elseif not st.done then
                s:playcommand("Show", {status = st})
            end
        end)
        -- ask for a name unless a lookup is already under way
        local st = CompEOStatus and CompEOStatus() or nil
        if st and st.username ~= "" then lastName = st.username else self:sleep(0.2):queuecommand("Ask") end
    end,
    AskCommand = function(self) ask(self) end,
    CompChartDanReadyMessageCommand = function(self) dirty = true end,
}
t[#t + 1] = U.background()
t[#t + 1] = header

-- status line
t[#t + 1] = U.text {name = "Status", x = pad, y = headerH + pad + px(14), zoom = z(18), color = U.DIM,
    text = CompEOLookup and "Press Enter and type a username" or "The lookup needs this build of comp.exe"}
t[#t].ShowCommand = function(self, p)
    local st = p.status
    if st.running then
        self:settextf("Fetching %s from EtternaOnline…  page %d of %s", st.username, st.pages + 1, st.lastPage > 0 and st.lastPage or "?")
        self:diffuse(U.DIM)
    elseif st.error ~= "" then
        self:settext(st.error):diffuse(U.BAD)
    elseif estimate then
        local pending = (estimate.pending or 0) > 0 and string.format("   ·   %d charts still being rated…", estimate.pending) or ""
        self:settextf("%s   ·   %d valid 4K scores: %d rated exactly (charts in your library), %d from their MSD%s",
            st.username, estimate.scores4k, estimate.exact, estimate.approx, pending)
        self:diffuse(U.DIM)
    end
end

-- player and dan
local y1 = headerH + pad + px(44)
local h1 = px(230)
local leftW = W * 0.3
t[#t + 1] = U.panel(pad, y1, leftW, h1, "Player")
t[#t + 1] = Def.ActorFrame {
    InitCommand = function(self) self:xy(pad, y1) self:visible(false) end,
    ShowCommand = function(self, p)
        local st = p.status
        self:visible(st.done and st.error == "")
        self:GetChild("Name"):settext(st.username)
        self:GetChild("Rating"):settextf("%.2f", st.rating)
        self:GetChild("Info"):settextf("%s%d valid scores fetched", st.country ~= "" and (st.country .. "   ·   ") or "", #(st.scores or {}))
    end,
    U.text {name = "Name", x = px(24), y = px(84), zoom = z(40), large = true, color = U.TEXT, maxwidth = leftW - px(48)},
    U.text {name = "Rating", x = px(24), y = px(148), zoom = z(30), large = true, color = "accent"},
    U.text {x = px(24), y = px(176), zoom = z(13), color = U.DIM, text = "EtternaOnline rating"},
    U.text {name = "Info", x = px(24), y = px(206), zoom = z(14), color = U.DIM},
}

local danX = pad + leftW + gap
local danW = W - danX - pad
t[#t + 1] = U.panel(danX, y1, danW, h1, "Dan estimate · 4K")
local badgeH = h1 * 0.6
local dan = Def.ActorFrame {
    InitCommand = function(self) self:xy(danX, y1) self:visible(false) end,
    ShowCommand = function(self, p)
        local e = estimate
        self:visible(e ~= nil)
        if e == nil then return end
        local badge = self:GetChild("Badge")
        if e.dan then
            badge:visible(true):Load(D.badgePath(e.dan, e.family))
            badge:zoom(badgeH / badge:GetHeight())
            self:GetChild("Name"):settext(D.name(e.dan, e.family) .. " dan")
            self:GetChild("Raw"):settextf("%.2f   ·   %d clears count", e.dan, e.clears)
        else
            badge:visible(false)
            self:GetChild("Name"):settext("Not enough clears")
            self:GetChild("Raw"):settextf("%d clears count; an estimate needs 4", e.clears)
        end
        local maxv = 0
        for _, tile in ipairs(D.TILES) do
            local tt = e.tiles[tile]
            if tt and tt.value then maxv = math.max(maxv, tt.value) end
        end
        for i, tile in ipairs(D.TILES) do
            local tt = e.tiles[tile] or {}
            local row = self:GetChild("Tile" .. i)
            row:GetChild("Value"):settext(tt.value and string.format("%.2f", tt.value) or "-")
            row:GetChild("Bar"):playcommand("SetBar", {fraction = tt.value and tt.value / math.max(1, maxv * 1.1) or 0,
                color = e.weakest == tile and U.BAD or U.accent()})
        end
    end,
    Def.Sprite {Name = "Badge", InitCommand = function(self) self:xy(px(24) + badgeH * 0.6, h1 * 0.56) end},
    U.text {name = "Name", x = px(40) + badgeH * 1.2, y = h1 * 0.46, zoom = z(40), large = true, color = "accent", maxwidth = danW * 0.4},
    U.text {name = "Raw", x = px(40) + badgeH * 1.2, y = h1 * 0.68, zoom = z(15), color = U.DIM, maxwidth = danW * 0.4},
}
for i, tile in ipairs(D.TILES) do
    local tw = danW * 0.3
    dan[#dan + 1] = Def.ActorFrame {
        Name = "Tile" .. i,
        InitCommand = function(self) self:xy(danW * 0.64, h1 * 0.24 + (i - 1) * h1 * 0.18) end,
        U.text {x = 0, y = 0, zoom = z(15), color = U.DIM, text = D.TILE_NAMES[tile]},
        U.text {name = "Value", x = tw, y = 0, zoom = z(15), color = U.TEXT, align = 1},
        U.bar(0, px(13), tw, px(5), "Bar"),
    }
end
t[#t + 1] = dan

-- the clears the estimate rests on
local y2 = y1 + h1 + gap
local h2 = H - y2 - pad
t[#t + 1] = U.panel(pad, y2, W - pad * 2, h2, "Best clears")
local rowH = px(34)
local rows = math.floor((h2 - px(70)) / rowH)
local cols = {{"Song", 0}, {"Difficulty", 0.42}, {"Rate", 0.56}, {"Wife3", 0.63}, {"Chart dan", 0.72}, {"Credit", 0.86}}
local tableW = W - pad * 2 - px(48)
for _, c in ipairs(cols) do
    t[#t + 1] = U.text {x = pad + px(24) + tableW * c[2], y = y2 + px(56), zoom = z(13), color = U.FAINT, text = c[1]}
end
for i = 1, rows do
    t[#t + 1] = Def.ActorFrame {
        InitCommand = function(self) self:xy(pad + px(24), y2 + px(56) + i * rowH) self:visible(false) end,
        ShowCommand = function(self)
            local c = estimate and estimate.list and estimate.list[i]
            self:visible(c ~= nil)
            if not c then return end
            local s = c.play.eo
            self:GetChild("Song"):settext(s.song .. (s.artist ~= "" and ("  ·  " .. s.artist) or ""))
            self:GetChild("Diff"):settext(s.difficulty)
            self:GetChild("Rate"):settext(COMP.rates.text(s.rate))
            self:GetChild("Wife"):settextf("%.2f%%", s.wife * 100)
            self:GetChild("Dan"):settext((c.approx and "~ " or "") .. D.name(c.chartDan, c.family))
            self:GetChild("Credit"):settextf("%.2f", c.credit)
        end,
        U.text {name = "Song", x = 0, y = 0, zoom = z(15), color = U.TEXT, maxwidth = tableW * 0.4},
        U.text {name = "Diff", x = tableW * 0.42, y = 0, zoom = z(15), color = U.DIM, maxwidth = tableW * 0.13},
        U.text {name = "Rate", x = tableW * 0.56, y = 0, zoom = z(15), color = U.DIM},
        U.text {name = "Wife", x = tableW * 0.63, y = 0, zoom = z(15), color = U.TEXT},
        U.text {name = "Dan", x = tableW * 0.72, y = 0, zoom = z(15), color = "accent"},
        U.text {name = "Credit", x = tableW * 0.86, y = 0, zoom = z(15), color = U.TEXT},
    }
end
t[#t + 1] = U.text {x = W - pad - px(24), y = y2 + px(26), zoom = z(12), color = U.FAINT, align = 1,
    text = "~ = chart not in your library, dan read from its MSD"}

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
