-- comp: Rebirth's results overlay (header, footer, mouse) plus a results
-- strip in the footer: rating change, the skillset that moved most, how the
-- play compares with your best on this chart and rate, and the dan change.
local rebirth = "/Themes/Rebirth/BGAnimations/"
local footerH = 50 / 1080 * SCREEN_HEIGHT

local t = Def.ActorFrame {
    Name = "OverlayFile",
    OnCommand = function(self)
        SCREENMAN:GetTopScreen():AddInputCallback(MPinput)
    end,
}
t[#t + 1] = LoadActor(rebirth .. "_mouse.lua")
t[#t + 1] = LoadActorWithParams(rebirth .. "playerInfoFrame/main.lua", {screen = "ScreenEvaluationNormal"})
t[#t + 1] = LoadActorWithParams(rebirth .. "footer.lua", {Width = SCREEN_WIDTH, Height = footerH})

-- what changed with this play, as {text, highlight} pieces
local function resultPieces()
    local S = COMP.stats
    local hs = SCOREMAN:GetMostRecentScore()
    if hs == nil or S == nil then return nil end
    local play = S.query("SELECT * FROM plays WHERE scorekey = ?", {hs:GetScoreKey()})[1]
    if play == nil then return nil end -- not saved (autoplay, replay, practice)
    local pieces = {}
    local change = S.ratingChange(play.unix)
    if change ~= nil then
        local o = change.overall
        local d = o.after - o.before
        pieces[#pieces + 1] = {string.format("Rating %.2f > %.2f (%+.2f)", o.before, o.after, d), d > 0.005}
        local bestSkill, bestGain = nil, 0.005
        for _, skill in ipairs(S.SKILLS) do
            if skill ~= "overall" then
                local g = change[skill].after - change[skill].before
                if g > bestGain then bestSkill, bestGain = skill, g end
            end
        end
        if bestSkill then
            pieces[#pieces + 1] = {string.format("%s %+.2f", S.SKILL_NAMES[bestSkill], bestGain), true}
        end
    else
        pieces[#pieces + 1] = {"Rating unchanged", false}
    end
    local pb = S.previousBest(play.chartkey, play.rate, play.scorekey)
    if pb ~= nil then
        local d = (play.wife_j4 - pb.wife_j4) * 100
        pieces[#pieces + 1] = {
            string.format("Best at %.2fx: %s (%s%.2f%%)", play.rate, S.formatPercent(pb.wife_j4), d >= 0 and "+" or "", d),
            d > 0,
        }
    else
        pieces[#pieces + 1] = {string.format("First score at %.2fx", play.rate), false}
    end
    if COMP.dans ~= nil and COMP.dans.resultsText ~= nil then
        local text, moved = COMP.dans.resultsText(play)
        if text then pieces[#pieces + 1] = {text, moved} end
    end
    return pieces
end

local strip = Def.ActorFrame {
    Name = "CompResults",
    InitCommand = function(self)
        self:xy(0, SCREEN_HEIGHT - footerH)
    end,
    BeginCommand = function(self)
        local pieces = resultPieces()
        if pieces == nil then
            self:visible(false)
            return
        end
        local x = 20 / 1920 * SCREEN_WIDTH
        for i = 1, 5 do
            local txt = self:GetChild("Piece" .. i)
            local p = pieces[i]
            if p then
                txt:settext(p[1])
                txt:diffuse(p[2] and COMP.getAccentColor() or color("#e6e6e8"))
                txt:x(x)
                x = x + txt:GetZoomedWidth() + 28 / 1920 * SCREEN_WIDTH
            else
                txt:settext("")
            end
        end
    end,
    Def.Quad {
        -- covers the footer's tip text; the clock on the right stays visible
        InitCommand = function(self)
            self:halign(0):valign(0):zoomto(SCREEN_WIDTH * 0.78, footerH)
            self:diffuse(COLORS:getMainColor("PrimaryBackground"))
        end,
    },
}
for i = 1, 5 do
    strip[#strip + 1] = LoadFont("Common Normal") .. {
        Name = "Piece" .. i,
        InitCommand = function(self)
            self:halign(0):valign(0.5):y(footerH / 2):zoom(0.8)
            self:maxwidth(SCREEN_WIDTH * 0.3 / 0.8)
        end,
    }
end
t[#t + 1] = strip
return t
