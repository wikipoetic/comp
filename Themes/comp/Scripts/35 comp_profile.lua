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

-- a hexagon badge: tier colour, a dark inner face and the tier label
function P.badgeActor(size, name)
    local r = size / 2
    local function hex(radius, c)
        local verts = {{{0, 0, 0}, c}}
        for i = 0, 6 do
            local a = math.rad(60 * i - 90)
            verts[#verts + 1] = {{math.cos(a) * radius, math.sin(a) * radius, 0}, c}
        end
        return verts
    end
    return Def.ActorFrame {
        Name = name or "Badge",
        SetBadgeCommand = function(self, params)
            local a = params.achievement
            if a == nil then self:visible(false) return end
            self:visible(true)
            local c = P.tierColor(a)
            local locked = not a.unlocked
            self:GetChild("Rim"):SetVertices(hex(r, locked and color("#2a2a2e") or c))
            self:GetChild("Face"):SetVertices(hex(r * 0.8, color("#101012")))
            self:GetChild("Shine"):SetVertices(hex(r * 0.8, locked and color("#00000000") or {c[1], c[2], c[3], 0.18}))
            local txt = self:GetChild("Label")
            txt:settext(a.label):diffuse(locked and color("#55555c") or c)
            txt:zoom(r / 30):maxwidth(r * 1.25 / (r / 30))
        end,
        Def.ActorMultiVertex {Name = "Rim", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_Fan"} end},
        Def.ActorMultiVertex {Name = "Face", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_Fan"} end},
        Def.ActorMultiVertex {Name = "Shine", InitCommand = function(self) self:SetDrawState {Mode = "DrawMode_Fan"} end},
        LoadFont("Common Large") .. {Name = "Label"},
    }
end

-- The profile card: avatar, name, rating, dan badge, a stats line and
-- the featured badges. w x h, anchored at its top left.
function P.cardActor(w, h, opts)
    opts = opts or {}
    local pad = h * 0.08
    local av = h - pad * 2
    local badgeCount = opts.badges or 5
    local badgeSize = math.min(h * 0.3, (w - av - pad * 3) / (badgeCount + 0.5))
    if h / COMP.ui.S < 140 then badgeSize = h * 0.32 end
    local textX = pad * 2 + av
    local accent = COMP.getAccentColor()
    local U = COMP.ui
    local hp = h / U.S -- height in 1080p pixels, for text sizes
    local small = hp < 140
    local card = Def.ActorFrame {
        Name = opts.name or "ProfileCard",
        InitCommand = function(self) self:playcommand("Refresh") end,
        AvatarChangedMessageCommand = function(self) self:playcommand("Refresh") end,
        CompProfileChangedMessageCommand = function(self) self:playcommand("Refresh") end,
        RefreshCommand = function(self)
            local profile = PROFILEMAN:GetProfile(PLAYER_1)
            if profile == nil then return end
            P.evaluate()
            local e = P.lastEstimate or {}
            self:GetChild("Name"):settext(profile:GetDisplayName())
            self:GetChild("Rating"):settextf("%.2f", profile:GetPlayerRating())
            local dan = self:GetChild("Dan")
            local danText = self:GetChild("DanText")
            if e.dan then
                dan:visible(true):Load(COMP.dans.badgePath(e.dan, e.family))
                dan:zoom(h * 0.3 / dan:GetHeight())
                danText:settext(COMP.dans.name(e.dan, e.family) .. " dan")
            else
                dan:visible(false)
                danText:settext("no dan yet")
            end
            local v = P.cache.values
            self:GetChild("Line"):settextf("%s plays   %s notes   %s", fmtCount(v.plays), fmtCount(v.notes),
                COMP.stats and COMP.stats.formatDuration(v.hours * 3600) or "")
            local featured = P.featured(badgeCount)
            for i = 1, badgeCount do
                self:GetChild("B" .. i):playcommand("SetBadge", {achievement = featured[i]})
            end
            local avatar = self:GetChild("Avatar")
            avatar:Load(getAvatarPath())
            avatar:zoomto(av, av)
        end,
        Def.Quad {
            InitCommand = function(self)
                self:halign(0):valign(0):zoomto(w, h):diffuse(color("#141416"))
            end,
        },
        Def.Quad {
            InitCommand = function(self)
                self:halign(0):valign(0):zoomto(3, h):diffuse(accent)
            end,
        },
        Def.Sprite {
            Name = "Avatar",
            InitCommand = function(self) self:halign(0):valign(0):xy(pad, pad) end,
        },
        LoadFont("Common Large") .. {
            Name = "Name",
            InitCommand = function(self)
                self:halign(0):valign(0):xy(textX, pad):zoom(U.z(hp * 0.15)):diffuse(color("#f0f0f2"))
                self:maxwidth((w - textX - pad - U.px(hp * 0.7)) / self:GetZoom())
            end,
        },
        LoadFont("Common Large") .. {
            Name = "Rating",
            InitCommand = function(self)
                self:halign(1):valign(0):xy(w - pad, pad):zoom(U.z(hp * 0.15)):diffuse(accent)
            end,
        },
        Def.Sprite {
            Name = "Dan",
            InitCommand = function(self) self:halign(0):valign(0.5):xy(textX, h * 0.55) end,
        },
        LoadFont("Common Normal") .. {
            Name = "DanText",
            InitCommand = function(self)
                self:halign(0):valign(0.5):xy(textX + h * 0.42, h * 0.55):zoom(U.z(hp * 0.11)):diffuse(color("#e6e6e8"))
            end,
        },
        LoadFont("Common Normal") .. {
            Name = "Line",
            InitCommand = function(self)
                self:halign(0):valign(1):xy(textX, h - pad):zoom(U.z(hp * 0.085)):diffuse(color("#9a9aa2"))
                self:visible(not small)
                self:maxwidth((w - textX - pad - badgeCount * badgeSize * 1.1) / self:GetZoom())
            end,
        },
    }
    for i = 1, badgeCount do
        card[#card + 1] = P.badgeActor(badgeSize, "B" .. i) .. {
            InitCommand = function(self)
                self:xy(w - pad - badgeSize * 0.5 - (badgeCount - i) * badgeSize * 1.08, h - pad - badgeSize * 0.5)
            end,
        }
    end
    return card
end

function COMP.openProfile()
    SCREENMAN:set_input_redirected(PLAYER_1, false)
    SCREENMAN:SetNewScreen("ScreenCompProfile")
end
