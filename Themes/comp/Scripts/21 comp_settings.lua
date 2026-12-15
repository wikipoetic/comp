-- comp's pages in the settings panel (Rebirth's settings.lua calls this).
-- Presets page: pick, save, export, import and delete playfield presets,
-- and pick the accent colour.

-- text prompt that works from inside the settings panel (which redirects input)
local function prompt(question, maxLength, onOK, validate)
    local redir = SCREENMAN:get_input_redirected(PLAYER_1)
    local function restore()
        if redir then SCREENMAN:set_input_redirected(PLAYER_1, true) end
    end
    if redir then SCREENMAN:set_input_redirected(PLAYER_1, false) end
    askForInputStringWithFunction(
        question,
        maxLength,
        false,
        function(answer)
            onOK(answer)
            restore()
        end,
        function(answer)
            if validate == nil then return true, "" end
            local ok, why = validate(answer)
            if not ok then
                SCREENMAN:GetTopScreen():GetChild("Question"):settext(question .. "\n" .. (why or ""))
            end
            return ok, why or ""
        end,
        restore
    )
end

local function trim(s)
    return (tostring(s or ""):gsub("^%s+", ""):gsub("%s+$", ""))
end

local function notify(text)
    SCREENMAN:SystemMessage(text)
end

-- options on other pages that show values a preset changes
local PRESET_AFFECTS = {
    "Scroll Type", "Scroll Speed", "Scroll Direction", "Noteskin", "Receptor Size",
}

local function cyclePreset(direction)
    local names = PRESETS.list()
    if #names == 0 then return end
    local current = PRESETS.getActiveName()
    local index = 0
    for i, name in ipairs(names) do
        if name == current then index = i break end
    end
    index = index + direction
    if index < 1 then index = #names end
    if index > #names then index = 1 end
    if PRESETS.select(names[index]) then
        COMP.refreshSettingsPanel()
        notify("Playfield preset: " .. names[index])
    end
end

local function validPresetName(answer)
    local name = COMP.safeName(trim(answer))
    if name == "" then return false, "Type a name." end
    return true
end

local function presetOptions()
    return {
        {
            Name = "Playfield Preset",
            DisplayName = "Playfield Preset",
            Type = "SingleChoice",
            Explanation = "Switch between saved playfields: HUD layout, notefield, noteskin, scroll speed and HUD toggles. Applies right away.",
            AssociatedOptions = PRESET_AFFECTS,
            Directions = {
                Left = function() cyclePreset(-1) end,
                Right = function() cyclePreset(1) end,
            },
            ChoiceIndexGetter = function()
                local active = PRESETS.getActiveName()
                if active == "" then return "(unsaved)" end
                return active
            end,
        },
        {
            Name = "Save Preset",
            DisplayName = "Save Preset",
            Type = "Button",
            Explanation = "Save your current playfield into the active preset. Use Save As New for the Default preset.",
            Choices = {
                {
                    Name = "Save Preset",
                    ChosenFunction = function()
                        local active = PRESETS.getActiveName()
                        if active == "" or active == PRESETS.DEFAULT_NAME then
                            notify("Use Save As New to keep the Default preset unchanged.")
                            return
                        end
                        if PRESETS.saveCurrentAs(active) then
                            notify("Saved playfield preset " .. active)
                        end
                    end,
                },
            },
        },
        {
            Name = "Save As New Preset",
            DisplayName = "Save As New",
            Type = "Button",
            Explanation = "Save your current playfield as a new preset.",
            AssociatedOptions = {"Playfield Preset"},
            Choices = {
                {
                    Name = "Save As New",
                    ChosenFunction = function()
                        prompt("Name for the new playfield preset:", 48, function(answer)
                            local name = COMP.safeName(trim(answer))
                            if PRESETS.saveCurrentAs(name) then
                                notify("Saved playfield preset " .. name)
                                MESSAGEMAN:Broadcast("PlayfieldPresetApplied", {name = name})
                            end
                        end, validPresetName)
                    end,
                },
            },
        },
        {
            Name = "Export Preset",
            DisplayName = "Export Preset",
            Type = "Button",
            Explanation = "Copy the active preset to the Presets folder in your comp folder, to share or back it up.",
            Choices = {
                {
                    Name = "Export",
                    ChosenFunction = function()
                        local active = PRESETS.getActiveName()
                        if active == "" then
                            notify("Save the playfield as a preset first.")
                        elseif PRESETS.export(active) then
                            notify("Exported to Presets/" .. COMP.safeName(active) .. COMP.PRESET_EXT)
                        end
                    end,
                },
            },
        },
        {
            Name = "Import Presets",
            DisplayName = "Import Presets",
            Type = "Button",
            Explanation = "Add every .compreset file from the Presets folder in your comp folder. Presets with the same name are replaced.",
            Choices = {
                {
                    Name = "Import",
                    ChosenFunction = function()
                        local imported, skipped = PRESETS.importAll()
                        local msg = string.format("Imported %d preset(s)", #imported)
                        if #imported > 0 then msg = msg .. ": " .. table.concat(imported, ", ") end
                        for _, s in ipairs(skipped) do
                            msg = msg .. "\nSkipped " .. s.file .. " (" .. tostring(s.reason) .. ")"
                        end
                        notify(msg)
                    end,
                },
            },
        },
        {
            Name = "Delete Preset",
            DisplayName = "Delete Preset",
            Type = "Button",
            Explanation = "Delete the active preset. Your current playfield stays as it is.",
            AssociatedOptions = {"Playfield Preset"},
            Choices = {
                {
                    Name = "Delete",
                    ChosenFunction = function()
                        local active = PRESETS.getActiveName()
                        if active == "" or active == PRESETS.DEFAULT_NAME then
                            notify("The Default preset can't be deleted.")
                            return
                        end
                        local question = "Type the preset name to delete it: " .. active
                        prompt(question, 48, function(answer)
                            if PRESETS.delete(active) then
                                notify("Deleted playfield preset " .. active)
                                MESSAGEMAN:Broadcast("PlayfieldPresetApplied", {name = ""})
                            end
                        end, function(answer)
                            if trim(answer) == active then return true end
                            return false, "The name doesn't match."
                        end)
                    end,
                },
            },
        },
    }
end

local function accentOptions()
    local function currentChoiceName()
        local hex = (compConfig:get_data().AccentColor or COMP.DEFAULT_ACCENT):upper()
        for _, c in ipairs(COMP.ACCENT_CHOICES) do
            if c.hex:upper() == hex then return c.name end
        end
        return hex
    end
    local function cycle(direction)
        local hex = (compConfig:get_data().AccentColor or COMP.DEFAULT_ACCENT):upper()
        local index = 0
        for i, c in ipairs(COMP.ACCENT_CHOICES) do
            if c.hex:upper() == hex then index = i break end
        end
        index = index + direction
        if index < 1 then index = #COMP.ACCENT_CHOICES end
        if index > #COMP.ACCENT_CHOICES then index = 1 end
        COMP.setAccentHex(COMP.ACCENT_CHOICES[index].hex)
    end
    local function cycleSkin(direction)
        local current = compConfig:get_data().Skin
        local index = 1
        for i, name in ipairs(COMP.SKIN_ORDER) do
            if name == current then index = i break end
        end
        index = index + direction
        if index < 1 then index = #COMP.SKIN_ORDER end
        if index > #COMP.SKIN_ORDER then index = 1 end
        COMP.setSkin(COMP.SKIN_ORDER[index])
    end
    local function onOff(value) return value and "On" or "Off" end
    local function cycleFont(dir)
        local i = COMP.fonts.current()
        COMP.fonts.set((i - 1 + dir) % #COMP.fonts.FAMILIES + 1)
    end
    return {
        {
            Name = "Font",
            DisplayName = "Font",
            Type = "SingleChoice",
            Explanation = "The font for every comp screen: Inter, Manrope (clean), Montserrat (bold) or Plus Jakarta Sans (bold and clean). The screen reloads to switch.",
            Directions = {
                Left = function() cycleFont(-1) end,
                Right = function() cycleFont(1) end,
            },
            ChoiceIndexGetter = function()
                local _, f = COMP.fonts.current()
                return f.name
            end,
        },
        {
            Name = "Skin",
            DisplayName = "Skin",
            Type = "SingleChoice",
            Explanation = "Christmas: snow falls behind the menus and accents turn white. Your accent colour comes back when you switch to Default.",
            AssociatedOptions = {"Accent Colour"},
            Directions = {
                Left = function() cycleSkin(-1) end,
                Right = function() cycleSkin(1) end,
            },
            ChoiceIndexGetter = function() return compConfig:get_data().Skin end,
        },
        {
            Name = "Snow In Gameplay",
            DisplayName = "Snow In Gameplay",
            Type = "SingleChoice",
            Explanation = "With the Christmas skin, also show snow behind the notefield, dimmed like the song background.",
            Directions = {
                Toggle = function() COMP.setSnowInGameplay(not compConfig:get_data().SnowInGameplay) end,
            },
            ChoiceIndexGetter = function() return onOff(compConfig:get_data().SnowInGameplay) end,
        },
        {
            Name = "Christmas In December",
            DisplayName = "Auto Christmas",
            Type = "SingleChoice",
            Explanation = "Turn the Christmas skin on by itself from 1 December to 6 January.",
            AssociatedOptions = {"Accent Colour"},
            Directions = {
                Toggle = function() COMP.setChristmasInDecember(not compConfig:get_data().ChristmasInDecember) end,
            },
            ChoiceIndexGetter = function() return onOff(compConfig:get_data().ChristmasInDecember) end,
        },
        {
            Name = "Accent Colour",
            DisplayName = "Accent Colour",
            Type = "SingleChoice",
            Explanation = "The one colour comp uses for highlights, the cursor, progress bars and the error bar centre.",
            Directions = {
                Left = function() cycle(-1) end,
                Right = function() cycle(1) end,
            },
            ChoiceIndexGetter = currentChoiceName,
        },
        {
            Name = "Custom Accent Colour",
            DisplayName = "Custom Accent",
            Type = "Button",
            Explanation = "Type any colour as a hex code, like #F4B6C8.",
            AssociatedOptions = {"Accent Colour"},
            Choices = {
                {
                    Name = "Custom",
                    ChosenFunction = function()
                        prompt("Accent colour as a hex code (#RRGGBB):", 9, function(answer)
                            local hex = trim(answer)
                            if hex:sub(1, 1) ~= "#" then hex = "#" .. hex end
                            COMP.setAccentHex(hex)
                        end, function(answer)
                            local hex = trim(answer)
                            if hex:sub(1, 1) ~= "#" then hex = "#" .. hex end
                            if hex:match("^#%x%x%x%x%x%x$") then return true end
                            return false, "Use six hex digits, like #F4B6C8."
                        end)
                    end,
                },
            },
        },
        {
            Name = "Reset Accent Colour",
            DisplayName = "Reset Accent",
            Type = "Button",
            Explanation = "Back to comp's pastel pink.",
            AssociatedOptions = {"Accent Colour"},
            Choices = {
                {
                    Name = "Reset",
                    ChosenFunction = function() COMP.setAccentHex(COMP.DEFAULT_ACCENT) end,
                },
            },
        },
    }
end

-- keep the settings panel's cached speed values in step after a preset switch
local panelData = nil
local function refreshPanelData()
    if panelData == nil or panelData.speedMod == nil then return end
    local po = GAMESTATE:GetPlayerState():GetPlayerOptions("ModsLevel_Preferred")
    if po:MaxScrollBPM() > 0 then
        panelData.speedMod.mode = "M"
        panelData.speedMod.speed = math.round(po:MaxScrollBPM())
    elseif po:TimeSpacing() > 0 then
        panelData.speedMod.mode = "C"
        panelData.speedMod.speed = math.round(po:ScrollBPM())
    else
        panelData.speedMod.mode = "X"
        panelData.speedMod.speed = math.round(po:ScrollSpeed() * 100)
    end
end
COMP.refreshSettingsPanel = refreshPanelData

local function elementOptions()
    local out = {}
    for _, el in ipairs(COMP.elements.LIST) do
        out[#out + 1] = {
            Name = el.display,
            DisplayName = el.display,
            Type = "SingleChoice",
            Explanation = el.explanation .. " Move it in Customize Playfield.",
            Directions = {
                Toggle = function() COMP.elements.setEnabled(el.name, not COMP.elements.enabled(el.name)) end,
            },
            ChoiceIndexGetter = function() return COMP.elements.enabled(el.name) and "On" or "Off" end,
        }
    end
    return out
end

local function onlineOptions()
    local O = COMP.online
    local function onOff(value) return value and "On" or "Off" end
    return {
        {
            Name = "Etterna Online",
            DisplayName = "Etterna Online",
            Type = "SingleChoice",
            Explanation = "On: log in to EtternaOnline and upload every score you set (with its replay), like Etterna. Your online rank and the chart leaderboards come back. Off: comp stays fully offline. Pack downloads work either way.",
            AssociatedOptions = {"EtternaOnline Account", "Upload Scores"},
            RedrawOnOnlineChange = true,
            Directions = {
                Toggle = function() O.setEnabled(not O.enabled()) end,
            },
            ChoiceIndexGetter = function() return onOff(O.enabled()) end,
        },
        {
            Name = "EtternaOnline Account",
            DisplayName = "Account",
            Type = "SingleChoice",
            Explanation = "Log in with your EtternaOnline email and password (Ctrl+L also works). The login is saved for this profile only. Select again to log out.",
            RedrawOnOnlineChange = true,
            Directions = {
                Toggle = function()
                    if not O.enabled() then
                        SCREENMAN:SystemMessage("Turn Etterna Online on first.")
                    elseif DLMAN:IsLoggedIn() then
                        O.logout()
                    else
                        O.login()
                    end
                end,
            },
            ChoiceIndexGetter = function()
                if not O.enabled() then return "(online off)" end
                if DLMAN:IsLoggedIn() then return O.username() end
                return "Log in"
            end,
        },
        {
            Name = "Upload Scores",
            DisplayName = "Upload Scores",
            Type = "Button",
            Explanation = "Send every personal best EtternaOnline doesn't have yet. New scores upload by themselves while you're logged in.",
            Choices = {
                {
                    Name = "Upload all",
                    ChosenFunction = function() O.uploadAll() end,
                },
            },
        },
    }
end

local function songSelectOptions()
    return {
        {
            Name = "Chart Preview",
            DisplayName = "Chart Preview",
            Type = "SingleChoice",
            Explanation = "Watch the chart scroll with the music before you play: the Preview tab in song select, Space, or click the density graph. Off hides it.",
            Directions = {
                Toggle = function() COMP.preview.setEnabled(not COMP.preview.enabled()) end,
            },
            ChoiceIndexGetter = function() return COMP.preview.enabled() and "On" or "Off" end,
        },
        {
            Name = "4K Only",
            DisplayName = "4K Only",
            Type = "SingleChoice",
            Explanation = "On: hide every chart that isn't 4K (5K, 6K, 7K, 8K, ...). Songs with no 4K chart leave the wheel. Off shows every keymode.",
            Directions = {
                Toggle = function() COMP.keymode.set4kOnly(not COMP.keymode.only4k()) end,
            },
            ChoiceIndexGetter = function() return COMP.keymode.only4k() and "On" or "Off" end,
        },
    }
end

local function openScreen(name)
    SCREENMAN:set_input_redirected(PLAYER_1, false)
    SCREENMAN:SetNewScreen(name)
end

local function extraOptions()
    return {
        {
            Name = "Theme",
            DisplayName = "Theme",
            Type = "Button",
            Explanation = "Pick a theme or make your own: up to four colours, still or moving gradients, with a colour picker.",
            Choices = {{Name = "Edit", ChosenFunction = function() openScreen("ScreenCompTheme") end}},
        },
        {
            Name = "Discord Rich Presence",
            DisplayName = "Discord Rich Presence",
            Type = "Button",
            Explanation = "Choose what Discord shows while you play: map, rate, MSD, dans, your own text. With a live preview.",
            Choices = {{Name = "Customize", ChosenFunction = function() openScreen("ScreenCompDiscord") end}},
        },
        {
            Name = "Look Up a Player",
            DisplayName = "Look Up a Player",
            Type = "Button",
            Explanation = "Type an EtternaOnline username to see that player's dan estimate, worked out from their online scores.",
            Choices = {{Name = "Look up", ChosenFunction = function() openScreen("ScreenCompLookup") end}},
        },
        {
            Name = "Import Etterna Profiles",
            DisplayName = "Import Etterna Profiles",
            Type = "Button",
            Explanation = "Copy your Etterna profiles into comp: scores, name, playfield layout and avatar. Your dan is then estimated from all your Etterna plays. Etterna's files are only read.",
            Choices = {{Name = "Import", ChosenFunction = function() COMP.etterna.importInteractive() end}},
        },
        {
            Name = "Import Maps",
            DisplayName = "Import Maps",
            Type = "Button",
            Explanation = "Find mania maps from osu!lazer, osu! and Quaver on this PC and add them as packs named after each game.",
            Choices = {{Name = "Import", ChosenFunction = function() openScreen("ScreenCompImport") end}},
        },
    }
end

function COMP.extendSettings(optionDefs, pageCategoryLists, pageNames, translations, optionData)
    panelData = optionData
    optionDefs["Playfield Presets"] = presetOptions()
    optionDefs["comp Appearance"] = accentOptions()
    optionDefs["comp Extras"] = extraOptions()
    optionDefs["comp Playfield"] = elementOptions()
    optionDefs["comp Song Select"] = songSelectOptions()
    optionDefs["comp Online"] = onlineOptions()
    pageCategoryLists["Presets"] = {"Playfield Presets", "comp Playfield", "comp Appearance", "comp Song Select", "comp Online", "comp Extras"}
    -- right after Player, so it's easy to find
    table.insert(pageNames, 2, "Presets")
    translations["PageNamePresets"] = THEME:GetString("Settings", "PageNamePresets")
    translations["CategoryPlayfield Presets"] = THEME:GetString("Settings", "CategoryPlayfield Presets")
    translations["Categorycomp Appearance"] = THEME:GetString("Settings", "CategoryComp Appearance")
    translations["Categorycomp Extras"] = THEME:GetString("Settings", "CategoryComp Extras")
    translations["Categorycomp Playfield"] = THEME:GetString("Settings", "CategoryComp Playfield")
    translations["Categorycomp Song Select"] = THEME:GetString("Settings", "CategoryComp Song Select")
    translations["Categorycomp Online"] = THEME:GetString("Settings", "CategoryComp Online")
end
