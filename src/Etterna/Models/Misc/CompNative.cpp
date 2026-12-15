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
#include "CompNative.h"

#include "Core/Services/Locator.hpp"
#include "Etterna/Models/Misc/NoteTypes.h"
#include "Etterna/Models/Misc/TimingData.h"
#include "Etterna/Models/NoteData/NoteData.h"
#include "Etterna/Models/StepsAndStyles/Steps.h"
#include "Etterna/Singletons/GameState.h"
#include "Etterna/Singletons/LuaManager.h"
#include "Etterna/Singletons/SongManager.h"
#include "Etterna/Models/Songs/SongCacheIndex.h"
#include "RageUtil/File/RageFileManager.h"

#include <algorithm>
#include <map>
#include <fstream>
#include <set>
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

/* A path in the game's folder as the OS wants it: ResolvePath gives
 * "/C:/Games/comp/..." on Windows, which file APIs reject. */
auto
NativePath(const std::string& gamePath) -> std::string
{
	auto path = FILEMAN->ResolvePath(gamePath);
	if (path.size() > 2 && path[0] == '/' && path[2] == ':')
		path.erase(0, 1);
	return path;
}

constexpr int EXPECTED_ABI = 6;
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
	unsigned sets_replaced;
	unsigned rate_copies;
};

struct CompDanAsyncResult
{
	unsigned long long id;
	CompDanResult result;
};

using EstimateFn = int (*)(const char*, double, double, CompDanResult*);
using RequestFn = int (*)(unsigned long long, const char*, double, double);
using PollFn = size_t (*)(CompDanAsyncResult*, size_t);
RequestFn requestFn = nullptr;
PollFn pollFn = nullptr;
// request id -> (chartkey, rate)
std::map<unsigned long long, std::pair<std::string, double>> pendingDans;
unsigned long long nextDanId = 1;
using AbiFn = int (*)();
using ConvertStartFn = int (*)(const char*, unsigned);
using ConvertStatusFn = int (*)(CompConvertStatus*);
using ConvertDetectFn = int (*)(char*, size_t);

EstimateFn estimateFn = nullptr;
ConvertStartFn convertStartFn = nullptr;
ConvertStatusFn convertStatusFn = nullptr;
ConvertDetectFn convertDetectFn = nullptr;
bool triedLoading = false;
#ifdef _WIN32
HMODULE danDll = nullptr;
#endif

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
	requestFn =
	  reinterpret_cast<RequestFn>(GetProcAddress(dll, "comp_dan_request"));
	pollFn = reinterpret_cast<PollFn>(GetProcAddress(dll, "comp_dan_poll"));
	convertStartFn =
	  reinterpret_cast<ConvertStartFn>(GetProcAddress(dll, "comp_convert_start"));
	convertStatusFn = reinterpret_cast<ConvertStatusFn>(
	  GetProcAddress(dll, "comp_convert_status"));
	convertDetectFn = reinterpret_cast<ConvertDetectFn>(
	  GetProcAddress(dll, "comp_convert_detect"));
	danDll = dll;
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
	// etar leaves the offset out; add it so times match the music
	const double offset = td->m_fBeat0OffsetInSeconds;
	auto secondsAt = [&](int row) -> double {
		if (etar.empty())
			return 0.0;
		return etar[std::clamp(row, 0, static_cast<int>(etar.size()) - 1)] -
			   offset;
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

auto
CompNative::DanCalcLoaded() -> bool
{
	return LoadDanCalc();
}

auto
CompNative::DanProc(const char* name) -> void*
{
#ifdef _WIN32
	if (!LoadDanCalc() || danDll == nullptr)
		return nullptr;
	return reinterpret_cast<void*>(GetProcAddress(danDll, name));
#else
	return nullptr;
#endif
}

auto
CompNative::ChartAsOsu(Steps& steps) -> std::string
{
	auto text = ChartToOsu(steps);
	// free the note data again unless the chart is the one in use
	if (GAMESTATE == nullptr || GAMESTATE->m_pCurSteps != &steps)
		steps.Compress();
	return text;
}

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

/* CompChartAsOsu(chartkey) -> the chart as Etterna plays it, as .osu
 * text (note times from Etterna's own timing). For checking imports. */
static int
LuaFunc_CompChartAsOsu(lua_State* L)
{
	auto* steps = SONGMAN->GetStepsByChartkey(SArg(1));
	if (steps == nullptr) {
		lua_pushnil(L);
		return 1;
	}
	const auto text = ChartToOsu(*steps);
	lua_pushstring(L, text.c_str());
	return 1;
}

/* CompForgetImportCache(): drop the song cache entries of the import packs.
 * Etterna trusts its cache by default (BlindlyTrustCache), so a re-imported
 * set in a folder of the same name would keep stale data and its notes
 * would fail to load. Without the entries the songs are read from disk. */
static int
LuaFunc_CompForgetImportCache(lua_State* L)
{
	if (SONGINDEX != nullptr) {
		for (const std::string pack : { "osu!lazer", "osu!", "Quaver" }) {
			const auto prefix = "/Songs/" + pack + "/";
			SONGINDEX->DeleteSongFromDBByCondition(
			  "substr(dir, 1, " + std::to_string(prefix.size()) + ") = '" +
			  prefix + "'");
		}
		Locator::getLogger()->info("comp: cleared the song cache of imported packs");
	}
	return 0;
}

/* CompDanRequest(chartkey, rate) -> true if queued. The estimate runs on
 * a worker thread; CompDanPoll() returns finished ones as a list of
 * {chartkey, rate, ok, dan, name, family, tiles, error}. */
static int
LuaFunc_CompDanRequest(lua_State* L)
{
	const std::string chartkey = SArg(1);
	const double rate = lua_isnumber(L, 2) ? lua_tonumber(L, 2) : 1.0;
	auto* steps = LoadDanCalc() && requestFn != nullptr
					? SONGMAN->GetStepsByChartkey(chartkey)
					: nullptr;
	if (steps == nullptr) {
		lua_pushboolean(L, 0);
		return 1;
	}
	const auto text = ChartToOsu(*steps);
	if (GAMESTATE == nullptr || GAMESTATE->m_pCurSteps != steps)
		steps->Compress();
	const auto id = nextDanId++;
	pendingDans[id] = { chartkey, rate };
	lua_pushboolean(L, requestFn(id, text.c_str(), rate, DAN_OD) != 0 ? 1 : 0);
	return 1;
}

static int
LuaFunc_CompDanPoll(lua_State* L)
{
	lua_newtable(L);
	if (pollFn == nullptr)
		return 1;
	CompDanAsyncResult results[32];
	const auto n = pollFn(results, 32);
	int index = 1;
	for (size_t i = 0; i < n; ++i) {
		auto it = pendingDans.find(results[i].id);
		if (it == pendingDans.end())
			continue;
		const auto& r = results[i].result;
		lua_newtable(L);
		lua_pushstring(L, it->second.first.c_str());
		lua_setfield(L, -2, "chartkey");
		lua_pushnumber(L, it->second.second);
		lua_setfield(L, -2, "rate");
		lua_pushboolean(L, r.ok);
		lua_setfield(L, -2, "ok");
		lua_pushnumber(L, r.raw_dan);
		lua_setfield(L, -2, "dan");
		lua_pushstring(L, r.display_name);
		lua_setfield(L, -2, "name");
		lua_pushstring(L, r.family == 1 ? "ln" : "rice");
		lua_setfield(L, -2, "family");
		lua_pushstring(L, r.tiles);
		lua_setfield(L, -2, "tiles");
		lua_pushstring(L, r.error);
		lua_setfield(L, -2, "error");
		lua_rawseti(L, -2, index++);
		pendingDans.erase(it);
	}
	return 1;
}

/* CompImportEtternaProfiles(etternaFolder) -> {names...}, skipped, error
 * Copies every Etterna profile (Etterna.xml with all scores, Editable.ini,
 * Type.ini) into a new comp profile, and Etterna's replays. A profile
 * imported before (same folder) is skipped. The Etterna folder is only
 * read. comp reads the scores like its own; its stats store picks them up
 * when the profile is loaded, and the dan estimate follows. */
static int
LuaFunc_CompImportEtternaProfiles(lua_State* L)
{
	namespace fs = std::filesystem;
	std::error_code ec;
	auto u8 = [](const fs::path& p) {
		const auto s = p.u8string();
		return std::string(s.begin(), s.end());
	};
	const fs::path root = fs::u8path(std::string(SArg(1)));
	const fs::path src = root / "Save" / "LocalProfiles";
	lua_newtable(L);
	if (!fs::is_directory(src, ec)) {
		lua_pushinteger(L, 0);
		lua_pushstring(L, "no Save/LocalProfiles in that folder");
		return 3;
	}
	const fs::path dst = fs::u8path(NativePath("/Save/LocalProfiles/"));
	fs::create_directories(dst, ec);

	// what was imported before: marker files in comp's profiles
	std::set<std::string> done;
	for (const auto& e : fs::directory_iterator(dst, ec)) {
		std::ifstream in(e.path() / "comp_imported_from.txt");
		std::string line;
		if (in && std::getline(in, line))
			done.insert(line);
	}
	auto freeId = [&]() {
		for (int i = 0; i < 99999999; ++i) {
			char buf[16];
			snprintf(buf, sizeof(buf), "%08d", i);
			if (!fs::exists(dst / buf, ec))
				return std::string(buf);
		}
		return std::string();
	};

	int index = 1, skipped = 0;
	for (const auto& e : fs::directory_iterator(src, ec)) {
		const auto xml = e.path() / "Etterna.xml";
		if (!fs::is_regular_file(xml, ec))
			continue;
		const auto key = u8(fs::weakly_canonical(e.path(), ec));
		if (done.count(key) != 0) {
			skipped++;
			continue;
		}
		const auto id = freeId();
		const auto to = dst / id;
		fs::create_directories(to, ec);
		bool ok = true;
		for (const char* f : { "Etterna.xml", "Editable.ini", "Type.ini" }) {
			if (fs::exists(e.path() / f, ec) &&
				!fs::copy_file(e.path() / f, to / f, fs::copy_options::overwrite_existing, ec))
				ok = false;
		}
		if (!ok) {
			fs::remove_all(to, ec);
			continue;
		}
		std::ofstream(to / "comp_imported_from.txt") << key << "\n";
		// the profile's settings (playfield layout, gameplay options):
		// Rebirth's file is the one comp reads, under comp's settings folder
		const auto cfg = e.path() / "Rebirth_settings" / "playerConfig.lua";
		if (fs::is_regular_file(cfg, ec)) {
			for (const char* dir : { "comp_settings", "Rebirth_settings" }) {
				fs::create_directories(to / dir, ec);
				fs::copy_file(cfg, to / dir / "playerConfig.lua", fs::copy_options::overwrite_existing, ec);
			}
		}
		// the name it had in Etterna
		std::string name = id;
		std::ifstream ini(e.path() / "Editable.ini");
		for (std::string line; std::getline(ini, line);) {
			if (line.rfind("DisplayName=", 0) == 0) {
				name = line.substr(12);
				while (!name.empty() && (name.back() == '\r' || name.back() == ' '))
					name.pop_back();
			}
		}
		lua_pushstring(L, name.c_str());
		lua_rawseti(L, -2, index++);
		Locator::getLogger()->info("comp: imported Etterna profile {} as {}", u8(e.path()), id);
	}

	// replays (shared by all profiles), only ones comp doesn't have
	const fs::path rsrc = root / "Save" / "ReplaysV2";
	const fs::path rdst = fs::u8path(NativePath("/Save/ReplaysV2/"));
	if (fs::is_directory(rsrc, ec)) {
		fs::create_directories(rdst, ec);
		for (const auto& r : fs::directory_iterator(rsrc, ec)) {
			if (r.is_regular_file(ec) && !fs::exists(rdst / r.path().filename(), ec))
				fs::copy_file(r.path(), rdst / r.path().filename(), ec);
		}
	}
	// avatars, judgments and toasties, and which ones each profile picked
	// (merged by the theme from Save/comp_settings/etterna_assetsConfig.lua)
	for (const char* kind : { "Avatars", "Judgments", "Toasty" }) {
		const fs::path asrc = root / "Assets" / kind;
		const fs::path adst = fs::u8path(NativePath(std::string("/Assets/") + kind + "/"));
		if (!fs::is_directory(asrc, ec))
			continue;
		fs::create_directories(adst, ec);
		for (const auto& a : fs::recursive_directory_iterator(asrc, ec)) {
			const auto rel = fs::relative(a.path(), asrc, ec);
			if (a.is_directory(ec))
				fs::create_directories(adst / rel, ec);
			else if (!fs::exists(adst / rel, ec))
				fs::copy_file(a.path(), adst / rel, ec);
		}
	}
	const auto assets = root / "Save" / "Rebirth_settings" / "assetsConfig.lua";
	if (fs::is_regular_file(assets, ec)) {
		const fs::path cdir = fs::u8path(NativePath("/Save/comp_settings/"));
		fs::create_directories(cdir, ec);
		fs::copy_file(assets, cdir / "etterna_assetsConfig.lua", fs::copy_options::overwrite_existing, ec);
	}
	FILEMAN->FlushDirCache("/Save/");
	FILEMAN->FlushDirCache("/Assets/");
	lua_pushinteger(L, skipped);
	lua_pushnil(L);
	return 3;
}

/* CompFolderExists(path) -> true for an existing folder (any path) */
static int
LuaFunc_CompFolderExists(lua_State* L)
{
	std::error_code ec;
	lua_pushboolean(L, std::filesystem::is_directory(std::filesystem::u8path(std::string(SArg(1))), ec) ? 1 : 0);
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
	const auto songs = NativePath("/Songs/");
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
	setNumber("replaced", s.sets_replaced);
	setNumber("rateCopies", s.rate_copies);
	setString("phase", s.phase);
	setString("lastError", s.last_error);
	setString("found", s.found);
	return 1;
}

/* Copies an image into Assets/Avatars (keeping its name, adding " (2)" etc.
 * if another picture has it) and returns the new file name, or "" on
 * failure. */
static std::string
AddAvatarFile(const std::filesystem::path& src)
{
	namespace fs = std::filesystem;
	std::error_code ec;
	if (!fs::is_regular_file(src, ec))
		return "";
	auto ext = src.extension().wstring();
	std::transform(ext.begin(), ext.end(), ext.begin(), ::towlower);
	if (ext != L".png" && ext != L".jpg" && ext != L".jpeg")
		return "";
	const fs::path dir = fs::u8path(NativePath("/Assets/Avatars/"));
	fs::create_directories(dir, ec);

	const auto stem = src.stem().wstring();
	fs::path dst = dir / (stem + ext);
	for (int n = 2; fs::exists(dst, ec); ++n) {
		// the same picture added before: use it again
		if (fs::file_size(dst, ec) == fs::file_size(src, ec))
			break;
		dst = dir / (stem + L" (" + std::to_wstring(n) + L")" + ext);
	}
	if (!fs::exists(dst, ec) && !fs::copy_file(src, dst, ec)) {
		Locator::getLogger()->warn("comp: could not copy avatar: {}",
								   ec.message());
		return "";
	}
	auto utf8 = [](const std::u8string& u) {
		return std::string(u.begin(), u.end());
	};
	Locator::getLogger()->info("comp: added avatar {}", utf8(dst.u8string()));
	// the game caches folder listings: without this the avatar page
	// wouldn't see the new file
	FILEMAN->FlushDirCache("/Assets/Avatars/");
	return utf8(dst.filename().u8string());
}

/* CompAddAvatarFile(path) -> file name in Assets/Avatars, or nil */
static int
LuaFunc_CompAddAvatarFile(lua_State* L)
{
	const auto name = AddAvatarFile(std::filesystem::u8path(std::string(SArg(1))));
	if (name.empty())
		lua_pushnil(L);
	else
		lua_pushstring(L, name.c_str());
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
	const auto name = picked ? AddAvatarFile(std::filesystem::path(file)) : "";
	if (name.empty())
		lua_pushnil(L);
	else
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
	lua_register(L, "CompImportEtternaProfiles", LuaFunc_CompImportEtternaProfiles);
	lua_register(L, "CompFolderExists", LuaFunc_CompFolderExists);
	lua_register(L, "CompDanRequest", LuaFunc_CompDanRequest);
	lua_register(L, "CompDanPoll", LuaFunc_CompDanPoll);
	lua_register(L, "CompAddAvatarFile", LuaFunc_CompAddAvatarFile);
	lua_register(L, "CompChartAsOsu", LuaFunc_CompChartAsOsu);
	lua_register(L, "CompForgetImportCache", LuaFunc_CompForgetImportCache);
	lua_register(L, "CompImportDetect", LuaFunc_CompImportDetect);
	lua_register(L, "CompImportStart", LuaFunc_CompImportStart);
	lua_register(L, "CompImportStatus", LuaFunc_CompImportStatus);
	lua_register(L, "CompDanEstimate", LuaFunc_CompDanEstimate);
	lua_register(L, "CompDanAvailable", LuaFunc_CompDanAvailable);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompDan);
