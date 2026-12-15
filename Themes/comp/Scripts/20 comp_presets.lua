-- comp playfield presets.
--
-- A preset is a named snapshot of everything that decides how gameplay looks:
--   layouts  per keymode: position of every HUD element and the notefield,
--            and element sizes (Rebirth's GameplayXYCoordinates/GameplaySizes)
--   settings HUD toggles and options (error bar, judge counter, target, ...)
--   mods     the player options string: noteskin, scroll speed, Reverse, ...
--
-- Positions are stored as fractions of the screen width/height, so a preset
-- looks the same at any resolution or aspect ratio.
--
-- Files: Save/comp_settings/presets/<name>.compreset (JSON, shared by all
-- profiles). Each profile remembers its active preset. Presets/ in the game
-- folder is for exchanging presets: Export writes there, Import reads there.

PRESETS = {}

local FORMAT = "compreset"
local VERSION = 1

PRESETS.DEFAULT_NAME = "Default"

-- playerConfig keys that belong in a preset
local SETTING_KEYS = {
    "BPMDisplay", "DisplayPercent", "ErrorBar", "FullProgressBar", "JudgeCounter",
    "LaneCover", "DisplayMean", "DisplayEWMA", "DisplayStdDev", "Leaderboard",
    "MeasureCounter", "MiniProgressBar", "NPSDisplay", "NPSGraph", "PlayerInfo",
    "RateDisplay", "TargetTracker", "JudgmentText", "JudgmentTweens", "ComboText",
    "ComboGlow", "ComboLabel", "ComboTweens", "CBHighlight", "ScreenFilter",
    "TargetGoal", "TargetTrackerMode", "ReceptorSize", "ErrorBarCount",
    -- comp elements (33 comp_elements.lua)
    "CompChartDan", "CompPlayerStats", "CompLiveMSD",
}

-- size keys measured in pixels (everything else in GameplaySizes is a zoom)
local SIZE_AXIS = {
    ErrorBarWidth = "X",
    ErrorBarHeight = "Y",
    CoverHeight = "Y",
}

local function axisOfCoordinate(key)
    local last = key:sub(-1)
    if last == "X" or last == "Y" then return last end
    return nil
end

-- pixels at (w, h) -> fractions, or the other way with invert
local function convertTable(t, w, h, axisOf, invert)
    local out = {}
    for k, v in pairs(t or {}) do
        if type(v) == "number" then
            local axis = axisOf(k)
            if axis == "X" then
                out[k] = invert and v * w or v / w
            elseif axis == "Y" then
                out[k] = invert and v * h or v / h
            else
                out[k] = v
            end
        end
    end
    return out
end

local function sizeAxis(k) return SIZE_AXIS[k] end

---------------------------------------------------------------------------
-- building presets

-- preset from a Rebirth/Til Death style playerConfig table, saved at
-- width x height (CurrentWidth/CurrentHeight in that table)
function PRESETS.fromPlayerConfig(name, pc, mods)
    local w = tonumber(pc.CurrentWidth) or SCREEN_WIDTH
    local h = tonumber(pc.CurrentHeight) or SCREEN_HEIGHT
    local preset = {
        format = FORMAT,
        version = VERSION,
        name = name,
        mods = mods or "",
        settings = {},
        layouts = {},
    }
    for _, key in ipairs(SETTING_KEYS) do
        if pc[key] ~= nil then preset.settings[key] = pc[key] end
    end
    for keymode, coords in pairs(pc.GameplayXYCoordinates or {}) do
        preset.layouts[keymode] = preset.layouts[keymode] or {}
        preset.layouts[keymode].coords = convertTable(coords, w, h, axisOfCoordinate, false)
    end
    for keymode, sizes in pairs(pc.GameplaySizes or {}) do
        preset.layouts[keymode] = preset.layouts[keymode] or {}
        preset.layouts[keymode].sizes = convertTable(sizes, w, h, sizeAxis, false)
    end
    return preset
end

local function currentMods()
    return GAMESTATE:GetPlayerState():GetPlayerOptionsString("ModsLevel_Preferred")
end

-- preset from what the player is using right now
function PRESETS.capture(name)
    return PRESETS.fromPlayerConfig(name, playerConfig:get_data(), currentMods())
end

---------------------------------------------------------------------------
-- applying presets

local MOD_LEVELS = {"ModsLevel_Preferred", "ModsLevel_Stage", "ModsLevel_Song", "ModsLevel_Current"}

function PRESETS.apply(preset)
    local pc = playerConfig:get_data()

    for key, value in pairs(preset.settings or {}) do
        if pc[key] ~= nil and type(pc[key]) == type(value) then
            pc[key] = value
        end
    end
    for keymode, layout in pairs(preset.layouts or {}) do
        if pc.GameplayXYCoordinates[keymode] ~= nil and layout.coords ~= nil then
            local px = convertTable(layout.coords, SCREEN_WIDTH, SCREEN_HEIGHT, axisOfCoordinate, true)
            for k, v in pairs(px) do pc.GameplayXYCoordinates[keymode][k] = v end
        end
        if pc.GameplaySizes[keymode] ~= nil and layout.sizes ~= nil then
            local px = convertTable(layout.sizes, SCREEN_WIDTH, SCREEN_HEIGHT, sizeAxis, true)
            for k, v in pairs(px) do pc.GameplaySizes[keymode][k] = v end
        end
    end
    -- the values are now in this screen's units; stop Rebirth from converting them again
    pc.CurrentWidth = SCREEN_WIDTH
    pc.CurrentHeight = SCREEN_HEIGHT
    pc.ConvertedAspectRatio = true
    playerConfig:set_dirty()
    playerConfig:save()

    if preset.mods ~= nil and preset.mods ~= "" then
        local ps = GAMESTATE:GetPlayerState()
        for _, level in ipairs(MOD_LEVELS) do
            ps:SetPlayerOptions(level, preset.mods)
        end
    end
    MESSAGEMAN:Broadcast("PlayfieldPresetApplied", {name = preset.name})
end

---------------------------------------------------------------------------
-- storage

local function presetPath(name)
    return COMP.PRESET_DIR .. COMP.safeName(name) .. COMP.PRESET_EXT
end

local function validate(preset)
    if type(preset) ~= "table" then return false, "not a preset" end
    if preset.format ~= FORMAT then return false, "not a .compreset file" end
    if type(preset.name) ~= "string" or COMP.safeName(preset.name) == "" then return false, "preset has no name" end
    if type(preset.layouts) ~= "table" then preset.layouts = {} end
    if type(preset.settings) ~= "table" then preset.settings = {} end
    if type(preset.mods) ~= "string" then preset.mods = "" end
    return true
end

function PRESETS.decode(text)
    local preset, err = COMP.jsonDecode(text)
    if preset == nil then return nil, err end
    local ok, why = validate(preset)
    if not ok then return nil, why end
    return preset
end

function PRESETS.list()
    local names = {}
    for _, file in ipairs(COMP.listFiles(COMP.PRESET_DIR, COMP.PRESET_EXT)) do
        names[#names + 1] = file:sub(1, -#COMP.PRESET_EXT - 1)
    end
    return names
end

function PRESETS.exists(name)
    return FILEMAN:DoesFileExist(presetPath(name))
end

function PRESETS.load(name)
    local text = COMP.readFile(presetPath(name))
    if text == nil then return nil, "preset not found" end
    return PRESETS.decode(text)
end

function PRESETS.save(preset)
    preset.name = COMP.safeName(preset.name)
    local ok = COMP.writeFile(presetPath(preset.name), COMP.jsonEncode(preset))
    FILEMAN:FlushDirCache(COMP.PRESET_DIR)
    return ok
end

function PRESETS.delete(name)
    if name == PRESETS.DEFAULT_NAME then return false end
    local ok = FILEMAN:DeleteFile(presetPath(name))
    FILEMAN:FlushDirCache(COMP.PRESET_DIR)
    if PRESETS.getActiveName() == name then PRESETS.setActiveName("") end
    return ok
end

function PRESETS.getActiveName()
    return COMP.getProfileSetting("ActivePreset") or ""
end

function PRESETS.setActiveName(name)
    COMP.setProfileSetting("ActivePreset", name or "")
end

-- apply a stored preset and make it the profile's active one
function PRESETS.select(name)
    local preset, err = PRESETS.load(name)
    if preset == nil then
        ms.ok("Could not load preset " .. tostring(name) .. ": " .. tostring(err))
        return false
    end
    PRESETS.apply(preset)
    PRESETS.setActiveName(preset.name)
    return true
end

-- save the current playfield into a preset (new or existing name)
function PRESETS.saveCurrentAs(name)
    name = COMP.safeName(name)
    if name == "" then return false end
    local ok = PRESETS.save(PRESETS.capture(name))
    if ok then PRESETS.setActiveName(name) end
    return ok
end

---------------------------------------------------------------------------
-- exchange folder (Presets/ next to the game)

function PRESETS.export(name)
    local text = COMP.readFile(presetPath(name))
    if text == nil then return false end
    return COMP.writeFile(COMP.EXPORT_DIR .. COMP.safeName(name) .. COMP.PRESET_EXT, text)
end

-- copies every valid .compreset from Presets/ into the preset store.
-- returns imported names, skipped (file, reason) pairs
function PRESETS.importAll()
    local imported, skipped = {}, {}
    for _, file in ipairs(COMP.listFiles(COMP.EXPORT_DIR, COMP.PRESET_EXT)) do
        local preset, err = PRESETS.decode(COMP.readFile(COMP.EXPORT_DIR .. file))
        if preset ~= nil then
            PRESETS.save(preset)
            imported[#imported + 1] = preset.name
        else
            skipped[#skipped + 1] = {file = file, reason = err}
        end
    end
    return imported, skipped
end

---------------------------------------------------------------------------
-- pending imports from an Etterna profile (written by tools/import-etterna-layout.ps1)
--   import/<name>.playerConfig.lua  the Etterna theme's playerConfig.lua
--   import/<name>.mods.txt          the profile's 4K modifiers (optional)
--   import/<name>.apply             present: make it the active preset

local function loadLuaTable(text)
    if text == nil then return nil end
    local chunk = loadstring(text)
    if chunk == nil then return nil end
    setfenv(chunk, {})
    local ok, result = pcall(chunk)
    if ok and type(result) == "table" then return result end
    return nil
end

function PRESETS.processPendingImports()
    local suffix = ".playerConfig.lua"
    for _, file in ipairs(COMP.listFiles(COMP.IMPORT_DIR, suffix)) do
        local name = file:sub(1, -#suffix - 1)
        local base = COMP.IMPORT_DIR .. name
        local pc = loadLuaTable(COMP.readFile(COMP.IMPORT_DIR .. file))
        if pc ~= nil then
            local mods = COMP.readFile(base .. ".mods.txt") or ""
            mods = mods:gsub("^%s+", ""):gsub("%s+$", "")
            local preset = PRESETS.fromPlayerConfig(name, pc, mods)
            PRESETS.save(preset)
            if FILEMAN:DoesFileExist(base .. ".apply") then
                PRESETS.apply(preset)
                PRESETS.setActiveName(preset.name)
            end
            SCREENMAN:SystemMessage("Imported playfield preset " .. name)
        else
            Warn("comp: could not read layout import " .. file)
        end
        FILEMAN:DeleteFile(COMP.IMPORT_DIR .. file)
        FILEMAN:DeleteFile(base .. ".mods.txt")
        FILEMAN:DeleteFile(base .. ".apply")
    end
    FILEMAN:FlushDirCache(COMP.IMPORT_DIR)
end

---------------------------------------------------------------------------
-- profile start: make sure a Default preset exists, then run imports

COMP.onProfileLoaded(function()
    if not PRESETS.exists(PRESETS.DEFAULT_NAME) then
        -- the Default preset is Rebirth's stock layout. Its mods are empty, so
        -- picking it keeps your noteskin and scroll speed.
        local defaults = DeepCopy(playerConfig:get_data())
        defaults.CurrentWidth = SCREEN_WIDTH
        defaults.CurrentHeight = SCREEN_HEIGHT
        for _, coords in pairs(defaults.GameplayXYCoordinates or {}) do
            for k, _ in pairs(coords) do
                local v = getDefaultGameplayCoordinate(k)
                if v ~= nil then coords[k] = v end
            end
        end
        for _, sizes in pairs(defaults.GameplaySizes or {}) do
            for k, _ in pairs(sizes) do
                local v = getDefaultGameplaySize(k)
                if v ~= nil then sizes[k] = v end
            end
        end
        PRESETS.save(PRESETS.fromPlayerConfig(PRESETS.DEFAULT_NAME, defaults, ""))
    end
    PRESETS.processPendingImports()
end)
