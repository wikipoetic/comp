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

-- a radar web: one axis per label, the first pointing up, clockwise.
-- o = {name, r = radius, labels = {...}, rings = 4, zoom = label text zoom}
-- SetRadar {values = {...}, max = n, weakest = index (drawn in U.BAD)}
-- Values are drawn as a fraction of max (default: the biggest value * 1.1).
function U.radar(o)
    local n = #o.labels
    local r = o.r
    local rings = o.rings or 4
    local lz = o.zoom or U.z(13)
    local line = math.max(1, U.px(1.5))

    local function at(i, f)
        local a = -math.pi / 2 + (i - 1) * 2 * math.pi / n
        return math.cos(a) * r * f, math.sin(a) * r * f
    end
    -- a line as a thin quad, so width works everywhere
    local function seg(v, x1, y1, x2, y2, w, c)
        local dx, dy = x2 - x1, y2 - y1
        local len = math.sqrt(dx * dx + dy * dy)
        if len == 0 then return end
        local nx, ny = -dy / len * w / 2, dx / len * w / 2
        v[#v + 1] = {{x1 + nx, y1 + ny, 0}, c}
        v[#v + 1] = {{x2 + nx, y2 + ny, 0}, c}
        v[#v + 1] = {{x2 - nx, y2 - ny, 0}, c}
        v[#v + 1] = {{x1 - nx, y1 - ny, 0}, c}
    end

    local grid = {}
    for k = 1, rings do
        local f = k / rings
        for i = 1, n do
            local x1, y1 = at(i, f)
            local x2, y2 = at(i % n + 1, f)
            seg(grid, x1, y1, x2, y2, line, U.alpha(U.LINE, k == rings and 1 or 0.7))
        end
    end
    for i = 1, n do
        local x, y = at(i, 1)
        seg(grid, 0, 0, x, y, line, U.alpha(U.LINE, 0.7))
    end

    local f = Def.ActorFrame {
        Name = o.name,
        InitCommand = o.init,
        SetRadarCommand = function(self, p)
            local values = p.values or {}
            local max = p.max
            if max == nil then
                max = 0
                for i = 1, n do max = math.max(max, values[i] or 0) end
                max = max * 1.1
            end
            max = math.max(max, 1e-9)
            local acc = U.accent()
            local fill = {{{0, 0, 0}, U.alpha(acc, 0.28)}}
            local edge, dots = {}, {}
            local d = U.px(3)
            for i = 1, n + 1 do
                local k = (i - 1) % n + 1
                local x, y = at(k, math.max(0, math.min(1, (values[k] or 0) / max)))
                fill[#fill + 1] = {{x, y, 0}, U.alpha(acc, 0.28)}
                if i <= n then
                    local nx, ny = at(k % n + 1, math.max(0, math.min(1, (values[k % n + 1] or 0) / max)))
                    seg(edge, x, y, nx, ny, line * 1.5, acc)
                    local c = (p.weakest == k) and U.BAD or acc
                    dots[#dots + 1] = {{x - d, y - d, 0}, c}
                    dots[#dots + 1] = {{x + d, y - d, 0}, c}
                    dots[#dots + 1] = {{x + d, y + d, 0}, c}
                    dots[#dots + 1] = {{x - d, y + d, 0}, c}
                end
            end
            self:GetChild("Fill"):SetVertices(fill)
            self:GetChild("Edge"):SetVertices(edge)
            self:GetChild("Dots"):SetVertices(dots)
            for i = 1, n do
                local lab = self:GetChild("L" .. i)
                lab:GetChild("Value"):settext(values[i] and string.format("%.2f", values[i]) or "-")
                lab:GetChild("Name"):diffuse(p.weakest == i and U.BAD or U.DIM)
            end
        end,
        Def.ActorMultiVertex {
            InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_Quads"} self:SetVertices(grid) end,
        },
        Def.ActorMultiVertex {Name = "Fill", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_Fan"} end},
        Def.ActorMultiVertex {Name = "Edge", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_Quads"} end},
        Def.ActorMultiVertex {Name = "Dots", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_Quads"} end},
    }
    -- labels just outside the web, aligned away from the centre
    for i, label in ipairs(o.labels) do
        local x, y = at(i, 1)
        local cx, cy = math.cos(-math.pi / 2 + (i - 1) * 2 * math.pi / n), math.sin(-math.pi / 2 + (i - 1) * 2 * math.pi / n)
        local gap = U.px(10)
        local ax = math.abs(cx) < 0.3 and 0.5 or (cx > 0 and 0 or 1)
        local lh = lz * 24 * 1.05
        -- above the top point, below the bottom one, centred beside the others
        local oy = math.abs(cy) < 0.3 and -lh / 2 or (cy < 0 and -lh * 2 or 0)
        f[#f + 1] = Def.ActorFrame {
            Name = "L" .. i,
            InitCommand = function(self) self:xy(x + cx * gap, y + cy * gap + oy) end,
            U.text {name = "Name", x = 0, y = lh * 0.5, zoom = lz, color = U.DIM, align = ax, text = label},
            U.text {name = "Value", x = 0, y = lh * 1.5, zoom = lz, color = U.TEXT, align = ax},
        }
    end
    return f
end

-- a colour picker: hue/brightness box, saturation bar, the colour and its
-- hex (with a button to type one). o = {x, y, box (size), get = function()
-- -> "#RRGGBB" or nil, set = function(hex)}. Redraws on "Refresh".
function U.colorPicker(o)
    local px, z, box = U.px, U.z, o.box
    local hue, sat, val = 0, 0, 0
    local function read()
        local hx = o.get()
        if hx then hue, sat, val = colorToHSVNums(color(hx)) end
    end
    local function write()
        o.set("#" .. ColorToHex(HSV(hue, 1 - sat, 1 - val)):sub(1, 6):upper())
    end
    local function picking(p) return p.event == "DeviceButton_left mouse button" end
    return Def.ActorFrame {
        Name = o.name or "Picker",
        InitCommand = function(self) self:xy(o.x, o.y) end,
        RefreshCommand = function(self)
            read()
            self:GetChild("Dot"):xy(box * hue / 360, box * val)
            self:GetChild("SatOverlay"):diffusealpha(sat)
            self:GetChild("SatDot"):y(box * sat)
            local hx = o.get()
            self:GetChild("Current"):diffuse(color(hx or "#FFFFFF")):diffusealpha(hx and 1 or 0.15)
            self:GetChild("Hex"):settext(hx or (o.emptyText or "-"))
        end,
        Def.Sprite {
            Texture = THEME:GetPathG("", "color_hsv"),
            InitCommand = function(self) self:halign(0):valign(0):zoomto(box, box) end,
        },
        Def.Sprite {
            Name = "SatOverlay",
            Texture = THEME:GetPathG("", "color_sat_overlay"),
            InitCommand = function(self) self:halign(0):valign(0):zoomto(box, box) end,
        },
        UIElements.QuadButton(1) .. {
            InitCommand = function(self) self:halign(0):valign(0):zoomto(box, box):diffusealpha(0) end,
            MouseDownCommand = function(self, p) self:playcommand("Pick", p) end,
            MouseDragCommand = function(self, p) self:playcommand("Pick", p) end,
            PickCommand = function(self, p)
                if not picking(p) then return end
                read()
                hue = math.max(0, math.min(359.99, 359.99 * p.MouseX / box))
                val = math.max(0, math.min(1, p.MouseY / box))
                write()
            end,
        },
        Def.Quad {Name = "Dot", InitCommand = function(self) self:zoomto(px(12), px(12)):diffuse(color("#ffffff")) end},
        Def.Quad {
            InitCommand = function(self)
                self:halign(0):valign(0):x(box + px(20)):zoomto(px(28), box)
                self:diffusetopedge(color("#ffffff")):diffusebottomedge(color("#808080"))
            end,
        },
        UIElements.QuadButton(1) .. {
            InitCommand = function(self) self:halign(0):valign(0):x(box + px(20)):zoomto(px(28), box):diffusealpha(0) end,
            MouseDownCommand = function(self, p) self:playcommand("Sat", p) end,
            MouseDragCommand = function(self, p) self:playcommand("Sat", p) end,
            SatCommand = function(self, p)
                if not picking(p) then return end
                read()
                sat = math.max(0, math.min(1, p.MouseY / box))
                write()
            end,
        },
        Def.Quad {Name = "SatDot", InitCommand = function(self) self:halign(0):x(box + px(16)):zoomto(px(36), px(4)):diffuse(color("#ffffff")) end},
        Def.Quad {Name = "Current", InitCommand = function(self) self:halign(0):valign(0):xy(box + px(72), 0):zoomto(px(120), px(120)) end},
        U.text {name = "Hex", x = box + px(72), y = px(142), zoom = z(20), color = U.TEXT},
        UIElements.TextButton(1, 1, "Common Normal") .. {
            InitCommand = function(self)
                self:xy(box + px(72) + px(60), px(186))
                self:GetChild("Text"):zoom(z(15)):settext("Type a hex code"):diffuse(U.DIM)
                self:GetChild("BG"):zoomto(px(120), px(32)):diffuse(U.SURFACE2)
            end,
            ClickCommand = function(self, p)
                if p.update ~= "OnMouseDown" then return end
                SCREENMAN:AddNewScreenToTop("ScreenTextEntry")
                SCREENMAN:GetTopScreen():Load({
                    Question = "Colour as a hex code (#RRGGBB)",
                    MaxInputLength = 7,
                    InitialAnswer = o.get() or "#",
                    OnOK = function(answer)
                        local hx = answer:match("^#?(%x%x%x%x%x%x)$")
                        if hx then o.set("#" .. hx:upper()) end
                    end,
                    Validate = function() return true, "" end,
                    OnCancel = function() end,
                })
            end,
        },
    }
end
