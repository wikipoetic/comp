/* comp: the dan index, for searching the library by dan.
 *
 * dan-calc takes a good part of a second per chart and rate, far too slow to
 * ask while searching. So every 4K chart of the library is rated once, in
 * the background, at a few anchor rates (Cache/comp_dan_index.db, shared by
 * all profiles). A search then estimates a chart's dan at any rate between
 * two anchors, following the chart's own overall MSD (which Etterna knows at
 * every rate), and picks the rate closest to the dan asked for. The song
 * panel still shows the exact dan of the rate that is chosen.
 *
 * Lua:
 *   CompDanIndexStep(budgetMs) -> {indexed, total, working, workers}
 *     feeds the index from the main thread (note data has to be loaded
 *     there) for about budgetMs and stores what finished; call it every
 *     frame outside gameplay.
 *   CompDanIndexSearch{lo, hi, tiles, family, rmin, rmax, step}
 *     -> {[chartkey] = {rate, dan, tile}}, count
 *     dans in [lo, hi); tiles: a list of tile names (any of them, empty =
 *     any); family "rice" (default) or "ln"; rates rmin..rmax by step.
 */

#include "Etterna/Globals/global.h"
#include "CompNative.h"

#include "Core/Services/Locator.hpp"
#include "Etterna/Models/Songs/Song.h"
#include "Etterna/Models/StepsAndStyles/Steps.h"
#include "Etterna/Singletons/LuaManager.h"
#include "Etterna/Singletons/SongManager.h"
#include "RageUtil/File/RageFileManager.h"

#include <SQLiteCpp/SQLiteCpp.h>

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

namespace {

// bump when dan-calc or the anchors change: the index is built again
constexpr int INDEX_VERSION = 1;
constexpr std::array<double, 5> ANCHORS{ 0.7, 1.0, 1.3, 1.6, 2.0 };
constexpr int NR = static_cast<int>(ANCHORS.size());

const char* const TILE_NAMES[] = { "jack",	   "tech",		  "speed",
								   "stamina",  "lnhybrid",	  "lntechnical",
								   "lnwalls",  "lnspeed" };
constexpr int NUM_TILES = 8;

// the C side of comp_native.dll (lib.rs)
struct DanResult
{
	int ok;
	int supported;
	int family;
	double raw_dan;
	double confidence;
	char display_name[64];
	char tiles[64];
	char error[160];
};
struct IndexResult
{
	unsigned long long id;
	unsigned rate_index;
	DanResult result;
};
using RequestFn =
  int (*)(unsigned long long, const char*, const double*, size_t, double);
using PollFn = size_t (*)(IndexResult*, size_t);
using CountFn = size_t (*)();

RequestFn requestFn = nullptr;
PollFn pollFn = nullptr;
CountFn pendingFn = nullptr;
CountFn workersFn = nullptr;

struct Entry
{
	int family = -1; // -1 no dan, 0 rice, 1 LN
	std::array<float, NR> dan{};
	std::array<uint8_t, NR> tiles{};   // bit per TILE_NAMES entry
	std::array<int8_t, NR> primary{};  // index into TILE_NAMES, -1 none
	std::array<bool, NR> ok{};
};

struct InFlight
{
	std::string chartkey;
	Entry entry;
	int remaining = NR;
};

std::unique_ptr<SQLite::Database> db;
bool opened = false;
bool broken = false;
std::unordered_map<std::string, Entry> entries;
std::unordered_map<unsigned long long, InFlight> inFlight;
unsigned long long nextId = 1;

// the library's 4K charts and those not indexed yet
std::vector<std::string> library;
std::vector<std::string> todo;
size_t librarySongs = static_cast<size_t>(-1);

auto
TileBits(const char* list, int8_t& primary) -> uint8_t
{
	uint8_t bits = 0;
	primary = -1;
	std::string s(list);
	size_t start = 0;
	while (start <= s.size()) {
		auto end = s.find(',', start);
		if (end == std::string::npos)
			end = s.size();
		const auto name = s.substr(start, end - start);
		for (int i = 0; i < NUM_TILES; ++i) {
			if (name == TILE_NAMES[i]) {
				bits |= static_cast<uint8_t>(1U << i);
				if (primary < 0)
					primary = static_cast<int8_t>(i);
			}
		}
		start = end + 1;
	}
	return bits;
}

auto
Open() -> bool
{
	if (opened)
		return !broken;
	opened = true;
	if (!CompNative::DanCalcLoaded()) {
		broken = true;
		return false;
	}
	requestFn =
	  reinterpret_cast<RequestFn>(CompNative::DanProc("comp_dan_index_request"));
	pollFn = reinterpret_cast<PollFn>(CompNative::DanProc("comp_dan_index_poll"));
	pendingFn =
	  reinterpret_cast<CountFn>(CompNative::DanProc("comp_dan_index_pending"));
	workersFn =
	  reinterpret_cast<CountFn>(CompNative::DanProc("comp_dan_index_workers"));
	if (!requestFn || !pollFn || !pendingFn || !workersFn) {
		broken = true;
		return false;
	}
	auto path = FILEMAN->ResolvePath("/Cache/comp_dan_index.db");
	if (path.size() > 2 && path[0] == '/' && path[2] == ':')
		path.erase(0, 1);
	try {
		db = std::make_unique<SQLite::Database>(
		  path, SQLite::OPEN_READWRITE | SQLite::OPEN_CREATE);
		std::string cols;
		for (int i = 0; i < NR; ++i)
			cols += ", d" + std::to_string(i) + " REAL, t" + std::to_string(i) +
					" INTEGER";
		db->exec("CREATE TABLE IF NOT EXISTS dan_index (chartkey TEXT "
				 "PRIMARY KEY, version INTEGER, family INTEGER" +
				 cols + ")");
		SQLite::Statement q(*db,
							"SELECT * FROM dan_index WHERE version = ?");
		q.bind(1, INDEX_VERSION);
		while (q.executeStep()) {
			Entry e;
			e.family = q.getColumn(2).getInt();
			for (int i = 0; i < NR; ++i) {
				const auto d = q.getColumn(3 + i * 2);
				const auto t = q.getColumn(4 + i * 2).getInt();
				e.ok[i] = !d.isNull();
				e.dan[i] = e.ok[i] ? static_cast<float>(d.getDouble()) : 0.F;
				e.tiles[i] = static_cast<uint8_t>(t & 0xFF);
				e.primary[i] = static_cast<int8_t>((t >> 8) - 1);
			}
			entries.emplace(q.getColumn(0).getString(), e);
		}
		Locator::getLogger()->info("comp: dan index has {} charts",
								   entries.size());
	} catch (std::exception& ex) {
		Locator::getLogger()->warn("comp: dan index unavailable: {}",
								   ex.what());
		db.reset();
		broken = true;
		return false;
	}
	return true;
}

// the library's 4K charts, again when songs were added or removed
void
RefreshLibrary()
{
	const auto& songs = SONGMAN->GetAllSongs();
	if (songs.size() == librarySongs)
		return;
	librarySongs = songs.size();
	library.clear();
	todo.clear();
	std::unordered_map<std::string, bool> seen;
	for (auto* song : songs) {
		for (auto* steps : song->GetAllSteps()) {
			if (steps->m_StepsType != StepsType_dance_single)
				continue;
			const auto& ck = steps->GetChartKey();
			if (ck.empty() || !seen.emplace(ck, true).second)
				continue;
			library.push_back(ck);
			if (entries.find(ck) == entries.end())
				todo.push_back(ck);
		}
	}
	// popped from the back: index in library order
	std::reverse(todo.begin(), todo.end());
	for (const auto& [id, f] : inFlight)
		todo.erase(std::remove(todo.begin(), todo.end(), f.chartkey),
				   todo.end());
}

void
Store(const std::string& chartkey, const Entry& e)
{
	entries[chartkey] = e;
	if (!db)
		return;
	std::string sql = "INSERT OR REPLACE INTO dan_index VALUES (?,?,?";
	for (int i = 0; i < NR; ++i)
		sql += ",?,?";
	sql += ")";
	SQLite::Statement ins(*db, sql);
	ins.bind(1, chartkey);
	ins.bind(2, INDEX_VERSION);
	ins.bind(3, e.family);
	for (int i = 0; i < NR; ++i) {
		if (e.ok[i])
			ins.bind(4 + i * 2, static_cast<double>(e.dan[i]));
		else
			ins.bind(4 + i * 2);
		ins.bind(5 + i * 2, e.tiles[i] | ((e.primary[i] + 1) << 8));
	}
	ins.exec();
}

void
Collect()
{
	IndexResult results[64];
	size_t n;
	std::unique_ptr<SQLite::Transaction> tx;
	while ((n = pollFn(results, 64)) > 0) {
		for (size_t i = 0; i < n; ++i) {
			auto it = inFlight.find(results[i].id);
			if (it == inFlight.end() || results[i].rate_index >= NR)
				continue;
			auto& f = it->second;
			const auto& r = results[i].result;
			const auto k = results[i].rate_index;
			if (r.ok != 0) {
				f.entry.ok[k] = true;
				f.entry.dan[k] = static_cast<float>(r.raw_dan);
				f.entry.tiles[k] = TileBits(r.tiles, f.entry.primary[k]);
				// the family at 1.0x, else the first one found
				if (f.entry.family < 0 || ANCHORS[k] == 1.0)
					f.entry.family = r.family;
			} else {
				f.entry.primary[k] = -1;
			}
			if (--f.remaining == 0) {
				try {
					if (!tx && db)
						tx = std::make_unique<SQLite::Transaction>(*db);
					Store(f.chartkey, f.entry);
				} catch (std::exception& ex) {
					Locator::getLogger()->warn("comp: dan index write: {}",
											   ex.what());
				}
				inFlight.erase(it);
			}
		}
	}
	if (tx) {
		try {
			tx->commit();
		} catch (std::exception& ex) {
			Locator::getLogger()->warn("comp: dan index commit: {}",
									   ex.what());
		}
	}
}

void
Feed(double budgetMs)
{
	using clock = std::chrono::steady_clock;
	const auto start = clock::now();
	// a couple of charts per worker queued: enough to keep them busy, little
	// enough to finish soon after the game stops asking
	const auto keep = workersFn() * NR * 2;
	while (!todo.empty() && pendingFn() < keep) {
		const auto ck = todo.back();
		todo.pop_back();
		if (entries.find(ck) != entries.end())
			continue;
		auto* steps = SONGMAN->GetStepsByChartkey(ck);
		if (steps == nullptr)
			continue;
		const auto text = CompNative::ChartAsOsu(*steps);
		const auto id = nextId++;
		InFlight f;
		f.chartkey = ck;
		if (requestFn(id,
					  text.c_str(),
					  ANCHORS.data(),
					  ANCHORS.size(),
					  CompNative::DAN_OD) != 0)
			inFlight.emplace(id, std::move(f));
		const std::chrono::duration<double, std::milli> spent =
		  clock::now() - start;
		if (spent.count() >= budgetMs)
			break;
	}
}

// a chart's dan at a rate from its anchors, following its overall MSD
auto
Estimate(const Entry& e,
		 const std::array<float, NR>& msd,
		 float msdAt,
		 double rate,
		 float& dan,
		 uint8_t& tiles,
		 int8_t& primary) -> bool
{
	int i = 0;
	while (i < NR - 2 && rate > ANCHORS[i + 1] + 1e-9)
		++i;
	if (!e.ok[i] || !e.ok[i + 1])
		return false;
	const auto span = msd[i + 1] - msd[i];
	double t;
	if (std::abs(span) > 0.01F)
		t = (msdAt - msd[i]) / span;
	else
		t = (rate - ANCHORS[i]) / (ANCHORS[i + 1] - ANCHORS[i]);
	t = std::clamp(t, 0.0, 1.0);
	dan = static_cast<float>(e.dan[i] + (e.dan[i + 1] - e.dan[i]) * t);
	const int near = t < 0.5 ? i : i + 1;
	tiles = e.tiles[near];
	primary = e.primary[near];
	return true;
}

auto
NumberField(lua_State* L, int table, const char* name, double fallback)
  -> double
{
	lua_getfield(L, table, name);
	const auto v = lua_isnumber(L, -1) ? lua_tonumber(L, -1) : fallback;
	lua_pop(L, 1);
	return v;
}

} // namespace

static int
LuaFunc_CompDanIndexStep(lua_State* L)
{
	const auto budget = lua_isnumber(L, 1) ? lua_tonumber(L, 1) : 3.0;
	if (!Open() || SONGMAN == nullptr) {
		lua_pushnil(L);
		return 1;
	}
	RefreshLibrary();
	Collect();
	Feed(budget);
	size_t indexed = 0;
	for (const auto& ck : library)
		if (entries.find(ck) != entries.end())
			++indexed;
	lua_newtable(L);
	lua_pushnumber(L, static_cast<double>(indexed));
	lua_setfield(L, -2, "indexed");
	lua_pushnumber(L, static_cast<double>(library.size()));
	lua_setfield(L, -2, "total");
	lua_pushboolean(L, !todo.empty() || !inFlight.empty());
	lua_setfield(L, -2, "working");
	lua_pushnumber(L, static_cast<double>(workersFn()));
	lua_setfield(L, -2, "workers");
	return 1;
}

static int
LuaFunc_CompDanIndexSearch(lua_State* L)
{
	lua_newtable(L); // results
	if (!lua_istable(L, 1) || !Open() || SONGMAN == nullptr) {
		lua_pushnumber(L, 0);
		return 2;
	}
	const auto lo = NumberField(L, 1, "lo", 0);
	const auto hi = NumberField(L, 1, "hi", 100);
	const auto rmin = std::clamp(NumberField(L, 1, "rmin", 1), 0.7, 2.0);
	const auto rmax =
	  std::clamp(NumberField(L, 1, "rmax", 1), rmin, 2.0);
	const auto step = std::max(0.01, NumberField(L, 1, "step", 0.05));
	lua_getfield(L, 1, "family");
	const int family =
	  (lua_isstring(L, -1) && std::string(lua_tostring(L, -1)) == "ln") ? 1
																		  : 0;
	lua_pop(L, 1);
	uint8_t want = 0;
	lua_getfield(L, 1, "tiles");
	if (lua_istable(L, -1)) {
		const auto n = static_cast<int>(lua_objlen(L, -1));
		for (int i = 1; i <= n; ++i) {
			lua_rawgeti(L, -1, i);
			if (lua_isstring(L, -1)) {
				int8_t unused;
				want |= TileBits(lua_tostring(L, -1), unused);
			}
			lua_pop(L, 1);
		}
	}
	lua_pop(L, 1);

	const auto center = (lo + hi) / 2;
	lua_pushvalue(L, 2); // the results table, at a known index
	const int results = lua_gettop(L);
	int count = 0;
	std::array<float, NR> msd{};
	for (const auto& ck : library) {
		auto it = entries.find(ck);
		if (it == entries.end() || it->second.family != family)
			continue;
		const auto& e = it->second;
		auto* steps = SONGMAN->GetStepsByChartkey(ck);
		if (steps == nullptr)
			continue;
		for (int i = 0; i < NR; ++i)
			msd[i] = steps->GetMSD(static_cast<float>(ANCHORS[i]), Skill_Overall);
		double bestRate = -1;
		float bestDan = 0;
		int8_t bestTile = -1;
		double bestScore = 1e9;
		for (auto r = rmin; r <= rmax + 1e-9; r += step) {
			const auto rate = std::round(r * 100) / 100;
			float dan;
			uint8_t tiles;
			int8_t primary;
			if (!Estimate(e,
						  msd,
						  steps->GetMSD(static_cast<float>(rate), Skill_Overall),
						  rate,
						  dan,
						  tiles,
						  primary))
				continue;
			if (dan < lo || dan >= hi || (want != 0 && (tiles & want) == 0))
				continue;
			// closest to the dan asked for; then closest to 1.0x
			const auto score = std::abs(dan - center) + std::abs(rate - 1) * 1e-3;
			if (score < bestScore) {
				bestScore = score;
				bestRate = rate;
				bestDan = dan;
				bestTile = primary;
				if (want != 0 && primary >= 0 && ((1U << primary) & want) == 0) {
					// the tile asked for, not the chart's first one
					for (int t = 0; t < NUM_TILES; ++t)
						if ((tiles & want) & (1U << t)) {
							bestTile = static_cast<int8_t>(t);
							break;
						}
				}
			}
		}
		if (bestRate < 0)
			continue;
		lua_newtable(L);
		lua_pushnumber(L, bestRate);
		lua_setfield(L, -2, "rate");
		lua_pushnumber(L, bestDan);
		lua_setfield(L, -2, "dan");
		if (bestTile >= 0) {
			lua_pushstring(L, TILE_NAMES[bestTile]);
			lua_setfield(L, -2, "tile");
		}
		lua_setfield(L, results, ck.c_str());
		++count;
	}
	lua_pop(L, 1);
	lua_pushnumber(L, count);
	return 2;
}

static void
LuaFunc_Register_CompDanIndex(lua_State* L)
{
	lua_register(L, "CompDanIndexStep", LuaFunc_CompDanIndexStep);
	lua_register(L, "CompDanIndexSearch", LuaFunc_CompDanIndexSearch);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompDanIndex);
