/* comp: chart dans from mania-tracker's dan-calc (extern/comp-dan, MIT).
 *
 * comp_dan.dll is loaded on first use from the Program folder. A chart is
 * turned into minimal .osu text (OD 8, the spec's OD) and estimated at a
 * rate. Without the DLL, CompDanEstimate returns nil and the theme says the
 * dan estimate is unavailable; nothing else depends on it.
 *
 * Lua: CompDanEstimate(chartkey, rate) ->
 *   {dan = raw dan, name = "7-", tiles = "speed,tech", family = "rice"|"ln",
 *    confidence = n} or nil, reason */

#include "Etterna/Globals/global.h"

#include "Core/Services/Locator.hpp"
#include "Etterna/Models/Misc/NoteTypes.h"
#include "Etterna/Models/Misc/TimingData.h"
#include "Etterna/Models/NoteData/NoteData.h"
#include "Etterna/Models/StepsAndStyles/Steps.h"
#include "Etterna/Singletons/GameState.h"
#include "Etterna/Singletons/LuaManager.h"
#include "Etterna/Singletons/SongManager.h"

#include <algorithm>
#include <cmath>
#include <sstream>
#include <string>
#include <vector>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

namespace {

constexpr int EXPECTED_ABI = 2;
constexpr double DAN_OD = 8.0;

struct CompDanResult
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

using EstimateFn = int (*)(const char*, double, double, CompDanResult*);
using AbiFn = int (*)();

EstimateFn estimateFn = nullptr;
bool triedLoading = false;

auto
LoadDanCalc() -> bool
{
	if (triedLoading)
		return estimateFn != nullptr;
	triedLoading = true;
#ifdef _WIN32
	HMODULE dll = LoadLibraryA("comp_dan.dll");
	if (dll == nullptr) {
		Locator::getLogger()->warn("comp dans: comp_dan.dll not found");
		return false;
	}
	auto abi = reinterpret_cast<AbiFn>(GetProcAddress(dll, "comp_dan_abi"));
	auto fn =
	  reinterpret_cast<EstimateFn>(GetProcAddress(dll, "comp_dan_estimate"));
	if (abi == nullptr || fn == nullptr || abi() != EXPECTED_ABI) {
		Locator::getLogger()->warn(
		  "comp dans: comp_dan.dll is from another version");
		return false;
	}
	estimateFn = fn;
	Locator::getLogger()->info("comp dans: dan-calc loaded");
	return true;
#else
	return false;
#endif
}

struct HitObject
{
	int column;
	long long start;
	long long end; // -1 for a tap
};

// minimal osu!mania file: the notes, one timing point, OD 8
auto
ChartToOsu(Steps& steps) -> std::string
{
	NoteData nd;
	steps.GetNoteData(nd);
	auto* td = steps.GetTimingData();
	const int keys = nd.GetNumTracks();

	// seconds at every row up to the last hold end (as the calculator does)
	int lastRow = 0;
	for (int t = 0; t < keys; ++t)
		for (auto it = nd.begin(t); it != nd.end(t); ++it)
			lastRow = std::max(lastRow, it->first + std::max(0, it->second.iDuration));
	const auto& etar = td->BuildAndGetEtar(lastRow + 1);
	auto secondsAt = [&](int row) -> double {
		if (etar.empty())
			return 0.0;
		return etar[std::clamp(row, 0, static_cast<int>(etar.size()) - 1)];
	};

	std::vector<HitObject> objects;
	for (int t = 0; t < keys; ++t) {
		for (auto it = nd.begin(t); it != nd.end(t); ++it) {
			const auto& tn = it->second;
			const int row = it->first;
			if (tn.type != TapNoteType_Tap && tn.type != TapNoteType_HoldHead &&
				tn.type != TapNoteType_Lift)
				continue;
			const auto start = std::llround(secondsAt(row) * 1000.0);
			long long end = -1;
			if (tn.type == TapNoteType_HoldHead && tn.iDuration > 0) {
				end = std::llround(secondsAt(row + tn.iDuration) * 1000.0);
			}
			objects.push_back({ t, start, end });
		}
	}
	std::sort(objects.begin(), objects.end(), [](const auto& a, const auto& b) {
		return a.start < b.start || (a.start == b.start && a.column < b.column);
	});
	long long shift = 0;
	if (!objects.empty() && objects.front().start < 0)
		shift = -objects.front().start;

	const double bpm = std::max(1.0F, td->GetBPMAtBeat(0.F));
	std::ostringstream osu;
	osu << "osu file format v14\n\n[General]\nMode: 3\n\n"
		<< "[Metadata]\nTitle:comp\nArtist:comp\nVersion:" << steps.GetChartKey()
		<< "\n\n[Difficulty]\nHPDrainRate:8\nCircleSize:" << keys
		<< "\nOverallDifficulty:" << DAN_OD
		<< "\nApproachRate:5\nSliderMultiplier:1\nSliderTickRate:1\n\n"
		<< "[TimingPoints]\n0," << 60000.0 / bpm << ",4,1,0,100,1,0\n\n"
		<< "[HitObjects]\n";
	for (const auto& o : objects) {
		const int x = static_cast<int>((o.column + 0.5) * 512.0 / keys);
		if (o.end >= 0)
			osu << x << ",192," << o.start + shift << ",128,0," << o.end + shift
				<< ":0:0:0:0:\n";
		else
			osu << x << ",192," << o.start + shift << ",1,0,0:0:0:0:\n";
	}
	return osu.str();
}

} // namespace

static int
LuaFunc_CompDanEstimate(lua_State* L)
{
	const std::string chartkey = SArg(1);
	const double rate = lua_isnumber(L, 2) ? lua_tonumber(L, 2) : 1.0;
	if (!LoadDanCalc()) {
		lua_pushnil(L);
		lua_pushstring(L, "dan-calc not available");
		return 2;
	}
	auto* steps = SONGMAN->GetStepsByChartkey(chartkey);
	if (steps == nullptr) {
		lua_pushnil(L);
		lua_pushstring(L, "chart not loaded");
		return 2;
	}
	const auto text = ChartToOsu(*steps);
	// free the note data again unless the chart is the one in use
	if (GAMESTATE == nullptr || GAMESTATE->m_pCurSteps != steps)
		steps->Compress();

	CompDanResult r{};
	estimateFn(text.c_str(), rate, DAN_OD, &r);
	if (r.ok == 0) {
		lua_pushnil(L);
		lua_pushstring(L, r.error);
		return 2;
	}
	lua_newtable(L);
	lua_pushnumber(L, r.raw_dan);
	lua_setfield(L, -2, "dan");
	lua_pushstring(L, r.display_name);
	lua_setfield(L, -2, "name");
	lua_pushstring(L, r.tiles);
	lua_setfield(L, -2, "tiles");
	lua_pushstring(L, r.family == 1 ? "ln" : "rice");
	lua_setfield(L, -2, "family");
	lua_pushnumber(L, r.confidence);
	lua_setfield(L, -2, "confidence");
	return 1;
}

/* CompDanAvailable() -> true when comp_dan.dll is present and matches */
static int
LuaFunc_CompDanAvailable(lua_State* L)
{
	lua_pushboolean(L, LoadDanCalc() ? 1 : 0);
	return 1;
}

static void
LuaFunc_Register_CompDan(lua_State* L)
{
	lua_register(L, "CompDanEstimate", LuaFunc_CompDanEstimate);
	lua_register(L, "CompDanAvailable", LuaFunc_CompDanAvailable);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompDan);
