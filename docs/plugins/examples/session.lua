-- Session: what you played since you started comp, on the title screen and
-- the results, and a bar for your last 40 hits during a play.

local plays, notes, best = 0, 0, nil
local hits = {}

local function forget_hits() hits = {} end

return {
	name = "Session",
	about = "Plays, notes and best score since comp started",
	version = "1.0",
	options = {
		{ key = "bar", title = "Early/late bar", explain = "Your last 40 hits as ticks at the bottom of the screen." },
		{ key = "width", title = "Bar width", choices = { 200, 300, 400 }, default = 300 },
	},

	start = forget_hits,

	judge = function(e)
		if not e.offset then return end
		hits[#hits + 1] = e.offset
		if #hits > 40 then table.remove(hits, 1) end
	end,

	play = function(c)
		if not options.bar then return end
		local mid, y = c.w / 2, c.h - 40
		draw.rect(mid - 1, y - 10, 2, 20, "text", 0.6)
		for i, ms in ipairs(hits) do
			local x = mid + ms / 180 * options.width / 2
			draw.rect(x - 1, y - 7, 2, 14, "accent", i / #hits)
		end
	end,

	finish = function(c)
		if c.kind ~= "play" or c.gave_up then return end
		plays = plays + 1
		for name, n in pairs(c.judgments) do
			if name ~= "miss" and name ~= "mine" then notes = notes + n end
		end
		if not best or c.wife > best then best = c.wife end
	end,

	menu = function(c)
		if c.screen ~= "title" or plays == 0 then return end
		local line = string.format("%d plays, %d notes, best %.2f%%", plays, notes, best)
		draw.text(line, c.w / 2, c.h - 30, 16, { color = "dim", align = "center" })
	end,
}
