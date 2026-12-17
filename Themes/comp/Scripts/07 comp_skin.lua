-- comp UI skins. A skin is a small set of overrides on top of the base look:
-- an accent colour that replaces the player's own while it's on, and extra
-- background layers. Adding a skin doesn't touch layout code.
--
-- Christmas: white accents and snow behind the menus (optionally in gameplay).

COMP.SKINS = {
    Default = {},
    Christmas = {
        accent = "#FFFFFF",
        snow = true,
    },
}
COMP.SKIN_ORDER = {"Default", "Christmas"}

local function inChristmasSeason()
    -- MonthOfYear is 0-based: December = 11, January = 0
    local month, day = MonthOfYear(), DayOfMonth()
    return month == 11 or (month == 0 and day <= 6)
end

-- the skin in effect right now
function COMP.activeSkinName()
    local data = compConfig:get_data()
    local chosen = data.Skin
    if COMP.SKINS[chosen] == nil then chosen = "Default" end
    if chosen == "Default" and data.ChristmasInDecember and inChristmasSeason() then
        return "Christmas"
    end
    return chosen
end

function COMP.activeSkin()
    return COMP.SKINS[COMP.activeSkinName()]
end

-- the skin's accent (Christmas: white) only stands in for the theme until
-- the player picks a theme of their own; after that their theme wins
function COMP.skinAccent()
    local theme = compConfig:get_data().Theme or {}
    if theme.Chosen then return nil end
    return COMP.activeSkin().accent
end

local function applySkin()
    COMP.accentOverride = COMP.skinAccent()
    MESSAGEMAN:Broadcast("ColorConfigUpdated")
    MESSAGEMAN:Broadcast("CompSkinChanged")
end

local function setConfig(key, value)
    compConfig:get_data()[key] = value
    compConfig:set_dirty()
    compConfig:save()
    applySkin()
end

function COMP.setSkin(name)
    if COMP.SKINS[name] == nil then return end
    setConfig("Skin", name)
end

function COMP.setSnowInGameplay(on) setConfig("SnowInGameplay", on and true or false) end
function COMP.setChristmasInDecember(on) setConfig("ChristmasInDecember", on and true or false) end

-- set the accent override now, before any actor asks for colours
COMP.accentOverride = COMP.skinAccent()

---------------------------------------------------------------------------
-- snow

local function flakeCount()
    -- one flake per ~6500 square units of screen, so ultrawide screens get
    -- more and 4:3 fewer; capped so it never costs frame time
    return clamp(math.floor(SCREEN_WIDTH * SCREEN_HEIGHT / 6500), 40, 180)
end

-- snow layer for a screen. params.gameplay: the gameplay variant, shown only
-- with "Snow in gameplay" on and dimmed like the song background.
function COMP.snowLayer(params)
    params = params or {}
    local count = flakeCount()
    local flakes = {}
    local frame

    local function enabled()
        local skin = COMP.activeSkin()
        if not skin.snow then return false end
        if params.gameplay then return compConfig:get_data().SnowInGameplay end
        return true
    end

    local function dimming()
        if not params.gameplay then return 1 end
        return PREFSMAN:GetPreference("BGBrightness")
    end

    local function reset(f, anywhere)
        -- depth 0.35 (far) to 1 (near): near flakes are bigger, faster, brighter
        f.depth = 0.35 + math.random() * 0.65
        f.size = 2 + 5 * f.depth
        f.speed = 18 + 46 * f.depth
        f.alpha = 0.18 + 0.6 * f.depth
        f.drift = 6 + math.random() * 22
        f.phase = math.random() * math.pi * 2
        f.wobble = 0.3 + math.random() * 0.7
        f.baseX = math.random() * SCREEN_WIDTH
        f.y = anywhere and math.random() * SCREEN_HEIGHT or -f.size - math.random() * 40
        f.t = 0
    end

    local function update(self, delta)
        if not self:GetVisible() then return end
        delta = math.min(delta, 0.1)
        for _, f in ipairs(flakes) do
            f.t = f.t + delta
            f.y = f.y + f.speed * delta
            if f.y > SCREEN_HEIGHT + f.size then
                reset(f, false)
            end
            f.actor:xy(f.baseX + math.sin(f.phase + f.t * f.wobble) * f.drift, f.y)
        end
    end

    local t = Def.ActorFrame {
        Name = "CompSnow",
        InitCommand = function(self)
            frame = self
            self:SetUpdateFunction(update)
            self:playcommand("CompSkinChanged")
        end,
        CompSkinChangedMessageCommand = function(self)
            local on = enabled()
            self:visible(on)
            if on then
                local dim = dimming()
                for _, f in ipairs(flakes) do
                    f.actor:diffusealpha(f.alpha * dim)
                end
            end
        end,
    }
    for i = 1, count do
        t[#t + 1] = Def.Sprite {
            Texture = THEME:GetPathG("", "comp snowflake"),
            InitCommand = function(self)
                local f = {actor = self}
                reset(f, true)
                flakes[#flakes + 1] = f
                self:zoomto(f.size, f.size)
                self:diffusealpha(f.alpha * dimming())
                self:xy(f.baseX, f.y)
            end,
        }
    end
    return t
end

-- wraps a Rebirth underlay so comp can add layers on top of it
-- (e.g. snow above the background but below every panel)
function COMP.underlay(rebirthPath, extra)
    local t = Def.ActorFrame {Name = "CompUnderlay"}
    t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/" .. rebirthPath)
    for _, a in ipairs(extra or {}) do
        t[#t + 1] = a
    end
    return t
end
