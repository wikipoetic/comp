-- comp theme editor: presets, up to four colours with a colour picker,
-- how they move, and a live preview.
-- Up/Down row, Left/Right change, Enter edit, Esc back. Click the colour
-- box and the saturation bar to pick.

local U, T = COMP.ui, COMP.theme
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local header, headerH = U.header("Theme", "Up/Down row   Left/Right change   Enter edit   click the box to pick   Esc back")
local pad = px(28)

local state = {row = 1, slot = 1}
local function hexes() return T.hexes() end

-- rows
local rows = {
    {kind = "preset", label = "Preset"},
    {kind = "mode", label = "Style"},
    {kind = "speed", label = "Speed"},
}
for i = 1, 4 do rows[#rows + 1] = {kind = "color", slot = i, label = "Colour " .. i} end
rows[#rows + 1] = {kind = "add", label = "Add a colour"}
rows[#rows + 1] = {kind = "remove", label = "Remove the last colour"}

local function presetIndex()
    for i, p in ipairs(T.PRESETS) do if p.name == T.presetName() then return i end end
    return 0
end

local function value(r)
    local hx = hexes()
    if r.kind == "preset" then
        local i = presetIndex()
        return "< " .. (i > 0 and T.PRESETS[i].name or "Custom") .. " >"
    elseif r.kind == "mode" then return "< " .. T.MODE_NAMES[T.mode()] .. " >"
    elseif r.kind == "speed" then return string.format("< %.1fx >", T.speed())
    elseif r.kind == "color" then return hx[r.slot] or "-"
    end
    return ""
end

local function setSlot(slot, hex)
    local hx = hexes()
    hx[slot] = hex
    T.setColors(hx)
end

local function change(r, dir)
    if r.kind == "preset" then
        local i = presetIndex() + dir
        if i < 1 then i = #T.PRESETS elseif i > #T.PRESETS then i = 1 end
        T.apply(T.PRESETS[i])
    elseif r.kind == "mode" then
        local idx = 1
        for i, m in ipairs(T.MODES) do if m == T.mode() then idx = i end end
        idx = (idx - 1 + dir) % #T.MODES + 1
        T.setMode(T.MODES[idx])
    elseif r.kind == "speed" then
        T.setSpeed(math.floor((T.speed() + dir * 0.1) * 10 + 0.5) / 10)
    end
end

local function activate(r)
    local hx = hexes()
    if r.kind == "color" then
        if hx[r.slot] then
            state.slot = r.slot
        else
            hx[#hx + 1] = hx[#hx]
            T.setColors(hx)
            state.slot = #hx
        end
    elseif r.kind == "add" then
        if #hx < 4 then hx[#hx + 1] = hx[#hx] T.setColors(hx) state.slot = #hx end
    elseif r.kind == "remove" then
        if #hx > 1 then hx[#hx] = nil T.setColors(hx) state.slot = math.min(state.slot, #hx) end
    else
        change(r, 1)
    end
end

local t = Def.ActorFrame {
    Name = "CompTheme",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type == "InputEventType_Release" then return end
            local b = event.button
            if b == "Back" and event.type == "InputEventType_FirstPress" then
                SCREENMAN:GetTopScreen():Cancel()
                return
            elseif b == "MenuUp" or b == "Up" then state.row = state.row == 1 and #rows or state.row - 1
            elseif b == "MenuDown" or b == "Down" then state.row = state.row % #rows + 1
            elseif b == "MenuLeft" or b == "Left" then change(rows[state.row], -1)
            elseif b == "MenuRight" or b == "Right" then change(rows[state.row], 1)
            elseif b == "Start" and event.type == "InputEventType_FirstPress" then activate(rows[state.row])
            elseif event.DeviceInput.button == "DeviceButton_left mouse button" and event.type == "InputEventType_FirstPress" then
                for i = 1, #rows do
                    if isOver(self:GetChild("Row" .. i):GetChild("BG")) then state.row = i activate(rows[i]) end
                end
            else
                return
            end
            self:playcommand("Refresh")
        end)
        self:playcommand("Refresh")
    end,
    CompThemeChangedMessageCommand = function(self) self:playcommand("Refresh") end,
}
t[#t + 1] = U.background()
t[#t + 1] = header

-- the list
local listW = W * 0.4
local rowH = px(56)
for i, r in ipairs(rows) do
    t[#t + 1] = Def.ActorFrame {
        Name = "Row" .. i,
        InitCommand = function(self) self:xy(pad, headerH + pad + (i - 1) * rowH) end,
        RefreshCommand = function(self)
            local sel = state.row == i
            local hx = hexes()
            self:GetChild("BG"):diffuse(sel and U.alpha(U.accent(), 0.14) or U.SURFACE)
            self:GetChild("Mark"):diffusealpha(sel and 1 or 0)
            self:GetChild("Value"):settext(value(r))
            local sw = self:GetChild("Swatch")
            if r.kind == "color" and hx[r.slot] then
                sw:visible(true):diffuse(color(hx[r.slot]))
                self:GetChild("Label"):diffuse(state.slot == r.slot and U.TEXT or U.DIM)
                self:GetChild("Label"):settext(r.label .. (state.slot == r.slot and "  (editing)" or ""))
            else
                sw:visible(false)
                self:GetChild("Label"):diffuse(sel and U.TEXT or U.DIM):settext(r.label)
            end
            self:visible(not (r.kind == "color" and hx[r.slot] == nil))
        end,
        U.rect(0, 0, listW, rowH - px(6), U.SURFACE, "BG"),
        U.rect(0, 0, px(3), rowH - px(6), "accent", "Mark"),
        U.text {name = "Label", x = px(18), y = (rowH - px(6)) / 2, zoom = z(17), color = U.DIM},
        U.rect(listW * 0.46, px(12), px(26), rowH - px(30), U.TEXT, "Swatch"),
        U.text {name = "Value", x = listW * 0.46 + px(40), y = (rowH - px(6)) / 2, zoom = z(17), color = U.TEXT},
    }
end

-- the picker
local px0 = pad * 2 + listW
local box = math.min(px(420), H - headerH - px(330))
local pickY = headerH + pad + px(40)
t[#t + 1] = U.panel(px0, headerH + pad, W - px0 - pad, box + px(70), "Colour picker")
local picker = U.colorPicker {
    x = px0 + px(24), y = pickY, box = box,
    get = function() return hexes()[state.slot] end,
    set = function(hex) setSlot(state.slot, hex) end,
}
t[#t + 1] = picker

-- live preview: what comp's accents look like with this theme
local pvY = headerH + pad + box + px(90)
local pvW = W - px0 - pad
local pvH = H - pvY - pad
t[#t + 1] = U.panel(px0, pvY, pvW, pvH, "Preview")
t[#t + 1] = U.rect(px0 + px(24), pvY + px(56), pvW - px(48), px(10), "accent")
t[#t + 1] = U.text {x = px0 + px(24), y = pvY + px(110), zoom = z(44), large = true, color = "accent", text = "comp  9th dan  25.16"}
for i = 1, 3 do
    t[#t + 1] = U.bar(px0 + px(24), pvY + px(150) + (i - 1) * px(26), (pvW - px(48)) * (1 - i * 0.18), px(6), "P" .. i, true) .. {
        OnCommand = function(self) self:playcommand("SetBar", {fraction = 1}) end,
    }
end

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
