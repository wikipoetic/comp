-- comp results screen: the score, judgments, a timing plot, what the play
-- changed (rating, best, dan), unlocked achievements and your other
-- scores on the chart. Enter or Esc continues.

local U = COMP.ui
local px, z = U.px, U.z
local W, H = SCREEN_WIDTH, SCREEN_HEIGHT
local pad = px(28)
local gap = px(20)

local JUDGES = {
    {"TapNoteScore_W1", "Marvelous", "#9ad8ff"},
    {"TapNoteScore_W2", "Perfect", "#f4e28c"},
    {"TapNoteScore_W3", "Great", "#8ee39a"},
    {"TapNoteScore_W4", "Good", "#6fb3f2"},
    {"TapNoteScore_W5", "Bad", "#d58cf2"},
    {"TapNoteScore_Miss", "Miss", "#f38b8b"},
}

local song = GAMESTATE:GetCurrentSong()
local steps = GAMESTATE:GetCurrentSteps()
local pss = STATSMAN:GetCurStageStats():GetPlayerStageStats()
local hs = SCOREMAN:GetMostRecentScore()
local rate = hs and hs:GetMusicRate() or getCurRateValue()
local wife = pss:GetWifeScore()

local header, headerH = U.header("Results", "Left/Right judge or OD   ·   Up/Down accuracy system   ·   Enter continue   ·   Esc back")
local ACC = COMP.accuracy
local accPlay = ACC.playData(hs, pss)
local t = Def.ActorFrame {
    Name = "CompResults",
    BeginCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(function(event)
            if event.type == "InputEventType_Release" then return end
            local b = event.button
            if b == "MenuLeft" or b == "Left" then ACC.step(0, -1)
            elseif b == "MenuRight" or b == "Right" then ACC.step(0, 1)
            elseif b == "MenuUp" or b == "Up" then ACC.step(-1, 0)
            elseif b == "MenuDown" or b == "Down" then ACC.step(1, 0)
            else return end
            self:playcommand("Accuracy")
        end)
        self:playcommand("Accuracy")
    end,
}
t[#t + 1] = U.rect(0, 0, W, H, U.alpha(U.BASE, 0.82))
t[#t + 1] = header

-- song line in the header
local chartName = steps and COMP.difficultyLabel and COMP.difficultyLabel(steps, false) or ""
t[#t + 1] = U.text {x = W * 0.3, y = headerH / 2, zoom = z(20), color = U.DIM, maxwidth = W * 0.45,
    text = song and string.format("%s - %s   ·   %s", song:GetDisplayMainTitle(), song:GetDisplayArtist(), chartName) or ""}

---------------------------------------------------------------- score
local y1 = headerH + pad
local leftW = W * 0.36
local h1 = px(330)
t[#t + 1] = U.panel(pad, y1, leftW, h1, "Score")
local grade = pss:GetWifeGrade()
t[#t + 1] = U.text {x = pad + px(24), y = y1 + px(112), zoom = z(84), large = true, color = "accent",
    text = getGradeStrings and getGradeStrings(grade) or ""}
-- the score in the picked accuracy system (Left/Right, Up/Down, or click)
local function pct(v) return string.format("%.2f%%", math.floor(v * 100) / 100) end
t[#t + 1] = U.text {name = "AccValue", x = pad + leftW - px(24), y = y1 + px(108), zoom = z(56), large = true, color = U.TEXT, align = 1, maxwidth = leftW * 0.62,
    text = pct(wife * 100)} .. {
    AccuracyCommand = function(self)
        local m, s = ACC.current()
        -- the play's own judge: the score as the game saved it
        if m.name == "Wife3" and s == (GetTimingDifficulty and GetTimingDifficulty() or 4) and wife > 0 then
            self:settext(pct(wife * 100))
        else
            self:settext(pct(ACC.compute(accPlay, m, s)))
        end
    end,
}
t[#t + 1] = UIElements.TextButton(1, 1, "Common Normal") .. {
    InitCommand = function(self)
        self:xy(pad + leftW - px(24), y1 + px(160))
        self:GetChild("Text"):halign(1):zoom(z(15)):diffuse(U.DIM)
        self:GetChild("BG"):halign(1):diffusealpha(0)
    end,
    AccuracyCommand = function(self)
        local m, s = ACC.current()
        local txt = self:GetChild("Text")
        txt:settext(string.format("%s · %s   ‹ ›", m.name, m.label(s)))
        self:GetChild("BG"):zoomto(txt:GetZoomedWidth() + px(12), px(26))
    end,
    ClickCommand = function(self, p)
        if p.update ~= "OnMouseDown" then return end
        ACC.step(p.event == "DeviceButton_right mouse button" and -1 or 1, 0)
        self:GetParent():playcommand("Accuracy")
    end,
}
-- every judge / OD of the picked system at a glance; the picked one lit
local accRow = Def.ActorFrame {
    InitCommand = function(self) self:xy(pad + px(24), y1 + px(192)) end,
    AccuracyCommand = function(self)
        local m, s = ACC.current()
        local parts = {}
        local step = #m.settings > 6 and 2 or 1
        for i = 1, #m.settings, step do
            local v = m.settings[i]
            parts[#parts + 1] = {v, string.format("%s %.2f", m.label(v), ACC.compute(accPlay, m, v))}
        end
        local x = 0
        local maxW = leftW - px(48)
        for i = 1, 11 do
            local cell = self:GetChild("C" .. i)
            local p = parts[i]
            cell:visible(p ~= nil)
            if p then
                cell:settext(p[2]):x(x):diffuse(p[1] == s and U.accent() or U.FAINT)
                x = x + cell:GetZoomedWidth() + px(14)
            end
        end
        -- squeeze to the panel if the row is wider
        self:zoomx(x > maxW and maxW / x or 1)
    end,
}
for i = 1, 11 do accRow[#accRow + 1] = U.text {name = "C" .. i, x = 0, y = 0, zoom = z(12), color = U.FAINT} end
t[#t + 1] = accRow

local msd = steps and steps:GetMSD(rate, 1) or 0
local ssr = hs and hs:GetSkillsetSSR("Overall") or 0
local facts = {
    {"Rate", COMP.rates.text(rate)},
    {"MSD", string.format("%.2f", msd)},
    {"Score rating", string.format("%.2f", ssr)},
    {"Max combo", tostring(hs and hs:GetMaxCombo() or 0)},
}
for i, f in ipairs(facts) do
    local x = pad + px(24) + (i - 1) * (leftW - px(48)) / 4
    t[#t + 1] = U.text {x = x, y = y1 + h1 - px(70), zoom = z(26), large = true, color = U.TEXT, text = f[2]}
    t[#t + 1] = U.text {x = x, y = y1 + h1 - px(40), zoom = z(13), color = U.DIM, text = f[1]}
end
local note = COMP.rates.note(rate)
local status = (pss:GetFailed() and "Failed") or note or (hs and not hs:GetEtternaValid() and "Unranked score") or "Ranked score"
t[#t + 1] = U.text {x = pad + px(24), y = y1 + px(226), zoom = z(16), color = (status == "Ranked score") and U.GOOD or U.BAD, text = status}

---------------------------------------------------------------- judgments
local y2 = y1 + h1 + gap
local h2 = H - y2 - pad
t[#t + 1] = U.panel(pad, y2, leftW, h2, "Judgments")
local total = 0
for _, j in ipairs(JUDGES) do total = total + pss:GetTapNoteScores(j[1]) end
local rowH = (h2 - px(70)) / #JUDGES
for i, j in ipairs(JUDGES) do
    local n = pss:GetTapNoteScores(j[1])
    local y = y2 + px(56) + (i - 1) * rowH
    t[#t + 1] = U.text {x = pad + px(24), y = y + rowH * 0.3, zoom = z(17), color = color(j[3]), text = j[2]}
    t[#t + 1] = U.text {x = pad + leftW - px(24), y = y + rowH * 0.3, zoom = z(17), color = U.TEXT, align = 1,
        text = string.format("%d   %5.1f%%", n, total > 0 and n / total * 100 or 0)}
    t[#t + 1] = U.bar(pad + px(24), y + rowH * 0.62, leftW - px(48), px(6)) .. {
        OnCommand = function(self) self:playcommand("SetBar", {fraction = total > 0 and n / total or 0, color = color(j[3])}) end,
    }
end

---------------------------------------------------------------- timing plot
local rx = pad + leftW + gap
local rw = W - rx - pad
local h3 = px(330)
t[#t + 1] = U.panel(rx, y1, rw, h3, "Timing")
do
    local offsets = pss:GetOffsetVector() or {}
    local rows = pss:GetNoteRowVector() or {}
    local td = steps and steps:GetTimingData()
    local px0, py0 = rx + px(24), y1 + px(48)
    local pw, ph = rw - px(48), h3 - px(76)
    local window = 180
    local mid = py0 + ph / 2
    t[#t + 1] = U.rect(px0, mid, pw, 1, U.LINE)
    for _, ms in ipairs({-90, -45, 45, 90}) do
        t[#t + 1] = U.rect(px0, mid - ms / window * ph / 2, pw, 1, U.alpha(U.LINE, 0.5))
    end
    local last = 1
    local times = {}
    for i, r in ipairs(rows) do
        local tm = td and td:GetElapsedTimeFromNoteRow(r) or i
        times[i] = tm
        last = math.max(last, tm)
    end
    local verts = {}
    local sum, sq, n = 0, 0, 0
    local dot = math.max(1, px(3))
    for i, off in ipairs(offsets) do
        local miss = math.abs(off) >= window
        local x = px0 + (times[i] or 0) / last * pw
        local o = miss and window or off
        local y = mid - o / window * ph / 2
        local c = miss and color("#f38b8b") or
            (math.abs(off) <= 22.5 and color("#9ad8ff")) or (math.abs(off) <= 45 and color("#f4e28c")) or
            (math.abs(off) <= 90 and color("#8ee39a")) or color("#6fb3f2")
        if miss then
            verts[#verts + 1] = {{x - 0.5, py0, 0}, U.alpha(c, 0.35)}
            verts[#verts + 1] = {{x + 0.5, py0, 0}, U.alpha(c, 0.35)}
            verts[#verts + 1] = {{x + 0.5, py0 + ph, 0}, U.alpha(c, 0.35)}
            verts[#verts + 1] = {{x - 0.5, py0 + ph, 0}, U.alpha(c, 0.35)}
        else
            verts[#verts + 1] = {{x - dot / 2, y - dot / 2, 0}, c}
            verts[#verts + 1] = {{x + dot / 2, y - dot / 2, 0}, c}
            verts[#verts + 1] = {{x + dot / 2, y + dot / 2, 0}, c}
            verts[#verts + 1] = {{x - dot / 2, y + dot / 2, 0}, c}
            sum, sq, n = sum + off, sq + off * off, n + 1
        end
    end
    t[#t + 1] = Def.ActorMultiVertex {
        InitCommand = function(self)
            self:SetDrawState {Mode = "DrawMode_Quads"}
            self:SetVertices(verts)
        end,
    }
    local mean = n > 0 and sum / n or 0
    local sd = n > 1 and math.sqrt(math.max(0, sq / n - mean * mean)) or 0
    t[#t + 1] = U.text {x = rx + rw - px(24), y = y1 + px(26), zoom = z(14), color = U.DIM, align = 1,
        text = string.format("mean %+.1f ms   ·   SD %.1f ms   ·   late above", mean, sd)}
end

---------------------------------------------------------------- what changed
local y4 = y1 + h3 + gap
local changeW = rw * 0.5 - gap / 2
local h4 = H - y4 - pad
t[#t + 1] = U.panel(rx, y4, changeW, h4, "This play")
do
    local S = COMP.stats
    local lines = {}
    local play = hs and S and S.query("SELECT * FROM plays WHERE scorekey = ?", {hs:GetScoreKey()})[1]
    if play == nil then
        lines[#lines + 1] = {"Not saved", "autoplay, practice, replay or under 0.5x", false}
    else
        local change = S.ratingChange(play.unix)
        if change then
            local o = change.overall
            local d = o.after - o.before
            lines[#lines + 1] = {"Rating", string.format("%.2f  →  %.2f   (%+.2f)", o.before, o.after, d), d > 0.005}
            local bestSkill, bestGain = nil, 0.005
            for _, s in ipairs(S.SKILLS) do
                if s ~= "overall" then
                    local g = change[s].after - change[s].before
                    if g > bestGain then bestSkill, bestGain = s, g end
                end
            end
            if bestSkill then lines[#lines + 1] = {S.SKILL_NAMES[bestSkill], string.format("%+.2f", bestGain), true} end
        else
            lines[#lines + 1] = {"Rating", "unchanged", false}
        end
        local pb = S.previousBest(play.chartkey, play.rate, play.scorekey)
        if pb then
            local d = (play.wife_j4 - pb.wife_j4) * 100
            lines[#lines + 1] = {"Best at " .. COMP.rates.text(play.rate), string.format("%s   (%+.2f%%)", S.formatPercent(pb.wife_j4), d), d > 0}
        else
            lines[#lines + 1] = {"Best at " .. COMP.rates.text(play.rate), "first score", false}
        end
        if COMP.dans and COMP.dans.resultsText then
            local text, moved = COMP.dans.resultsText(play)
            if text then lines[#lines + 1] = {"Dan", text:gsub("^Dan ", ""), moved} end
        end
        if steps and COMP.dans then
            local cd = COMP.dans.chartDan(steps:GetChartKey(), rate)
            if cd then lines[#lines + 1] = {"Chart dan", COMP.dans.name(cd.dan, cd.family), false} end
        end
    end
    local lh = math.min(px(46), (h4 - px(60)) / math.max(1, #lines))
    for i, l in ipairs(lines) do
        local y = y4 + px(60) + (i - 1) * lh
        t[#t + 1] = U.text {x = rx + px(24), y = y, zoom = z(15), color = U.DIM, text = l[1]}
        t[#t + 1] = U.text {x = rx + changeW - px(24), y = y, zoom = z(17), align = 1, maxwidth = changeW * 0.62,
            color = l[3] and U.accent() or U.TEXT, text = l[2]}
    end
end

-- achievements unlocked by this play
local achX = rx + changeW + gap
local achW = rw - changeW - gap
t[#t + 1] = U.panel(achX, y4, achW, h4, "Unlocked")
do
    local fresh = COMP.profile.checkNew()
    if #fresh == 0 then
        t[#t + 1] = U.text {x = achX + px(24), y = y4 + px(66), zoom = z(15), color = U.DIM, text = "Nothing new this time"}
    end
    local bs = px(52)
    local lh = bs * 1.2
    for i, a in ipairs(fresh) do
        if i > math.floor((h4 - px(60)) / lh) then break end
        local y = y4 + px(50) + (i - 1) * lh + lh / 2
        t[#t + 1] = COMP.profile.badgeActor(bs) .. {
            InitCommand = function(self) self:xy(achX + px(24) + bs / 2, y) end,
            OnCommand = function(self)
                self:playcommand("SetBadge", {achievement = a})
                self:zoom(0):sleep(0.2 + i * 0.12):decelerate(0.25):zoom(1)
            end,
        }
        t[#t + 1] = U.text {x = achX + px(36) + bs, y = y - px(10), zoom = z(17), color = U.TEXT, text = a.group.name}
        t[#t + 1] = U.text {x = achX + px(36) + bs, y = y + px(13), zoom = z(13), color = U.DIM, text = a.desc,
            maxwidth = achW - bs - px(60)}
    end
end

return t
