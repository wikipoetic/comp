-- comp: Rebirth's song select overlay runs underneath for its side panels
-- (settings, downloads, search, avatars) and keyboard shortcuts; its header
-- is hidden because comp's top bar (decorations) replaces it.
local HIDE = {BG = true, Avatar = true, ConnectionSprite = true, LeftText = true,
    RightText = true, Icons = true, GameVersion = true}

updateNowPlaying()
return Def.ActorFrame {
    OnCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(MPinput)
    end,
    -- Rebirth's header, without its audio visualizer
    LoadActorWithParams("/Themes/Rebirth/BGAnimations/playerInfoFrame/main.lua", {visualizer = false, screen = "ScreenSelectMusic"}) .. {
        OnCommand = function(self)
            local frame = self
            if frame == nil then return end
            for name in pairs(HIDE) do
                local a = frame:GetChild(name)
                if a then
                    -- GetChild can return a table when names repeat
                    if type(a) == "table" and a.visible == nil then
                        for _, x in ipairs(a) do x:visible(false) end
                    else
                        a:visible(false)
                    end
                end
            end
        end,
    },
    LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua"),
}
