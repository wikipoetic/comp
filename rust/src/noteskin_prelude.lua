-- The part of Etterna's Lua a noteskin sees while it loads: actors are plain
-- tables (Class, Texture, children) that noteskin_lua.rs reads afterwards.
-- __find(button, element), __kind(path), __source(path), __near(dir, name) and
-- __metric(group, name) come from Rust.

local vars, dirs = {}, {}
function Var(k) return vars[k] end

local actor = {}
actor.__concat = function(a, b)
	local out = setmetatable({}, actor)
	for k, v in pairs(a) do out[k] = v end
	for k, v in pairs(b) do out[k] = v end
	return out
end

local function resolve(name)
	if type(name) ~= "string" or name == "" then return nil end
	return __near(dirs[#dirs] or "", name)
end

Def = setmetatable({}, {__index = function(_, class)
	return function(t)
		t = t or {}
		t.Class = class
		if t.Texture ~= nil then t.Texture = resolve(t.Texture) end
		return setmetatable(t, actor)
	end
end})

local function run(path, ...)
	local chunk, err = loadstring(__source(path), "@" .. path)
	if not chunk then error(err, 0) end
	dirs[#dirs + 1] = path:match("^(.*)[/\\]") or ""
	local got = {pcall(chunk, ...)}
	dirs[#dirs] = nil
	if not got[1] then error(got[2], 0) end
	return got[2]
end

function LoadActor(name, ...)
	local path = resolve(name)
	if path == nil then error("no file " .. tostring(name), 0) end
	local kind = __kind(path)
	if kind == "image" then return Def.Sprite {Texture = path} end
	if kind == "lua" then return run(path, ...) end
	return Def.Actor {}
end

-- what a skin may ask the running game: anything answers with itself
local any = {}
local reverse = false
local thing = setmetatable({}, any)
any.__index = function(_, k)
	if k == "UsingReverse" then return function() return reverse end end
	return function() return thing end
end
any.__call = function() return thing end
any.__concat = function() return "" end
any.__tostring = function() return "" end
for _, n in ipairs {"GAMESTATE", "THEME", "PREFSMAN", "SCREENMAN", "PROFILEMAN", "Sprite", "SOUND", "MESSAGEMAN"} do
	_G[n] = thing
end
PLAYER_1 = "PlayerNumber_P1"
SCREEN_WIDTH, SCREEN_HEIGHT = 854, 480
function color() return {1, 1, 1, 1} end
function Trace() end
Warn = Trace

local loader
local function load_part(button, element)
	local b, e = vars.Button, vars.Element
	vars.Button, vars.Element = button, element
	local ok, t = pcall(type(loader) == "table" and loader.Load or loader)
	vars.Button, vars.Element = b, e
	if not ok then error(t, 0) end
	return t
end

NOTESKIN = {}
function NOTESKIN:GetPath(b, e) return __find(b, e) end
function NOTESKIN:LoadActor(b, e) return load_part(b, e) end
function NOTESKIN:GetMetric(g, n) return __metric(g, n) end
function NOTESKIN:GetMetricA(g, n) return __metric(g, n) end
function NOTESKIN:GetMetricF(g, n) return tonumber(__metric(g, n)) or 0 end
function NOTESKIN:GetMetricI(g, n) return math.floor(tonumber(__metric(g, n)) or 0) end
function NOTESKIN:GetMetricB(g, n) return (tonumber(__metric(g, n)) or 0) ~= 0 end

-- each NoteSkin.lua from the base fallback up, handed the last one's result
function __setup(scripts)
	for _, p in ipairs(scripts) do loader = run(p, loader) or loader end
	return loader ~= nil
end

-- does InitCommand hide it?
local function hidden(t)
	local c = t.InitCommand
	if type(c) == "string" then
		return c:gsub("%s", ""):find("visible,false", 1, true) ~= nil
	end
	if type(c) ~= "function" then return false end
	local shown, rec = true, nil
	rec = setmetatable({}, {__index = function(_, k)
		return function(_, v)
			if k == "visible" then shown = v and true or false end
			return rec
		end
	end})
	pcall(c, rec)
	return not shown
end

-- the pictures an element draws, bottom first, and how far it is turned
function __part(button, element, rev)
	reverse, dirs = rev, {}
	local t = load_part(button, element)
	local out, turn = {}, nil
	local function walk(a, depth)
		if type(a) ~= "table" or a == thing or depth > 8 or hidden(a) then return end
		turn = turn or tonumber(a.BaseRotationZ)
		if a.Texture then out[#out + 1] = a.Texture end
		for _, c in ipairs(a) do walk(c, depth + 1) end
	end
	walk(t, 0)
	return out, turn or 0
end
