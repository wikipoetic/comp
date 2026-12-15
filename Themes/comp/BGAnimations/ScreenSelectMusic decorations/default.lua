-- comp song select: card wheel on the left, the song on the right, comp's
-- own top bar. Underneath it still runs Rebirth's wheel engine (search,
-- sorting, packs, favourites) and Rebirth's side panels (settings,
-- downloads, search, avatars), which slide in from the right.
--
-- Keys: Left/Right songs, Enter play, Up Up / Down Down difficulty,
-- EffectUp/EffectDown rate (Ctrl: 0.01 steps), right click pauses music.

local U = COMP.ui
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT

local TOP = px(110) -- Rebirth's panels expect a header this tall
local pad = px(28)
local wheelW = W * 0.43
local itemH = px(84)
local numWheelItems = 14
local panelX = pad + wheelW + px(24)
local panelW = W - panelX - pad

local SKILLS = {"Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"}

local function rate() return getCurRateValue() end

-- the chart of a song the wheel should talk about: the selected one, else
-- the one closest to the selected difficulty
local function chartFor(song)
    local cur = GAMESTATE:GetCurrentSteps()
    if cur and GAMESTATE:GetCurrentSong() == song then return cur end
    local charts = WHEELDATA:GetChartsMatchingFilter(song)
    if #charts == 0 then return nil end
    local want = cur and Difficulty:Reverse()[cur:GetDifficulty()] or 3
    local best, bestD
    for _, c in ipairs(charts) do
        local d = math.abs(Difficulty:Reverse()[c:GetDifficulty()] - want)
        if bestD == nil or d < bestD then best, bestD = c, d end
    end
    return best
end

local DS = COMP.danSearch

-- a chart's rate on the wheel: where a dan search found it, else the current
local function rateOf(steps)
    if steps == nil then return rate() end
    return DS and DS.rateFor(steps:GetChartKey()) or rate()
end

local function danFor(steps)
    if steps == nil or COMP.dans == nil then return nil end
    return COMP.dans.chartDan(steps:GetChartKey(), rateOf(steps))
end

---------------------------------------------------------------- wheel items

local function songItem()
    return Def.ActorFrame {
        Name = "SongFrame",
        CompChartDanReadyMessageCommand = function(self, p)
            if self.ck == p.chartkey and self.song then self:playcommand("Dan") end
        end,
        DanCommand = function(self)
            local cd = danFor(self.steps)
            local badge = self:GetChild("Badge")
            if cd then
                badge:visible(true):Load(COMP.dans.badgePath(cd.dan, cd.family))
                badge:zoom(itemH * 0.5 / badge:GetHeight())
                self:GetChild("DanName"):settext(COMP.dans.name(cd.dan, cd.family))
            else
                badge:visible(false)
                -- a dan search's estimate until the exact dan is in
                local m = DS and self.steps and DS.match(self.steps:GetChartKey())
                if m then
                    self:GetChild("DanName"):settext("~" .. COMP.dans.name(m.dan, DS.skill().family))
                else
                    self:GetChild("DanName"):settext(self.steps and (self.steps:GetStepsType() == "StepsType_Dance_Single") and "…" or "")
                end
            end
        end,
        U.rect(-wheelW / 2, -itemH / 2 + px(3), wheelW, itemH - px(6), U.SURFACE, "BG"),
        U.rect(-wheelW / 2, -itemH / 2 + px(3), px(4), itemH - px(6), U.SURFACE2, "Stripe"),
        Def.Sprite {
            Name = "Banner",
            InitCommand = function(self) self:halign(0):xy(-wheelW / 2 + px(14), 0) end,
        },
        U.text {name = "Title", x = -wheelW / 2 + px(170), y = -px(13), zoom = z(19), color = U.TEXT, maxwidth = wheelW * 0.5},
        U.text {name = "Artist", x = -wheelW / 2 + px(170), y = px(15), zoom = z(14), color = U.DIM, maxwidth = wheelW * 0.5},
        Def.Sprite {Name = "Badge", InitCommand = function(self) self:halign(0.5):xy(wheelW / 2 - px(150), 0) end},
        U.text {name = "DanName", x = wheelW / 2 - px(110), y = -px(12), zoom = z(17), color = U.TEXT},
        U.text {name = "MSD", x = wheelW / 2 - px(110), y = px(14), zoom = z(15), color = U.DIM},
        U.text {name = "Grade", x = wheelW / 2 - px(18), y = 0, zoom = z(17), color = U.TEXT, align = 1},
    }
end

local function songUpdater(f, song, isCurrent)
    f.song = song
    local steps = chartFor(song)
    f.steps = steps
    f.ck = steps and steps:GetChartKey() or nil
    f:GetChild("Title"):settext(song:GetDisplayMainTitle())
    f:GetChild("Artist"):settext(song:GetDisplayArtist() .. (song:GetDisplaySubTitle() ~= "" and ("  ·  " .. song:GetDisplaySubTitle()) or ""))
    f:GetChild("BG"):diffuse(isCurrent and U.alpha(U.accent(), 0.14) or U.alpha(U.SURFACE, 0.92))
    f:GetChild("Stripe"):diffuse(isCurrent and U.accent() or (steps and colorByDifficulty(GetCustomDifficulty(steps:GetStepsType(), steps:GetDifficulty())) or U.SURFACE2))
    local r = rateOf(steps)
    local shown = steps and string.format("%.2f", steps:GetMSD(r, 1)) or ""
    if steps and math.abs(r - rate()) > 0.001 then shown = shown .. "  ·  " .. COMP.rates.text(r) end
    f:GetChild("MSD"):settext(shown)
    local grade = song:GetHighestGrade()
    f:GetChild("Grade"):settext(grade and getGradeStrings(grade) or "")
    local banner = f:GetChild("Banner")
    local path = song:GetBannerPath() or THEME:GetPathG("Common", "fallback banner")
    if banner.path ~= path then banner:Load(path) banner.path = path end
    banner:zoomto(px(140), px(44))
    f:playcommand("Dan")
end

local function groupItem()
    return Def.ActorFrame {
        Name = "GroupFrame",
        U.rect(-wheelW / 2, -itemH / 2 + px(3), wheelW, itemH - px(6), U.SURFACE2, "BG"),
        U.rect(-wheelW / 2, -itemH / 2 + px(3), px(4), itemH - px(6), U.FAINT, "Stripe"),
        U.text {name = "Title", x = -wheelW / 2 + px(28), y = -px(12), zoom = z(21), color = U.TEXT, maxwidth = wheelW * 0.7},
        U.text {name = "Info", x = -wheelW / 2 + px(28), y = px(18), zoom = z(15), color = U.DIM},
        U.text {name = "Avg", x = wheelW / 2 - px(18), y = 0, zoom = z(18), color = "accent", align = 1},
    }
end

local function groupUpdater(f, pack, isCurrent)
    local count = WHEELDATA:GetFolderCount(pack)
    local avg = WHEELDATA:GetFolderAverageDifficulty(pack)
    f:GetChild("Title"):settext(pack)
    f:GetChild("Info"):settextf("%d songs", count)
    f:GetChild("Avg"):settext(avg and avg[1] and string.format("%.1f avg", avg[1]) or "")
    f:GetChild("BG"):diffuse(isCurrent and U.alpha(U.accent(), 0.16) or U.alpha(U.SURFACE2, 0.95))
    f:GetChild("Stripe"):diffuse(isCurrent and U.accent() or U.FAINT)
end

local visible = true
local t = Def.ActorFrame {U.painter()}

t[#t + 1] = Def.ActorFrame {
    Name = "WheelFile",
    -- what Rebirth's search panel and header call on the wheel
    WheelSettledMessageCommand = function(self, params) if params then self.hovered = params.hovered end end,
    OpenedGroupMessageCommand = function(self, params) self.openedGroup = params.group end,
    ClosedGroupMessageCommand = function(self) self.openedGroup = "" end,
    ReloadWheelCommand = function(self)
        local group, chartkey = self.openedGroup, nil
        if self.hovered and self.hovered.GetDisplayMainTitle and GAMESTATE:GetCurrentSteps() then
            chartkey = GAMESTATE:GetCurrentSteps():GetChartKey()
        else
            group = self.hovered
        end
        WHEELDATA:ReloadWheelData()
        self:playcommand("ReloadFilteredSongs", {group = group, chartkey = chartkey})
    end,
    ApplyFilterCommand = function(self)
        if WHEELDATA:IsSearchFilterEmpty() then
            self:playcommand("ReloadWheel")
        else
            WHEELDATA:ReloadWheelData()
            local exact = WHEELDATA:FindExactSearchMatchSong() or WHEELDATA:FindTheOnlySearchResult()
            if exact then self:playcommand("FindSong", {song = exact})
            else self:playcommand("ReloadFilteredSongs") end
        end
    end,
    -- new songs load in the background; the wheel keeps working meanwhile
    DFRStartedMessageCommand = function(self)
        ms.ok("Loading new songs in the background…")
    end,
    DFRFinishedMessageCommand = function(self, params)
        if params and params.newsongs and params.newsongs > 0 then
            self:playcommand("ReloadWheel")
            ms.ok(params.newsongs .. " new songs loaded")
        end
    end,
    DeletedCurrentSongMessageCommand = function(self) self:playcommand("ReloadWheel") end,
    CompDanSearchChangedMessageCommand = function(self) self:playcommand("ReloadWheel") end,
    -- a dan search set up elsewhere (the stats tips) runs once the wheel is up
    OnCommand = function(self) self:sleep(0.05):queuecommand("PendingDanSearch") end,
    PendingDanSearchCommand = function(self)
        if DS and DS.pendingApply then
            DS.pendingApply = false
            DS.apply()
        end
    end,
    ReloadedCurrentPackMessageCommand = function(self) self:playcommand("ReloadWheel") end,
    ReloadedCurrentSongMessageCommand = function(self) self:playcommand("ReloadWheel") end,
    -- MSD and dans depend on the rate
    CurrentRateChangedMessageCommand = function(self) self:playcommand("UpdateWheel") end,
    ChangedStepsMessageCommand = function(self) self:playcommand("UpdateWheel") end,

    Def.ActorFrame {
        Name = "WheelContainer",
        InitCommand = function(self)
            self:xy(pad + wheelW / 2, TOP + (H - TOP) / 2 - itemH)
            SCREENMAN:set_input_redirected(PLAYER_1, true)
        end,
        BeginCommand = function(self)
            SCREENMAN:GetTopScreen():GetMusicWheel():visible(false)
        end,
        MusicWheel:new({
            count = numWheelItems,
            startOnPreferred = true,
            songActorBuilder = songItem,
            groupActorBuilder = groupItem,
            songActorUpdater = songUpdater,
            groupActorUpdater = groupUpdater,
            highlightBuilder = function() return Def.ActorFrame {} end,
            frameTransformer = function(frame, offsetFromCenter, index, total)
                frame:xy(0, offsetFromCenter * itemH)
                local d = math.abs(offsetFromCenter)
                frame:diffusealpha(math.max(0, 1 - math.max(0, d - 4) * 0.35))
            end,
            frameBuilder = function()
                local f
                f = Def.ActorFrame {
                    Name = "ItemFrame",
                    InitCommand = function(self) f.actor = self end,
                    UIElements.QuadButton(1) .. {
                        InitCommand = function(self) self:diffusealpha(0):zoomto(wheelW, itemH) end,
                        MouseDownCommand = function(self, params)
                            if not visible or params.event ~= "DeviceButton_left mouse button" then return end
                            local distance = math.floor(self:GetParent().index - numWheelItems / 2) - 1
                            local wheel = self:GetParent():GetParent()
                            if distance ~= 0 then
                                wheel:playcommand("Move", {direction = distance})
                                wheel:playcommand("OpenIfGroup")
                            else
                                wheel:playcommand("SelectCurrent")
                            end
                        end,
                    },
                    groupItem() .. {BeginCommand = function(self) f.actor.g = self end},
                    songItem() .. {BeginCommand = function(self) f.actor.s = self end},
                }
                return f
            end,
            frameUpdater = function(frame, item, offset, isCurrent)
                if item.GetAllSteps then
                    frame.s:visible(true) frame.g:visible(false)
                    songUpdater(frame.s, item, isCurrent)
                else
                    frame.s:visible(false) frame.g:visible(true)
                    groupUpdater(frame.g, item, isCurrent)
                end
            end,
        }),
    },
    -- mouse wheel over the left side scrolls the list
    Def.Quad {
        InitCommand = function(self) self:halign(0):valign(0):xy(0, TOP):zoomto(panelX, H - TOP):diffusealpha(0) end,
        MouseScrollMessageCommand = function(self, params)
            if visible and isOver(self) then
                self:GetParent():GetChild("WheelContainer"):playcommand("Move", {direction = params.direction == "Up" and -1 or 1})
            end
        end,
        MouseClickPressMessageCommand = function(self, params)
            if params and params.button == "DeviceButton_right mouse button" and isOver(self) then
                SCREENMAN:GetTopScreen():PauseSampleMusic()
            end
        end,
    },
}

---------------------------------------------------------------- song panel

local panel = Def.ActorFrame {
    Name = "SongPanel",
    InitCommand = function(self) self:xy(panelX, TOP + pad) end,
    WheelSettledMessageCommand = function(self, p) self:playcommand("Set", p) end,
    ChangedStepsMessageCommand = function(self) self:playcommand("Set") end,
    CurrentStepsChangedMessageCommand = function(self) self:playcommand("Set") end,
    CurrentRateChangedMessageCommand = function(self) self:playcommand("Set") end,
    CompChartDanReadyMessageCommand = function(self, p)
        local s = GAMESTATE:GetCurrentSteps()
        if s and s:GetChartKey() == p.chartkey then self:playcommand("Set") end
    end,
    PlayerInfoFrameTabSetMessageCommand = function(self)
        self:finishtweening():smooth(0.12):diffusealpha(0):x(W)
    end,
    CompDanSearchOpenMessageCommand = function(self)
        self:finishtweening():smooth(0.12):diffusealpha(0):x(W)
    end,
    CompChartPreviewShownMessageCommand = function(self)
        self:finishtweening():smooth(0.12):diffusealpha(0):x(W)
    end,
    GeneralTabSetMessageCommand = function(self)
        self:finishtweening():smooth(0.12):diffusealpha(1):x(panelX)
    end,
}
local ph = H - TOP - pad * 2
local inner = panelW - px(48)
panel[#panel + 1] = U.rect(0, 0, panelW, ph, U.alpha(U.SURFACE, 0.94))
panel[#panel + 1] = U.rect(0, 0, px(48), px(3), "accent")

-- banner and title block
local bw = math.floor(inner * 0.34)
local bh = math.floor(bw / 3.2)
local y0 = px(24)
panel[#panel + 1] = U.rect(px(24), y0, bw, bh, U.SURFACE2)
panel[#panel + 1] = Def.Sprite {
    Name = "Banner",
    InitCommand = function(self) self:halign(0):valign(0):xy(px(24), y0) end,
}
local tx = px(24) + bw + px(20)
local tw = panelW - tx - px(24)
panel[#panel + 1] = U.text {name = "Title", x = tx, y = y0 + bh * 0.24, zoom = z(28), large = true, color = U.TEXT, maxwidth = tw}
panel[#panel + 1] = U.text {name = "Artist", x = tx, y = y0 + bh * 0.58, zoom = z(16), color = U.DIM, maxwidth = tw}
panel[#panel + 1] = U.text {name = "ChartName", x = tx, y = y0 + bh * 0.86, zoom = z(16), color = "accent", maxwidth = tw}

-- difficulty chips
local chipY = y0 + bh + px(18)
local chipW, chipH = px(112), px(50)
local maxChips = math.floor(inner / (chipW + px(8)))
for i = 1, maxChips do
    panel[#panel + 1] = Def.ActorFrame {
        Name = "Chip" .. i,
        InitCommand = function(self) self:xy(px(24) + (i - 1) * (chipW + px(8)), chipY) end,
        U.rect(0, 0, chipW, chipH, U.SURFACE2, "BG"),
        U.rect(0, 0, chipW, px(3), U.FAINT, "Top"),
        U.text {name = "MSD", x = px(10), y = px(20), zoom = z(17), color = U.TEXT},
        U.text {name = "Label", x = px(10), y = px(38), zoom = z(12), color = U.DIM, maxwidth = chipW - px(20)},
        UIElements.QuadButton(1) .. {
            InitCommand = function(self) self:halign(0):valign(0):zoomto(chipW, chipH):diffusealpha(0) end,
            MouseDownCommand = function(self)
                local s = self:GetParent().steps
                if s then
                    GAMESTATE:SetPreferredDifficulty(PLAYER_1, s:GetDifficulty())
                    GAMESTATE:SetCurrentSteps(PLAYER_1, s)
                    MESSAGEMAN:Broadcast("ChangedSteps", {steps = s})
                end
            end,
        },
    }
end

-- the big numbers: MSD, chart dan, rate
local bigY = chipY + chipH + px(22)
local col2 = inner * 0.33 + px(24)
local col3 = inner * 0.72 + px(24)
local label = function(x, text) return U.text {x = x, y = bigY, zoom = z(12), color = U.DIM, text = U.spaced(text)} end
panel[#panel + 1] = label(px(24), "MSD")
panel[#panel + 1] = U.text {name = "BigMSD", x = px(24), y = bigY + px(42), zoom = z(40), large = true, color = U.TEXT}
panel[#panel + 1] = U.text {name = "TopSkill", x = px(24), y = bigY + px(80), zoom = z(14), color = U.DIM}
panel[#panel + 1] = label(col2, "Chart dan")
panel[#panel + 1] = Def.Sprite {Name = "DanBadge", InitCommand = function(self) self:halign(0):valign(0.5):xy(col2, bigY + px(52)) end}
panel[#panel + 1] = U.text {name = "DanName", x = col2 + px(82), y = bigY + px(40), zoom = z(24), large = true, color = "accent"}
panel[#panel + 1] = U.text {name = "DanTile", x = col2 + px(82), y = bigY + px(70), zoom = z(14), color = U.DIM}
panel[#panel + 1] = label(col3, "Rate")
panel[#panel + 1] = U.text {name = "Rate", x = col3, y = bigY + px(42), zoom = z(40), large = true, color = U.TEXT}
panel[#panel + 1] = U.text {name = "RateNote", x = col3, y = bigY + px(80), zoom = z(14), color = U.DIM}
-- the rate is a button: left click up, right click down, wheel both ways
panel[#panel + 1] = UIElements.QuadButton(1) .. {
    InitCommand = function(self) self:halign(0):valign(0):xy(col3 - px(8), bigY - px(10)):zoomto(inner * 0.28, px(104)):diffusealpha(0) end,
    MouseDownCommand = function(self, p)
        if p.event == "DeviceButton_left mouse button" then changeMusicRate(1)
        elseif p.event == "DeviceButton_right mouse button" then changeMusicRate(-1) end
    end,
    MouseScrollMessageCommand = function(self, p)
        if isOver(self) then changeMusicRate(p.direction == "Up" and 1 or -1) end
    end,
}

-- facts line
local factsY = bigY + px(112)
panel[#panel + 1] = U.rect(px(24), factsY - px(14), inner, 1, U.LINE)
panel[#panel + 1] = U.text {name = "Facts", x = px(24), y = factsY + px(8), zoom = z(15), color = U.TEXT, maxwidth = inner}

-- note density over the song
local graphY = factsY + px(30)
local graphH = px(96)
panel[#panel + 1] = U.rect(px(24), graphY, inner, graphH, U.alpha(U.SURFACE2, 0.6))
panel[#panel + 1] = Def.ActorMultiVertex {
    Name = "Density",
    InitCommand = function(self) self:xy(px(24), graphY) self:SetDrawState {Mode = "DrawMode_QuadStrip"} end,
}
panel[#panel + 1] = U.text {name = "PeakNPS", x = px(24) + inner - px(8), y = graphY + px(12), zoom = z(12), color = U.DIM, align = 1}
-- click the graph: chart preview (when it's on)
panel[#panel + 1] = U.text {name = "PreviewHint", x = px(32), y = graphY + px(12), zoom = z(12), color = U.DIM,
    init = function(self) self:visible(COMP.preview.enabled()) self:settext("click to preview") end}
panel[#panel + 1] = UIElements.QuadButton(1) .. {
    InitCommand = function(self) self:halign(0):valign(0):xy(px(24), graphY):zoomto(inner, graphH):diffusealpha(0) end,
    MouseOverCommand = function(self)
        if COMP.preview.enabled() then self:GetParent():GetChild("PreviewHint"):diffuse(U.TEXT) end
    end,
    MouseOutCommand = function(self) self:GetParent():GetChild("PreviewHint"):diffuse(U.DIM) end,
    MouseDownCommand = function(self, p)
        if p.event == "DeviceButton_left mouse button" and COMP.preview.enabled() then
            MESSAGEMAN:Broadcast("CompChartPreviewToggle")
        end
    end,
}
panel.CompChartPreviewSwitchedMessageCommand = function(self, p)
    self:GetChild("PreviewHint"):visible(p and p.enabled or false)
end

-- skillset bars, two columns
local skY = graphY + graphH + px(26)
local colW = (inner - px(24)) / 2
for i, name in ipairs(SKILLS) do
    local col = (i - 1) % 2
    local row = math.floor((i - 1) / 2)
    panel[#panel + 1] = Def.ActorFrame {
        Name = "Skill" .. i,
        InitCommand = function(self) self:xy(px(24) + col * (colW + px(24)), skY + row * px(36)) end,
        U.text {x = 0, y = 0, zoom = z(14), color = U.DIM, text = name},
        U.text {name = "Value", x = colW, y = 0, zoom = z(14), color = U.TEXT, align = 1},
        U.bar(0, px(11), colW, px(4), "Bar", true),
    }
end

-- your scores on this chart
local scY = skY + 4 * px(36) + px(10)
panel[#panel + 1] = U.text {x = px(24), y = scY, zoom = z(12), color = U.DIM, text = U.spaced("Your scores")}
local scoreRows = math.max(1, math.floor((ph - scY - px(60)) / px(30)))
for i = 1, scoreRows do
    panel[#panel + 1] = Def.ActorFrame {
        Name = "Score" .. i,
        InitCommand = function(self) self:xy(px(24), scY + px(8) + i * px(30)) end,
        U.text {name = "Wife", x = 0, y = 0, zoom = z(15), color = U.TEXT},
        U.text {name = "Rate", x = px(120), y = 0, zoom = z(14), color = U.DIM},
        U.text {name = "SSR", x = px(200), y = 0, zoom = z(14), color = U.DIM},
        U.text {name = "Judges", x = px(300), y = 0, zoom = z(13), color = U.FAINT},
        U.text {name = "Date", x = inner, y = 0, zoom = z(13), color = U.FAINT, align = 1},
    }
end
panel[#panel + 1] = U.text {x = px(24), y = ph - px(22), zoom = z(13), color = U.FAINT, maxwidth = inner,
    text = "Left/Right songs  ·  Enter play  ·  Up Up / Down Down difficulty  ·  rate: click it, EffectUp/Down, Ctrl+{ Ctrl+} for 0.01  ·  right click: pause music"}

local function scoresFor(steps)
    local out = {}
    local ok, byRate = pcall(function() return SCOREMAN:GetScoresByKey(steps:GetChartKey()) end)
    if not ok or byRate == nil then return out end
    for _, sar in pairs(byRate) do
        for _, s in ipairs(sar:GetScores()) do out[#out + 1] = s end
    end
    table.sort(out, function(a, b) return a:GetWifeScore() > b:GetWifeScore() end)
    return out
end

panel.SetCommand = function(self)
    local song, steps = GAMESTATE:GetCurrentSong(), GAMESTATE:GetCurrentSteps()
    self:visible(song ~= nil)
    if song == nil then return end
    -- a chart a dan search found at another rate: play it at that rate
    if DS and steps and DS.state.anyRate then
        local ck = steps:GetChartKey()
        local m = DS.match(ck)
        if m and DS.lastAutoKey ~= ck then
            DS.lastAutoKey = ck
            if math.abs(m.rate - rate()) > 0.001 then
                setMusicRate(m.rate)
                return -- CurrentRateChanged sets the panel again
            end
        end
    end
    local r = rate()
    self:GetChild("Title"):settext(song:GetDisplayMainTitle())
    self:GetChild("Artist"):settext(song:GetDisplayArtist() .. "   ·   " .. song:GetGroupName())
    local chartName = steps and COMP.importedChartName and COMP.importedChartName(steps) or nil
    if chartName == nil and steps then
        chartName = getDifficulty(steps:GetDifficulty()) .. (steps:GetAuthorCredit() ~= "" and ("  ·  " .. steps:GetAuthorCredit()) or "")
    end
    self:GetChild("ChartName"):settext(chartName or "")
    local banner = self:GetChild("Banner")
    local bpath = song:GetBannerPath() or song:GetBackgroundPath()
    if bpath then
        if banner.path ~= bpath then banner:Load(bpath) banner.path = bpath end
        banner:visible(true):scaletocover(0, 0, bw, bh):xy(px(24), y0):halign(0):valign(0)
        banner:zoomto(bw, bh)
    else
        banner:visible(false)
    end

    local charts = WHEELDATA:GetChartsMatchingFilter(song)
    for i = 1, maxChips do
        local chip = self:GetChild("Chip" .. i)
        local c = charts[i]
        chip.steps = c
        chip:visible(c ~= nil)
        if c then
            local col = colorByDifficulty(GetCustomDifficulty(c:GetStepsType(), c:GetDifficulty()))
            chip:GetChild("BG"):diffuse(c == steps and U.alpha(U.accent(), 0.18) or U.SURFACE2)
            chip:GetChild("Top"):diffuse(col)
            chip:GetChild("MSD"):settextf("%.2f", c:GetMSD(r, 1))
            local cd = danFor(c)
            local name = COMP.importedChartName and COMP.importedChartName(c) or getShortDifficulty(getDifficulty(c:GetDifficulty()))
            chip:GetChild("Label"):settext((cd and (COMP.dans.name(cd.dan, cd.family) .. " · ") or "") .. name)
        end
    end

    if steps == nil then return end
    local msd = steps:GetMSD(r, 1)
    self:GetChild("BigMSD"):settextf("%.2f", msd)
    local best, bestV = 1, -1
    for i = 2, 8 do
        local v = steps:GetMSD(r, i)
        if v > bestV then best, bestV = i, v end
        local row = self:GetChild("Skill" .. (i - 1))
        row:GetChild("Value"):settextf("%.2f", v)
        row:GetChild("Bar"):playcommand("SetBar", {fraction = v / math.max(1, msd * 1.15)})
    end
    self:GetChild("TopSkill"):settext("top skill: " .. SKILLS[best - 1])

    local cd = danFor(steps)
    local badge = self:GetChild("DanBadge")
    if cd then
        badge:visible(true):Load(COMP.dans.badgePath(cd.dan, cd.family))
        badge:zoom(px(72) / badge:GetHeight())
        local dx = col2 + badge:GetZoomedWidth() + px(12)
        self:GetChild("DanName"):settext(COMP.dans.name(cd.dan, cd.family) .. " dan"):x(dx)
        local tile = cd.tiles and cd.tiles[1]
        self:GetChild("DanTile"):settextf("%s%.2f", tile and (tile:sub(1, 1):upper() .. tile:sub(2) .. "  ·  ") or "", cd.dan):x(dx)
    else
        badge:visible(false)
        local dance = steps:GetStepsType() == "StepsType_Dance_Single"
        self:GetChild("DanName"):settext(dance and "working…" or "-"):x(col2)
        self:GetChild("DanTile"):settext(dance and "" or "4K only"):x(col2)
    end

    self:GetChild("Rate"):settext(COMP.rates.text(r))
    local note = COMP.rates.note(r)
    self:GetChild("RateNote"):settext(note or "ranked"):diffuse(note and U.BAD or U.DIM)

    local len = steps:GetLengthSeconds() / r
    local notes = steps:GetRadarValues(PLAYER_1):GetValue("RadarCategory_Notes")
    local bpms = song:GetDisplayBpms()
    local bpm = bpms and (math.abs(bpms[1] - bpms[2]) < 0.5 and string.format("%d", bpms[1] * r + 0.5) or
        string.format("%d-%d", bpms[1] * r + 0.5, bpms[2] * r + 0.5)) or "?"
    self:GetChild("Facts"):settextf("%s   ·   %s BPM   ·   %d notes   ·   %.1f NPS average",
        SecondsToMMSS(len), bpm, notes, len > 0 and notes / len or 0)

    -- density graph from the calculator's notes-per-second vector
    local vec = steps:GetCDGraphVectors(math.max(0.05, r))
    local nps = vec and vec[1] or {}
    local verts, peak = {}, 1
    for _, v in ipairs(nps) do peak = math.max(peak, v * 2) end
    local n = #nps
    for i, v in ipairs(nps) do
        local x = n > 1 and (i - 1) / (n - 1) * inner or 0
        local y = graphH - (v * 2) / peak * (graphH - px(8))
        local c = COMP.theme.colorFor(panelX + px(24) + x, 0)
        verts[#verts + 1] = {{x, y, 0}, {c[1], c[2], c[3], 0.85}}
        verts[#verts + 1] = {{x, graphH, 0}, {c[1], c[2], c[3], 0.12}}
    end
    self:GetChild("Density"):SetVertices(verts)
    self:GetChild("PeakNPS"):settextf("peak %d NPS", math.floor(peak + 0.5))

    local scores = scoresFor(steps)
    for i = 1, scoreRows do
        local row = self:GetChild("Score" .. i)
        local s = scores[i]
        row:visible(s ~= nil)
        if s then
            local sr = s:GetMusicRate()
            row:GetChild("Wife"):settextf("%.2f%%", s:GetWifeScore() * 100)
            row:GetChild("Wife"):diffuse(math.abs(sr - r) < 0.001 and U.accent() or U.TEXT)
            row:GetChild("Rate"):settext(COMP.rates.text(sr))
            row:GetChild("SSR"):settextf("%.2f", s:GetSkillsetSSR("Overall"))
            row:GetChild("Judges"):settextf("%d / %d / %d / %d / %d / %d",
                s:GetTapNoteScore("TapNoteScore_W1"), s:GetTapNoteScore("TapNoteScore_W2"),
                s:GetTapNoteScore("TapNoteScore_W3"), s:GetTapNoteScore("TapNoteScore_W4"),
                s:GetTapNoteScore("TapNoteScore_W5"), s:GetTapNoteScore("TapNoteScore_Miss"))
            row:GetChild("Date"):settext(s:GetDate():sub(1, 10))
        end
    end
    if #scores == 0 then
        self:GetChild("Score1"):visible(true)
        self:GetChild("Score1"):GetChild("Wife"):settext("Not played yet"):diffuse(U.DIM)
        for _, nm in ipairs({"Rate", "SSR", "Judges", "Date"}) do self:GetChild("Score1"):GetChild(nm):settext("") end
    end
    -- Discord shows what's selected
    COMP.discord.refreshSoon()
end

-- difficulty: Up Up / Down Down; rate: EffectUp/Down (0.05), Ctrl+{ / Ctrl+} (0.01)
panel.BeginCommand = function(self)
    local scr = SCREENMAN:GetTopScreen()
    local last, lastTime = nil, 0
    scr:AddInputCallback(function(event)
        if not CONTEXTMAN:CheckContextSet(scr:GetName(), "Main1") then return end
        if event.type == "InputEventType_Release" then return end
        local b, key = event.button, event.DeviceInput.button
        if INPUTFILTER:IsControlPressed() and (key == "DeviceButton_[" or key == "DeviceButton_]") then
            setMusicRate(COMP.rates.round(getCurRateValue() + (key == "DeviceButton_]" and 0.01 or -0.01)))
            return
        end
        if b == "EffectUp" or b == "EffectDown" then
            changeMusicRate(b == "EffectUp" and 1 or -1)
            return
        end
        if event.type ~= "InputEventType_FirstPress" then return end
        -- Space: chart preview on/off
        if key == "DeviceButton_space" and COMP.preview.enabled() then
            MESSAGEMAN:Broadcast("CompChartPreviewToggle")
            return
        end
        local dir = (b == "Up" or b == "MenuUp") and -1 or ((b == "Down" or b == "MenuDown") and 1 or nil)
        if dir == nil then return end
        local now = GetTimeSinceStart()
        if last == dir and now - lastTime < 0.4 then
            local song, steps = GAMESTATE:GetCurrentSong(), GAMESTATE:GetCurrentSteps()
            if song and steps then
                local charts = WHEELDATA:GetChartsMatchingFilter(song)
                for i, c in ipairs(charts) do
                    if c == steps then
                        local n = charts[i + dir]
                        if n then
                            GAMESTATE:SetPreferredDifficulty(PLAYER_1, n:GetDifficulty())
                            GAMESTATE:SetCurrentSteps(PLAYER_1, n)
                            MESSAGEMAN:Broadcast("ChangedSteps", {steps = n})
                        end
                        break
                    end
                end
            end
            last = nil
        else
            last, lastTime = dir, now
        end
    end)
end
t[#t + 1] = panel

---------------------------------------------------------------- dan search

if DS then
    local dp = Def.ActorFrame {
        Name = "DanSearchPanel",
        InitCommand = function(self) self:xy(W, TOP + pad):diffusealpha(0) end,
        CompDanSearchOpenMessageCommand = function(self)
            self:finishtweening():smooth(0.12):diffusealpha(1):x(panelX)
            self:playcommand("Refresh")
        end,
        GeneralTabSetMessageCommand = function(self) self:finishtweening():smooth(0.12):diffusealpha(0):x(W) end,
        PlayerInfoFrameTabSetMessageCommand = function(self) self:finishtweening():smooth(0.12):diffusealpha(0):x(W) end,
        CompChartPreviewShownMessageCommand = function(self) self:finishtweening():smooth(0.12):diffusealpha(0):x(W) end,
        CompDanSearchChangedMessageCommand = function(self) self:playcommand("Refresh") end,
        CurrentRateChangedMessageCommand = function(self) self:playcommand("Refresh") end,
        -- the index fills while the panel is open
        OnCommand = function(self) self:queuecommand("Tick") end,
        TickCommand = function(self)
            self:GetChild("Index"):settext(DS.progressText())
            local p = DS.progress
            self:GetChild("IndexBar"):playcommand("SetBar", {fraction = p and p.indexed / math.max(1, p.total) or 0})
            self:sleep(0.5):queuecommand("Tick")
        end,
    }
    dp[#dp + 1] = U.rect(0, 0, panelW, ph, U.alpha(U.SURFACE, 0.96))
    dp[#dp + 1] = U.rect(0, 0, px(48), px(3), "accent")
    dp[#dp + 1] = U.text {x = px(24), y = px(36), zoom = z(28), large = true, color = U.TEXT, text = "Dan search"}
    dp[#dp + 1] = U.text {x = px(24), y = px(70), zoom = z(14), color = U.DIM, maxwidth = inner,
        text = "Charts of a dan, at your rate or at any rate from 0.7x to 2.0x, for one skill or all."}

    -- a row of chips: labels, which one is on, what a click does
    local function chipRow(name, y, title, labels, isOn, onClick, w)
        local f = Def.ActorFrame {
            Name = name,
            InitCommand = function(self) self:xy(px(24), y) end,
            RefreshCommand = function(self)
                for i = 1, #labels do
                    local c = self:GetChild("C" .. i)
                    local on = isOn(i)
                    c:GetChild("BG"):diffuse(on and U.alpha(U.accent(), 0.28) or U.SURFACE2)
                    c:GetChild("Top"):diffuse(on and U.accent() or U.SURFACE2)
                    c:GetChild("Label"):diffuse(on and U.TEXT or U.DIM)
                    if type(labels[i]) == "function" then c:GetChild("Label"):settext(labels[i]()) end
                end
            end,
            U.text {x = 0, y = 0, zoom = z(12), color = U.DIM, text = U.spaced(title)},
        }
        local gap = px(6)
        local chipH = px(40)
        for i, label in ipairs(labels) do
            f[#f + 1] = Def.ActorFrame {
                Name = "C" .. i,
                InitCommand = function(self) self:xy((i - 1) * (w + gap), px(18)) end,
                U.rect(0, 0, w, chipH, U.SURFACE2, "BG"),
                U.rect(0, 0, w, px(3), U.SURFACE2, "Top"),
                U.text {name = "Label", x = w / 2, y = chipH / 2 + px(1), zoom = z(15), color = U.DIM, align = 0.5,
                    maxwidth = w - px(8), text = type(label) == "string" and label or ""},
                UIElements.QuadButton(1) .. {
                    InitCommand = function(self) self:halign(0):valign(0):zoomto(w, chipH):diffusealpha(0) end,
                    MouseDownCommand = function(self, p)
                        if p.event ~= "DeviceButton_left mouse button" then return end
                        onClick(i)
                        self:GetParent():GetParent():GetParent():playcommand("Refresh")
                    end,
                },
            }
        end
        return f
    end

    local LEVEL_LABELS = {"1", "2", "3", "4", "5", "6", "7", "8", "9", "10",
        "Alpha", "Beta", "Gamma", "Delta", "Eps", "Zeta", "Eta", "Theta", "Iota", "Kappa"}
    local levelW = (inner - px(6) * 9) / 10
    -- levels in two rows of ten (LN goes to 17)
    for row = 0, 1 do
        local labels = {}
        for i = 1, 10 do
            local level = row * 10 + i
            labels[i] = function()
                if DS.skill().family == "ln" then return level <= 17 and ("LN " .. level) or "" end
                return LEVEL_LABELS[level]
            end
        end
        dp[#dp + 1] = chipRow("Levels" .. row, px(112) + row * px(64), row == 0 and "Dan" or "", labels,
            function(i) return DS.state.level == row * 10 + i end,
            function(i) if row * 10 + i <= DS.maxLevel() then DS.state.level = row * 10 + i end end, levelW)
    end
    local vLabels = {}
    for i, v in ipairs(DS.VARIANTS) do vLabels[i] = v.name == "=" and "Exact" or (v.name == "Any" and "Any variant" or v.name) end
    local sixW = (inner - px(6) * 5) / 6
    dp[#dp + 1] = chipRow("Variants", px(240), "Variant", vLabels,
        function(i) return DS.state.variant == i end, function(i) DS.state.variant = i end, sixW)
    local sLabels = {}
    for i, sk in ipairs(DS.SKILLS) do sLabels[i] = sk.name end
    dp[#dp + 1] = chipRow("Skills", px(324), "Skillset", sLabels,
        function(i) return DS.state.skill == i end,
        function(i)
            DS.state.skill = i
            DS.state.level = math.min(DS.state.level, DS.maxLevel())
        end, sixW)
    dp[#dp + 1] = chipRow("Rates", px(408), "Rate", {
            function() return string.format("Any rate (%s-%s)", COMP.rates.text(DS.ANY_RATE.min), COMP.rates.text(DS.ANY_RATE.max)) end,
            function() return "Current rate (" .. COMP.rates.text(rate()) .. ")" end,
        },
        function(i) return (i == 1) == DS.state.anyRate end,
        function(i) DS.state.anyRate = i == 1 end, (inner - px(6)) / 2)

    -- what will be searched, and the buttons
    local sumY = px(500)
    dp[#dp + 1] = U.rect(px(24), sumY - px(8), inner, 1, U.LINE)
    dp[#dp + 1] = Def.Sprite {Name = "Badge", InitCommand = function(self) self:halign(0):valign(0.5):xy(px(24), sumY + px(56)) end}
    dp[#dp + 1] = U.text {name = "Choice", x = px(120), y = sumY + px(40), zoom = z(26), large = true, color = "accent", maxwidth = inner * 0.5}
    dp[#dp + 1] = U.text {name = "Range", x = px(120), y = sumY + px(74), zoom = z(14), color = U.DIM, maxwidth = inner * 0.5}
    local function button(name, x, w, label, fn)
        return Def.ActorFrame {
            Name = name,
            InitCommand = function(self) self:xy(x, sumY + px(32)) end,
            U.rect(0, 0, w, px(48), U.SURFACE2, "BG"),
            U.text {name = "Label", x = w / 2, y = px(25), zoom = z(17), color = U.TEXT, align = 0.5, text = label},
            UIElements.QuadButton(1) .. {
                InitCommand = function(self) self:halign(0):valign(0):zoomto(w, px(48)):diffusealpha(0) end,
                MouseOverCommand = function(self) self:GetParent():GetChild("BG"):diffuse(U.alpha(U.accent(), 0.3)) end,
                MouseOutCommand = function(self) self:GetParent():GetChild("BG"):diffuse(U.SURFACE2) end,
                MouseDownCommand = function(self, p)
                    if p.event == "DeviceButton_left mouse button" then fn() end
                end,
            },
        }
    end
    dp[#dp + 1] = button("Search", inner - px(330), px(180), "Search", function()
        local n = DS.apply()
        if n > 0 then
            MESSAGEMAN:Broadcast("GeneralTabSet")
            ms.ok(string.format("%d charts in %d songs", n, DS.songs))
        else
            ms.ok("No charts found" .. ((DS.progress and DS.progress.indexed < DS.progress.total) and " yet (the index is still filling)" or ""))
        end
    end)
    dp[#dp + 1] = button("Clear", inner - px(140), px(164), "Clear", function() DS.clear() end)

    dp[#dp + 1] = U.text {name = "Status", x = px(24), y = sumY + px(130), zoom = z(16), color = U.TEXT, maxwidth = inner}
    dp[#dp + 1] = U.text {name = "Index", x = px(24), y = sumY + px(172), zoom = z(14), color = U.DIM, maxwidth = inner}
    dp[#dp + 1] = U.bar(px(24), sumY + px(190), inner, px(4), "IndexBar", true)
    dp[#dp + 1] = U.text {x = px(24), y = ph - px(60), zoom = z(13), color = U.FAINT, maxwidth = inner,
        text = "A chart found at another rate switches to it when you pick it; the song panel then shows its exact dan."}
    dp[#dp + 1] = U.text {x = px(24), y = ph - px(34), zoom = z(13), color = U.FAINT, maxwidth = inner,
        text = "Dans between 0.7x, 1.0x, 1.3x, 1.6x and 2.0x are estimated from the chart's MSD (marked ~ on the wheel)."}

    dp.RefreshCommand = function(self)
        local family = DS.skill().family
        local lo, hi = DS.range()
        local mid = (lo + hi) / 2
        local badge = self:GetChild("Badge")
        badge:Load(COMP.dans.badgePath(mid, family))
        badge:zoom(px(80) / badge:GetHeight())
        local sk = DS.skill()
        self:GetChild("Choice"):settext(DS.danText() .. (sk.tiles and ("  ·  " .. sk.name) or ""))
        self:GetChild("Range"):settextf("dan %.1f to %.1f  ·  %s", lo, hi,
            DS.state.anyRate and "any rate" or ("at " .. COMP.rates.text(rate())))
        if DS.active() then
            self:GetChild("Status"):settextf("Showing %d charts in %d songs: %s", DS.count, DS.songs, DS.label())
        else
            self:GetChild("Status"):settext("No dan search on: the wheel shows every song")
        end
    end
    t[#t + 1] = dp
end

---------------------------------------------------------------- chart preview
-- The chart scrolls with the music, from the start of the song. Opens from
-- the Preview tab, Space, or a click on the density graph; Settings >
-- Presets > comp Song Select turns it off. Uses Rebirth's preview switch
-- (SCUFF.preview) so the wheel leaves the music to the preview.

local CP = COMP.preview
CP.open = false
-- a preview left open when the song started must not keep the wheel quiet
SCUFF.preview.active = false
SCUFF.preview.resetmusic = false

local function restartPreviewMusic()
    local top = SCREENMAN:GetTopScreen()
    if top and top.PlayCurrentSongSampleMusic and GAMESTATE:GetCurrentSong() then
        SCUFF.preview.resetmusic = true
        SOUND:StopMusic()
        -- forced, accurate sync, the whole song
        top:PlayCurrentSongSampleMusic(true, true)
    end
end

do
    local cp = Def.ActorFrame {
        Name = "ChartPreviewPanel",
        InitCommand = function(self) self:xy(W, TOP + pad):diffusealpha(0) end,
        CompChartPreviewToggleMessageCommand = function(self)
            if CP.open then
                MESSAGEMAN:Broadcast("GeneralTabSet")
                return
            end
            if not CP.enabled() or GAMESTATE:GetCurrentSong() == nil then return end
            CP.open = true
            SCUFF.preview.active = true
            self:finishtweening():smooth(0.12):diffusealpha(1):x(panelX)
            self:playcommand("Load")
            restartPreviewMusic()
            MESSAGEMAN:Broadcast("CompChartPreviewShown")
        end,
        CloseCommand = function(self)
            if not CP.open then return end
            CP.open = false
            SCUFF.preview.active = false
            SCUFF.preview.resetmusic = false
            self:finishtweening():smooth(0.12):diffusealpha(0):x(W)
        end,
        GeneralTabSetMessageCommand = function(self) self:playcommand("Close") end,
        PlayerInfoFrameTabSetMessageCommand = function(self) self:playcommand("Close") end,
        CompDanSearchOpenMessageCommand = function(self) self:playcommand("Close") end,
        CompChartPreviewCloseMessageCommand = function(self)
            if CP.open then MESSAGEMAN:Broadcast("GeneralTabSet") end
        end,
        WheelSettledMessageCommand = function(self, p)
            if not CP.open then return end
            if GAMESTATE:GetCurrentSong() == nil then
                MESSAGEMAN:Broadcast("GeneralTabSet")
                return
            end
            self:playcommand("Load")
            restartPreviewMusic()
        end,
        ChangedStepsMessageCommand = function(self)
            if not CP.open then return end
            local before = self.music
            self:playcommand("Load")
            -- .ssc charts can each have their own music
            if self.music ~= before then restartPreviewMusic() end
        end,
        CurrentRateChangedMessageCommand = function(self)
            if CP.open then self:playcommand("Load") end
        end,
        LoadCommand = function(self)
            local steps = GAMESTATE:GetCurrentSteps()
            self.music = steps and steps:GetPreviewMusicPath() or nil
        end,
        -- right click anywhere on it pauses the music, like the wheel side
        MouseClickPressMessageCommand = function(self, p)
            if CP.open and p and p.button == "DeviceButton_right mouse button" and isOver(self:GetChild("BG")) then
                SCREENMAN:GetTopScreen():PauseSampleMusic()
            end
        end,
    }
    cp[#cp + 1] = U.rect(0, 0, panelW, ph, U.alpha(U.SURFACE, 0.96), "BG")
    cp[#cp + 1] = U.rect(0, 0, px(48), px(3), "accent")
    cp[#cp + 1] = U.text {x = px(24), y = px(36), zoom = z(28), large = true, color = U.TEXT, text = "Chart preview"}
    cp[#cp + 1] = U.text {x = px(24), y = px(70), zoom = z(14), color = U.DIM, maxwidth = inner,
        text = "The chart scrolls with the music from the start, at your rate and with your mods."}

    -- the lane on the left
    local laneX, laneY = px(24), px(100)
    local laneW = math.min(inner * 0.5, px(560))
    local laneH = ph - laneY - px(56)
    local receptorGap = px(70)
    local RECEPTOR_Y = 164 -- Rebirth's ReceptorArrowsYStandard (comp's notefield)
    cp[#cp + 1] = U.rect(laneX, laneY, laneW, laneH, U.alpha(U.BASE, 0.9))
    cp[#cp + 1] = U.rect(laneX, laneY, laneW, 1, U.LINE)
    cp[#cp + 1] = U.rect(laneX, laneY + laneH - 1, laneW, 1, U.LINE)

    cp[#cp + 1] = Def.NoteFieldPreview {
        Name = "NoteField",
        DrawDistanceBeforeTargetsPixels = laneH,
        DrawDistanceAfterTargetsPixels = 0, -- notes vanish at the receptors
        InitCommand = function(self)
            self:xy(laneX + laneW / 2, laneY + receptorGap + RECEPTOR_Y)
            self:SetFollowPlayerOptions(true) -- your mods, mirror included
            self:SetUpdateFunction(function() ArrowEffects.Update() end)
        end,
        LoadCommand = function(self)
            local steps = GAMESTATE:GetCurrentSteps()
            if steps then self:LoadNoteData(steps, true) else self:LoadDummyNoteData() end
            -- fit the style's width into the lane
            local style = GAMESTATE:GetCurrentStyle()
            local width = style and style:GetWidth() or 256
            local zoom = math.min(1, (laneW - px(24)) / width)
            self:zoom(zoom)
            self:SetConstantMini(ReceptorSizeToMini(zoom))
            local reverse = getPlayerOptions():UsingReverse()
            -- receptors a little inside the top (bottom with reverse) of the lane
            local recY = reverse and (laneY + laneH - receptorGap) or (laneY + receptorGap)
            self:y(recY + (reverse and -RECEPTOR_Y or RECEPTOR_Y) * zoom)
            self:UpdateYReversePixels(0)
            self:UpdateDrawDistance(0, math.floor((laneH - receptorGap) / zoom))
        end,
        OptionUpdatedMessageCommand = function(self, p)
            -- mods that change the notes or the direction apply at once
            local reload = {Mirror = true, Turn = true, ["Pattern Transform"] = true, ["Hold Transform"] = true,
                Remove = true, Insert = true, Mines = true, ["Scroll Direction"] = true}
            if CP.open and p and reload[p.name] then self:playcommand("Load") end
        end,
    }

    -- the song on the right
    local rx = laneX + laneW + px(24)
    local rw = inner - laneW - px(24)
    cp[#cp + 1] = U.text {name = "Title", x = rx, y = laneY + px(18), zoom = z(24), large = true, color = U.TEXT, maxwidth = rw}
    cp[#cp + 1] = U.text {name = "Artist", x = rx, y = laneY + px(50), zoom = z(15), color = U.DIM, maxwidth = rw}
    cp[#cp + 1] = U.text {name = "Chart", x = rx, y = laneY + px(76), zoom = z(15), color = "accent", maxwidth = rw}
    cp[#cp + 1] = U.rect(rx, laneY + px(100), rw, 1, U.LINE)
    cp[#cp + 1] = U.text {x = rx, y = laneY + px(124), zoom = z(12), color = U.DIM, text = U.spaced("MSD")}
    cp[#cp + 1] = U.text {name = "MSD", x = rx, y = laneY + px(160), zoom = z(36), large = true, color = U.TEXT}
    cp[#cp + 1] = U.text {x = rx + rw * 0.5, y = laneY + px(124), zoom = z(12), color = U.DIM, text = U.spaced("Rate")}
    cp[#cp + 1] = U.text {name = "Rate", x = rx + rw * 0.5, y = laneY + px(160), zoom = z(36), large = true, color = U.TEXT}
    cp[#cp + 1] = U.text {name = "Dan", x = rx, y = laneY + px(198), zoom = z(15), color = U.DIM, maxwidth = rw}

    -- where the song is: time, a bar, and the density graph with a playhead
    local gy = laneY + px(240)
    local gh = px(110)
    cp[#cp + 1] = U.text {name = "Time", x = rx, y = gy, zoom = z(16), color = U.TEXT}
    cp[#cp + 1] = U.text {name = "Left", x = rx + rw, y = gy, zoom = z(14), color = U.DIM, align = 1}
    cp[#cp + 1] = U.bar(rx, gy + px(18), rw, px(4), "Progress", true)
    cp[#cp + 1] = U.rect(rx, gy + px(34), rw, gh, U.alpha(U.SURFACE2, 0.6))
    cp[#cp + 1] = Def.ActorMultiVertex {
        Name = "Density",
        InitCommand = function(self) self:xy(rx, gy + px(34)) self:SetDrawState {Mode = "DrawMode_QuadStrip"} end,
    }
    cp[#cp + 1] = U.rect(rx, gy + px(34), px(2), gh, U.TEXT, "Playhead")
    cp[#cp + 1] = UIElements.QuadButton(1) .. {
        -- click the graph: nothing to seek to yet, so it just pauses/resumes
        InitCommand = function(self) self:halign(0):valign(0):xy(rx, gy + px(34)):zoomto(rw, gh):diffusealpha(0) end,
        MouseDownCommand = function(self, p)
            if CP.open and p.event == "DeviceButton_left mouse button" then
                SCREENMAN:GetTopScreen():PauseSampleMusic()
            end
        end,
    }

    cp[#cp + 1] = U.text {x = rx, y = ph - px(84), zoom = z(13), color = U.FAINT, maxwidth = rw,
        text = "Space or Preview: close  ·  right click or click the graph: pause"}
    cp[#cp + 1] = U.text {x = rx, y = ph - px(58), zoom = z(13), color = U.FAINT, maxwidth = rw,
        text = "Up Up / Down Down: difficulty  ·  EffectUp/Down: rate"}
    cp[#cp + 1] = U.text {x = px(24), y = ph - px(26), zoom = z(13), color = U.FAINT, maxwidth = inner,
        text = "Mods from your playfield (mirror, scroll direction, receptor size) apply to the preview too."}

    -- text and graph for the chart
    local songLength = 1
    local previous = cp.LoadCommand
    cp.LoadCommand = function(self)
        previous(self)
        local song, steps = GAMESTATE:GetCurrentSong(), GAMESTATE:GetCurrentSteps()
        if song == nil then return end
        local r = rate()
        self:GetChild("Title"):settext(song:GetDisplayMainTitle())
        self:GetChild("Artist"):settext(song:GetDisplayArtist() .. "   ·   " .. song:GetGroupName())
        if steps == nil then return end
        local name = COMP.importedChartName and COMP.importedChartName(steps) or getDifficulty(steps:GetDifficulty())
        self:GetChild("Chart"):settext(name .. (steps:GetAuthorCredit() ~= "" and ("  ·  " .. steps:GetAuthorCredit()) or ""))
        self:GetChild("MSD"):settextf("%.2f", steps:GetMSD(r, 1))
        self:GetChild("Rate"):settext(COMP.rates.text(r))
        local cd = danFor(steps)
        self:GetChild("Dan"):settext(cd and (COMP.dans.name(cd.dan, cd.family) .. " dan") or "")
        songLength = math.max(1, steps:GetLastSecond())

        local vec = steps:GetCDGraphVectors(math.max(0.05, r))
        local nps = vec and vec[1] or {}
        local verts, peak = {}, 1
        for _, v in ipairs(nps) do peak = math.max(peak, v * 2) end
        local n = #nps
        for i, v in ipairs(nps) do
            local x = n > 1 and (i - 1) / (n - 1) * rw or 0
            local y = gh - (v * 2) / peak * (gh - px(8))
            local c = COMP.theme.colorFor(panelX + rx + x, 0)
            verts[#verts + 1] = {{x, y, 0}, {c[1], c[2], c[3], 0.85}}
            verts[#verts + 1] = {{x, gh, 0}, {c[1], c[2], c[3], 0.12}}
        end
        self:GetChild("Density"):SetVertices(verts)
    end
    cp.OnCommand = function(self)
        -- follow the music: time, bar and playhead
        self:SetUpdateFunction(function(self)
            if not CP.open then return end
            local pos = GAMESTATE:GetSongPosition()
            local sec = pos and pos:GetMusicSeconds() or 0
            local frac = math.max(0, math.min(1, sec / songLength))
            local r = rate()
            self:GetChild("Time"):settext(SecondsToMMSS(math.max(0, sec) / r))
            self:GetChild("Left"):settext("-" .. SecondsToMMSS(math.max(0, songLength - sec) / r))
            self:GetChild("Progress"):playcommand("SetBar", {fraction = frac})
            self:GetChild("Playhead"):x(rx + frac * (rw - px(2)))
        end)
        self:SetUpdateFunctionInterval(1 / 30)
    end
    t[#t + 1] = cp
end

---------------------------------------------------------------- top bar

local bar = Def.ActorFrame {Name = "CompTopBar"}
bar[#bar + 1] = U.rect(0, 0, W, TOP, U.alpha(U.SURFACE, 0.97))
bar[#bar + 1] = U.rect(0, TOP - 1, W, 1, U.LINE)
bar[#bar + 1] = Def.Sprite {
    Texture = THEME:GetPathG("", "comp logo"),
    InitCommand = function(self) self:halign(0):valign(0.5):xy(pad, TOP / 2):zoomto(px(58), px(58)) end,
}
bar[#bar + 1] = U.text {x = pad + px(70), y = TOP / 2, zoom = z(30), large = true, color = "accent", text = "comp"}
-- Etterna Online status under the wordmark (nothing while it's off)
bar[#bar + 1] = U.text {name = "OnlineStatus", x = pad + px(72), y = TOP / 2 + px(30), zoom = z(12), color = U.DIM, maxwidth = px(150),
    init = function(self) self:settext(COMP.online.statusText()) end} .. {
    LoginMessageCommand = function(self) self:queuecommand("Refresh") end,
    LogOutMessageCommand = function(self) self:queuecommand("Refresh") end,
    LoginFailedMessageCommand = function(self) self:queuecommand("Refresh") end,
    OnlineUpdateMessageCommand = function(self) self:queuecommand("Refresh") end,
    CompOnlineToggledMessageCommand = function(self) self:queuecommand("Refresh") end,
    RefreshCommand = function(self)
        self:settext(COMP.online.statusText())
        self:diffuse(COMP.online.loggedIn() and U.TEXT or U.DIM)
    end,
}

local function openPreview()
    if CP.open then
        MESSAGEMAN:Broadcast("GeneralTabSet")
    else
        -- back to the song first (closes Search, Downloads, Settings)
        MESSAGEMAN:Broadcast("GeneralTabSet")
        MESSAGEMAN:Broadcast("CompChartPreviewToggle")
    end
end

-- {label, what a click does, shown?}
local navItems = {
    {"Play", function() MESSAGEMAN:Broadcast("GeneralTabSet") end},
    {"Search", function() MESSAGEMAN:Broadcast("PlayerInfoFrameTabSet", {tab = "Search"}) end},
    {"Dans", function() MESSAGEMAN:Broadcast("CompDanSearchOpen") end},
    {"Preview", openPreview, function() return COMP.preview.enabled() end},
    {"Stats", function() COMP.openStats() end},
    {"Profile", function() COMP.openProfile() end},
    {"Lookup", function()
        SCREENMAN:set_input_redirected(PLAYER_1, false)
        SCREENMAN:SetNewScreen("ScreenCompLookup")
    end},
    {"Downloads", function() MESSAGEMAN:Broadcast("PlayerInfoFrameTabSet", {tab = "Downloads"}) end},
    {"Settings", function() MESSAGEMAN:Broadcast("PlayerInfoFrameTabSet", {tab = "Settings"}) end},
    {"Exit", function() SCREENMAN:GetTopScreen():Cancel() end},
}
local NAV = {}
for i, item in ipairs(navItems) do NAV[item[1]] = i end
local navX = pad + px(230)
local cardW = px(430)
-- tabs keep to the room left of the profile card (narrow screens squeeze them)
local navRoom = W - pad - cardW - px(12) - navX
local function navShown(item) return item[3] == nil or item[3]() end
local function navLayout()
    local shown = 0
    for _, item in ipairs(navItems) do if navShown(item) then shown = shown + 1 end end
    local w = math.min(px(118), navRoom / math.max(1, shown))
    local slots, n = {}, 0
    for i, item in ipairs(navItems) do
        if navShown(item) then slots[i] = n n = n + 1 end
    end
    return slots, w
end
local navSlots, navW = navLayout()
local activeNav = 1
for i, item in ipairs(navItems) do
    bar[#bar + 1] = Def.ActorFrame {
        Name = "Nav" .. i,
        InitCommand = function(self) self:playcommand("Place") self:playcommand("Look") end,
        PlaceCommand = function(self)
            self:visible(navSlots[i] ~= nil)
            self:xy(navX + (navSlots[i] or 0) * navW, 0)
            self:GetChild("Label"):x(navW / 2):maxwidth((navW - px(8)) / z(17))
            self:GetChild("Under"):x(navW * 0.2):zoomto(navW * 0.6, px(3))
            self:GetChild("Hit"):zoomto(navW, TOP)
        end,
        CompChartPreviewSwitchedMessageCommand = function(self)
            navSlots, navW = navLayout()
            self:playcommand("Place")
        end,
        GeneralTabSetMessageCommand = function(self) activeNav = NAV.Play self:playcommand("Look") end,
        CompDanSearchOpenMessageCommand = function(self) activeNav = NAV.Dans self:playcommand("Look") end,
        CompChartPreviewShownMessageCommand = function(self) activeNav = NAV.Preview self:playcommand("Look") end,
        CompDanSearchChangedMessageCommand = function(self) self:playcommand("Look") end,
        PlayerInfoFrameTabSetMessageCommand = function(self, p)
            activeNav = p and NAV[p.tab] or 0
            self:playcommand("Look")
        end,
        LookCommand = function(self)
            local on = activeNav == i
            -- "Dans" shows when a dan search filters the wheel
            if item[1] == "Dans" then
                self:GetChild("Label"):settext(DS and DS.active() and "Dans •" or "Dans")
            end
            self:GetChild("Label"):diffuse(on and U.TEXT or ((item[1] == "Dans" and DS and DS.active()) and U.accent() or U.DIM))
            self:GetChild("Under"):diffusealpha(on and 1 or 0)
        end,
        U.text {name = "Label", x = navW / 2, y = TOP / 2, zoom = z(17), color = U.DIM, align = 0.5, text = item[1]},
        U.rect(navW * 0.2, TOP - px(4), navW * 0.6, px(3), "accent", "Under"),
        UIElements.QuadButton(1) .. {
            Name = "Hit",
            InitCommand = function(self) self:halign(0):valign(0):zoomto(navW, TOP):diffusealpha(0) end,
            MouseOverCommand = function(self) self:GetParent():GetChild("Label"):diffuse(U.TEXT) end,
            MouseOutCommand = function(self) self:GetParent():playcommand("Look") end,
            MouseDownCommand = function(self, p)
                if p.event == "DeviceButton_left mouse button" then item[2]() end
            end,
        },
    }
end

-- compact profile on the right: click for the avatar page
bar[#bar + 1] = COMP.profile.cardActor(cardW, TOP - px(16), {badges = 3, name = "MiniCard"}) .. {
    OnCommand = function(self) self:xy(W - pad - cardW, px(8)) end,
}
bar[#bar + 1] = UIElements.QuadButton(1) .. {
    InitCommand = function(self) self:halign(0):valign(0):xy(W - pad - cardW, px(8)):zoomto(TOP, TOP - px(16)):diffusealpha(0) end,
    MouseDownCommand = function(self, p)
        if p.event == "DeviceButton_left mouse button" then
            MESSAGEMAN:Broadcast("PlayerInfoFrameTabSet", {tab = "AssetSettings"})
        end
    end,
}
t[#t + 1] = bar

-- the song's background behind everything, dimmed
table.insert(t, 1, Def.Sprite {
    Name = "SongBG",
    InitCommand = function(self) self:Center() end,
    WheelSettledMessageCommand = function(self) self:playcommand("Load") end,
    LoadCommand = function(self)
        local song = GAMESTATE:GetCurrentSong()
        local path = song and song:GetBackgroundPath() or nil
        if path == self.path then return end
        self.path = path
        if path then
            self:finishtweening():diffusealpha(0):Load(path)
            self:scaletocover(0, 0, W, H):smooth(0.3):diffusealpha(0.16)
        else
            self:diffusealpha(0)
        end
    end,
})

return t
