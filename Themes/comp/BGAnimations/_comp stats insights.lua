-- comp stats, page 2: top plays per category on the left, tips on where to
-- improve on the right. Left/Right (or a click) picks the category; a tip's
-- "Find charts" goes back to song select with a dan search for it.

local U, S, D, I = COMP.ui, COMP.stats, COMP.dans, COMP.insights
local DS = COMP.danSearch
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local pad, gap = px(28), px(20)
local top = px(92) + pad
local ph = H - top - pad
local listW = W * 0.56
local tipX = pad + listW + gap
local tipW = W - tipX - pad
local cats = I.CATEGORIES

local function category() return cats[I.state.category] or cats[1] end

local t = Def.ActorFrame {
    Name = "Insights",
    OnCommand = function(self) self:playcommand("Insights") end,
    CompInsightsCategoryMessageCommand = function(self) self:playcommand("Insights") end,
    -- chart dans coming in can change the dan lists and tips
    CompChartDanReadyMessageCommand = function(self)
        self:stoptweening():sleep(1.5):queuecommand("Insights")
    end,
    InsightsCommand = function(self)
        self.estimate = D.estimate()
        self:playcommand("Fill", {estimate = self.estimate})
    end,
}

---------------------------------------------------------------- top plays

t[#t + 1] = U.panel(pad, top, listW, ph, "Top plays")
local perRow = 7
local chipGap = px(6)
local chipW = (listW - px(36) - chipGap * (perRow - 1)) / perRow
local chipH = px(36)
for i, cat in ipairs(cats) do
    local col = (i - 1) % perRow
    local row = math.floor((i - 1) / perRow)
    t[#t + 1] = Def.ActorFrame {
        InitCommand = function(self)
            self:xy(pad + px(18) + col * (chipW + chipGap), top + px(48) + row * (chipH + chipGap))
        end,
        FillCommand = function(self)
            local on = I.state.category == i
            self:GetChild("BG"):diffuse(on and U.alpha(U.accent(), 0.28) or U.SURFACE2)
            self:GetChild("Label"):diffuse(on and U.TEXT or U.DIM)
        end,
        U.rect(0, 0, chipW, chipH, U.SURFACE2, "BG"),
        U.text {name = "Label", x = chipW / 2, y = chipH / 2 + px(1), zoom = z(14), align = 0.5, color = U.DIM,
            maxwidth = chipW - px(8), text = cat.name},
        UIElements.QuadButton(1) .. {
            InitCommand = function(self) self:halign(0):valign(0):zoomto(chipW, chipH):diffusealpha(0) end,
            MouseDownCommand = function(self, p)
                if p.event ~= "DeviceButton_left mouse button" then return end
                I.state.category = i
                MESSAGEMAN:Broadcast("CompInsightsCategory")
            end,
        },
    }
end

local rowsTop = top + px(48) + 2 * (chipH + chipGap) + px(26)
local rowH = px(40)
local nRows = math.max(1, math.min(20, math.floor((top + ph - rowsTop - px(20)) / rowH) - 1))
local colX = {
    rank = px(18), title = px(64), rate = listW * 0.62, wife = listW * 0.72,
    value = listW * 0.86, date = listW - px(18),
}
local function head(x, text, align)
    return U.text {x = pad + x, y = rowsTop, zoom = z(12), color = U.DIM, align = align or 0, text = U.spaced(text)}
end
t[#t + 1] = head(colX.rank, "#")
t[#t + 1] = head(colX.title, "Chart")
t[#t + 1] = head(colX.rate, "Rate")
t[#t + 1] = head(colX.wife, "Wife3")
t[#t + 1] = U.text {name = "ValueHead", x = pad + colX.value, y = rowsTop, zoom = z(12), color = U.DIM, text = "",
    init = function(self) end}
t[#t + 1] = head(colX.date, "Date", 1)
t[#t + 1] = U.rect(pad + px(18), rowsTop + px(14), listW - px(36), 1, U.LINE)

local list = Def.ActorFrame {
    Name = "List",
    FillCommand = function(self, p)
        local cat = category()
        self:GetParent():GetChild("ValueHead"):settext(U.spaced(cat.kind == "dan" and "Credit" or (cat.kind == "msd" and "MSD" or "SSR")))
        local rows = I.topPlays(cat, nRows, p and p.estimate)
        for i = 1, nRows do
            local row = self:GetChild("Row" .. i)
            local r = rows[i]
            row:visible(r ~= nil)
            if r then
                row:GetChild("Rank"):settext(tostring(i))
                row:GetChild("Title"):settext((r.title or "?") .. ((r.difficulty and r.difficulty ~= "") and ("  ·  " .. r.difficulty) or ""))
                row:GetChild("Rate"):settext(COMP.rates.text(r.rate or 1))
                row:GetChild("Wife"):settext(S.formatPercent(r.wife))
                local v = I.valueText(cat, r)
                if cat.kind == "dan" then v = string.format("%s  %.2f", v, r.value) end
                row:GetChild("Value"):settext(v)
                row:GetChild("Date"):settext(r.unix and S.formatDate(r.unix):sub(1, 10) or "")
            end
        end
        local empty = self:GetChild("Empty")
        empty:visible(#rows == 0)
        if cat.kind == "dan" then
            empty:settext("No clears count toward this tile yet: 96% (osu!) on a chart with this skill counts")
        else
            empty:settext("No plays yet")
        end
    end,
    U.text {name = "Empty", x = pad + px(18), y = rowsTop + px(50), zoom = z(15), color = U.DIM, maxwidth = listW - px(36)},
}
for i = 1, nRows do
    local y = rowsTop + px(14) + i * rowH - rowH / 2 + px(4)
    list[#list + 1] = Def.ActorFrame {
        Name = "Row" .. i,
        InitCommand = function(self) self:xy(pad, y) end,
        U.rect(px(18), -rowH / 2 + px(2), listW - px(36), rowH - px(4), i % 2 == 0 and U.alpha(U.SURFACE2, 0.5) or U.alpha(U.SURFACE2, 0)),
        U.text {name = "Rank", x = colX.rank + px(8), y = 0, zoom = z(15), color = U.FAINT},
        U.text {name = "Title", x = colX.title, y = 0, zoom = z(16), color = U.TEXT, maxwidth = colX.rate - colX.title - px(16)},
        U.text {name = "Rate", x = colX.rate, y = 0, zoom = z(15), color = U.DIM},
        U.text {name = "Wife", x = colX.wife, y = 0, zoom = z(15), color = U.TEXT},
        U.text {name = "Value", x = colX.value, y = 0, zoom = z(16), color = "accent", maxwidth = colX.date - colX.value - px(70)},
        U.text {name = "Date", x = colX.date, y = 0, zoom = z(13), color = U.FAINT, align = 1},
    }
end
t[#t + 1] = list

---------------------------------------------------------------- tips

t[#t + 1] = U.panel(tipX, top, tipW, ph, "Where to improve")
local cardGap = px(12)
local cardH = px(150)
local nCards = math.max(1, math.floor((ph - px(60)) / (cardH + cardGap)))
local textW = tipW - px(60)
local tips = Def.ActorFrame {
    Name = "Tips",
    FillCommand = function(self, p)
        local list = I.tips(p and p.estimate)
        for i = 1, nCards do
            local card = self:GetChild("Card" .. i)
            local tip = list[i]
            card.tip = tip
            card:visible(tip ~= nil)
            if tip then
                card:GetChild("Title"):settext(tip.title)
                card:GetChild("Text"):settext(tip.text)
                card:GetChild("Find"):visible(tip.action ~= nil and DS ~= nil and DS.available())
            end
        end
        self:GetChild("Empty"):visible(#list == 0)
    end,
    U.text {name = "Empty", x = tipX + px(18), y = top + px(70), zoom = z(15), color = U.DIM, maxwidth = tipW - px(36),
        text = "Nothing stands out: keep playing and check back"},
}
for i = 1, nCards do
    local y = top + px(48) + (i - 1) * (cardH + cardGap)
    tips[#tips + 1] = Def.ActorFrame {
        Name = "Card" .. i,
        InitCommand = function(self) self:xy(tipX + px(18), y) end,
        U.rect(0, 0, tipW - px(36), cardH, U.SURFACE2),
        U.rect(0, 0, px(3), cardH, "accent"),
        U.text {name = "Title", x = px(18), y = px(24), zoom = z(18), color = U.TEXT, maxwidth = textW - px(160)},
        U.text {name = "Text", x = px(18), y = px(44), zoom = z(14), color = U.DIM, valign = 0,
            init = function(self) self:wrapwidthpixels(textW / z(14)) end},
        Def.ActorFrame {
            Name = "Find",
            InitCommand = function(self) self:xy(tipW - px(36) - px(150), px(10)) end,
            U.rect(0, 0, px(136), px(30), U.alpha(U.accent(), 0.2), "BG"),
            U.text {x = px(68), y = px(16), zoom = z(13), color = U.TEXT, align = 0.5, text = "Find charts"},
            UIElements.QuadButton(1) .. {
                InitCommand = function(self) self:halign(0):valign(0):zoomto(px(136), px(30)):diffusealpha(0) end,
                MouseOverCommand = function(self) self:GetParent():GetChild("BG"):diffuse(U.alpha(U.accent(), 0.45)) end,
                MouseOutCommand = function(self) self:GetParent():GetChild("BG"):diffuse(U.alpha(U.accent(), 0.2)) end,
                MouseDownCommand = function(self, p)
                    if p.event ~= "DeviceButton_left mouse button" then return end
                    local tip = self:GetParent():GetParent().tip
                    if tip == nil or tip.action == nil then return end
                    DS.preset(tip.action)
                    SCREENMAN:GetTopScreen():Cancel()
                end,
            },
        },
    }
end
t[#t + 1] = tips

return t
