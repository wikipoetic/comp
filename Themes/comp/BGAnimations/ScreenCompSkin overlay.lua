-- comp skin editor: the look of the notes and receptors, nothing else.
-- Works on comp skins: comp's own ("Default") and osu! skins (.osk)
-- imported here. Playfield width is per key count and works with any skin.
-- Up/Down row, Left/Right change, Enter choose/edit, Esc back; rows and the
-- colour picker can be clicked.

local U, O, P = COMP.ui, COMP.osk, COMP.playfield
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local header, headerH = U.header("Skin editor", "Up/Down row   Left/Right change   Enter choose   click a colour to edit   Esc back")
local pad = px(28)

local MAX_KEYS = 7
local REBUILD_DELAY = 0.25 -- seconds after the last colour change

local state = {
    row = 1,
    skin = nil,      -- noteskin name being edited ("comp <name>")
    keys = 4,
    edit = nil,      -- colour being edited: {kind = "lane"|"snap", i = n}
    found = {},      -- importable skins found on this PC
    importIdx = 1,
    dirtyAt = nil,   -- colours changed, strips not rebuilt yet
}

local function name() return O.nameOfNoteskin(state.skin) end
local function data() return O.load(name() or "") end
local function param(key) return O.param(data(), key) end

local function keyModes()
    local out = {}
    local d = data()
    for _, k in ipairs(O.KEYMODES) do
        if d and d.keys and d.keys[tostring(k)] then out[#out + 1] = k end
    end
    return #out > 0 and out or {4}
end

local function cycle(list, cur, dir)
    local idx = 1
    for i, v in ipairs(list) do
        if v == cur or (type(v) == "string" and O.sameSkin(v, cur)) then idx = i end
    end
    return list[(idx - 1 + dir) % #list + 1]
end

local function pct(v) return string.format("%d%%", math.floor(v * 100 + 0.5)) end
local function onOff(v, on, off) return v and (on or "On") or (off or "Off") end

---------------------------------------------------------------------------
-- rows: each kind says how it shows, changes and activates

local function importChoices()
    local out = {{label = "Choose a file...", pick = true}}
    for _, f in ipairs(state.found) do
        out[#out + 1] = {label = f.name .. "  (" .. f.where .. ")", path = f.path}
    end
    return out
end

local function useSkin(skin)
    state.skin = skin
    O.apply(skin)
    local modes = keyModes()
    if O.keymode(data(), state.keys) == nil then state.keys = modes[1] end
end

local function importSkin()
    local choice = importChoices()[state.importIdx]
    if choice == nil then return end
    local path = choice.path
    if choice.pick then
        path = CompOskPick and CompOskPick()
        if path == nil then return end
    end
    local skin, err = O.import(path)
    if skin then
        useSkin(skin)
        SCREENMAN:SystemMessage("Imported " .. skin)
    else
        SCREENMAN:SystemMessage("Could not import that skin: " .. tostring(err))
    end
end

local function markDirty() state.dirtyAt = GetTimeSinceStart() end

local KINDS = {
    skin = {
        value = function()
            local inUse = O.sameSkin(O.currentNoteskin(), state.skin)
            return "< " .. (name() or "-") .. " >" .. (inUse and "" or "   (Enter: use it)")
        end,
        change = function(_, dir)
            local skins = O.installed()
            if #skins > 0 then useSkin(cycle(skins, state.skin, dir)) end
        end,
        activate = function() if state.skin then useSkin(state.skin) end end,
    },
    import = {
        value = function()
            local c = importChoices()[state.importIdx]
            return "< " .. (c and c.label or "-") .. " >"
        end,
        change = function(_, dir)
            local n = #importChoices()
            state.importIdx = (state.importIdx - 1 + dir) % n + 1
        end,
        activate = importSkin,
    },
    keys = {
        value = function() return "< " .. state.keys .. "K >" end,
        change = function(_, dir) state.keys = cycle(keyModes(), state.keys, dir) end,
    },
    toggle = {
        value = function(r) return onOff(param(r.param), r.on, r.off) end,
        change = function(r) O.setParam(name(), r.param, not param(r.param)) end,
    },
    number = {
        value = function(r) return "< " .. pct(param(r.param)) .. " >" end,
        change = function(r, dir)
            local v = math.floor((param(r.param) + dir * r.step) * 100 + 0.5) / 100
            O.setParam(name(), r.param, math.max(r.min, math.min(r.max, v)))
        end,
    },
    playfield = {
        value = function() return "< " .. pct(P.width(state.keys)) .. " >   (" .. state.keys .. "K, any skin)" end,
        change = function(_, dir) P.setWidth(state.keys, P.width(state.keys) + dir * 0.05) end,
    },
    mode = {
        value = function() return "< " .. O.COLOR_MODE_NAMES[O.colorMode(data())] .. " >" end,
        change = function(_, dir)
            O.setColorMode(name(), cycle(O.COLOR_MODES, O.colorMode(data()), dir))
            markDirty()
        end,
    },
    lane = {
        color = function(r) return O.laneColor(data(), state.keys, r.i) end,
        value = function(r) return O.laneColor(data(), state.keys, r.i) or "The skin's own" end,
        set = function(r, hex) O.setLaneColor(name(), state.keys, r.i, hex) end,
    },
    snap = {
        color = function(r) return O.snapColor(data(), r.i) end,
        value = function(r) return O.snapColor(data(), r.i) or "The skin's own" end,
        set = function(r, hex) O.setSnapColor(name(), r.i, hex) end,
    },
    saveas = {
        value = function() return "Enter: name it" end,
        activate = function()
            if state.dirtyAt then O.rebuild(name()) state.dirtyAt = nil end
            SCREENMAN:AddNewScreenToTop("ScreenTextEntry")
            SCREENMAN:GetTopScreen():Load({
                Question = "Name for the new skin (it is saved next to your other noteskins)",
                MaxInputLength = 48,
                InitialAnswer = name() .. " edit",
                OnOK = function(answer)
                    local skin, err = O.saveAs(name(), answer)
                    if skin then
                        useSkin(skin)
                        SCREENMAN:SystemMessage("Saved as " .. skin)
                    else
                        SCREENMAN:SystemMessage("Not saved: " .. tostring(err))
                    end
                    MESSAGEMAN:Broadcast("CompOskChanged")
                end,
                Validate = function() return true, "" end,
                OnCancel = function() end,
            })
        end,
    },
    reset = {
        value = function() return "" end,
        activate = function()
            O.resetColors(name())
            state.edit = nil
            markDirty()
        end,
    },
}

local BASE_ROWS = {
    {kind = "skin", label = "Skin"},
    {kind = "import", label = "Import an osu! skin"},
    {kind = "keys", label = "Key count"},
    {kind = "toggle", param = "receptorFeedback", label = "Receptor feedback"},
    {kind = "toggle", param = "showKeys", label = "Receptors", on = "Shown", off = "Hidden"},
    {kind = "number", param = "keyScale", label = "Receptor size", step = 0.05, min = 0.3, max = 2},
    {kind = "number", param = "bodyScale", label = "Long note width", step = 0.05, min = 0.5, max = 1},
    {kind = "toggle", param = "explosions", label = "Hit lighting"},
    {kind = "playfield", label = "Playfield width"},
    {kind = "mode", label = "Note colours"},
}

-- the rows shown now (lane rows for "by lane", snap rows for "by snap")
local function visibleRows()
    local out = {}
    for _, r in ipairs(BASE_ROWS) do out[#out + 1] = r end
    if O.colorMode(data()) == "snap" then
        for i, s in ipairs(O.SNAPS) do out[#out + 1] = {kind = "snap", i = i, label = s .. " notes"} end
    else
        for i = 1, state.keys do out[#out + 1] = {kind = "lane", i = i, label = "Lane " .. i} end
    end
    out[#out + 1] = {kind = "reset", label = "Reset colours"}
    out[#out + 1] = {kind = "saveas", label = "Save as a new skin"}
    return out
end
local MAX_ROWS = #BASE_ROWS + math.max(MAX_KEYS, #O.SNAPS) + 2

local function isColor(r) return r.kind == "lane" or r.kind == "snap" end

local function sameColor(a, b) return a and b and a.kind == b.kind and a.i == b.i end

local function change(r, dir)
    local k = KINDS[r.kind]
    if k.change and name() then k.change(r, dir) end
end

local function activate(r)
    if not name() and r.kind ~= "import" then return end
    if isColor(r) then
        state.edit = {kind = r.kind, i = r.i}
        return
    end
    local k = KINDS[r.kind]
    if k.activate then k.activate(r) elseif k.change then k.change(r, 1) end
end

-- the colour row being edited, if it is on screen
local function editedRow()
    if not state.edit then return nil end
    for _, r in ipairs(visibleRows()) do
        if sameColor(r, state.edit) then return r end
    end
    return nil
end

---------------------------------------------------------------------------
-- screen

local t = Def.ActorFrame {
    Name = "CompSkin",
    BeginCommand = function(self)
        state.found = CompOskFind and CompOskFind() or {}
        local builtin = O.ensureBuiltin()
        local cur = O.currentNoteskin()
        local curName = O.nameOfNoteskin(cur)
        state.skin = curName and O.load(curName) and (O.PREFIX .. curName) or builtin or O.installed()[1]
        state.keys = keyModes()[1]
        self:SetUpdateFunction(function()
            if state.dirtyAt and GetTimeSinceStart() - state.dirtyAt > REBUILD_DELAY then
                state.dirtyAt = nil
                if name() then O.rebuild(name()) end
                self:playcommand("Refresh")
            end
        end)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type == "InputEventType_Release" then return end
            local rows = visibleRows()
            local b = event.button
            local first = event.type == "InputEventType_FirstPress"
            if b == "Back" and first then
                if state.dirtyAt and name() then O.rebuild(name()) end
                SCREENMAN:GetTopScreen():Cancel()
                return
            elseif b == "MenuUp" or b == "Up" then state.row = state.row == 1 and #rows or state.row - 1
            elseif b == "MenuDown" or b == "Down" then state.row = state.row % #rows + 1
            elseif b == "MenuLeft" or b == "Left" then change(rows[state.row], -1)
            elseif b == "MenuRight" or b == "Right" then change(rows[state.row], 1)
            elseif b == "Start" and first then activate(rows[state.row])
            elseif event.DeviceInput.button == "DeviceButton_left mouse button" and first then
                local hit = false
                for i = 1, #rows do
                    if U.over(self:GetChild("Row" .. i):GetChild("BG")) then
                        state.row = i
                        activate(rows[i])
                        hit = true
                    end
                end
                if not hit then return end
            else
                return
            end
            state.row = math.min(state.row, #visibleRows())
            self:playcommand("Refresh")
        end)
        self:playcommand("Refresh")
    end,
    CompOskChangedMessageCommand = function(self) self:playcommand("Refresh") end,
}
t[#t + 1] = U.background()
t[#t + 1] = header

-- the list
local listW = W * 0.36
local rowH = math.min(px(50), (H - headerH - pad * 2) / MAX_ROWS)
local valueX = listW * 0.42
for i = 1, MAX_ROWS do
    t[#t + 1] = Def.ActorFrame {
        Name = "Row" .. i,
        InitCommand = function(self) self:xy(pad, headerH + pad + (i - 1) * rowH) end,
        RefreshCommand = function(self)
            local r = visibleRows()[i]
            self:visible(r ~= nil)
            if r == nil then return end
            local sel = state.row == i
            local editing = sameColor(r, state.edit)
            self:GetChild("BG"):diffuse(sel and U.alpha(U.accent(), 0.14) or U.SURFACE)
            self:GetChild("Mark"):diffusealpha(sel and 1 or 0)
            local label = r.label .. (editing and "  (editing)" or "")
            self:GetChild("Label"):settext(label):diffuse((sel or editing) and U.TEXT or U.DIM)
            local k = KINDS[r.kind]
            local hex = k.color and k.color(r)
            local sw = self:GetChild("Swatch")
            sw:visible(k.color ~= nil):diffuse(color(hex or "#FFFFFF")):diffusealpha(hex and 1 or 0.12)
            local v = self:GetChild("Value")
            v:x(valueX + (k.color and px(40) or 0))
            v:settext(name() == nil and r.kind ~= "import" and "-" or k.value(r))
        end,
        U.rect(0, 0, listW, rowH - px(5), U.SURFACE, "BG"),
        U.rect(0, 0, px(3), rowH - px(5), "accent", "Mark"),
        U.text {name = "Label", x = px(18), y = (rowH - px(5)) / 2, zoom = z(16), color = U.DIM, maxwidth = valueX - px(24)},
        U.rect(valueX, px(9), px(26), rowH - px(23), U.TEXT, "Swatch"),
        U.text {name = "Value", x = valueX, y = (rowH - px(5)) / 2, zoom = z(16), color = U.TEXT, maxwidth = listW - valueX - px(56)},
    }
end

-- the middle: preview (full height); the right: colour picker
local pvX = pad * 2 + listW
local pvY = headerH + pad
local pvW = (W - pvX - pad * 2) * 0.5
local pvH = H - pvY - pad
local rx = pvX + pvW + pad
local rw = W - rx - pad
local box = math.min(px(300), rw - px(260))
local pickY = pvY
local pickH = box + px(300)

t[#t + 1] = U.panel(rx, pickY, rw, pickH, "Colour")
t[#t + 1] = U.text {
    name = "PickHint", x = rx + px(24), y = pickY + px(80), zoom = z(17), color = U.DIM,
    text = "Choose a lane (or, with Note colours By snap, a snap) to paint it. Lanes you leave alone keep the skin's own colours; painting keeps the skin's shading.",
    init = function(self) self:wrapwidthpixels((rw - px(48)) / z(17)) end,
} .. {
    RefreshCommand = function(self) self:visible(editedRow() == nil) end,
}
t[#t + 1] = U.text {name = "EditName", x = rx + rw - px(18), y = pickY + px(26), zoom = z(14), color = U.DIM, align = 1} .. {
    RefreshCommand = function(self)
        local r = editedRow()
        self:settext(r and r.label or "")
    end,
}
t[#t + 1] = Def.ActorFrame {
    RefreshCommand = function(self) self:visible(editedRow() ~= nil) end,
    U.colorPicker {
        x = rx + px(24), y = pickY + px(54), box = box, emptyText = "The skin's own",
        get = function()
            local r = editedRow()
            return r and KINDS[r.kind].color(r)
        end,
        set = function(hex)
            local r = editedRow()
            if r == nil then return end
            KINDS[r.kind].set(r, hex)
            markDirty()
        end,
    },
    UIElements.TextButton(1, 1, "Common Normal") .. {
        InitCommand = function(self)
            self:xy(rx + px(24) + box + px(72) + px(70), pickY + px(54) + px(232))
            self:GetChild("Text"):zoom(z(15)):settext("Use the skin's own"):diffuse(U.DIM)
            self:GetChild("BG"):zoomto(px(140), px(32)):diffuse(U.SURFACE2)
        end,
        ClickCommand = function(self, p)
            if p.update ~= "OnMouseDown" then return end
            local r = editedRow()
            if r == nil then return end
            KINDS[r.kind].set(r, r.kind == "snap" and "" or nil)
            markDirty()
        end,
    },
}

-- preview: the playfield as it will look (falling notes, receptors at the
-- bottom), lanes pressed one after another to show the feedback
t[#t + 1] = U.panel(pvX, pvY, pvW, pvH, "Preview")
t[#t + 1] = U.text {name = "PvInfo", x = pvX + pvW - px(18), y = pvY + px(26), zoom = z(14), color = U.DIM, align = 1} .. {
    RefreshCommand = function(self)
        local d = data()
        self:settext(d and (d.title .. (d.author ~= "" and ("  by " .. d.author) or "")) or "")
    end,
}

local NOTE_FRAMES = {0, 1, 3, 5} -- 4th, 8th, 16th, 32nd, bottom to top
local NOTE_GAP = 80
local HOLD_LEN = 100
local FIELD_TOP = HOLD_LEN + NOTE_GAP * (#NOTE_FRAMES + 1) + 40 -- above the hit line
local FIELD_BOTTOM = 200 -- below it (receptor pictures)
local fieldH = FIELD_TOP + FIELD_BOTTOM
local pressed = {lane = 0, t = 0}

local function lanePreview(col)
    local look
    local lane = Def.ActorFrame {
        Name = "Lane" .. col,
        PvLoadCommand = function(self, p)
            look = p.looks[col]
            self:visible(look ~= nil)
            if look == nil then return end
            self:x(p.xs[col]):zoomx(p.width)
            self:GetChild("Key"):playcommand("Pv")
            self:GetChild("KeyDown"):playcommand("Pv")
            self:GetChild("Hint"):playcommand("Pv")
            self:GetChild("Light"):playcommand("Pv")
            for n = 1, #NOTE_FRAMES do self:GetChild("Note" .. n):playcommand("Pv") end
            self:GetChild("Body"):playcommand("Pv")
            self:GetChild("Head"):playcommand("Pv")
            self:playcommand("PvPress", {on = false})
        end,
        PvPressCommand = function(self, p)
            if look == nil then return end
            local fb = look.showKeys and look.feedback and look.keyDown ~= nil
            self:GetChild("Key"):visible(look.showKeys and look.key ~= nil and not (p.on and fb))
            self:GetChild("KeyDown"):visible(p.on and fb)
            if p.on and look.explosions and look.lightN then
                local l = self:GetChild("Light")
                l:finishtweening():diffusealpha(1):zoom(look.lightN.zoom * 1.05):decelerate(0.22):diffusealpha(0):zoom(look.lightN.zoom)
            end
        end,
    }
    local function keyPic(nm, pick)
        lane[#lane + 1] = Def.Sprite {
            Name = nm,
            PvCommand = function(self)
                local path = pick(look)
                self:visible(path ~= nil)
                if path then
                    self:Load(path):valign(look.keyV):zoomx(look.keyZoom):zoomy(look.keyZoom):y(look.keyY)
                end
            end,
        }
    end
    keyPic("Key", function(l) return l.key end)
    keyPic("KeyDown", function(l) return l.keyDown end)
    lane[#lane + 1] = Def.Sprite {
        Name = "Hint",
        PvCommand = function(self)
            self:visible(look.showKeys and look.hint ~= nil)
            if look.hint then self:Load(look.hint) end
        end,
    }
    for n, frame in ipairs(NOTE_FRAMES) do
        lane[#lane + 1] = Def.Sprite {
            Name = "Note" .. n,
            PvCommand = function(self)
                O.showOn(self, look.note, frame)
                self:valign(look.noteV):zoom(look.noteZoom):y(-n * NOTE_GAP + 20 - 35 * ((col - 1) % 2))
            end,
        }
    end
    -- a long note above the taps: body, then its head
    local headY = -(#NOTE_FRAMES + 1) * NOTE_GAP + 20 - 35 * ((col - 1) % 2)
    lane[#lane + 1] = Def.Sprite {
        Name = "Body",
        PvCommand = function(self)
            local b = look.body
            self:visible(b ~= nil)
            if b then self:Load(b.path):valign(1):zoomto(O.UNIT * look.bodyScale, HOLD_LEN):y(headY) end
        end,
    }
    lane[#lane + 1] = Def.Sprite {
        Name = "Head",
        PvCommand = function(self)
            O.showOn(self, look.head, 0)
            self:valign(look.noteV):zoom(look.noteZoom):y(headY)
        end,
    }
    lane[#lane + 1] = Def.Sprite {
        Name = "Light",
        PvCommand = function(self)
            self:visible(look.lightN ~= nil)
            if look.lightN then self:Load(look.lightN.path):blend("BlendMode_Add"):zoom(look.lightN.zoom):diffusealpha(0) end
        end,
    }
    return lane
end

local field = Def.ActorFrame {
    Name = "Field",
    InitCommand = function(self)
        self:SetUpdateFunction(function(s, delta)
            pressed.t = pressed.t + delta
            if pressed.t < 0.32 then return end
            pressed.t = 0
            local keys = state.keys
            if pressed.lane > 0 then s:GetChild("Lane" .. pressed.lane):playcommand("PvPress", {on = false}) end
            pressed.lane = pressed.lane % keys + 1
            s:GetChild("Lane" .. pressed.lane):playcommand("PvPress", {on = true})
        end)
    end,
    RefreshCommand = function(self)
        local d, nm = data(), name()
        local keys = state.keys
        local width = P.width(keys)
        local looks, xs = {}, {}
        for c = 1, keys do
            looks[c] = d and O.look(nm, d, keys, c, true) or nil
            xs[c] = (c - (keys + 1) / 2) * O.UNIT * width
        end
        local zoom = math.min(U.S * 1.5, (pvH - px(80)) / fieldH, (pvW - px(40)) / (O.UNIT * (keys * width + 1)))
        self:xy(pvX + pvW / 2, pvY + px(60) + FIELD_TOP * zoom):zoom(zoom)
        pressed.lane = 0
        self:playcommand("PvLoad", {looks = looks, xs = xs, width = width})
    end,
}
for c = 1, MAX_KEYS do field[#field + 1] = lanePreview(c) end
t[#t + 1] = field

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
