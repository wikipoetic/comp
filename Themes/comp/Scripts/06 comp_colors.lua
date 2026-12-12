-- comp palette: matte black surfaces, grey text, one accent colour.
-- Rebirth's colour system stays (COLORS:getColor). comp answers first for the
-- elements below while the "default" colour preset is in use, so custom colour
-- presets made in Rebirth's colour config still work as before.
-- Grade, judgment, difficulty, clear type and skillset colours are not touched.

local BASE = "#0b0b0c"
local SURFACE = "#141416"
local SURFACE_2 = "#1c1c1f"
local TEXT = "#e6e6e8"
local TEXT_DIM = "#9a9aa2"
local LINE = "#2a2a2e"

-- elements that use the accent colour
local ACCENT_ELEMENTS = {
    main = {"SeparationDivider"},
    musicWheel = {"HighlightColor"},
    options = {"Cursor"},
    title = {"LogoTriangle", "ItemTriangle", "GradientColor1", "GradientColor2"},
    gameplay = {"ErrorBarCenter", "FullProgressBar", "MiniProgressBar", "TargetGoalAhead"},
    downloader = {"ProgressBarFill"},
    evaluation = {"LifeGraphTint", "ComboGraphTint"},
    chartPreview = {"GraphProgress", "GraphSeekBar"},
    replay = {"ButtonBG"},
}

local PALETTE = {
    main = {
        PrimaryBackground = BASE,
        SecondaryBackground = SURFACE,
        PrimaryText = TEXT,
        SecondaryText = TEXT_DIM,
        IconColor = TEXT,
        Visualizer = TEXT_DIM,
        SelectMusicBackground = BASE,
    },
    musicWheel = {
        HeaderBackground = SURFACE,
        FolderBackground = SURFACE,
        SongBackground = SURFACE,
        ItemDivider = LINE,
        GraphLine = TEXT_DIM,
    },
    generalBox = {
        SliderBackground = BASE,
    },
    chartPreview = {
        Background = BASE,
    },
    downloader = {
        ProgressBarBackground = SURFACE_2,
    },
    options = {
        Arrows = TEXT_DIM,
        KeybindButtonEdge = TEXT_DIM,
        KeybindButtonBackground = SURFACE,
    },
    evaluation = {
        LifeGraphBackground = SURFACE_2,
        ComboGraphBackground = SURFACE,
        MaxComboText = TEXT_DIM,
        NormalComboText = TEXT,
    },
    offsetPlot = {
        Background = BASE,
        Text = TEXT,
    },
    title = {
        PrimaryText = TEXT,
        SecondaryText = TEXT_DIM,
        ProfileBackground = SURFACE,
        Separator = LINE,
        UnderlayBackground = BASE,
        LogoE = TEXT,
    },
    gameplay = {
        FullProgressBarBG = SURFACE_2,
        MiniProgressBarBG = SURFACE_2,
        MiniProgressBarEnd = LINE,
        LaneCover = SURFACE,
        NoteFieldBG = "#000000",
        PrimaryText = TEXT,
        PrimaryBackground = BASE,
        SplashBackground = BASE,
        SplashText = TEXT,
    },
    leaderboard = {
        Background = SURFACE,
        Border = LINE,
    },
    assetSettings = {
        HoveredItem = TEXT,
        SavedItem = TEXT_DIM,
    },
    replay = {
        ButtonBorder = LINE,
    },
}

-- turn the accent list into a lookup
local isAccent = {}
for category, elements in pairs(ACCENT_ELEMENTS) do
    isAccent[category] = {}
    for _, element in ipairs(elements) do
        isAccent[category][element] = true
    end
end

local function validHex(s)
    return type(s) == "string" and (s:match("^#%x%x%x%x%x%x$") or s:match("^#%x%x%x%x%x%x%x%x$")) ~= nil
end

-- the accent as a hex string. Seasonal skins (M3) may override this
-- without changing the player's chosen colour.
function COMP.getAccentHex()
    if COMP.accentOverride ~= nil then return COMP.accentOverride end
    local c = compConfig:get_data().AccentColor
    if validHex(c) then return c end
    return COMP.DEFAULT_ACCENT
end

function COMP.getAccentColor()
    return color(COMP.getAccentHex())
end

function COMP.setAccentHex(hex)
    if not validHex(hex) then return false end
    compConfig:get_data().AccentColor = hex:upper()
    -- a single accent picked the classic way is a solid theme
    local theme = compConfig:get_data().Theme
    if theme then theme.Colors = hex:upper():sub(1, 7) theme.Mode = "solid" theme.Preset = "" end
    compConfig:set_dirty()
    compConfig:save()
    MESSAGEMAN:Broadcast("ColorConfigUpdated")
    MESSAGEMAN:Broadcast("CompThemeChanged")
    return true
end

-- choices offered in Options (plus a custom hex entry)
COMP.ACCENT_CHOICES = {
    {name = "Pink", hex = "#F4B6C8"},
    {name = "Lilac", hex = "#C9B6F4"},
    {name = "Sky", hex = "#A8D4F5"},
    {name = "Mint", hex = "#A8E6C8"},
    {name = "Peach", hex = "#F7C9A4"},
    {name = "Lemon", hex = "#EFE3A0"},
    {name = "Coral", hex = "#F49A9A"},
    {name = "White", hex = "#FFFFFF"},
}

if COLORS ~= nil and COLORS.getColor ~= nil and not COMP.wrappedColors then
    COMP.wrappedColors = true
    local rebirthGetColor = COLORS.getColor
    COLORS.getColor = function(self, category, element)
        if element ~= nil and getColorPreset() == "default" then
            if isAccent[category] ~= nil and isAccent[category][element] then
                return COMP.getAccentColor()
            end
            local cat = PALETTE[category]
            if cat ~= nil and cat[element] ~= nil then
                return color(cat[element])
            end
        end
        return rebirthGetColor(self, category, element)
    end
end
