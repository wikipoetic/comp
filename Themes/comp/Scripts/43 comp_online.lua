-- comp online: the Etterna Online switch and the EtternaOnline account.
--
-- comp is offline unless the player turns Etterna Online on (Settings >
-- Presets > comp Online). On: log in with your EtternaOnline account and
-- every score you set is uploaded with its replay, like in Etterna; your
-- online rank and the chart leaderboards come back. Off (the default): no
-- account requests at all. Pack downloads work either way.
--
-- The switch is a game preference (CompOnlineEnabled, Preferences.ini).
-- The login token is kept per profile in Rebirth's playerConfig, where
-- Rebirth's header already saves it, so each profile has its own account.

COMP.online = {}
local O = COMP.online

-- older builds have no switch: treat them as offline
local function hasSwitch()
    return DLMAN ~= nil and DLMAN.IsOnlineEnabled ~= nil
end

function O.enabled()
    return hasSwitch() and DLMAN:IsOnlineEnabled()
end

function O.loggedIn()
    return O.enabled() and DLMAN:IsLoggedIn()
end

function O.username()
    if not O.loggedIn() then return "" end
    return DLMAN:GetUsername()
end

-- Who the player is, for the profile card, Discord and the playfield
-- elements: the EtternaOnline profile (name, online rating, rank, avatar)
-- while Etterna Online is on and logged in, else the local profile.
-- Online values that haven't arrived yet fall back to the local ones.
function O.identity()
    local profile = PROFILEMAN:GetProfile(PLAYER_1)
    local id = {
        online = false,
        name = profile and profile:GetDisplayName() or "",
        rating = profile and profile:GetPlayerRating() or 0,
        rank = 0,
        avatar = getAvatarPath and getAvatarPath() or nil,
    }
    if not O.loggedIn() then return id end
    id.online = true
    local name = DLMAN:GetUsername()
    if name ~= nil and name ~= "" then id.name = name end
    local rating = DLMAN:GetSkillsetRating("Overall")
    if rating ~= nil and rating > 0 then id.rating = rating end
    id.rank = DLMAN:GetSkillsetRank("Overall") or 0
    local avatar = DLMAN.GetOnlineAvatarPath and DLMAN:GetOnlineAvatarPath() or ""
    if avatar ~= "" and FILEMAN:DoesFileExist(avatar) then id.avatar = avatar end
    return id
end

-- the online identity for one local profile (title menu list): only the
-- loaded profile is logged in, so any other one gets nil
function O.identityFor(profile)
    if not O.loggedIn() or profile == nil then return nil end
    local current = PROFILEMAN:GetProfile(PLAYER_1)
    if current == nil or current:GetGUID() ~= profile:GetGUID() then return nil end
    return O.identity()
end

-- the token Rebirth saved for this profile, if any
local function savedLogin()
    if playerConfig == nil then return nil, nil end
    local data = playerConfig:get_data()
    if data == nil then return nil, nil end
    local user, token = data.UserName, data.PasswordToken
    if user == nil or user == "" or token == nil or token == "" then return nil, nil end
    return user, token
end

-- log back in with this profile's saved token (no prompt)
function O.resume()
    if not O.enabled() or DLMAN:IsLoggedIn() then return false end
    local user, token = savedLogin()
    if user == nil then return false end
    DLMAN:LoginWithToken(user, token)
    return true
end

function O.setEnabled(on)
    if not hasSwitch() then
        SCREENMAN:SystemMessage("This build of comp has no Etterna Online support.")
        return
    end
    on = not not on
    if on == O.enabled() then return end
    DLMAN:SetOnlineEnabled(on)
    if on then
        if O.resume() then
            SCREENMAN:SystemMessage("Etterna Online on: logging in…")
        else
            SCREENMAN:SystemMessage("Etterna Online on. Log in with your EtternaOnline account (Ctrl+L).")
        end
    else
        SCREENMAN:SystemMessage("Etterna Online off: comp is offline. Your login is kept for next time.")
    end
end

-- the login prompt lives in Rebirth's header (email, then password);
-- comp's song select keeps that header loaded under its own top bar
function O.login()
    if not O.enabled() then
        SCREENMAN:SystemMessage("Turn Etterna Online on first.")
        return
    end
    if DLMAN:IsLoggedIn() then return end
    MESSAGEMAN:Broadcast("TriggerLoginLogout")
end

function O.logout()
    if DLMAN:IsLoggedIn() then
        MESSAGEMAN:Broadcast("TriggerLoginLogout")
    end
end

-- upload every personal best that EtternaOnline doesn't have yet
function O.uploadAll()
    if not O.loggedIn() then
        SCREENMAN:SystemMessage("Log in to EtternaOnline first.")
        return
    end
    DLMAN:UploadAllScores()
    local total = DLMAN:GetQueuedScoreUploadTotal()
    if total > 0 then
        SCREENMAN:SystemMessage(string.format("Uploading %d scores to EtternaOnline…", total))
    else
        SCREENMAN:SystemMessage("EtternaOnline already has all your scores.")
    end
end

-- one line for the UI: "", "online · name (#12)", "online · logging in…"
function O.statusText()
    if not O.enabled() then return "" end
    if DLMAN:IsLoggedIn() then
        local rank = DLMAN:GetSkillsetRank("Overall")
        local name = DLMAN:GetUsername()
        if rank and rank > 0 then
            return string.format("online · %s  #%d", name, rank)
        end
        return "online · " .. name
    end
    local user = savedLogin()
    if user then return "online · logging in…" end
    return "online · not logged in"
end

-- with Etterna Online on, a profile with a saved login logs in by itself
-- (Rebirth's header does this on song select; this covers the other way in)
COMP.onProfileLoaded(function()
    if O.enabled() then O.resume() end
end)

---------------------------------------------------------------------------
-- 4K only: hides every chart that isn't 4 keys from the wheel and the
-- chart lists (Preference Comp4KOnly, read by the engine)

COMP.keymode = {}

function COMP.keymode.only4k()
    return PREFSMAN:PreferenceExists("Comp4KOnly") and PREFSMAN:GetPreference("Comp4KOnly") == true
end

function COMP.keymode.set4kOnly(on)
    if not PREFSMAN:PreferenceExists("Comp4KOnly") then
        SCREENMAN:SystemMessage("This build of comp can't filter keymodes.")
        return
    end
    on = not not on
    PREFSMAN:SetPreference("Comp4KOnly", on)
    PREFSMAN:SavePreferences()
    -- rebuild the wheel so hidden songs leave (or come back) right away
    local top = SCREENMAN:GetTopScreen()
    if top and top.GetMusicWheel and top:GetMusicWheel() then
        top:GetMusicWheel():ReloadSongList()
    end
    MESSAGEMAN:Broadcast("CompKeymodeFilterChanged", {only4k = on})
    SCREENMAN:SystemMessage(on and "4K only: other keymodes are hidden." or "Showing every keymode.")
end

---------------------------------------------------------------------------
-- chart preview switch (song select)

COMP.preview = {}

function COMP.preview.enabled()
    return compConfig:get_data().ChartPreview ~= false
end

function COMP.preview.setEnabled(on)
    compConfig:get_data().ChartPreview = not not on
    compConfig:set_dirty()
    compConfig:save()
    if not on then
        MESSAGEMAN:Broadcast("CompChartPreviewClose")
    end
    MESSAGEMAN:Broadcast("CompChartPreviewSwitched", {enabled = not not on})
end
