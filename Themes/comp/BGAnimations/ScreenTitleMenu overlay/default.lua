-- comp: Rebirth's profile list and mouse, without the crash-upload prompt
-- (comp has no crash uploads) and without Rebirth's seasonal eggs
-- (comp's Christmas skin has its own snow).
local rebirth = "/Themes/Rebirth/BGAnimations/"
local t = Def.ActorFrame {Name = "OverlayFile"}
t[#t + 1] = LoadActor(rebirth .. "ScreenTitleMenu overlay/profileSelect.lua")
t[#t + 1] = LoadActorWithParams(rebirth .. "_mouse.lua", {waitForMouseMovement = true})
return t
