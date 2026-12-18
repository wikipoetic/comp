-- comp: Discord Rich Presence editor with a live preview.
-- Up/Down pick a row, Enter (or click) edits or toggles it, Left/Right
-- switch which situation is shown (playing, results, song select, menus).

local DC = COMP.discord
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local pad = H * 0.035
local headerH = H * 0.09
local listX, listW = pad, W * 0.5
local cardX = listX + listW + pad * 2
local cardW = W - cardX - pad
local rowH = H * 0.042
local textZoom = 0.5
local smallZoom = 0.38

local state = {context = 1, row = 1}

local function accent() return COMP.getAccentColor() end
local function ctx() return DC.CONTEXTS[state.context].id end

-- the rows of the list
local rows = {}
rows[#rows + 1] = {kind = "preset", label = "Preset"}
rows[#rows + 1] = {kind = "savepreset", label = "Save as preset"}
rows[#rows + 1] = {kind = "deletepreset", label = "Delete preset"}
rows[#rows + 1] = {kind = "context", label = "Showing"}
rows[#rows + 1] = {kind = "template", line = "details", label = "Line 1"}
rows[#rows + 1] = {kind = "template", line = "state", label = "Line 2"}
rows[#rows + 1] = {kind = "large", label = "Hover text"}
rows[#rows + 1] = {kind = "custom", label = "Custom text"}
rows[#rows + 1] = {kind = "lines", label = "Random lines"}
for _, sw in ipairs(DC.SWITCHES) do
    rows[#rows + 1] = {kind = "switch", key = sw.key, label = "Show " .. sw.name}
end
rows[#rows + 1] = {kind = "reset", label = "Reset to defaults"}

local function rowValue(r)
    if r.kind == "preset" then
        local n = DC.presetName()
        if n == "" then n = "Custom (not saved)" elseif DC.isUserPreset(n) then n = n .. "  (yours)" end
        return "< " .. n .. " >"
    end
    if r.kind == "savepreset" then
        return DC.isUserPreset(DC.presetName()) and "Update \"" .. DC.presetName() .. "\" or save as new" or "Name it and keep it"
    end
    if r.kind == "deletepreset" then
        return DC.isUserPreset(DC.presetName()) and "Delete \"" .. DC.presetName() .. "\"" or "(pick one of your presets first)"
    end
    if r.kind == "context" then return "< " .. DC.CONTEXTS[state.context].name .. " >" end
    if r.kind == "template" then return DC.template(ctx(), r.line) end
    if r.kind == "large" then return DC.largeTextTemplate() end
    if r.kind == "custom" then
        local c = DC.customText()
        return c ~= "" and c or "(none)"
    end
    if r.kind == "lines" then
        if state.linesNote then return state.linesNote end
        return #DC.readLines() .. " lines for {random}   Enter: open the file"
    end
    if r.kind == "switch" then return DC.switch(r.key) and "On" or "Off" end
    return ""
end

local function prompt(question, current, onOK, validate)
    local redir = SCREENMAN:get_input_redirected(PLAYER_1)
    if redir then SCREENMAN:set_input_redirected(PLAYER_1, false) end
    SCREENMAN:AddNewScreenToTop("ScreenTextEntry")
    SCREENMAN:GetTopScreen():Load({
        Question = question,
        MaxInputLength = 128,
        InitialAnswer = current,
        OnOK = function(answer) onOK(answer) end,
        Validate = function(answer)
            if validate then
                local err = validate(answer)
                if err then return false, err end
            end
            return true, ""
        end,
        OnCancel = function() end,
    })
end

local tokenHelp
do
    local parts = {}
    for _, t in ipairs(DC.TOKENS) do parts[#parts + 1] = "{" .. t[1] .. "} " .. t[2] end
    tokenHelp = "Tokens: " .. table.concat(parts, "   ")
end

local function activate(i)
    local r = rows[i]
    if r.kind == "preset" then
        DC.cyclePreset(1)
        return
    elseif r.kind == "savepreset" then
        local current = DC.isUserPreset(DC.presetName()) and DC.presetName() or ""
        prompt("Save these Discord settings as a preset. Name:\n(an existing name of yours is replaced)", current,
            function(answer) DC.savePreset(answer) end, DC.checkPresetName)
        return
    elseif r.kind == "deletepreset" then
        if DC.isUserPreset(DC.presetName()) then DC.deletePreset(DC.presetName()) end
        return
    elseif r.kind == "context" then
        state.context = state.context % #DC.CONTEXTS + 1
    elseif r.kind == "template" then
        prompt(string.format("%s (%s). Leave empty to show nothing.\n%s", r.label, DC.CONTEXTS[state.context].name, tokenHelp),
            DC.template(ctx(), r.line), function(answer) DC.setTemplate(ctx(), r.line, answer) end)
        return
    elseif r.kind == "large" then
        prompt("Hover text (shown when someone points at the comp picture).\n" .. tokenHelp,
            DC.largeTextTemplate(), function(answer) DC.setTemplate("largeText", nil, answer) end)
        return
    elseif r.kind == "custom" then
        prompt("Your custom text, used by {custom}.", DC.customText(), function(answer) DC.setCustomText(answer) end)
        return
    elseif r.kind == "lines" then
        if DC.openLinesFile() then
            state.linesNote = "Opened. Saved changes show up with the next line picked"
        else
            state.linesNote = "Couldn't open it: it's Save/comp_discord_lines.txt"
        end
        DC.rerollRandom()
        DC.refreshSoon()
    elseif r.kind == "switch" then
        DC.setSwitch(r.key, not DC.switch(r.key))
        return
    elseif r.kind == "reset" then
        DC.reset()
        return
    end
    MESSAGEMAN:Broadcast("CompDiscordChanged")
end

local t = Def.ActorFrame {
    Name = "CompDiscord",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type ~= "InputEventType_FirstPress" and event.type ~= "InputEventType_Repeat" then return end
            local b = event.button
            local device = event.DeviceInput.button
            if b == "Back" and event.type == "InputEventType_FirstPress" then
                SCREENMAN:GetTopScreen():Cancel()
            elseif b == "MenuUp" or b == "Up" then
                state.row = state.row == 1 and #rows or state.row - 1
                state.linesNote = nil
                MESSAGEMAN:Broadcast("CompDiscordChanged")
            elseif b == "MenuDown" or b == "Down" then
                state.row = state.row % #rows + 1
                state.linesNote = nil
                MESSAGEMAN:Broadcast("CompDiscordChanged")
            elseif (b == "MenuLeft" or b == "Left") and rows[state.row].kind == "preset" then
                DC.cyclePreset(-1)
            elseif (b == "MenuRight" or b == "Right") and rows[state.row].kind == "preset" then
                DC.cyclePreset(1)
            elseif b == "MenuLeft" or b == "Left" then
                state.context = state.context == 1 and #DC.CONTEXTS or state.context - 1
                MESSAGEMAN:Broadcast("CompDiscordChanged")
            elseif b == "MenuRight" or b == "Right" then
                state.context = state.context % #DC.CONTEXTS + 1
                MESSAGEMAN:Broadcast("CompDiscordChanged")
            elseif b == "Start" and event.type == "InputEventType_FirstPress" then
                activate(state.row)
            elseif device == "DeviceButton_left mouse button" and event.type == "InputEventType_FirstPress" then
                for i = 1, #rows do
                    local bg = self:GetChild("Row" .. i):GetChild("BG")
                    if isOver(bg) then
                        state.row = i
                        activate(i)
                        break
                    end
                end
            end
        end)
        self:playcommand("CompDiscordChanged")
    end,
    CompDiscordChangedMessageCommand = function(self)
        self:playcommand("Refresh")
    end,
    RefreshCommand = function(self)
        -- Discord shows the situation on screen while editing
        if DC.previewContext ~= ctx() then
            DC.previewContext = ctx()
            DC.refreshSoon()
        end
    end,
    OffCommand = function(self)
        DC.previewContext = nil
        DC.refreshSoon()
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
    ColorConfigUpdatedMessageCommand = function(self) self:diffuse(accent()) end,
}
t[#t + 1] = LoadFont("Common Large") .. {
    InitCommand = function(self)
        self:halign(0):xy(pad, headerH / 2):zoom(0.6):settext("Discord Rich Presence"):diffuse(accent())
    end,
}
t[#t + 1] = LoadFont("Common Normal") .. {
    InitCommand = function(self)
        self:halign(1):xy(W - pad, headerH / 2):zoom(smallZoom):diffuse(color("#9a9aa2"))
        self:settext("Up/Down row   Enter edit   Left/Right situation (preset on the Preset row)   Esc back")
    end,
}

-- the list
for i, r in ipairs(rows) do
    local y = headerH + pad + (i - 1) * rowH
    t[#t + 1] = Def.ActorFrame {
        Name = "Row" .. i,
        InitCommand = function(self) self:xy(listX, y) end,
        Def.Quad {
            Name = "BG",
            InitCommand = function(self) self:halign(0):valign(0):zoomto(listW, rowH * 0.9) end,
            RefreshCommand = function(self)
                if i == state.row then
                    self:diffuse(accent()):diffusealpha(0.16)
                else
                    self:diffuse(color("#141416")):diffusealpha(1)
                end
            end,
        },
        Def.Quad {
            InitCommand = function(self) self:halign(0):valign(0):zoomto(3, rowH * 0.9) end,
            RefreshCommand = function(self)
                self:diffuse(accent()):diffusealpha(i == state.row and 1 or 0)
            end,
        },
        LoadFont("Common Normal") .. {
            InitCommand = function(self)
                self:halign(0):xy(pad * 0.5, rowH * 0.45):zoom(textZoom * 0.9):settext(r.label)
                self:maxwidth(listW * 0.3 / (textZoom * 0.9))
            end,
            RefreshCommand = function(self)
                self:diffuse(i == state.row and color("#e6e6e8") or color("#9a9aa2"))
            end,
        },
        LoadFont("Common Normal") .. {
            InitCommand = function(self)
                self:halign(0):xy(listW * 0.33, rowH * 0.45):zoom(textZoom * 0.9)
                self:maxwidth(listW * 0.64 / (textZoom * 0.9))
            end,
            RefreshCommand = function(self)
                self:settext(rowValue(r))
                if r.kind == "switch" then
                    self:diffuse(DC.switch(r.key) and accent() or color("#9a9aa2"))
                else
                    self:diffuse(color("#e6e6e8"))
                end
            end,
        },
    }
end

-- token help under the list
t[#t + 1] = LoadFont("Common Normal") .. {
    InitCommand = function(self)
        self:halign(0):valign(0):xy(listX, headerH + pad + #rows * rowH + pad * 0.4)
        self:zoom(smallZoom * 0.9):wrapwidthpixels(listW / (smallZoom * 0.9)):diffuse(color("#9a9aa2"))
        self:settext(tokenHelp)
    end,
}

-- the preview card, drawn like Discord's activity card
local cardY = headerH + pad
local cardH = H * 0.3
local img = cardH * 0.5
local card = Def.ActorFrame {
    InitCommand = function(self) self:xy(cardX, cardY) end,
    Def.Quad {
        InitCommand = function(self) self:halign(0):valign(0):zoomto(cardW, cardH):diffuse(color("#232428")) end,
    },
    LoadFont("Common Normal") .. {
        InitCommand = function(self)
            self:halign(0):xy(pad * 0.7, pad * 0.8):zoom(smallZoom):diffuse(color("#b5bac1"))
            self:settext("PLAYING A GAME")
        end,
    },
    Def.Sprite {
        Texture = THEME:GetPathG("", "comp logo"),
        InitCommand = function(self)
            self:halign(0):valign(0):xy(pad * 0.7, pad * 1.6):zoomto(img, img)
        end,
    },
    LoadFont("Common Normal") .. {
        Name = "Game",
        InitCommand = function(self)
            self:halign(0):valign(0):xy(pad * 1.4 + img, pad * 1.6):zoom(textZoom):diffuse(color("#f2f3f5"))
            self:settext("comp")
        end,
    },
}
local lines = {"Details", "State", "Timer"}
for n, name in ipairs(lines) do
    card[#card + 1] = LoadFont("Common Normal") .. {
        Name = name,
        InitCommand = function(self)
            self:halign(0):valign(0):xy(pad * 1.4 + img, pad * 1.6 + n * img * 0.24)
            self:zoom(textZoom * 0.85):maxwidth((cardW - img - pad * 2.2) / (textZoom * 0.85))
            self:diffuse(color("#dbdee1"))
        end,
    }
end
card[#card + 1] = LoadFont("Common Normal") .. {
    Name = "Hover",
    InitCommand = function(self)
        self:halign(0):valign(0):xy(pad * 0.7, pad * 2 + img)
        self:zoom(smallZoom):maxwidth((cardW - pad * 1.4) / smallZoom):diffuse(color("#949ba4"))
    end,
}
card.RefreshCommand = function(self)
    local built = DC.build(DC.previewInfo(ctx()))
    self:GetChild("Details"):settext(built.details)
    self:GetChild("State"):settext(built.state)
    local timer = ""
    if built.timer then
        timer = ctx() == "gameplay" and "02:41 left" or "12:34 elapsed"
    end
    self:GetChild("Timer"):settext(timer)
    self:GetChild("Hover"):settext("Hover: " .. (built.largeText ~= "" and built.largeText or "comp"))
end
t[#t + 1] = card

t[#t + 1] = LoadFont("Common Normal") .. {
    InitCommand = function(self)
        self:halign(0):valign(0):xy(cardX, cardY + cardH + pad * 0.6)
        self:zoom(smallZoom):wrapwidthpixels(cardW / smallZoom):diffuse(color("#9a9aa2"))
        self:settext("The preview uses the chart selected in song select (or an example). While you are on this screen Discord shows the situation picked above, so you can see your changes there right away. Turn it all off with EnableDiscord=0 in Preferences.ini.")
    end,
}

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
