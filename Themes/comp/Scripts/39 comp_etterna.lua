-- comp: importing Etterna profiles (Options > comp Extras > Import Etterna
-- Profiles). Each profile's scores, name, settings (playfield layout) and
-- avatar/judgment picks come over as a new comp profile; Etterna's folder
-- is only read. Scores go into comp's stats store when the profile is
-- loaded, and the dan estimate is worked out from them in the background.

COMP.etterna = {}
local E = COMP.etterna

local NOTE = "Save/comp_etterna_folder.txt" -- written by the installer too

local function isEtterna(dir)
    return dir ~= nil and dir ~= "" and CompFolderExists ~= nil and CompFolderExists(dir .. "/Save/LocalProfiles")
end

-- Etterna's folder: the installer's note, the shared song folder's parent,
-- or a usual place
function E.findFolder()
    local note = COMP.readFile(NOTE)
    if note then
        note = note:gsub("%s+$", "")
        if isEtterna(note) then return note end
    end
    local extra = PREFSMAN:GetPreference("AdditionalSongFolders") or ""
    for dir in extra:gmatch("[^,]+") do
        local root = dir:gsub("[/\\]+$", ""):gsub("[/\\][Ss]ongs$", "")
        if isEtterna(root) then return root end
    end
    for _, dir in ipairs({"C:/Games/Etterna", "C:/Etterna", "C:/Program Files/Etterna", "C:/Program Files (x86)/Etterna", "D:/Etterna", "D:/Games/Etterna"}) do
        if isEtterna(dir) then return dir end
    end
    return nil
end

-- avatar/judgment/toasty picks of the imported profiles (by profile GUID)
local function mergeAssets()
    local text = COMP.readFile("Save/comp_settings/etterna_assetsConfig.lua")
    if text == nil then return end
    local fn = loadstring(text)
    if fn == nil then return end
    local ok, t = pcall(fn)
    if not ok or type(t) ~= "table" then return end
    local data = assetsConfig:get_data()
    for _, kind in ipairs({"avatar", "judgment", "toasty"}) do
        if type(t[kind]) == "table" then
            data[kind] = data[kind] or {}
            for guid, path in pairs(t[kind]) do
                if guid ~= "default" and data[kind][guid] == nil then data[kind][guid] = path end
            end
        end
    end
    assetsConfig:set_dirty()
    assetsConfig:save()
end

-- returns a message for the player
function E.import(root)
    if CompImportEtternaProfiles == nil then return "The importer (comp_native.dll) is missing." end
    root = root:gsub("[/\\]+$", "")
    if not isEtterna(root) then return "No Etterna profiles in " .. root end
    local names, skipped, err = CompImportEtternaProfiles(root)
    if err then return err end
    COMP.writeFile(NOTE, root)
    mergeAssets()
    COMP.writeFile("Save/comp_settings/etterna_assets_merged.txt", "1")
    if #names == 0 then
        return skipped > 0 and "Those Etterna profiles were imported before." or "No Etterna profiles found."
    end
    return string.format("Imported %d profile%s (%s). Restart comp, then pick one on the title screen.",
        #names, #names == 1 and "" or "s", table.concat(names, ", "))
end

function E.importInteractive()
    local root = E.findFolder()
    local function run(dir)
        local msg = E.import(dir)
        SCREENMAN:SystemMessage(msg)
        if ms and ms.ok then ms.ok(msg) end
    end
    if root then run(root) return end
    local redir = SCREENMAN:get_input_redirected(PLAYER_1)
    if redir then SCREENMAN:set_input_redirected(PLAYER_1, false) end
    SCREENMAN:AddNewScreenToTop("ScreenTextEntry")
    SCREENMAN:GetTopScreen():Load({
        Question = "Where is Etterna installed? (the folder with Etterna's Save folder, e.g. C:/Games/Etterna)",
        MaxInputLength = 255,
        OnOK = function(answer)
            if redir then SCREENMAN:set_input_redirected(PLAYER_1, true) end
            run(answer)
        end,
        Validate = function() return true, "" end,
        OnCancel = function() if redir then SCREENMAN:set_input_redirected(PLAYER_1, true) end end,
    })
end

-- every profile load: bring its scores into comp's stats store
if COMP.onProfileLoaded then
    COMP.onProfileLoaded(function()
        if CompStatsSync then CompStatsSync() end
        -- profiles the installer imported: take over their avatar picks once
        if COMP.readFile("Save/comp_settings/etterna_assetsConfig.lua") and
            not COMP.readFile("Save/comp_settings/etterna_assets_merged.txt") then
            mergeAssets()
            COMP.writeFile("Save/comp_settings/etterna_assets_merged.txt", "1")
        end
    end)
end
