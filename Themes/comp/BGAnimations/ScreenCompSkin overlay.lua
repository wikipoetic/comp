-- comp skin editor: the look of the notes and receptors, nothing else.
-- Works on comp skins: comp's own ("Default") and editable copies of the
-- noteskins you have installed. A noteskin is only shown as it is until you
-- save a copy of it here; the copy is what you edit (the noteskin itself is
-- never changed). Before a skin is first changed here it is backed up to
-- Save/comp_skin_backups/. Playfield width is per key count and works with
-- any skin.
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
    skin = nil,      -- noteskin shown: a comp skin ("comp <name>") or an installed noteskin
    keys = 4,
    edit = nil,      -- colour being edited: {kind = "lane"|"snap", i = n}
    sources = {},    -- installed noteskins a comp skin can be made from
    sourceIdx = 1,
    backedUp = {},   -- skins backed up since the editor was opened
    pendingApply = false, -- shown, not made your skin until it is changed
    dirtyAt = nil,   -- colours changed, strips not rebuilt yet
    confirmDelete = nil, -- skin waiting for a second Enter to be deleted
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

local function useSkin(skin, preview)
    state.skin = skin
    state.pendingApply = preview and true or false
    if not preview then O.apply(skin) end
    local modes = keyModes()
    if O.keymode(data(), state.keys) == nil then state.keys = modes[1] end
end

-- before the first change to a skin: back it up, and make it your skin if
-- it was only being shown
local function beforeEdit()
    local n = name()
    if n == nil then return end
    if not state.backedUp[n:lower()] then
        state.backedUp[n:lower()] = true
        if not O.backup(n) then SCREENMAN:SystemMessage("Could not back up " .. n) end
    end
    if state.pendingApply then
        state.pendingApply = false
        O.apply(state.skin)
    end
end

-- an installed noteskin (not a comp skin) is being shown: it can't be
-- changed until a copy of it is saved
local function viewingOriginal() return state.skin ~= nil and name() == nil end

local function askName(question, initial, onOK)
    SCREENMAN:AddNewScreenToTop("ScreenTextEntry")
    SCREENMAN:GetTopScreen():Load({
        Question = question,
        MaxInputLength = 48,
        InitialAnswer = initial,
        OnOK = onOK,
        Validate = function() return true, "" end,
        OnCancel = function() end,
    })
end

-- saves an editable copy of installed noteskin skin, under a name you give
local function saveCopyOf(skin)
    if skin == nil then return end
    askName("Name for your copy of " .. skin .. " (it is saved next to your other noteskins)",
        O.freeName(COMP.safeName(skin)), function(answer)
            local made, err = O.fromNoteskin(skin, answer)
            if made then
                useSkin(made)
                SCREENMAN:SystemMessage("Saved a copy: " .. O.nameOfNoteskin(made))
            else
                SCREENMAN:SystemMessage("Not saved: " .. tostring(err))
            end
            state.changed = true
            MESSAGEMAN:Broadcast("CompOskChanged")
        end)
end

local function needCopy()
    SCREENMAN:SystemMessage(state.skin .. " is shown as installed: save a copy of it to edit it")
end

-- the preview draws the skin being edited without making it your skin:
-- only the per-song option levels change, and they go back on leaving
local PREVIEW_LEVELS = {"ModsLevel_Stage", "ModsLevel_Song", "ModsLevel_Current"}
local function previewSkin(skin)
    local ps = GAMESTATE:GetPlayerState()
    for _, lv in ipairs(PREVIEW_LEVELS) do ps:GetPlayerOptions(lv):NoteSkin(skin) end
end

local SKIN_ROWS = 1 -- rows in the skins list (set with the layout below)

local function markDirty() state.dirtyAt = GetTimeSinceStart() end

local KINDS = {
    skin = {
        value = function()
            if viewingOriginal() then return "< " .. state.skin .. " >   (as installed)" end
            local inUse = O.sameSkin(O.currentNoteskin(), state.skin)
            return "< " .. (name() or "-") .. " >" .. (inUse and "" or "   (Enter: use it)")
        end,
        change = function(_, dir)
            local skins = O.installed()
            if #skins > 0 then useSkin(cycle(skins, state.skin, dir)) end
        end,
        activate = function() if state.skin and not viewingOriginal() then useSkin(state.skin) end end,
    },
    source = {
        value = function()
            local sk = state.sources[state.sourceIdx]
            if sk == nil then return "No noteskins found" end
            return "< " .. sk .. " >   (Enter: save a copy to edit)"
        end,
        -- shows the noteskin as it is; nothing is made
        change = function(_, dir)
            local n = #state.sources
            if n == 0 then return end
            state.sourceIdx = (state.sourceIdx - 1 + dir) % n + 1
            useSkin(state.sources[state.sourceIdx], true)
        end,
        activate = function() saveCopyOf(state.sources[state.sourceIdx]) end,
    },
    keys = {
        value = function() return "< " .. state.keys .. "K >" end,
        change = function(_, dir) state.keys = cycle(keyModes(), state.keys, dir) end,
    },
    toggle = {
        value = function(r) return onOff(param(r.param), r.on, r.off) end,
        change = function(r) beforeEdit() O.setParam(name(), r.param, not param(r.param)) end,
    },
    number = {
        value = function(r) return "< " .. pct(param(r.param)) .. " >" end,
        change = function(r, dir)
            beforeEdit()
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
            beforeEdit()
            O.setColorMode(name(), cycle(O.COLOR_MODES, O.colorMode(data()), dir))
            markDirty()
        end,
    },
    lane = {
        color = function(r) return O.laneColor(data(), state.keys, r.i) end,
        value = function(r) return O.laneColor(data(), state.keys, r.i) or "The skin's own" end,
        set = function(r, hex) beforeEdit() O.setLaneColor(name(), state.keys, r.i, hex) end,
    },
    snap = {
        color = function(r) return O.snapColor(data(), r.i) end,
        value = function(r) return O.snapColor(data(), r.i) or "The skin's own" end,
        set = function(r, hex) beforeEdit() O.setSnapColor(name(), r.i, hex) end,
    },
    saveas = {
        value = function() return "Enter: name it" end,
        activate = function()
            if state.dirtyAt then O.rebuild(name()) state.dirtyAt = nil end
            askName("Name for the new skin (it is saved next to your other noteskins)",
                O.freeName(name() .. " edit"), function(answer)
                    local skin, err = O.saveAs(name(), answer)
                    if skin then
                        useSkin(skin)
                        SCREENMAN:SystemMessage("Saved as " .. skin)
                    else
                        SCREENMAN:SystemMessage("Not saved: " .. tostring(err))
                    end
                    state.changed = true
                    MESSAGEMAN:Broadcast("CompOskChanged")
                end)
        end,
    },
    delete = {
        value = function()
            if state.confirmDelete and O.sameSkin(state.confirmDelete, state.skin) then
                return "Enter again to delete " .. name() .. " for good"
            end
            local d = data()
            return d and d.builtin and "comp's own skin can't be deleted" or "Enter: delete " .. name()
        end,
        activate = function()
            if not (state.confirmDelete and O.sameSkin(state.confirmDelete, state.skin)) then
                state.confirmDelete = state.skin
                return
            end
            state.confirmDelete = nil
            local gone = name()
            if state.dirtyAt then state.dirtyAt = nil end
            local ok, err = O.delete(gone)
            if not ok then
                SCREENMAN:SystemMessage("Not deleted: " .. tostring(err))
                return
            end
            useSkin(O.currentNoteskin())
            if not O.load(name() or "") then useSkin(O.installed()[1]) end
            SCREENMAN:SystemMessage("Deleted " .. gone)
            MESSAGEMAN:Broadcast("CompOskChanged")
        end,
    },
    reset = {
        value = function() return "" end,
        activate = function()
            beforeEdit()
            O.resetColors(name())
            state.edit = nil
            markDirty()
        end,
    },
}

local BASE_ROWS = {
    {kind = "skin", label = "Skin"},
    {kind = "source", label = "Edit one of your noteskins"},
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
    out[#out + 1] = {kind = "delete", label = "Delete this skin"}
    return out
end
local MAX_ROWS = #BASE_ROWS + math.max(MAX_KEYS, #O.SNAPS) + 3

local function isColor(r) return r.kind == "lane" or r.kind == "snap" end

local function sameColor(a, b) return a and b and a.kind == b.kind and a.i == b.i end

-- rows that work while an installed noteskin is only shown
local FREE_ROWS = {skin = true, source = true, keys = true, playfield = true}

local function change(r, dir)
    local k = KINDS[r.kind]
    if not k.change then return end
    if name() or FREE_ROWS[r.kind] then k.change(r, dir) elseif viewingOriginal() then needCopy() end
end

local function activate(r)
    if not name() and not FREE_ROWS[r.kind] then
        if viewingOriginal() and r.kind ~= "reset" then needCopy() end
        return
    end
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
        local builtin = O.ensureBuiltin()
        state.sources = O.noteskinsToEdit()
        local cur = O.currentNoteskin()
        local curName = O.nameOfNoteskin(cur)
        state.skin = curName and O.load(curName) and (O.PREFIX .. curName) or builtin or O.installed()[1]
        -- you play with a noteskin that isn't a comp skin: show it as it
        -- is (nothing is made until you save a copy)
        if not curName and cur then
            for i, sk in ipairs(state.sources) do
                if O.sameSkin(sk, cur) then
                    state.sourceIdx = i
                    useSkin(sk, true)
                end
            end
        end
        state.keys = keyModes()[1]
        self:SetUpdateFunction(function()
            if state.dirtyAt and GetTimeSinceStart() - state.dirtyAt > REBUILD_DELAY then
                state.dirtyAt = nil
                if name() then O.rebuild(name()) end
                state.changed = true
                self:playcommand("Refresh")
            end
        end)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type == "InputEventType_Release" then return end
            local rows = visibleRows()
            local b = event.button
            local first = event.type == "InputEventType_FirstPress"
            local nav = {MenuUp = 1, Up = 1, MenuDown = 1, Down = 1, MenuLeft = 1, Left = 1, MenuRight = 1, Right = 1}
            if nav[b] then state.confirmDelete = nil end
            if b == "Back" and first then
                if state.dirtyAt and name() then O.rebuild(name()) end
                SCREENMAN:GetTopScreen():Cancel()
                return
            elseif b == "MenuUp" or b == "Up" then state.row = state.row == 1 and #rows or state.row - 1
            elseif b == "MenuDown" or b == "Down" then state.row = state.row % #rows + 1
            elseif b == "MenuLeft" or b == "Left" then change(rows[state.row], -1) state.changed = true
            elseif b == "MenuRight" or b == "Right" then change(rows[state.row], 1) state.changed = true
            elseif b == "Start" and first then activate(rows[state.row]) state.changed = true
            elseif event.DeviceInput.button == "DeviceButton_left mouse button" and first then
                local hit = false
                for i = 1, #rows do
                    if U.over(self:GetChild("Row" .. i):GetChild("BG")) then
                        state.row = i
                        activate(rows[i])
                        state.changed = true
                        hit = true
                    end
                end
                local list = self:GetChild("Skins")
                for i = 1, SKIN_ROWS do
                    local row = list and list:GetChild("Skin" .. i)
                    if row and row.skin and row:GetVisible() and U.over(row:GetChild("BG")) then
                        useSkin(row.skin)
                        state.changed = true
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
    OffCommand = function() previewSkin(O.currentNoteskin()) end,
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
            v:settext(name() == nil and not FREE_ROWS[r.kind] and "-" or k.value(r))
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

-- every skin comp can edit, the one being edited marked; click one to edit it
local listY = pickY + pickH + pad
local listH = H - listY - pad
local skinRowH = px(24)
SKIN_ROWS = math.max(1, math.floor((listH - px(50)) / skinRowH))
local skinsFrame = Def.ActorFrame {
    Name = "Skins",
    RefreshCommand = function(self)
        local skins = O.installed()
        local cur = nil -- none while an installed noteskin is only shown
        for i, sk in ipairs(skins) do if O.sameSkin(sk, state.skin) then cur = i end end
        local first = math.max(1, math.min((cur or 1) - math.floor(SKIN_ROWS / 2), #skins - SKIN_ROWS + 1))
        self:GetChild("Count"):settext(#skins .. (#skins == 1 and " skin" or " skins"))
        for i = 1, SKIN_ROWS do
            local sk = skins[first + i - 1]
            self:GetChild("Skin" .. i):playcommand("Show", {skin = sk, on = sk ~= nil and first + i - 1 == cur})
        end
    end,
    U.panel(rx, listY, rw, listH, "Skins"),
    U.text {name = "Count", x = rx + rw - px(18), y = listY + px(26), zoom = z(14), color = U.DIM, align = 1},
}
for i = 1, SKIN_ROWS do
    skinsFrame[#skinsFrame + 1] = Def.ActorFrame {
        Name = "Skin" .. i,
        InitCommand = function(self) self:xy(rx + px(12), listY + px(44) + (i - 1) * skinRowH) end,
        ShowCommand = function(self, p)
            self.skin = p.skin
            self:visible(p.skin ~= nil)
            if p.skin == nil then return end
            local d = O.load(O.nameOfNoteskin(p.skin) or "")
            self:GetChild("BG"):diffuse(p.on and U.alpha(U.accent(), 0.14) or U.SURFACE)
            self:GetChild("Name"):settext(O.nameOfNoteskin(p.skin) .. (d and d.builtin and "  (comp's own)" or ""))
                :diffuse(p.on and U.TEXT or U.DIM)
            self:GetChild("Use"):settext(O.sameSkin(O.currentNoteskin(), p.skin) and "in use" or "")
        end,
        U.rect(0, 0, rw - px(24), skinRowH - px(3), U.SURFACE, "BG"),
        U.text {name = "Name", x = px(10), y = (skinRowH - px(3)) / 2, zoom = z(14), color = U.DIM, maxwidth = rw - px(110)},
        U.text {name = "Use", x = rw - px(34), y = (skinRowH - px(3)) / 2, zoom = z(13), color = U.DIM, align = 1},
    }
end
t[#t + 1] = skinsFrame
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
        if d == nil and viewingOriginal() then self:settext(state.skin .. "  (as installed)") return end
        self:settext(d and (d.title .. (d.author ~= "" and ("  by " .. d.author) or "")) or "")
    end,
}

-- the game's own note field, as in gameplay (your scroll direction, speed,
-- receptor size and playfield width), scaled into the panel. It plays a
-- demo pattern like autoplay: taps by snap, then long notes and chords.

-- {beat, lane (1 = leftmost; negative counts from the right), hold beats}
local DEMO = {
    {0, 1}, {1, 2}, {2, -2}, {3, -1},                          -- 4ths
    {4, 1}, {4.5, 2}, {5, -2}, {5.5, -1},                      -- 8ths
    {6, 1}, {6 + 1/3, 2}, {6 + 2/3, -2}, {7, -1},              -- 12ths
    {7.5, 1}, {7.75, 2}, {8, -2}, {8.25, -1},                  -- 16ths
    {9, 1}, {9 + 1/6, 2}, {9 + 2/6, -2}, {9.5, -1},            -- 24ths
    {10, 1}, {10.125, 2}, {10.25, -2}, {10.375, -1},           -- 32nds
    {11, 1, 3}, {11.5, -1}, {12, -2}, {12.5, -1}, {13, -2},    -- a long note under taps
    {14.5, -1, 1.5}, {14.5, 2}, {15, 1}, {15.5, 2},
    {17, 1, 1}, {17, 2, 1}, {17, -2, 1}, {17, -1, 1},          -- long note chord
    {18.5, 1}, {18.5, -1}, {19, 2, 2}, {19.5, -1}, {20, 1}, {20.5, -1},
}
local DEMO_END = 22.5 -- beats, then it starts over
local LEAD = 2.5      -- seconds before the first note reaches the receptors
local PRESS_TIME = 0.08

local demo = {notes = {}, i = 1, t = 0, from = 0, to = 0, held = {}, cols = 4}

local function curSteps()
    local steps = GAMESTATE:GetCurrentSteps()
    if steps then return steps end
    -- nothing chosen yet: the first chart for this key mode (style)
    local st = GAMESTATE:GetCurrentStyle()
    local want = st and st:GetStepsType()
    for _, song in ipairs(SONGMAN:GetAllSongs()) do
        for _, c in ipairs(song:GetChartsOfCurrentGameMode()) do
            if want == nil or c:GetStepsType() == want then
                GAMESTATE:SetCurrentSong(song)
                GAMESTATE:SetCurrentSteps(PLAYER_1, c)
                return c
            end
        end
    end
    return nil
end

-- the demo in song seconds on the chart's timing, so snaps come out right
local function buildDemo(nf, cols)
    local steps = curSteps()
    if steps == nil then return false end
    local td = steps:GetTimingData()
    local b0 = math.ceil(td:GetBeatFromElapsedTime(math.max(10, td:GetElapsedTimeFromBeat(0) + 10)))
    local notes, list = {}, {}
    for _, n in ipairs(DEMO) do
        local col = n[2] < 0 and cols + 1 + n[2] or n[2]
        if col >= 1 and col <= cols then
            local t0 = td:GetElapsedTimeFromBeat(b0 + n[1])
            local len = n[3] and (td:GetElapsedTimeFromBeat(b0 + n[1] + n[3]) - t0) or 0
            notes[#notes + 1] = {t0, col, len}
        end
    end
    table.sort(notes, function(x, y) return x[1] < y[1] end)
    for i, n in ipairs(notes) do list[i] = {n[1], n[2], n[3]} end
    nf:LoadDemoNotes(list)
    demo.notes, demo.cols = notes, cols
    demo.from = td:GetElapsedTimeFromBeat(b0) - LEAD
    demo.to = td:GetElapsedTimeFromBeat(b0 + DEMO_END)
    demo.t, demo.i, demo.held = demo.from, 1, {}
    return true
end

local W1, HELD = "TapNoteScore_W1", "HoldNoteScore_Held"

-- move the song on and hit what reaches the receptors, as autoplay does
local function tickDemo(nf, delta)
    demo.t = demo.t + delta
    if demo.t > demo.to then demo.t, demo.i, demo.held = demo.from, 1, {} end
    nf:SetSongSeconds(demo.t)
    local feedback = param("receptorFeedback") ~= false
    while demo.notes[demo.i] and demo.notes[demo.i][1] <= demo.t do
        local n = demo.notes[demo.i]
        nf:step(n[2], W1)
        nf:did_tap_note(n[2], W1, true)
        demo.held[n[2]] = n[1] + math.max(n[3], PRESS_TIME)
        demo.i = demo.i + 1
    end
    for col, untilT in pairs(demo.held) do
        if demo.t < untilT then
            if feedback then nf:set_pressed(col) end
        else
            demo.held[col] = nil
        end
    end
    ArrowEffects.Update()
end

local function styleCols()
    local st = GAMESTATE:GetCurrentStyle()
    return st and st:ColumnsPerPlayer() or 4
end

local pvTop = pvY + px(44)
local pvFieldH = pvH - px(54)
t[#t + 1] = U.text {name = "PvNote", x = pvX + px(18), y = pvY + pvH - px(16), zoom = z(13), color = U.DIM, align = 0} .. {
    RefreshCommand = function(self)
        local cols = styleCols()
        self:settext(state.keys ~= cols and ("Shown at " .. cols .. "K, the key count you are playing") or "")
    end,
}
t[#t + 1] = Def.ActorFrame {
    Name = "Field",
    InitCommand = function(self)
        -- a gameplay screen, scaled to the panel and clipped to it
        self:xy(pvX + pvW / 2, pvTop + pvFieldH / 2)
    end,
    Def.NoteFieldPreview {
        Name = "NoteField",
        DrawDistanceBeforeTargetsPixels = H,
        InitCommand = function(self)
            self:SetFollowPlayerOptions(false)
            self:SetUpdateFunction(function(nf, delta)
                if demo.ready then tickDemo(nf, delta) end
            end)
        end,
        BeginCommand = function(self) self:queuecommand("Refresh") end,
        RefreshCommand = function(self)
            local cols = styleCols()
            -- placed as in gameplay: player offset, column width and spacing
            local keymode = cols .. "K"
            local pc = playerConfig and playerConfig:get_data()
            local xy = pc and pc.GameplayXYCoordinates and pc.GameplayXYCoordinates[keymode] or {}
            local reverse = GAMESTATE:GetPlayerState():GetCurrentPlayerOptions():UsingReverse()
            local mini = GAMESTATE:GetPlayerState():GetPlayerOptions("ModsLevel_Preferred"):Mini() or 0
            self:xy(xy.NoteFieldX or 0, (xy.NoteFieldY or 0) * (reverse and -1 or 1))
            -- notes appear at the top of the panel, as at the top of the screen
            local recY = THEME:GetMetric("Player", reverse and "ReceptorArrowsYReverse" or "ReceptorArrowsYStandard")
            self:UpdateDrawDistance(THEME:GetMetric("Player", "DrawDistanceAfterTargetsPixels"),
                math.max(0, H / 2 + math.abs(recY + self:GetY()) - O.UNIT / 2))
            self:zoom(1 - mini / 2)
            -- the whole screen height fits the panel; narrow it if wide fields would not fit
            local fieldW = O.UNIT * cols * P.width(cols) * (1 - mini / 2) + O.UNIT
            self:GetParent():zoom(math.min(pvFieldH / H, (pvW - px(20)) / fieldW))
            local sizes = pc and pc.GameplaySizes and pc.GameplaySizes[keymode] or {}
            local cs = self:get_column_actors()
            local half = math.floor(#cs / 2)
            for i, col in ipairs(cs) do
                col:zoomtowidth(P.width(cols)):zoomtoheight(sizes.NoteFieldHeight or 1)
                col:x((i - half - 1) * (sizes.NoteFieldSpacing or 0))
            end
            -- after the draw distance is set: loading uses it
            if state.changed or not demo.ready or demo.cols ~= cols then
                state.changed = false
                if state.skin then previewSkin(state.skin) end
                demo.ready = buildDemo(self, cols)
                self:ReloadNoteSkins()
            end
        end,
    },
}

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
