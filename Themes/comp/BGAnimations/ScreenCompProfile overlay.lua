-- comp: profile card, badges and achievements.
-- Up/Down pick a group, Enter shows/hides its badge on your card, Esc back.

local U, P = COMP.ui, COMP.profile
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT

local list, _, values = P.evaluate()
local groups = {}
for _, g in ipairs(P.GROUPS) do
    local entry = {group = g, tiers = {}}
    for _, a in ipairs(list) do
        if a.group == g then entry.tiers[#entry.tiers + 1] = a end
    end
    groups[#groups + 1] = entry
end

local header, headerH = U.header("Profile", "Up/Down pick   Enter feature badge   F5 stats   Esc back")
local pad = px(28)
local cardH = px(200)
local listY = headerH + pad + cardH + pad
local rowH = px(62)
local visibleRows = math.floor((H - listY - pad) / rowH)
local cursor, top = 1, 1

local unlockedCount = 0
for _, a in ipairs(list) do if a.unlocked then unlockedCount = unlockedCount + 1 end end

local t = Def.ActorFrame {
    Name = "CompProfile",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type == "InputEventType_Release" then return end
            local b = event.button
            local key = event.DeviceInput.button
            if b == "Back" and event.type == "InputEventType_FirstPress" then
                SCREENMAN:GetTopScreen():Cancel()
            elseif b == "MenuUp" or b == "Up" then
                cursor = math.max(1, cursor - 1)
            elseif b == "MenuDown" or b == "Down" then
                cursor = math.min(#groups, cursor + 1)
            elseif b == "Start" and event.type == "InputEventType_FirstPress" then
                P.toggleFeatured(groups[cursor].group.key)
                MESSAGEMAN:Broadcast("CompProfileChanged")
            elseif key == "DeviceButton_F5" and event.type == "InputEventType_FirstPress" then
                COMP.openStats()
                return
            elseif key == "DeviceButton_mousewheel up" then
                cursor = math.max(1, cursor - 1)
            elseif key == "DeviceButton_mousewheel down" then
                cursor = math.min(#groups, cursor + 1)
            else
                return
            end
            if cursor < top then top = cursor end
            if cursor >= top + visibleRows then top = cursor - visibleRows + 1 end
            self:playcommand("Refresh")
        end)
        self:playcommand("Refresh")
    end,
    CompProfileChangedMessageCommand = function(self) self:playcommand("Refresh") end,
}

t[#t + 1] = U.background()
t[#t + 1] = header

-- the card, wide, and a summary next to it
local cardW = W * 0.5
t[#t + 1] = P.cardActor(cardW, cardH, {badges = 5}) .. {
    OnCommand = function(self) self:xy(pad, headerH + pad) end,
}
local sumX = pad * 2 + cardW
local sumW = W - sumX - pad
t[#t + 1] = U.panel(sumX, headerH + pad, sumW, cardH, "Achievements")
t[#t + 1] = U.text {x = sumX + px(18), y = headerH + pad + px(92), zoom = z(64), large = true, color = "accent",
    text = string.format("%d", unlockedCount)}
t[#t + 1] = U.text {x = sumX + px(18), y = headerH + pad + px(150), zoom = z(17), color = U.DIM,
    text = string.format("of %d unlocked   ·   %d badges", #list, #P.badges())}
-- progress ring stand-in: a bar
t[#t + 1] = U.bar(sumX + px(18), headerH + pad + cardH - px(28), sumW - px(36), px(6), "Total", true) .. {
    OnCommand = function(self) self:playcommand("SetBar", {fraction = unlockedCount / math.max(1, #list)}) end,
}

-- group rows
local badgeSize = px(46)
for r = 1, visibleRows do
    local y = listY + (r - 1) * rowH
    local row = Def.ActorFrame {
        Name = "Row" .. r,
        InitCommand = function(self) self:xy(pad, y) end,
        RefreshCommand = function(self)
            local entry = groups[top + r - 1]
            self:visible(entry ~= nil)
            if entry == nil then return end
            local g = entry.group
            local selected = (top + r - 1) == cursor
            self:GetChild("BG"):diffuse(selected and U.alpha(U.accent(), 0.12) or U.SURFACE)
            self:GetChild("Bar"):diffusealpha(selected and 1 or 0)
            self:GetChild("Name"):settext(g.name)
            -- next tier to reach
            local nextA, best
            for _, a in ipairs(entry.tiers) do
                if a.unlocked then best = a elseif nextA == nil then nextA = a end
            end
            local featured = false
            local pick = COMP.getProfileSetting("FeaturedBadges") or ""
            for key in pick:gmatch("[^;]+") do if key == g.key then featured = true end end
            self:GetChild("Feat"):settext(featured and "on card" or "")
            if nextA then
                self:GetChild("Desc"):settext(nextA.desc)
                local value = nextA.value
                local shown = g.key == "hours" and string.format("%.1f", value) or
                    (g.key == "rate" and string.format("%.2fx", value)) or
                    (g.key == "marathon" and string.format("%.1fm", value)) or
                    (g.key == "skill" or g.key == "rating") and string.format("%.2f", value) or
                    P.fmtCount(value)
                self:GetChild("Progress"):settextf("%s / %s", shown, nextA.label)
                local prev = best and best.threshold or 0
                self:GetChild("PBar"):playcommand("SetBar", {fraction = (value - prev) / math.max(1e-9, nextA.threshold - prev)})
            else
                self:GetChild("Desc"):settext("Every tier unlocked")
                self:GetChild("Progress"):settext("done")
                self:GetChild("PBar"):playcommand("SetBar", {fraction = 1, color = U.GOOD})
            end
            for i = 1, 15 do
                self:GetChild("T" .. i):playcommand("SetBadge", {achievement = entry.tiers[i]})
            end
        end,
        U.rect(0, 0, W - pad * 2, rowH - px(6), U.SURFACE, "BG"),
        U.rect(0, 0, px(3), rowH - px(6), U.accent(), "Bar"),
        U.text {name = "Name", x = px(18), y = px(18), zoom = z(20), color = U.TEXT},
        U.text {name = "Desc", x = px(18), y = px(42), zoom = z(14), color = U.DIM, maxwidth = W * 0.22},
        U.text {name = "Feat", x = W * 0.25, y = px(18), zoom = z(13), color = "accent", align = 0},
        U.text {name = "Progress", x = W * 0.25, y = px(42), zoom = z(14), color = U.DIM},
        U.bar(W * 0.25 + px(110), px(38), px(140), px(5), "PBar"),
    }
    for i = 1, 15 do
        row[#row + 1] = P.badgeActor(badgeSize, "T" .. i) .. {
            InitCommand = function(self)
                self:xy(W * 0.25 + px(300) + (i - 0.5) * badgeSize * 1.12, (rowH - px(6)) / 2)
            end,
        }
    end
    t[#t + 1] = row
end

t[#t + 1] = LoadActor("/Themes/Rebirth/BGAnimations/_mouse.lua")
return t
