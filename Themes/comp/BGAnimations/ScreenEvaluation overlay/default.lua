-- comp: the results screen is drawn by ScreenEvaluation decorations; the
-- overlay only keeps the mouse and Rebirth's shared input.
return Def.ActorFrame {
    Name = "OverlayFile",
    OnCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(MPinput)
    end,
    LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua"),
}
