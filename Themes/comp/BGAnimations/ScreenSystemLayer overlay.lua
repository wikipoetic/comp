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

-- development hook: a local "_comp debug.lua" next to this file is loaded if
-- present (never shipped; the release zip and the repo don't contain it)
local themeDir = THEME:GetCurrentThemeDirectory()
if themeDir:sub(1, 1) ~= "/" then themeDir = "/" .. themeDir end
local debugPath = themeDir .. "BGAnimations/_comp debug.lua"
if FILEMAN:DoesFileExist(debugPath) then
    t[#t + 1] = LoadActor(debugPath)
end
return t
