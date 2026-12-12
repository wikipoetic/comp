/* comp: comp_native.dll (extern/comp-native, Rust) on first use from the
 * Program folder:
 *  - chart dans from mania-tracker's dan-calc (MIT);
 *  - the map importer for osu!lazer, osu! and Quaver (see convert.rs).
 *
 * Dans: A chart is
 * turned into minimal .osu text (OD 8, the spec's OD) and estimated at a
 * rate. Without the DLL, CompDanEstimate returns nil and the theme says the
 * dan estimate is unavailable; nothing else depends on it.
 *
 * Lua: CompDanEstimate(chartkey, rate) ->
 *   {dan = raw dan, name = "7-", tiles = "speed,tech", family = "rice"|"ln",
 *    confidence = n} or nil, reason
 *
 * Importer:
 *   CompImportDetect() -> "osu!lazer, osu!, Quaver" (games found)
 *   CompImportStart(sources) -> true if started (1 lazer, 2 osu!, 4 Quaver)
 *   CompImportStatus() -> {running, finished, total, done, imported,
 *     skipped, charts, errors, phase, lastError, found} */

#include "Etterna/Globals/global.h"

#include "Core/Services/Locator.hpp"
#include "Etterna/Models/Misc/NoteTypes.h"
#include "Etterna/Models/Misc/TimingData.h"
#include "Etterna/Models/NoteData/NoteData.h"
#include "Etterna/Models/StepsAndStyles/Steps.h"
#include "Etterna/Singletons/GameState.h"
#include "Etterna/Singletons/LuaManager.h"
#include "Etterna/Singletons/SongManager.h"
#include "RageUtil/File/RageFileManager.h"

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
#include <commdlg.h>
#include "archutils/Win32/GraphicsWindow.h"
#pragma comment(lib, "comdlg32.lib")
#endif
#include <filesystem>

namespace {

constexpr int EXPECTED_ABI = 3;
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

struct CompConvertStatus
{
	int running;
	int finished;
	unsigned sets_total;
	unsigned sets_done;
	unsigned sets_imported;
	unsigned sets_skipped;
	unsigned charts;
	unsigned errors;
	char phase[96];
	char last_error[256];
	char found[96];
};

using EstimateFn = int (*)(const char*, double, double, CompDanResult*);
using AbiFn = int (*)();
using ConvertStartFn = int (*)(const char*, unsigned);
using ConvertStatusFn = int (*)(CompConvertStatus*);
using ConvertDetectFn = int (*)(char*, size_t);

EstimateFn estimateFn = nullptr;
ConvertStartFn convertStartFn = nullptr;
ConvertStatusFn convertStatusFn = nullptr;
ConvertDetectFn convertDetectFn = nullptr;
bool triedLoading = false;

auto
LoadDanCalc() -> bool
{
	if (triedLoading)
		return estimateFn != nullptr;
	triedLoading = true;
#ifdef _WIN32
	HMODULE dll = LoadLibraryA("comp_native.dll");
	if (dll == nullptr) {
		Locator::getLogger()->warn("comp: comp_native.dll not found");
		return false;
	}
	auto abi = reinterpret_cast<AbiFn>(GetProcAddress(dll, "comp_dan_abi"));
	auto fn =
	  reinterpret_cast<EstimateFn>(GetProcAddress(dll, "comp_dan_estimate"));
	if (abi == nullptr || fn == nullptr || abi() != EXPECTED_ABI) {
		Locator::getLogger()->warn(
		  "comp: comp_native.dll is from another version");
		return false;
	}
	estimateFn = fn;
	convertStartFn =
	  reinterpret_cast<ConvertStartFn>(GetProcAddress(dll, "comp_convert_start"));
	convertStatusFn = reinterpret_cast<ConvertStatusFn>(
	  GetProcAddress(dll, "comp_convert_status"));
	convertDetectFn = reinterpret_cast<ConvertDetectFn>(
	  GetProcAddress(dll, "comp_convert_detect"));
	Locator::getLogger()->info("comp: comp_native.dll loaded");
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

/* CompDanAvailable() -> true when comp_native.dll is present and matches */
static int
LuaFunc_CompDanAvailable(lua_State* L)
{
	lua_pushboolean(L, LoadDanCalc() ? 1 : 0);
	return 1;
}

static int
LuaFunc_CompImportDetect(lua_State* L)
{
	char buf[96] = {};
	if (LoadDanCalc() && convertDetectFn != nullptr)
		convertDetectFn(buf, sizeof(buf));
	lua_pushstring(L, buf);
	return 1;
}

static int
LuaFunc_CompImportStart(lua_State* L)
{
	const auto sources = static_cast<unsigned>(IArg(1));
	if (!LoadDanCalc() || convertStartFn == nullptr) {
		lua_pushboolean(L, 0);
		return 1;
	}
	// comp's own Songs folder; the source games' folders are only read
	auto songs = FILEMAN->ResolvePath("/Songs/");
	// ResolvePath gives "/C:/Games/comp/Songs/" on Windows
	if (songs.size() > 2 && songs[0] == '/' && songs[2] == ':')
		songs.erase(0, 1);
	Locator::getLogger()->info("comp: importing maps into {}", songs);
	lua_pushboolean(L, convertStartFn(songs.c_str(), sources) != 0 ? 1 : 0);
	return 1;
}

static int
LuaFunc_CompImportStatus(lua_State* L)
{
	CompConvertStatus s{};
	if (!LoadDanCalc() || convertStatusFn == nullptr ||
		convertStatusFn(&s) == 0) {
		lua_pushnil(L);
		return 1;
	}
	lua_newtable(L);
	auto setNumber = [&](const char* k, double v) {
		lua_pushnumber(L, v);
		lua_setfield(L, -2, k);
	};
	auto setString = [&](const char* k, const char* v) {
		lua_pushstring(L, v);
		lua_setfield(L, -2, k);
	};
	lua_pushboolean(L, s.running);
	lua_setfield(L, -2, "running");
	lua_pushboolean(L, s.finished);
	lua_setfield(L, -2, "finished");
	setNumber("total", s.sets_total);
	setNumber("done", s.sets_done);
	setNumber("imported", s.sets_imported);
	setNumber("skipped", s.sets_skipped);
	setNumber("charts", s.charts);
	setNumber("errors", s.errors);
	setString("phase", s.phase);
	setString("lastError", s.last_error);
	setString("found", s.found);
	return 1;
}

/* CompPickAvatar() -> file name in Assets/Avatars, or nil if cancelled.
 * Opens the system file picker for an image and copies it into the game's
 * avatar folder, so players never have to touch the game files. */
static int
LuaFunc_CompPickAvatar(lua_State* L)
{
#ifdef _WIN32
	wchar_t file[MAX_PATH * 4] = {};
	OPENFILENAMEW ofn{};
	ofn.lStructSize = sizeof(ofn);
	ofn.hwndOwner = GraphicsWindow::GetHwnd();
	ofn.lpstrFilter = L"Images (*.png, *.jpg, *.jpeg)\0*.png;*.jpg;*.jpeg\0";
	ofn.lpstrFile = file;
	ofn.nMaxFile = static_cast<DWORD>(std::size(file));
	ofn.lpstrTitle = L"Choose an avatar";
	// OFN_NOCHANGEDIR: the game relies on its working directory
	ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR |
				OFN_HIDEREADONLY | OFN_EXPLORER;
	const auto picked = GetOpenFileNameW(&ofn) != 0;
	// a fullscreen game may have been minimised by the dialog
	if (auto* hwnd = GraphicsWindow::GetHwnd()) {
		ShowWindow(hwnd, SW_RESTORE);
		SetForegroundWindow(hwnd);
	}
	if (!picked) {
		lua_pushnil(L);
		return 1;
	}
	namespace fs = std::filesystem;
	std::error_code ec;
	const fs::path src(file);
	const fs::path dir = fs::u8path(FILEMAN->ResolvePath("/Assets/Avatars/"));
	fs::create_directories(dir, ec);

	// keep the name; add " (2)" etc. if another picture has it already
	auto stem = src.stem().wstring();
	auto ext = src.extension().wstring();
	std::transform(ext.begin(), ext.end(), ext.begin(), ::towlower);
	fs::path dst = dir / (stem + ext);
	for (int n = 2; fs::exists(dst, ec); ++n) {
		if (fs::file_size(dst, ec) == fs::file_size(src, ec) &&
			fs::equivalent(dst, src, ec) == false) {
			// same size: likely the same picture added before; reuse it
			break;
		}
		dst = dir / (stem + L" (" + std::to_wstring(n) + L")" + ext);
	}
	if (!fs::exists(dst, ec) && !fs::copy_file(src, dst, ec)) {
		Locator::getLogger()->warn("comp: could not copy avatar: {}",
								   ec.message());
		lua_pushnil(L);
		return 1;
	}
	auto utf8 = [](const std::u8string& u) {
		return std::string(u.begin(), u.end());
	};
	Locator::getLogger()->info("comp: added avatar {}", utf8(dst.u8string()));
	const auto name = utf8(dst.filename().u8string());
	lua_pushstring(L, name.c_str());
	return 1;
#else
	lua_pushnil(L);
	return 1;
#endif
}

static void
LuaFunc_Register_CompDan(lua_State* L)
{
	lua_register(L, "CompPickAvatar", LuaFunc_CompPickAvatar);
	lua_register(L, "CompImportDetect", LuaFunc_CompImportDetect);
	lua_register(L, "CompImportStart", LuaFunc_CompImportStart);
	lua_register(L, "CompImportStatus", LuaFunc_CompImportStatus);
	lua_register(L, "CompDanEstimate", LuaFunc_CompDanEstimate);
	lua_register(L, "CompDanAvailable", LuaFunc_CompDanAvailable);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompDan);
