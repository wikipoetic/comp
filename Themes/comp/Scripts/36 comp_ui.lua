-- comp UI kit: the pieces every comp screen is built from, so they read
-- as one game. Matte black, one accent, panels with a short accent tab
-- and small spaced-out labels, big numbers.

COMP.ui = {}
local U = COMP.ui

U.BASE = color("#0b0b0c")
U.SURFACE = color("#141416")
U.SURFACE2 = color("#1c1c1f")
U.LINE = color("#26262b")
U.TEXT = color("#ececef")
U.DIM = color("#8d8d96")
U.FAINT = color("#55555c")
U.GOOD = color("#9be3a6")
U.BAD = color("#f39a9a")

function U.accent() return COMP.getAccentColor() end

-- sizes are given in pixels of a 1080p screen
U.S = SCREEN_HEIGHT / 1080
function U.px(v) return v * U.S end
-- text zoom for a font size in 1080p pixels (both fonts are 24px)
function U.z(size) return size * U.S / 24 end
function U.alpha(c, a) return {c[1], c[2], c[3], a} end

-- "SECTION" -> "S E C T I O N"-ish spacing for small labels
function U.spaced(s)
    -- whole UTF-8 characters, so "·" survives
    return (s:upper():gsub("([%z\1-\127\194-\244][\128-\191]*)", "%1 "):gsub(" $", ""))
end

-- text with the usual setup; o = {x, y, zoom, color, align (0..1), valign,
-- maxwidth, text, name, large}
function U.text(o)
    return LoadFont(o.large and "Common Large" or "Common Normal") .. {
        Name = o.name,
        InitCommand = function(self)
            self:halign(o.align or 0):valign(o.valign or 0.5):xy(o.x or 0, o.y or 0):zoom(o.zoom or 0.5)
            if o.color == "accent" then U.paint(self, "text") else self:diffuse(o.color or U.TEXT) end
            if o.maxwidth then self:maxwidth(o.maxwidth / (o.zoom or 0.5)) end
            if o.text then self:settext(o.text) end
            if o.init then o.init(self) end
        end,
    }
end

function U.rect(x, y, w, h, c, name)
    return Def.Quad {
        Name = name,
        InitCommand = function(self)
            self:halign(0):valign(0):xy(x, y):zoomto(w, h)
            if c == "accent" then U.paint(self, "fill") else self:diffuse(c) end
        end,
    }
end

-- a panel: surface, an accent tab at the top left and a spaced label
function U.panel(x, y, w, h, label, name)
    local scale = SCREEN_HEIGHT / 1080
    local f = Def.ActorFrame {
        Name = name,
        InitCommand = function(self) self:xy(x, y) end,
        U.rect(0, 0, w, h, U.SURFACE),
        Def.Quad {
            InitCommand = function(self)
                self:halign(0):valign(0):zoomto(math.min(48 * scale, w * 0.2), 3 * scale)
                U.paint(self, "fill")
            end,
        },
    }
    if label then
        f[#f + 1] = U.text {x = 18 * scale, y = 26 * scale, zoom = U.z(14), color = U.DIM, text = U.spaced(label)}
    end
    return f
end

-- the top bar of a comp screen: wordmark, title, key hints on the right
function U.header(title, hints)
    local s = SCREEN_HEIGHT / 1080
    local h = 92 * s
    return Def.ActorFrame {
        Name = "CompHeader",
        U.rect(0, 0, SCREEN_WIDTH, h, U.SURFACE),
        U.rect(0, h - 2, SCREEN_WIDTH, 2, "accent"),
        Def.Sprite {
            Texture = THEME:GetPathG("", "comp logo"),
            InitCommand = function(self) self:halign(0):valign(0.5):xy(28 * s, h / 2):zoomto(46 * s, 46 * s) end,
        },
        U.text {x = 88 * s, y = h / 2, zoom = U.z(32), color = U.TEXT, text = title},
        LoadFont("Common Normal") .. {
            InitCommand = function(self)
                self:halign(1):valign(0.5):xy(SCREEN_WIDTH - 28 * s, h / 2):zoom(U.z(15)):diffuse(U.DIM)
                self:settext(hints or "")
            end,
        },
    }, h
end

-- screen background: base colour and the skin's snow
function U.background()
    return Def.ActorFrame {
        U.painter(),
        U.rect(0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, U.BASE),
        COMP.snowLayer and COMP.snowLayer() or Def.Actor {},
    }
end

-- a horizontal bar with a value: fraction 0..1
-- accent = true: the fill follows the theme (unless SetBar gives a colour)
function U.bar(x, y, w, h, name, accent)
    return Def.ActorFrame {
        Name = name,
        InitCommand = function(self) self:xy(x, y) end,
        SetBarCommand = function(self, p)
            local fill = self:GetChild("Fill")
            fill:finishtweening():zoomto(math.max(0, math.min(1, p.fraction or 0)) * w, h)
            if p.color then fill:diffuse(p.color) end
            if self.painter then self:GetParent():playcommand("CompPaintAll") end
        end,
        U.rect(0, 0, w, h, U.SURFACE2, "Track"),
        Def.Quad {
            Name = "Fill",
            InitCommand = function(self)
                self:halign(0):valign(0):zoomto(0, h)
                if accent then U.paint(self, "fill") else self:diffuse(U.accent()) end
            end,
        },
    }
end

-- clicking: true when the mouse is over an actor (Rebirth's helper)
function U.over(actor)
    return isOver ~= nil and isOver(actor)
end
