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
        local hex = COMP.getAccentHex():upper()
        for _, c in ipairs(COMP.ACCENT_CHOICES) do
            if c.hex:upper() == hex then return c.name end
        end
        return hex
    end
    local function cycle(direction)
        local hex = COMP.getAccentHex():upper()
        local index = 0
        for i, c in ipairs(COMP.ACCENT_CHOICES) do
            if c.hex:upper() == hex then index = i break end
        end
        index = index + direction
        if index < 1 then index = #COMP.ACCENT_CHOICES end
        if index > #COMP.ACCENT_CHOICES then index = 1 end
        COMP.setAccentHex(COMP.ACCENT_CHOICES[index].hex)
    end
    return {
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

function COMP.extendSettings(optionDefs, pageCategoryLists, pageNames, translations, optionData)
    panelData = optionData
    optionDefs["Playfield Presets"] = presetOptions()
    optionDefs["comp Appearance"] = accentOptions()
    pageCategoryLists["Presets"] = {"Playfield Presets", "comp Appearance"}
    -- right after Player, so it's easy to find
    table.insert(pageNames, 2, "Presets")
    translations["PageNamePresets"] = THEME:GetString("Settings", "PageNamePresets")
    translations["CategoryPlayfield Presets"] = THEME:GetString("Settings", "CategoryPlayfield Presets")
    translations["Categorycomp Appearance"] = THEME:GetString("Settings", "CategoryComp Appearance")
end
