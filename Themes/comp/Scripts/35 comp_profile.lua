-- comp profile: achievements, badges and the profile card.
--
-- Achievements come in tiered groups (Arrow Smasher 1k..10M notes, Skill
-- 5..40 on a score, Rating, Dan, ...). Everything is worked out from the
-- local stats store (comp_stats.db), so old scores count too. The first
-- time comp sees a tier unlocked it remembers when (compProfile), so the
-- results screen can announce new ones.
--
-- A group's highest unlocked tier is its badge.

COMP.profile = {}
local P = COMP.profile

-- tier colours: bronze, silver, gold, platinum, diamond, then the accent
P.TIER_COLORS = {"#C98A5A", "#C8CDD6", "#E8C35A", "#8EE3D8", "#B9A6FF", "#FF8FB1", "#FFFFFF"}

local function fmtCount(n)
    if n >= 1000000 then return (string.format("%.1f", n / 1000000):gsub("%.0$", "")) .. "M" end
    if n >= 1000 then return (string.format("%.1f", n / 1000):gsub("%.0$", "")) .. "k" end
    return tostring(math.floor(n))
end
P.fmtCount = fmtCount

local DAN_SHORT = {"1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "Al", "Be", "Ga", "De", "Ep"}
local DAN_LONG = {"1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th", "10th", "Alpha", "Beta", "Gamma", "Delta", "Epsilon"}

-- groups: key, name, unit text, thresholds, how a tier is labelled
P.GROUPS = {
    {key = "notes", name = "Arrow Smasher", desc = "Hit %s notes",
     tiers = {1000, 10000, 50000, 100000, 250000, 500000, 1000000, 2500000, 5000000, 10000000}, label = fmtCount},
    {key = "skill", name = "Skilled", desc = "Score a %s on any chart (score rating)",
     tiers = {5, 10, 15, 20, 25, 28, 30, 32, 35, 38, 40}, label = function(v) return tostring(v) end},
    {key = "rating", name = "Rated", desc = "Reach %s total rating",
     tiers = {5, 10, 15, 20, 25, 28, 30, 32, 35, 38}, label = function(v) return tostring(v) end},
    {key = "dan", name = "Dan", desc = "Reach %s dan (4K estimate)",
     tiers = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15},
     label = function(v) return DAN_SHORT[v] end, long = function(v) return DAN_LONG[v] end},
    {key = "plays", name = "Regular", desc = "Play %s times",
     tiers = {10, 100, 500, 1000, 2500, 5000, 10000}, label = fmtCount},
    {key = "hours", name = "Dedicated", desc = "Play for %s hours",
     tiers = {1, 10, 25, 50, 100, 250, 500}, label = function(v) return v .. "h" end},
    {key = "aa", name = "Clean", desc = "Get %s AA grades (93%%+)",
     tiers = {1, 10, 50, 100, 250, 500}, label = fmtCount},
    {key = "aaa", name = "Precise", desc = "Get %s AAA grades (99.75%%+)",
     tiers = {1, 5, 25, 100, 250}, label = fmtCount},
    {key = "aaaa", name = "Flawless", desc = "Get %s AAAA grades (99.955%%+)",
     tiers = {1, 5, 25}, label = fmtCount},
    {key = "fc", name = "Full Combo", desc = "Full combo %s charts (no Good, Bad or Miss)",
     tiers = {1, 10, 50, 100, 250, 500}, label = fmtCount},
    {key = "combo", name = "Combo", desc = "Reach a %s combo",
     tiers = {100, 250, 500, 1000, 2000, 3000, 5000}, label = fmtCount},
    {key = "rate", name = "Rate Pusher", desc = "Clear a chart at %s",
     tiers = {1.2, 1.5, 1.8, 2.0, 2.5}, label = function(v) return v .. "x" end},
    {key = "marathon", name = "Marathon", desc = "Clear a chart lasting %s minutes",
     tiers = {3, 5, 8, 12}, label = function(v) return v .. "m" end},
    {key = "daily", name = "Grinder", desc = "Play %s charts in one day",
     tiers = {25, 50, 100, 200}, label = fmtCount},
}

local function q(sql, params)
    return (COMP.stats and COMP.stats.query(sql, params or {})) or {}
end

-- current values for every group
function P.values()
    local v = {}
    local s = q([[SELECT COUNT(*) AS plays, COALESCE(SUM(seconds), 0) AS seconds,
        COALESCE(SUM(marv + perf + great + good + bad), 0) AS notes,
        MAX(CASE WHEN valid = 1 AND failed = 0 THEN ssr_overall END) AS skill,
        SUM(CASE WHEN failed = 0 AND wife_j4 >= 0.93 THEN 1 ELSE 0 END) AS aa,
        SUM(CASE WHEN failed = 0 AND wife_j4 >= 0.9975 THEN 1 ELSE 0 END) AS aaa,
        SUM(CASE WHEN failed = 0 AND wife_j4 >= 0.99955 THEN 1 ELSE 0 END) AS aaaa,
        SUM(CASE WHEN failed = 0 AND miss = 0 AND bad = 0 AND good = 0 AND (marv + perf + great) > 0 THEN 1 ELSE 0 END) AS fc,
        MAX(max_combo) AS combo,
        MAX(CASE WHEN failed = 0 AND rate >= 0.5 THEN rate END) AS rate,
        MAX(CASE WHEN failed = 0 THEN seconds END) AS longest
        FROM plays]])[1] or {}
    v.plays = s.plays or 0
    v.hours = (s.seconds or 0) / 3600
    v.notes = s.notes or 0
    v.skill = s.skill or 0
    v.aa, v.aaa, v.aaaa, v.fc = s.aa or 0, s.aaa or 0, s.aaaa or 0, s.fc or 0
    v.combo = s.combo or 0
    v.rate = s.rate or 0
    v.marathon = (s.longest or 0) / 60
    local d = q([[SELECT MAX(n) AS n FROM (SELECT COUNT(*) AS n FROM plays
        GROUP BY strftime('%Y-%m-%d', unix, 'unixepoch', 'localtime'))]])[1]
    v.daily = d and d.n or 0
    local profile = PROFILEMAN:GetProfile(PLAYER_1)
    v.rating = profile and profile:GetPlayerRating() or 0
    v.dan = 0
    if COMP.dans and COMP.dans.available() then
        local ok, e = pcall(COMP.dans.estimate)
        if ok and e and e.dan then v.dan = math.floor(e.dan + 0.5) end
        P.lastEstimate = ok and e or nil
    end
    return v
end

local function stored()
    local out = {}
    local raw = COMP.getProfileSetting and COMP.getProfileSetting("Achievements") or ""
    for id, unix in tostring(raw or ""):gmatch("([^=;]+)=(%d+)") do out[id] = tonumber(unix) end
    return out
end

local function save(map)
    local parts = {}
    for id, unix in pairs(map) do parts[#parts + 1] = id .. "=" .. unix end
    table.sort(parts)
    if COMP.setProfileSetting then COMP.setProfileSetting("Achievements", table.concat(parts, ";")) end
end

local function now()
    local r = q("SELECT CAST(strftime('%s', 'now') AS INTEGER) AS t")[1]
    return r and r.t or 0
end

-- when an old tier was reached, for the first time comp looks (else now)
local function backfillTime(key, threshold)
    local sql = ({
        skill = "SELECT MIN(unix) AS t FROM plays WHERE valid = 1 AND failed = 0 AND ssr_overall >= ?",
        rating = "SELECT MIN(unix) AS t FROM ratings WHERE overall >= ?",
        combo = "SELECT MIN(unix) AS t FROM plays WHERE max_combo >= ?",
        rate = "SELECT MIN(unix) AS t FROM plays WHERE failed = 0 AND rate >= ? - 0.0001",
        marathon = "SELECT MIN(unix) AS t FROM plays WHERE failed = 0 AND seconds >= ? * 60",
    })[key]
    if sql then
        local r = q(sql, {threshold})[1]
        if r and r.t then return r.t end
    end
    return now()
end

-- Every achievement with its state. Remembers newly unlocked ones and
-- returns them as the second value.
function P.evaluate()
    local values = P.values()
    local map = stored()
    local list, fresh, changed = {}, {}, false
    for _, g in ipairs(P.GROUPS) do
        local value = values[g.key] or 0
        for i, t in ipairs(g.tiers) do
            local id = g.key .. ":" .. tostring(t)
            local done = value + 1e-9 >= t
            if done and map[id] == nil then
                map[id] = backfillTime(g.key, t)
                fresh[#fresh + 1] = id
                changed = true
            end
            list[#list + 1] = {
                id = id, group = g, tier = i, threshold = t, value = value,
                unlocked = map[id] ~= nil, when = map[id],
                label = g.label(t),
                desc = string.format(g.desc, g.long and g.long(t) or g.label(t)),
            }
        end
    end
    if changed then save(map) end
    local byId = {}
    for _, a in ipairs(list) do byId[a.id] = a end
    local freshList = {}
    for _, id in ipairs(fresh) do freshList[#freshList + 1] = byId[id] end
    P.cache = {list = list, values = values, byId = byId}
    return list, freshList, values
end

-- newly unlocked since the last look, without saving the first look ever
-- as "new" (that would announce years of old scores at once)
function P.checkNew()
    local first = (COMP.getProfileSetting and (COMP.getProfileSetting("Achievements") or "") == "")
    local _, fresh = P.evaluate()
    if first then return {} end
    return fresh
end

-- badges: the best tier of each group that has one
function P.badges()
    local list = (P.cache and P.cache.list) or P.evaluate()
    local best = {}
    for _, a in ipairs(list) do
        if a.unlocked then best[a.group.key] = a end
    end
    local out = {}
    for _, g in ipairs(P.GROUPS) do
        if best[g.key] then out[#out + 1] = best[g.key] end
    end
    return out
end

function P.tierColor(a)
    local n = #a.group.tiers
    -- spread a group's tiers over the colours, top tier gets the last
    local idx = math.max(1, math.min(#P.TIER_COLORS, math.floor((a.tier - 1) / math.max(1, n - 1) * (#P.TIER_COLORS - 1) + 0.5) + 1))
    return color(P.TIER_COLORS[idx])
end

-- the badges shown on the card: the player's pick, else the rarest ones
function P.featured(count)
    local badges = P.badges()
    local pick = COMP.getProfileSetting and COMP.getProfileSetting("FeaturedBadges") or ""
    local out = {}
    if pick ~= "" then
        local byGroup = {}
        for _, b in ipairs(badges) do byGroup[b.group.key] = b end
        for key in pick:gmatch("[^;]+") do
            if byGroup[key] then out[#out + 1] = byGroup[key] end
        end
    end
    if #out == 0 then
        table.sort(badges, function(a, b)
            local ra, rb = a.tier / #a.group.tiers, b.tier / #b.group.tiers
            if ra ~= rb then return ra > rb end
            return a.tier > b.tier
        end)
        out = badges
    end
    local trimmed = {}
    for i = 1, math.min(count or 5, #out) do trimmed[i] = out[i] end
    return trimmed
end

function P.toggleFeatured(groupKey)
    local pick = COMP.getProfileSetting("FeaturedBadges") or ""
    local keys, found = {}, false
    for key in pick:gmatch("[^;]+") do
        if key == groupKey then found = true else keys[#keys + 1] = key end
    end
    if not found then keys[#keys + 1] = groupKey end
    while #keys > 5 do table.remove(keys, 1) end
    COMP.setProfileSetting("FeaturedBadges", table.concat(keys, ";"))
end

-- ---------------------------------------------------------------- actors

-- a badge: a tinted medal with the tier label; locked ones are outlines
function P.badgeActor(size, name)
    local G = "/" .. THEME:GetCurrentThemeDirectory() .. "Graphics/"
    return Def.ActorFrame {
        Name = name or "Badge",
        SetBadgeCommand = function(self, params)
            local a = params.achievement
            if a == nil then self:visible(false) return end
            self:visible(true)
            local c = P.tierColor(a)
            local medal = self:GetChild("Medal")
            local outline = self:GetChild("Outline")
            local txt = self:GetChild("Label")
            medal:visible(a.unlocked):diffuse(c)
            outline:visible(not a.unlocked):diffuse(color("#3a3a40"))
            txt:settext(a.label)
            txt:diffuse(a.unlocked and color("#141416") or color("#5a5a62"))
            local zoom = size / 90
            txt:zoom(zoom):maxwidth(size * 0.6 / zoom)
        end,
        Def.Sprite {Name = "Medal", Texture = G .. "comp badge.png", InitCommand = function(self) self:zoomto(size, size) end},
        Def.Sprite {Name = "Outline", Texture = G .. "comp badge locked.png", InitCommand = function(self) self:zoomto(size, size) end},
        LoadFont("Common Large") .. {Name = "Label", InitCommand = function(self) self:y(size * 0.02) end},
    }
end

-- The profile card: avatar, name and rating, the dan badge large, a stats
-- line and the featured badges. w x h, anchored at its top left.
function P.cardActor(w, h, opts)
    opts = opts or {}
    local U = COMP.ui
    local hp = h / U.S -- height in 1080p pixels, for text sizes
    local small = hp < 140
    local pad = h * 0.09
    local av = h - pad * 2
    local badgeCount = opts.badges or 5
    local badgeSize = small and h * 0.42 or math.min(h * 0.34, (w * 0.45) / badgeCount)
    local textX = pad * 2 + av
    local danH = small and h * 0.46 or h * 0.42
    local card = Def.ActorFrame {
        Name = opts.name or "ProfileCard",
        InitCommand = function(self) self:playcommand("Refresh") end,
        AvatarChangedMessageCommand = function(self) self:playcommand("Refresh") end,
        CompProfileChangedMessageCommand = function(self) self:playcommand("Refresh") end,
        -- with Etterna Online on, the card shows the online profile
        LoginMessageCommand = function(self) self:playcommand("Refresh") end,
        LogOutMessageCommand = function(self) self:playcommand("Refresh") end,
        OnlineUpdateMessageCommand = function(self) self:playcommand("Refresh") end,
        CompOnlineToggledMessageCommand = function(self) self:playcommand("Refresh") end,
        RefreshCommand = function(self)
            local profile = PROFILEMAN:GetProfile(PLAYER_1)
            if profile == nil then return end
            P.evaluate()
            local e = P.lastEstimate or {}
            local id = COMP.online and COMP.online.identity() or
                {name = profile:GetDisplayName(), rating = profile:GetPlayerRating(), rank = 0, avatar = getAvatarPath()}
            self:GetChild("Name"):settext(id.name ~= "" and id.name or "Player")
            if id.rank and id.rank > 0 then
                self:GetChild("Rating"):settextf("#%d   %.2f", id.rank, id.rating)
            else
                self:GetChild("Rating"):settextf("%.2f", id.rating)
            end
            local dan = self:GetChild("Dan")
            if e.dan then
                dan:visible(true):Load(COMP.dans.badgePath(e.dan, e.family))
                dan:zoom(danH / dan:GetHeight())
                self:GetChild("DanText"):settext(COMP.dans.name(e.dan, e.family) .. " dan")
                self:GetChild("DanText"):x(textX + dan:GetZoomedWidth() + pad * 0.6)
            else
                dan:visible(false)
                self:GetChild("DanText"):settext("no dan yet"):x(textX)
            end
            local v = P.cache.values
            self:GetChild("Line"):settextf("%s plays   ·   %s notes   ·   %s", fmtCount(v.plays), fmtCount(v.notes),
                COMP.stats and COMP.stats.formatDuration(v.hours * 3600) or "")
            local featured = P.featured(badgeCount)
            for i = 1, badgeCount do
                self:GetChild("B" .. i):playcommand("SetBadge", {achievement = featured[i]})
            end
            local avatar = self:GetChild("Avatar")
            avatar:Load(id.avatar or getAvatarPath())
            avatar:zoomto(av, av)
        end,
        U.rect(0, 0, w, h, U.SURFACE),
        U.rect(0, 0, U.px(3), h, "accent"),
        Def.Sprite {Name = "Avatar", InitCommand = function(self) self:halign(0):valign(0):xy(pad, pad) end},
        U.text {name = "Name", x = textX, y = pad + U.px(hp * 0.09), zoom = U.z(hp * (small and 0.2 or 0.15)), color = U.TEXT,
            maxwidth = w - textX - pad - U.px(hp * 0.8)},
        U.text {name = "Rating", x = w - pad, y = pad + U.px(hp * 0.09), zoom = U.z(hp * (small and 0.2 or 0.15)), color = "accent", align = 1},
        Def.Sprite {Name = "Dan", InitCommand = function(self) self:halign(0):valign(0.5):xy(textX, h * (small and 0.68 or 0.52)) end},
        U.text {name = "DanText", x = textX, y = h * (small and 0.68 or 0.52), zoom = U.z(hp * (small and 0.17 or 0.13)), color = U.TEXT},
        U.text {name = "Line", x = textX, y = h - pad - U.px(hp * 0.05), zoom = U.z(hp * 0.085), color = U.DIM,
            init = function(self) self:visible(not small) end,
            maxwidth = w - textX - pad - badgeCount * badgeSize * 1.05},
    }
    for i = 1, badgeCount do
        card[#card + 1] = P.badgeActor(badgeSize, "B" .. i) .. {
            InitCommand = function(self)
                local y = small and (h * 0.68) or (h - pad - badgeSize * 0.5)
                self:xy(w - pad - badgeSize * 0.5 - (badgeCount - i) * badgeSize * 1.04, y)
            end,
        }
    end
    return card
end

function COMP.openProfile()
    SCREENMAN:set_input_redirected(PLAYER_1, false)
    SCREENMAN:SetNewScreen("ScreenCompProfile")
end
