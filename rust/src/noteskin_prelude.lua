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
		if class == "Model" then
			t.Meshes = resolve(t.Meshes)
			t.Materials = resolve(t.Materials)
		end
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
local missing
function NOTESKIN:GetPath(b, e)
	local p = __find(b, e)
	if p == nil then missing = tostring(b) .. " " .. tostring(e) end
	return p
end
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

-- runs a command on an actor's state ({shown=, states=})
local function command(c, st)
	if type(c) == "string" then
		c = c:gsub("%s", "")
		if c:find("visible,false", 1, true) then st.shown = false end
		if c:find("visible,true", 1, true) then st.shown = true end
	end
	if type(c) ~= "function" then return end
	local rec
	rec = setmetatable({}, {__index = function(_, k)
		return function(_, v)
			if k == "visible" then st.shown = v and true or false end
			if k == "SetStateProperties" and type(v) == "table" then st.states = v end
			return rec
		end
	end})
	pcall(c, rec)
end

-- the frames a sprite names (Frame0000, Delay0000, ...) or sets
local function frames_of(a, st)
	local frames, delays = {}, {}
	local function add(f, d)
		f, d = tonumber(f), tonumber(d)
		if f and f >= 0 then
			frames[#frames + 1] = math.floor(f)
			delays[#delays + 1] = math.max(d or 1, 0)
		end
	end
	if st.states then
		for _, s in ipairs(st.states) do
			if type(s) == "table" then add(s.Frame, s.Delay) end
		end
	else
		for i = 0, 255 do
			local f = a[("Frame%04d"):format(i)]
			if f == nil then break end
			add(f, a[("Delay%04d"):format(i)])
		end
	end
	return frames, delays
end

-- the pictures an element draws, bottom first, and how far it is turned.
-- One that only a key press shows counts too: it comes after the first.
function __part(button, element, rev)
	reverse, dirs, missing = rev, {}, nil
	local t = load_part(button, element)
	local out, turn = {}, nil
	local function walk(a, depth)
		if type(a) ~= "table" or a == thing or depth > 8 then return end
		local st = {shown = true}
		command(a.InitCommand, st)
		local before = st.shown
		command(a.PressCommand, st)
		if not before and not st.shown then return end
		turn = turn or tonumber(a.BaseRotationZ)
		local path = a.Texture
		if a.Class == "Model" then path = a.Meshes end
		if path then
			local frames, delays = frames_of(a, st)
			out[#out + 1] = {
				path = path,
				materials = a.Class == "Model" and (a.Materials or path) or nil,
				frames = frames,
				delays = delays,
				press_hides = before and not st.shown,
			}
		end
		for _, c in ipairs(a) do walk(c, depth + 1) end
	end
	walk(t, 0)
	-- not blank on purpose: let the file names have a go
	if #out == 0 and missing then error("no file " .. missing, 0) end
	return out, turn or 0
end
