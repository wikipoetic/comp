-- comp: import mania maps from osu!lazer, osu! and Quaver into packs named
-- after each game (the work happens in comp_native.dll on its own thread).
-- Up/Down pick, Enter toggles a game or starts, Esc leaves (an import keeps
-- running and the songs appear when it's done).

local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local pad = H * 0.035
local headerH = H * 0.09
local boxW = math.min(W * 0.62, H * 1.3)
local boxX = (W - boxW) / 2
local rowH = H * 0.06
local textZoom = 0.55
local smallZoom = 0.4

local GAMES = {
    {name = "osu!lazer", bit = 1, note = "beatmaps in osu!lazer's library (read from its database, never changed)"},
    {name = "osu!", bit = 2, note = "the osu! (stable) Songs folder"},
    {name = "Quaver", bit = 4, note = "Quaver's Songs folder (charts are converted to .osu)"},
}

local available = (CompImportDetect and CompImportDetect()) or ""
local on = {}
for _, g in ipairs(GAMES) do
    g.found = available:find(g.name, 1, true) ~= nil
    -- "osu!" is also inside "osu!lazer"
    if g.name == "osu!" then
        g.found = (", " .. available .. ","):find(", osu!,", 1, true) ~= nil
    end
    on[g.name] = g.found
end
local cursor = 1
local rows = #GAMES + 1

local function accent() return COMP.getAccentColor() end

local function start()
    local mask = 0
    for _, g in ipairs(GAMES) do
        if on[g.name] and g.found then mask = mask + g.bit end
    end
    if mask == 0 then
        SCREENMAN:SystemMessage("Pick at least one game")
        return
    end
    if CompImportStart and CompImportStart(mask) then
        COMP.importPending = true
    else
        SCREENMAN:SystemMessage("An import is already running")
    end
end

local t = Def.ActorFrame {
    Name = "CompImport",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type ~= "InputEventType_FirstPress" then return end
            local b = event.button
            if b == "Back" then
                SCREENMAN:GetTopScreen():Cancel()
            elseif b == "MenuUp" or b == "Up" then
                cursor = cursor == 1 and rows or cursor - 1
            elseif b == "MenuDown" or b == "Down" then
                cursor = cursor % rows + 1
            elseif b == "Start" then
                if cursor <= #GAMES then
                    local g = GAMES[cursor]
                    if g.found then on[g.name] = not on[g.name] end
                else
                    start()
                end
            elseif event.DeviceInput.button == "DeviceButton_left mouse button" then
                for i = 1, rows do
                    if isOver(self:GetChild("Row" .. i):GetChild("BG")) then
                        cursor = i
                        if i <= #GAMES then
                            if GAMES[i].found then on[GAMES[i].name] = not on[GAMES[i].name] end
                        else
                            start()
                        end
                    end
                end
            end
            self:playcommand("Refresh")
        end)
        self:SetUpdateFunction(function(s)
            s:playcommand("Progress")
        end)
        self:SetUpdateRate(4)
        self:playcommand("Refresh")
    end,
}

t[#t + 1] = Def.Quad {
    InitCommand = function(self) self:halign(0):valign(0):zoomto(W, H):diffuse(color("#0b0b0c")) end,
}
t[#t + 1] = COMP.snowLayer()
t[#t + 1] = Def.Quad {
    InitCommand = function(self) self:halign(0):valign(0):zoomto(W, headerH):diffuse(color("#141416")) end,
}
t[#t + 1] = Def.Quad {
    InitCommand = function(self) self:halign(0):valign(0):xy(0, headerH - 2):zoomto(W, 2):diffuse(accent()) end,
}
t[#t + 1] = LoadFont("Common Large") .. {
    InitCommand = function(self)
        self:halign(0):xy(pad, headerH / 2):zoom(0.6):settext("Import maps"):diffuse(accent())
    end,
}
t[#t + 1] = LoadFont("Common Normal") .. {
    InitCommand = function(self)
        self:halign(1):xy(W - pad, headerH / 2):zoom(smallZoom):diffuse(color("#9a9aa2"))
        self:settext("Up/Down pick   Enter toggle / start   Esc back")
    end,
}
t[#t + 1] = LoadFont("Common Normal") .. {
    InitCommand = function(self)
        self:halign(0):valign(0):xy(boxX, headerH + pad):zoom(smallZoom):wrapwidthpixels(boxW / smallZoom)
        self:diffuse(color("#9a9aa2"))
        self:settext("Only mania maps are imported, with their audio and background. They go into comp's Songs folder as packs called osu!lazer, osu! and Quaver, each difficulty under its own name. Rate copies (1.1x, 1.2x...) are left out, since you can pick any rate in game. The other games' files are only read. Running it again adds just the new maps.")
    end,
}

local listY = headerH + pad * 3.2
for i = 1, rows do
    local g = GAMES[i]
    t[#t + 1] = Def.ActorFrame {
        Name = "Row" .. i,
        InitCommand = function(self) self:xy(boxX, listY + (i - 1) * rowH * 1.15) end,
        Def.Quad {
            Name = "BG",
            InitCommand = function(self) self:halign(0):valign(0):zoomto(boxW, rowH) end,
            RefreshCommand = function(self)
                if i == cursor then self:diffuse(accent()):diffusealpha(0.16)
                else self:diffuse(color("#141416")):diffusealpha(1) end
            end,
        },
        Def.Quad {
            InitCommand = function(self) self:halign(0):valign(0):zoomto(3, rowH) end,
            RefreshCommand = function(self) self:diffuse(accent()):diffusealpha(i == cursor and 1 or 0) end,
        },
        LoadFont("Common Normal") .. {
            InitCommand = function(self)
                self:halign(0):xy(pad * 0.6, rowH * (g and 0.36 or 0.5)):zoom(textZoom)
            end,
            RefreshCommand = function(self)
                if g then
                    self:settext(g.name)
                    self:diffuse(g.found and color("#e6e6e8") or color("#5a5a62"))
                else
                    self:settext("Start import"):diffuse(accent())
                end
            end,
        },
        LoadFont("Common Normal") .. {
            InitCommand = function(self)
                self:halign(0):xy(pad * 0.6, rowH * 0.74):zoom(smallZoom * 0.85)
                self:maxwidth(boxW * 0.75 / (smallZoom * 0.85)):diffuse(color("#9a9aa2"))
                if g then self:settext(g.found and g.note or "not found on this PC") else self:visible(false) end
            end,
        },
        LoadFont("Common Normal") .. {
            InitCommand = function(self) self:halign(1):xy(boxW - pad * 0.6, rowH / 2):zoom(textZoom) end,
            RefreshCommand = function(self)
                if not g then self:settext("") return end
                if not g.found then self:settext("-"):diffuse(color("#5a5a62")) return end
                self:settext(on[g.name] and "On" or "Off")
                self:diffuse(on[g.name] and accent() or color("#9a9aa2"))
            end,
        },
    }
end

-- progress
local progY = listY + rows * rowH * 1.15 + pad
t[#t + 1] = Def.ActorFrame {
    InitCommand = function(self) self:xy(boxX, progY) end,
    Def.Quad {
        InitCommand = function(self) self:halign(0):valign(0):zoomto(boxW, H * 0.012):diffuse(color("#1c1c1f")) end,
    },
    Def.Quad {
        Name = "Fill",
        InitCommand = function(self) self:halign(0):valign(0):zoomto(0, H * 0.012):diffuse(accent()) end,
        ProgressCommand = function(self)
            local s = CompImportStatus and CompImportStatus() or nil
            local f = (s and s.total > 0) and s.done / s.total or 0
            if s and s.finished then f = 1 end
            self:zoomto(boxW * f, H * 0.012)
        end,
    },
    LoadFont("Common Normal") .. {
        InitCommand = function(self)
            self:halign(0):valign(0):xy(0, H * 0.03):zoom(textZoom * 0.85):wrapwidthpixels(boxW / (textZoom * 0.85))
        end,
        ProgressCommand = function(self)
            local s = CompImportStatus and CompImportStatus() or nil
            if CompImportStart == nil then
                self:settext("The importer (comp_native.dll) is missing from the Program folder.")
                return
            end
            if s == nil then
                self:settext(available ~= "" and ("Found: " .. available) or "No osu!lazer, osu! or Quaver install found.")
                return
            end
            local lines = {}
            if s.running then
                lines[#lines + 1] = string.format("%s: %d of %d sets", s.phase, s.done, s.total)
            else
                lines[#lines + 1] = "Done."
            end
            lines[#lines + 1] = string.format("%d new sets (%d charts), %d already imported", s.imported - (s.replaced or 0), s.charts, s.skipped)
            if (s.rateCopies or 0) > 0 then
                lines[#lines + 1] = string.format("%d rate copies (1.1x, 1.2x...) left out: pick the rate in game instead", s.rateCopies)
            end
            if (s.replaced or 0) > 0 then
                lines[#lines + 1] = string.format("%d sets from the earlier import were redone with proper names and timing. Restart comp to see them.", s.replaced)
            end
            if s.errors > 0 then
                lines[#lines + 1] = string.format("%d problems; last: %s", s.errors, s.lastError)
            end
            if s.finished and COMP.importReloaded and s.imported > 0 then
                lines[#lines + 1] = "The new packs are in the song list."
            end
            self:settext(table.concat(lines, "\n"))
        end,
    },
}

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
