-- comp themes: one to four accent colours and how they move.
--
--   solid     the first colour everywhere
--   gradient  the colours spread across the screen, still
--   flow      the gradient slides across the screen
--   pulse     every accent cycles through the colours together
--
-- Accent actors on comp screens register with COMP.ui.paint (via the
-- "accent" colour in COMP.ui.rect/text/bar); each screen's painter
-- recolours them every frame when the theme moves. The first colour is
-- also the classic accent that Rebirth's panels use.

COMP.theme = {}
local T = COMP.theme

T.MODES = {"solid", "gradient", "flow", "pulse"}
T.MODE_NAMES = {solid = "Solid", gradient = "Gradient", flow = "Flowing gradient", pulse = "Pulse"}

T.PRESETS = {
    {name = "Sakura", colors = {"#F4B6C8"}, mode = "solid", speed = 1},
    {name = "Sunset", colors = {"#FF7EB3", "#FF9F6E", "#FFD27E"}, mode = "flow", speed = 1},
    {name = "Aurora", colors = {"#7CF5C5", "#5AA9FF", "#B388FF"}, mode = "flow", speed = 0.8},
    {name = "Ocean", colors = {"#5AC8FA", "#3A7BFF"}, mode = "gradient", speed = 1},
    {name = "Vapor", colors = {"#FF71CE", "#01CDFE", "#B967FF"}, mode = "flow", speed = 1.4},
    {name = "Ember", colors = {"#FF5E5E", "#FFB347"}, mode = "pulse", speed = 0.7},
    {name = "Mint", colors = {"#9BE3C8"}, mode = "solid", speed = 1},
    {name = "Lavender", colors = {"#C9B6F4", "#F4B6E6"}, mode = "gradient", speed = 1},
    {name = "Prism", colors = {"#FF6B6B", "#FFD93D", "#6BCB77", "#4D96FF"}, mode = "flow", speed = 1.2},
    {name = "Mono", colors = {"#E6E6EA", "#8D8D96"}, mode = "gradient", speed = 1},
}

local function data()
    return compConfig:get_data().Theme
end

-- the player's own theme (what the theme editor shows and changes)
function T.hexes()
    local out = {}
    for h in tostring(data().Colors or ""):gmatch("#%x%x%x%x%x%x") do out[#out + 1] = h end
    if #out == 0 then out[1] = COMP.getAccentHex() end
    return out
end

function T.mode()
    local m = data().Mode
    for _, x in ipairs(T.MODES) do if x == m then return m end end
    return "solid"
end

function T.speed() return data().Speed or 1 end
function T.animated()
    return COMP.accentOverride == nil and (T.mode() == "flow" or T.mode() == "pulse")
end

local cache = {key = nil, cols = nil}
local function cols()
    local hexes = T.hexes()
    local key = table.concat(hexes, ";")
    if cache.key ~= key then
        local c = {}
        for i, h in ipairs(hexes) do c[i] = color(h) end
        cache.key, cache.cols = key, c
    end
    return cache.cols
end

-- the colour at a point of the cycle (0..1 wraps), smooth between stops
function T.colorAt(p)
    local c = cols()
    local n = #c
    if n == 1 then return c[1] end
    p = p - math.floor(p)
    local f = p * n
    local i = math.floor(f)
    local a, b = c[i + 1], c[(i + 1) % n + 1]
    local u = f - i
    u = u * u * (3 - 2 * u)
    return {a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u, a[3] + (b[3] - a[3]) * u, 1}
end

-- the colour for a screen x position at the current time
function T.colorFor(x, now)
    if COMP.accentOverride ~= nil then return color(COMP.accentOverride) end
    local mode = T.mode()
    if mode == "solid" then return cols()[1] end
    local s = T.speed()
    if mode == "pulse" then return T.colorAt(now * 0.12 * s) end
    local p = (x or 0) / SCREEN_WIDTH * 0.9
    if mode == "flow" then p = p - now * 0.08 * s end
    return T.colorAt(p)
end

local function save()
    -- the player chose a theme: it now wins over a UI skin's accent
    data().Chosen = true
    COMP.accentOverride = COMP.skinAccent and COMP.skinAccent() or nil
    compConfig:set_dirty()
    compConfig:save()
    -- the first colour is the classic accent (Rebirth's panels, old screens)
    local first = T.hexes()[1]
    if first and COMP.accentOverride == nil then
        compConfig:get_data().AccentColor = first
    end
    MESSAGEMAN:Broadcast("ColorConfigUpdated")
    MESSAGEMAN:Broadcast("CompThemeChanged")
end

function T.apply(preset)
    local d = data()
    d.Colors = table.concat(preset.colors, ";")
    d.Mode = preset.mode
    d.Speed = preset.speed or 1
    d.Preset = preset.name
    save()
end

function T.setColors(hexes)
    data().Colors = table.concat(hexes, ";")
    data().Preset = ""
    save()
end

function T.setMode(mode)
    data().Mode = mode
    data().Preset = ""
    save()
end

function T.setSpeed(speed)
    data().Speed = math.max(0.1, math.min(4, speed))
    save()
end

function T.presetName()
    return data().Preset or ""
end

---------------------------------------------------------------- painting

local U = COMP.ui
local current = nil -- the painter list of the screen being built

-- call at the start of building a screen; returns its painter actor
function U.painter()
    local list = {}
    current = list
    local function paintOne(e, now)
        local a = e.actor
        if not a:GetVisible() then return end
        if e.kind == "fill" then
            local x0 = a:GetTrueX() - a:GetZoomedWidth() * a:GetHAlign()
            local w = a:GetZoomedWidth()
            local c0 = T.colorFor(x0, now)
            local c1 = T.colorFor(x0 + w, now)
            local alpha = e.alpha or a:GetDiffuseAlpha()
            a:diffuseleftedge({c0[1], c0[2], c0[3], alpha})
            a:diffuserightedge({c1[1], c1[2], c1[3], alpha})
        else
            local c = T.colorFor(a:GetTrueX(), now)
            a:diffuse({c[1], c[2], c[3], e.alpha or a:GetDiffuseAlpha()})
        end
    end
    local function paintAll()
        local now = GetTimeSinceStart()
        for _, e in ipairs(list) do paintOne(e, now) end
    end
    return Def.ActorFrame {
        Name = "CompPainter",
        OnCommand = function(self)
            paintAll()
            self:SetUpdateFunction(function()
                if T.animated() then paintAll() end
            end)
        end,
        CompThemeChangedMessageCommand = function(self) paintAll() end,
        ColorConfigUpdatedMessageCommand = function(self) paintAll() end,
        CompPaintAllCommand = function(self) paintAll() end,
    }
end

-- paint an actor with the theme ("fill" for quads, "text" otherwise)
function U.paint(actor, kind, alpha)
    local c = U.accent()
    actor:diffuse({c[1], c[2], c[3], alpha or 1})
    if current then current[#current + 1] = {actor = actor, kind = kind or "text", alpha = alpha} end
end

-- first run after the theme setting was added: keep a custom accent
do
    local d = data()
    local accent = compConfig:get_data().AccentColor
    if (d.Preset or "") == "Sakura" and d.Colors == "#F4B6C8" and accent and accent:upper() ~= "#F4B6C8" then
        d.Colors = accent:upper()
        d.Preset = ""
    end
end
