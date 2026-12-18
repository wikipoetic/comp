-- comp: Rebirth's system layer (always on top, on every screen) plus the
-- live-resize handler: when the window size settles, the engine broadcasts
-- ScreenResized and the current menu screen is rebuilt at the new size.
-- Gameplay is never interrupted; it picks up the new size on the next screen.
local t = Def.ActorFrame {Name = "CompSystemLayer"}
t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/ScreenSystemLayer overlay.lua")

local NOT_RELOADABLE = {
    ScreenGameplay = true, ScreenGameplayPractice = true, ScreenGameplayReplay = true,
    ScreenEvaluation = true, ScreenEvaluationNormal = true, ScreenStageInformation = true,
    ScreenInit = true, ScreenTextEntry = true, ScreenPrompt = true,
}

t[#t + 1] = Def.Actor {
    Name = "CompResize",
    ScreenResizedMessageCommand = function(self, params)
        local top = SCREENMAN:GetTopScreen()
        if top == nil then return end
        local name = top:GetName()
        if NOT_RELOADABLE[name] or name:find("Gameplay") or name:find("Evaluation") then
            return
        end
        SCREENMAN:set_input_redirected(PLAYER_1, false)
        SCREENMAN:SetNewScreen(name)
    end,
}

-- rates the profile's charts for the dan estimate in the background, one
-- every 0.3 s, only on menu screens (never during gameplay)
local warmAcc = 0
local indexAcc = 0
t[#t + 1] = Def.ActorFrame {
    Name = "CompDanWarmup",
    InitCommand = function(self)
        self:SetUpdateFunction(function(_, delta)
            -- finished chart dans come in every frame (cheap when none)
            if COMP.dans ~= nil and COMP.dans.poll ~= nil then COMP.dans.poll() end
            if COMP.discord ~= nil and COMP.discord.tick ~= nil then COMP.discord.tick() end
            if COMP.stats ~= nil and COMP.stats.runtimeTick ~= nil then COMP.stats.runtimeTick() end
            -- the library's dan index (for dan search): ten small steps a
            -- second on menu screens; whatever is queued finishes in ~1 s
            indexAcc = indexAcc + delta
            if indexAcc >= 0.1 and COMP.danSearch ~= nil then
                indexAcc = 0
                local top = SCREENMAN:GetTopScreen()
                local name = top and top:GetName() or ""
                if top ~= nil and not name:find("Gameplay") and name ~= "ScreenInit" then
                    COMP.danSearch.step(4)
                end
            end
            warmAcc = warmAcc + delta
            if warmAcc < 0.3 then return end
            warmAcc = 0
            local top = SCREENMAN:GetTopScreen()
            if top == nil then return end
            -- a finished map import: load the new songs (not mid-song)
            if COMP.importPending and CompImportStatus then
                local st = CompImportStatus()
                local name = top:GetName()
                if st and st.finished and not name:find("Gameplay") then
                    COMP.importPending = false
                    if st.imported > 0 then
                        -- re-imported folders keep their names: make the
                        -- song cache forget them so they're read again
                        if CompForgetImportCache then CompForgetImportCache() end
                        SONGMAN:DifferentialReload()
                        SCREENMAN:SystemMessage(string.format("Imported %d sets (%d charts)", st.imported, st.charts))
                    end
                    COMP.importReloaded = true
                end
            end
            if COMP.dans == nil then return end
            local name = top:GetName()
            if name:find("Gameplay") or name:find("Evaluation") then return end
            if PROFILEMAN:GetProfile(PLAYER_1) == nil then return end
            COMP.dans.warmupStep()
        end)
    end,
    -- a new play may be on a chart that isn't rated yet
    ScreenChangedMessageCommand = function(self)
        if COMP.dans ~= nil then COMP.dans.resetWarmup() end
        local top = SCREENMAN:GetTopScreen()
        if COMP.discord and top and top:GetName() ~= "ScreenCompDiscord" and COMP.discord.previewContext then
            COMP.discord.previewContext = nil
            COMP.discord.refreshSoon()
        end
    end,
}

-- development hook: a local "_comp debug.lua" next to this file is loaded if
-- present (never shipped; the release zip and the repo don't contain it)
local themeDir = THEME:GetCurrentThemeDirectory()
if themeDir:sub(1, 1) ~= "/" then themeDir = "/" .. themeDir end
local debugPath = themeDir .. "BGAnimations/_comp debug.lua"
if FILEMAN:DoesFileExist(debugPath) then
    t[#t + 1] = LoadActor(debugPath)
end
return t
