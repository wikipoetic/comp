-- comp stats: reads the per-profile SQLite store the engine writes after
-- every play (see src/Etterna/Models/Misc/CompStats.cpp) and turns it into
-- what the stats page, the results panel and the exports show.
-- Everything stays on this PC.

COMP.stats = {}
local S = COMP.stats

S.SKILLS = {"overall", "stream", "jumpstream", "handstream", "stamina", "jackspeed", "chordjack", "technical"}
S.SKILL_NAMES = {
    overall = "Overall", stream = "Stream", jumpstream = "Jumpstream", handstream = "Handstream",
    stamina = "Stamina", jackspeed = "JackSpeed", chordjack = "Chordjack", technical = "Technical",
}
S.PERIODS = {
    {name = "Day", format = "%Y-%m-%d"},
    {name = "Week", format = "%Y-W%W"},
    {name = "Month", format = "%Y-%m"},
}
S.SESSION_GAP = 30 * 60 -- a session ends after 30 idle minutes
S.EXPORT_DIR = "Save/comp_exports/"

local function available()
    return CompStatsQuery ~= nil
end

local function query(sql, params)
    if not available() then return {} end
    return CompStatsQuery(sql, params) or {}
end
S.query = query

-- pull in scores the store hasn't seen (older plays, other installs)
function S.sync()
    if not available() then return 0 end
    return CompStatsSync()
end

local function validSkill(skill)
    for _, s in ipairs(S.SKILLS) do
        if s == skill then return s end
    end
    return "overall"
end

function S.summary()
    local row = query([[
        SELECT COUNT(*) AS plays,
               COALESCE(SUM(seconds), 0) AS seconds,
               AVG(CASE WHEN failed = 0 THEN wife_j4 END) AS mean_wife,
               MAX(CASE WHEN failed = 0 AND valid = 1 THEN ssr_overall END) AS best_ssr,
               COUNT(DISTINCT chartkey) AS charts,
               SUM(marv) AS marv, SUM(perf) AS perf, SUM(great) AS great,
               SUM(good) AS good, SUM(bad) AS bad, SUM(miss) AS miss,
               AVG(sd_offset) AS sd
        FROM plays]])[1] or {}
    local rating = query("SELECT * FROM ratings ORDER BY unix DESC LIMIT 1")[1]
    row.rating = rating
    return row
end

-- rating at the end of each day/week/month: {{label, value, unix}, ...}
function S.ratingSeries(periodIndex, skill)
    local period = S.PERIODS[periodIndex] or S.PERIODS[1]
    skill = validSkill(skill)
    local rows = query(string.format([[
        SELECT strftime('%s', unix, 'unixepoch', 'localtime') AS label,
               MAX(unix) AS unix, %s AS value
        FROM ratings GROUP BY label ORDER BY unix]], period.format, skill))
    return rows
end

-- the rating just before a time and the latest one up to another
local function ratingAt(unix)
    return query("SELECT * FROM ratings WHERE unix <= ? ORDER BY unix DESC LIMIT 1", {unix})[1]
end

-- sessions, newest first: plays, time played, mean Wife3, rating gained, best
function S.sessions(limit)
    local plays = query([[
        SELECT unix, seconds, wife_j4, failed, ssr_overall, title, rate, scorekey
        FROM plays ORDER BY unix]])
    local sessions = {}
    local current
    for _, p in ipairs(plays) do
        local finish = p.unix + (p.seconds or 0)
        if current == nil or p.unix - current.finish > S.SESSION_GAP then
            current = {start = p.unix, finish = finish, plays = 0, seconds = 0, wifeSum = 0, wifeCount = 0, best = nil}
            sessions[#sessions + 1] = current
        end
        current.finish = math.max(current.finish, finish)
        current.plays = current.plays + 1
        current.seconds = current.seconds + (p.seconds or 0)
        if p.failed == 0 and p.wife_j4 ~= nil then
            current.wifeSum = current.wifeSum + p.wife_j4
            current.wifeCount = current.wifeCount + 1
            if current.best == nil or (p.ssr_overall or 0) > (current.best.ssr_overall or 0) then
                current.best = p
            end
        end
    end
    local out = {}
    limit = limit or #sessions
    for i = #sessions, math.max(1, #sessions - limit + 1), -1 do
        local s = sessions[i]
        s.meanWife = s.wifeCount > 0 and s.wifeSum / s.wifeCount or nil
        local before = ratingAt(s.start - 1)
        local after = ratingAt(s.finish)
        if after ~= nil then
            s.ratingGain = after.overall - (before and before.overall or 0)
        end
        out[#out + 1] = s
    end
    return out
end

-- early/late per column over the last N 4K plays that have offsets
function S.columns(lastPlays)
    return query([[
        SELECT c.col AS col, SUM(c.hits) AS hits,
               SUM(c.mean * c.hits) / SUM(c.hits) AS mean,
               SUM(c.early) AS early, SUM(c.late) AS late,
               AVG(c.sd) AS sd
        FROM columns c
        JOIN (SELECT scorekey FROM plays WHERE keys = 4 AND mean_offset IS NOT NULL
              ORDER BY unix DESC LIMIT ?) p ON p.scorekey = c.scorekey
        GROUP BY c.col ORDER BY c.col]], {lastPlays or 200})
end

-- offset SD (consistency) and mean Wife3 per day, oldest first
function S.consistency(days)
    local rows = query([[
        SELECT strftime('%Y-%m-%d', unix, 'unixepoch', 'localtime') AS label,
               AVG(sd_offset) AS sd, AVG(CASE WHEN failed = 0 THEN wife_j4 END) AS wife,
               COUNT(*) AS plays
        FROM plays GROUP BY label ORDER BY label DESC LIMIT ?]], {days or 60})
    local out = {}
    for i = #rows, 1, -1 do out[#out + 1] = rows[i] end
    return out
end

function S.recentPlays(limit)
    return query("SELECT * FROM plays ORDER BY unix DESC LIMIT ?", {limit or 50})
end

-- best earlier play on the same chart and rate (for the results screen)
function S.previousBest(chartkey, rate, excludeScoreKey)
    return query([[
        SELECT * FROM plays WHERE chartkey = ? AND ABS(rate - ?) < 0.001
          AND scorekey <> ? AND failed = 0
        ORDER BY wife_j4 DESC LIMIT 1]], {chartkey, rate, excludeScoreKey or ""})[1]
end

-- rating change caused by a play: the snapshot it wrote vs the one before
function S.ratingChange(unix)
    local after = query("SELECT * FROM ratings WHERE unix = ?", {unix})[1]
    if after == nil then return nil end
    local before = query("SELECT * FROM ratings WHERE unix < ? ORDER BY unix DESC LIMIT 1", {unix})[1]
    local change = {}
    for _, skill in ipairs(S.SKILLS) do
        change[skill] = {
            before = before and before[skill] or 0,
            after = after[skill],
        }
    end
    return change
end

---------------------------------------------------------------------------
-- time in game: how long comp has been running, over every session (not
-- only time in songs). Kept in one small file for the whole install; the
-- system layer calls S.runtimeTick() every frame and it is written every
-- S.RUNTIME_SAVE seconds, so a crash loses at most that much.

S.RUNTIME_FILE = "/Save/comp_runtime.txt"
S.RUNTIME_SAVE = 15

-- survives theme reloads (scripts run again, the Lua state stays): the
-- seconds before this run, and the clock when they were last written
compRuntime = compRuntime or {
    base = tonumber((COMP.readFile(S.RUNTIME_FILE) or ""):match("[%d%.]+")) or 0,
    savedAt = 0, -- GetTimeSinceStart() of the last write; 0 = start of this run
}
local R = compRuntime

-- seconds comp has been running, this session included
function S.totalRuntime()
    return R.base + math.max(0, GetTimeSinceStart() - R.savedAt)
end

function S.runtimeTick()
    local now = GetTimeSinceStart()
    if now - R.savedAt < S.RUNTIME_SAVE then return end
    R.base = R.base + (now - R.savedAt)
    R.savedAt = now
    COMP.writeFile(S.RUNTIME_FILE, string.format("%d\n", math.floor(R.base)))
end

---------------------------------------------------------------------------
-- formatting

function S.formatDuration(seconds)
    seconds = math.floor(seconds or 0)
    local h = math.floor(seconds / 3600)
    local m = math.floor((seconds % 3600) / 60)
    if h > 0 then return string.format("%dh %02dm", h, m) end
    return string.format("%dm %02ds", m, seconds % 60)
end

function S.formatPercent(wife)
    if wife == nil then return "-" end
    return string.format("%.2f%%", wife * 100)
end

function S.formatDate(unix)
    if unix == nil then return "-" end
    local row = query("SELECT strftime('%Y-%m-%d %H:%M', ?, 'unixepoch', 'localtime') AS d", {unix})[1]
    return row and row.d or "-"
end

---------------------------------------------------------------------------
-- export: CSV and JSON of every play, and a self-contained HTML report

local PLAY_COLUMNS = {
    "played_at", "title", "artist", "pack", "difficulty", "keys", "rate", "wife_j4", "wife", "judge",
    "grade", "failed", "valid", "msd", "ssr_overall", "ssr_stream", "ssr_jumpstream", "ssr_handstream",
    "ssr_stamina", "ssr_jackspeed", "ssr_chordjack", "ssr_technical", "marv", "perf", "great", "good",
    "bad", "miss", "mines", "holds_ok", "holds_dropped", "max_combo", "seconds", "mean_offset",
    "sd_offset", "chartkey", "scorekey",
}

local function csvField(v)
    if v == nil then return "" end
    v = tostring(v)
    if v:find('[,"\n]') then v = '"' .. v:gsub('"', '""') .. '"' end
    return v
end

local function stamp()
    local row = query("SELECT strftime('%Y-%m-%d_%H%M%S', 'now', 'localtime') AS s")[1]
    return row and row.s or "export"
end

local function profileName()
    local p = PROFILEMAN:GetProfile(PLAYER_1)
    local name = p and p:GetDisplayName() or ""
    if name == "" then name = "profile" end
    return COMP.safeName(name)
end

function S.exportCSV()
    local lines = {table.concat(PLAY_COLUMNS, ",")}
    for _, p in ipairs(query("SELECT * FROM plays ORDER BY unix")) do
        local fields = {}
        for i, c in ipairs(PLAY_COLUMNS) do fields[i] = csvField(p[c]) end
        lines[#lines + 1] = table.concat(fields, ",")
    end
    local path = S.EXPORT_DIR .. profileName() .. "_scores_" .. stamp() .. ".csv"
    if COMP.writeFile(path, table.concat(lines, "\n") .. "\n") then return path end
end

function S.exportJSON()
    local data = {
        exported = stamp(),
        profile = PROFILEMAN:GetProfile(PLAYER_1):GetDisplayName(),
        plays = query("SELECT * FROM plays ORDER BY unix"),
        ratings = query("SELECT * FROM ratings ORDER BY unix"),
        sessions = {},
        seconds_in_game = math.floor(S.totalRuntime()),
    }
    for _, s in ipairs(S.sessions()) do
        data.sessions[#data.sessions + 1] = {
            start = s.start, finish = s.finish, plays = s.plays, seconds = s.seconds,
            mean_wife = s.meanWife, rating_gain = s.ratingGain,
        }
    end
    local path = S.EXPORT_DIR .. profileName() .. "_stats_" .. stamp() .. ".json"
    if COMP.writeFile(path, COMP.jsonEncode(data)) then return path end
end

local function html(s)
    return tostring(s or ""):gsub("&", "&amp;"):gsub("<", "&lt;"):gsub(">", "&gt;")
end

-- a small inline SVG line chart
local function svgChart(points, width, height, accent)
    if #points < 2 then return "<p class=dim>Not enough data yet.</p>" end
    local lo, hi = math.huge, -math.huge
    for _, p in ipairs(points) do lo = math.min(lo, p.value) hi = math.max(hi, p.value) end
    if hi - lo < 0.5 then hi = lo + 0.5 end
    local coords = {}
    for i, p in ipairs(points) do
        local x = (i - 1) / (#points - 1) * (width - 20) + 10
        local y = height - 10 - (p.value - lo) / (hi - lo) * (height - 20)
        coords[#coords + 1] = string.format("%.1f,%.1f", x, y)
    end
    return string.format(
        '<svg viewBox="0 0 %d %d" width="100%%"><polyline fill="none" stroke="%s" stroke-width="2" points="%s"/>' ..
        '<text x="10" y="14" fill="#9a9aa2" font-size="11">%.2f</text><text x="10" y="%d" fill="#9a9aa2" font-size="11">%.2f</text></svg>',
        width, height, accent, table.concat(coords, " "), hi, height - 2, lo)
end

function S.exportHTML()
    local accent = COMP.getAccentHex()
    local sum = S.summary()
    local r = sum.rating or {}
    local out = {}
    local function add(s) out[#out + 1] = s end
    add("<!DOCTYPE html><html><head><meta charset=utf-8><title>comp stats</title><style>")
    add("body{background:#0b0b0c;color:#e6e6e8;font-family:system-ui,sans-serif;margin:32px auto;max-width:1100px;padding:0 16px}")
    add("h1,h2{font-weight:600}h2{margin-top:36px;border-bottom:1px solid #2a2a2e;padding-bottom:6px}")
    add(".tiles{display:flex;flex-wrap:wrap;gap:12px}.tile{background:#141416;padding:12px 16px;min-width:140px}")
    add(".tile b{display:block;font-size:22px;color:" .. accent .. "}.dim{color:#9a9aa2}")
    add("table{border-collapse:collapse;width:100%}td,th{padding:4px 8px;text-align:left;border-bottom:1px solid #1c1c1f}th{color:#9a9aa2;font-weight:500}")
    add("</style></head><body>")
    add("<h1>comp stats: " .. html(PROFILEMAN:GetProfile(PLAYER_1):GetDisplayName()) .. "</h1>")
    add("<p class=dim>Exported " .. html(stamp()) .. ". Wife3 percentages are normalised to J4.</p>")
    add("<div class=tiles>")
    add(string.format("<div class=tile><b>%.2f</b>Overall rating</div>", r.overall or 0))
    add(string.format("<div class=tile><b>%d</b>Plays</div>", sum.plays or 0))
    add(string.format("<div class=tile><b>%s</b>Time in songs</div>", S.formatDuration(sum.seconds)))
    add(string.format("<div class=tile><b>%s</b>Time in game</div>", S.formatDuration(S.totalRuntime())))
    add(string.format("<div class=tile><b>%s</b>Mean Wife3</div>", S.formatPercent(sum.mean_wife)))
    add(string.format("<div class=tile><b>%d</b>Charts</div>", sum.charts or 0))
    add("</div>")
    add("<h2>Rating over time</h2>")
    add(svgChart(S.ratingSeries(1, "overall"), 1000, 220, accent))
    add("<table><tr><th>Skillset</th><th>Rating</th></tr>")
    for _, skill in ipairs(S.SKILLS) do
        add(string.format("<tr><td>%s</td><td>%.2f</td></tr>", S.SKILL_NAMES[skill], r[skill] or 0))
    end
    add("</table>")
    if COMP.dans ~= nil and COMP.dans.htmlSection ~= nil then add(COMP.dans.htmlSection()) end
    add("<h2>Sessions</h2><table><tr><th>Start</th><th>Plays</th><th>Time</th><th>Mean Wife3</th><th>Rating gained</th><th>Best</th></tr>")
    for _, s in ipairs(S.sessions(50)) do
        add(string.format("<tr><td>%s</td><td>%d</td><td>%s</td><td>%s</td><td>%+.2f</td><td>%s</td></tr>",
            S.formatDate(s.start), s.plays, S.formatDuration(s.seconds), S.formatPercent(s.meanWife),
            s.ratingGain or 0, s.best and html(s.best.title) .. string.format(" (%.2f)", s.best.ssr_overall or 0) or "-"))
    end
    add("</table><h2>Timing by column (last 200 4K plays)</h2><table><tr><th>Column</th><th>Mean</th><th>SD</th><th>Early</th><th>Late</th></tr>")
    for _, c in ipairs(S.columns(200)) do
        add(string.format("<tr><td>%d</td><td>%+.1f ms</td><td>%.1f ms</td><td>%d</td><td>%d</td></tr>",
            c.col + 1, c.mean or 0, c.sd or 0, c.early or 0, c.late or 0))
    end
    add("</table><h2>Recent plays</h2><table><tr><th>Date</th><th>Chart</th><th>Rate</th><th>Wife3</th><th>SSR</th></tr>")
    for _, p in ipairs(S.recentPlays(100)) do
        add(string.format("<tr><td>%s</td><td>%s</td><td>%.2fx</td><td>%s</td><td>%.2f</td></tr>",
            html(p.played_at), html(p.title), p.rate or 1, S.formatPercent(p.wife_j4), p.ssr_overall or 0))
    end
    add("</table><p class=dim>Made by comp. This file works offline.</p></body></html>")
    local path = S.EXPORT_DIR .. profileName() .. "_report_" .. stamp() .. ".html"
    if COMP.writeFile(path, table.concat(out, "\n")) then return path end
end

---------------------------------------------------------------------------
-- song select header: a stats icon left of Search (Ctrl+6 also opens it)

function COMP.openStats()
    local top = SCREENMAN:GetTopScreen()
    if top == nil or top:GetName() ~= "ScreenSelectMusic" then return end
    SCREENMAN:set_input_redirected(PLAYER_1, false)
    SCREENMAN:SetNewScreen("ScreenCompStats")
end

function COMP.extendHeaderIcons(t, actuals, helpers)
    local icons
    for _, child in ipairs(t) do
        if child.Name == "Icons" then icons = child break end
    end
    if icons == nil then return end
    local size = 36 / 1080 * SCREEN_HEIGHT
    local gap = 525 / 1920 * SCREEN_WIDTH
    local function onSongSelect()
        local top = SCREENMAN:GetTopScreen()
        return top ~= nil and top:GetName() == "ScreenSelectMusic"
    end
    icons[#icons + 1] = UIElements.SpriteButton(1, 1, THEME:GetPathG("", "comp stats icon")) .. {
        Name = "CompStats",
        InitCommand = function(self)
            self:halign(1):valign(0)
            self:x(-gap)
            self:zoomto(size, size)
            self:diffusealpha(helpers.disabledButtonAlpha)
            registerActorToColorConfigElement(self, "main", "IconColor")
        end,
        BeginCommand = function(self)
            if not onSongSelect() then return end
            self:diffusealpha(1)
            local button = self
            SCREENMAN:GetTopScreen():AddInputCallback(function(event)
                if event.type ~= "InputEventType_FirstPress" then return end
                if event.char == "6" and INPUTFILTER:IsControlPressed() then
                    button:playcommand("Invoke")
                end
            end)
        end,
        MouseOverCommand = function(self)
            if not onSongSelect() then return end
            self:diffusealpha(helpers.hoverAlpha)
            TOOLTIP:SetText("Stats (Ctrl+6)")
            TOOLTIP:Show()
        end,
        MouseOutCommand = function(self)
            if not onSongSelect() then return end
            self:diffusealpha(1)
            TOOLTIP:Hide()
        end,
        InvokeCommand = function(self)
            if not onSongSelect() then return end
            TOOLTIP:Hide()
            COMP.openStats()
        end,
        MouseDownCommand = function(self)
            self:playcommand("Invoke")
        end,
    }
end
