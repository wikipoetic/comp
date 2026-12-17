/* comp: osu! skins (.osk) as comp skins.
 *
 * The C++ side only moves files and reads pictures. The theme (Scripts/
 * 44 comp_osk.lua) reads skin.ini and builds a noteskin from the pictures.
 *
 * Lua:
 *   CompOskFind() -> {{path, name, kind = "osk"|"folder", where}, ...}
 *       .osk/.zip files and skin folders in comp's Skins folder, Downloads,
 *       osu!lazer's exports and osu! (stable)'s Skins folder
 *   CompOskPick() -> path or nil
 *       system file picker for a .osk/.zip or a skin folder's skin.ini
 *   CompOskUnpack(path, replace) -> "/Save/comp_osk/<name>/", name | nil, err
 *       unzips a .osk (or copies a skin folder) into a new folder (or over
 *       the old one with replace); pictures and .ini only,
 *       every name lower case, a single top folder stripped
 *   CompOskImage(src, dstNoExt, width) -> file name, w, h | nil
 *       copies a picture next to dstNoExt; width > 0 adds "(res WxH)" so
 *       the game draws it width units wide whatever its pixel size
 *   CompOskSheet(dst, {src, ...}) -> true | nil
 *       stacks pictures into one 1xN sprite sheet (judgment images)
 *   CompOskStrip(src, dstNoExt, {colour, ...}, width) -> file, w, h, sw, sh
 *       a picture repainted once per colour (the skin editor's note colours)
 *   CompOskCopyDir(srcGame, dstGame) -> true | nil
 *       copies a skin folder ("Save as a new skin")
 *   CompOskRemove(gamePath) -> true | nil
 *       deletes a picture in a comp skin's img folder (old colour strips)
 *   CompOskRemoveDir(gamePath) -> true | nil
 *       deletes a comp skin's folder or its raw pictures (deleting a skin)
 *
 * Paths given by Lua are game paths ("/Save/..."), except the source of
 * CompOskUnpack, which is a path on disk. */

#include "Etterna/Globals/global.h"

#include "Core/Services/Locator.hpp"
#include "Etterna/Singletons/LuaManager.h"
#include "RageUtil/File/RageFileManager.h"

#include "RageUtil/File/RageFile.h"
#include "RageUtil/File/RageFileDriverMemory.h"
#include "RageUtil/File/RageFileDriverZip.h"
#include <stb/stb_image.h>
#include <stb/stb_image_write.h>

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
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

namespace fs = std::filesystem;

namespace {

constexpr std::uintmax_t MAX_FILE = 64ull << 20;   // one picture
constexpr std::uintmax_t MAX_TOTAL = 512ull << 20; // a whole skin

auto
Utf8(const fs::path& p) -> std::string
{
	const auto u = p.u8string();
	return std::string(u.begin(), u.end());
}

auto
NativePath(const std::string& gamePath) -> fs::path
{
	auto path = FILEMAN->ResolvePath(gamePath);
	if (path.size() > 2 && path[0] == '/' && path[2] == ':')
		path.erase(0, 1);
	return fs::u8path(path);
}

auto
Lower(std::string s) -> std::string
{
	std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) {
		return static_cast<char>(std::tolower(c));
	});
	return s;
}

auto
ReadBytes(const fs::path& p, std::vector<unsigned char>& out) -> bool
{
	std::error_code ec;
	const auto size = fs::file_size(p, ec);
	if (ec || size > MAX_TOTAL)
		return false;
	std::ifstream f(p, std::ios::binary);
	if (!f)
		return false;
	out.resize(static_cast<size_t>(size));
	return size == 0 ||
		   static_cast<bool>(f.read(reinterpret_cast<char*>(out.data()),
									static_cast<std::streamsize>(size)));
}

auto
WriteBytes(const fs::path& p, const void* data, size_t size) -> bool
{
	std::error_code ec;
	fs::create_directories(p.parent_path(), ec);
	std::ofstream f(p, std::ios::binary | std::ios::trunc);
	if (!f)
		return false;
	f.write(static_cast<const char*>(data), static_cast<std::streamsize>(size));
	return static_cast<bool>(f);
}

// the files a skin needs; anything else in a .osk is left out
auto
WantedFile(const std::string& lowerName) -> bool
{
	for (const char* ext : {".png", ".jpg", ".jpeg", ".ini"}) {
		const std::string e(ext);
		if (lowerName.size() > e.size() &&
			lowerName.compare(lowerName.size() - e.size(), e.size(), e) == 0)
			return true;
	}
	return false;
}

// "a\\b/../c" -> "" (rejected); "Mania\\Note1.PNG" -> "mania/note1.png"
auto
SafeRelative(std::string name) -> std::string
{
	std::replace(name.begin(), name.end(), '\\', '/');
	if (name.empty() || name[0] == '/' || name.find(':') != std::string::npos)
		return "";
	size_t start = 0;
	while (start <= name.size()) {
		const auto end = name.find('/', start);
		const auto part =
		  name.substr(start, end == std::string::npos ? std::string::npos
													  : end - start);
		if (part == "..")
			return "";
		if (end == std::string::npos)
			break;
		start = end + 1;
	}
	return Lower(name);
}

auto
SafeFolderName(std::string name) -> std::string
{
	for (auto& c : name)
		if (std::string("\\/:*?\"<>|").find(c) != std::string::npos ||
			static_cast<unsigned char>(c) < 32)
			c = '_';
	while (!name.empty() && (name.back() == ' ' || name.back() == '.'))
		name.pop_back();
	return name.empty() ? "skin" : name;
}

// the folder every name sits in, when there is exactly one ("Skin/x.png")
auto
CommonTopFolder(const std::vector<std::string>& names) -> std::string
{
	std::string top;
	for (const auto& n : names) {
		const auto slash = n.find('/');
		if (slash == std::string::npos)
			return "";
		const auto first = n.substr(0, slash + 1);
		if (top.empty())
			top = first;
		else if (top != first)
			return "";
	}
	return top;
}

// every file in a zip, recursively ("/a/b.png")
void
ZipFiles(RageFileDriverZip& zip, const std::string& dir,
		 std::vector<std::string>& out, int depth)
{
	std::vector<std::string> list;
	zip.GetDirListing(dir + "*", list, ONLY_FILE, true);
	out.insert(out.end(), list.begin(), list.end());
	if (depth >= 4)
		return;
	list.clear();
	zip.GetDirListing(dir + "*", list, ONLY_DIR, true);
	for (const auto& d : list)
		ZipFiles(zip, d + "/", out, depth + 1);
}

auto
Unzip(const fs::path& src, const fs::path& dst, std::string& err) -> bool
{
	std::vector<unsigned char> bytes;
	if (!ReadBytes(src, bytes)) {
		err = "could not read the file";
		return false;
	}
	// the game's own zip reader, over the file in memory
	auto* mem = new RageFileObjMem;
	mem->PutString(std::string(bytes.begin(), bytes.end()));
	bytes.clear();
	bool ok = true;
	{
		RageFileDriverZip zip;
		if (!zip.Load(mem)) {
			err = "not a zip file";
			ok = false;
		} else {
			std::vector<std::string> all;
			ZipFiles(zip, "/", all, 0);
			std::vector<std::string> names, rels;
			for (const auto& n : all) {
				const auto rel = SafeRelative(n.substr(n.find_first_not_of('/')));
				const auto* info = zip.GetFileInfo(n);
				if (rel.empty() || !WantedFile(rel) || info == nullptr ||
					static_cast<std::uintmax_t>(info->m_iUncompressedSize) >
					  MAX_FILE)
					continue;
				names.push_back(n);
				rels.push_back(rel);
			}
			const auto top = CommonTopFolder(rels);
			std::uintmax_t total = 0;
			for (size_t i = 0; i < names.size() && ok; ++i) {
				int e = 0;
				auto* f = zip.Open(names[i], RageFile::READ, e);
				if (f == nullptr)
					continue;
				std::string data;
				f->Read(data, -1);
				delete f;
				total += data.size();
				if (total > MAX_TOTAL) {
					err = "the skin is too large";
					ok = false;
					break;
				}
				WriteBytes(dst / fs::u8path(rels[i].substr(top.size())),
						   data.data(), data.size());
			}
		}
	}
	delete mem;
	return ok;
}

auto
CopyFolder(const fs::path& src, const fs::path& dst, std::string& err) -> bool
{
	std::error_code ec;
	std::uintmax_t total = 0;
	fs::recursive_directory_iterator it(
	  src, fs::directory_options::skip_permission_denied, ec);
	for (; !ec && it != fs::recursive_directory_iterator(); it.increment(ec)) {
		if (it.depth() > 4) {
			it.disable_recursion_pending();
			continue;
		}
		if (!it->is_regular_file(ec))
			continue;
		const auto rel = SafeRelative(Utf8(fs::relative(it->path(), src, ec)));
		const auto size = it->file_size(ec);
		if (rel.empty() || !WantedFile(rel) || size > MAX_FILE)
			continue;
		total += size;
		if (total > MAX_TOTAL) {
			err = "the skin is too large";
			return false;
		}
		const auto out = dst / fs::u8path(rel);
		fs::create_directories(out.parent_path(), ec);
		fs::copy_file(it->path(), out, fs::copy_options::overwrite_existing, ec);
	}
	return true;
}

#ifdef _WIN32
auto
EnvPath(const wchar_t* name) -> fs::path
{
	const wchar_t* v = _wgetenv(name);
	return v ? fs::path(v) : fs::path();
}
#endif

struct Found
{
	std::string path, name, kind, where;
};

void
Scan(const fs::path& dir, const char* where, bool folders,
	 std::vector<Found>& out)
{
	std::error_code ec;
	if (dir.empty() || !fs::is_directory(dir, ec))
		return;
	for (auto it = fs::directory_iterator(dir, ec);
		 !ec && it != fs::directory_iterator();
		 it.increment(ec)) {
		const auto& p = it->path();
		if (it->is_regular_file(ec)) {
			const auto ext = Lower(Utf8(p.extension()));
			if (ext == ".osk" || (ext == ".zip" && folders))
				out.push_back({ Utf8(p), Utf8(p.stem()), "osk", where });
		} else if (folders && it->is_directory(ec) &&
				   fs::exists(p / "skin.ini", ec)) {
			out.push_back({ Utf8(p), Utf8(p.filename()), "folder", where });
		}
	}
}

} // namespace

static int
LuaFunc_CompOskFind(lua_State* L)
{
	std::vector<Found> found;
	std::error_code ec;
	const auto own = NativePath("/Skins/");
	fs::create_directories(own, ec);
	Scan(own, "Skins folder", true, found);
#ifdef _WIN32
	Scan(EnvPath(L"USERPROFILE") / "Downloads", "Downloads", false, found);
	Scan(EnvPath(L"APPDATA") / "osu" / "exports", "osu!lazer exports", false,
		 found);
	Scan(EnvPath(L"LOCALAPPDATA") / "osu!" / "Skins", "osu!", true, found);
#endif
	lua_newtable(L);
	int i = 0;
	for (const auto& f : found) {
		lua_newtable(L);
		lua_pushstring(L, f.path.c_str());
		lua_setfield(L, -2, "path");
		lua_pushstring(L, f.name.c_str());
		lua_setfield(L, -2, "name");
		lua_pushstring(L, f.kind.c_str());
		lua_setfield(L, -2, "kind");
		lua_pushstring(L, f.where.c_str());
		lua_setfield(L, -2, "where");
		lua_rawseti(L, -2, ++i);
	}
	return 1;
}

static int
LuaFunc_CompOskPick(lua_State* L)
{
#ifdef _WIN32
	wchar_t file[MAX_PATH * 4] = {};
	OPENFILENAMEW ofn{};
	ofn.lStructSize = sizeof(ofn);
	ofn.hwndOwner = GraphicsWindow::GetHwnd();
	ofn.lpstrFilter =
	  L"osu! skins (*.osk, *.zip, skin.ini)\0*.osk;*.zip;skin.ini\0";
	ofn.lpstrFile = file;
	ofn.nMaxFile = static_cast<DWORD>(std::size(file));
	ofn.lpstrTitle = L"Choose an osu! skin (.osk, or skin.ini in a skin folder)";
	ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR |
				OFN_HIDEREADONLY | OFN_EXPLORER;
	const auto picked = GetOpenFileNameW(&ofn) != 0;
	if (auto* hwnd = GraphicsWindow::GetHwnd()) {
		ShowWindow(hwnd, SW_RESTORE);
		SetForegroundWindow(hwnd);
	}
	if (picked) {
		lua_pushstring(L, Utf8(fs::path(file)).c_str());
		return 1;
	}
#endif
	lua_pushnil(L);
	return 1;
}

static int
LuaFunc_CompOskUnpack(lua_State* L)
{
	const std::string arg = SArg(1);
	// a game path ("/Themes/...") for skins that come with comp
	auto src = !arg.empty() && arg[0] == '/' ? NativePath(arg) : fs::u8path(arg);
	std::error_code ec;
	// a skin.ini picked in a folder means that folder
	if (Lower(Utf8(src.filename())) == "skin.ini")
		src = src.parent_path();
	const bool folder = fs::is_directory(src, ec);
	if (!folder && !fs::is_regular_file(src, ec)) {
		lua_pushnil(L);
		lua_pushstring(L, "file not found");
		return 2;
	}
	// replace: unpack over a folder of the same name (comp's own skin);
	// otherwise a new folder, "name (2)" etc., so other skins stay intact
	const bool replace = lua_toboolean(L, 2) != 0;
	const auto base =
	  SafeFolderName(Utf8(folder ? src.filename() : src.stem()));
	auto name = base;
	for (int n = 2; !replace && fs::exists(NativePath("/Save/comp_osk/" + name + "/"), ec) && n < 1000; ++n)
		name = base + " (" + std::to_string(n) + ")";
	const std::string gameDir = "/Save/comp_osk/" + name + "/";
	const auto dst = NativePath(gameDir);
	fs::remove_all(dst, ec);
	fs::create_directories(dst, ec);
	std::string err;
	const bool ok = folder ? CopyFolder(src, dst, err) : Unzip(src, dst, err);
	FILEMAN->FlushDirCache(gameDir);
	if (!ok) {
		Locator::getLogger()->warn("comp: osu! skin {}: {}", Utf8(src), err);
		lua_pushnil(L);
		lua_pushstring(L, err.c_str());
		return 2;
	}
	Locator::getLogger()->info("comp: unpacked osu! skin {}", Utf8(src));
	lua_pushstring(L, gameDir.c_str());
	lua_pushstring(L, name.c_str());
	return 2;
}

static int
LuaFunc_CompOskImage(lua_State* L)
{
	const auto src = NativePath(SArg(1));
	const std::string dstNoExt = SArg(2);
	const int width = static_cast<int>(luaL_optinteger(L, 3, 0));
	std::vector<unsigned char> bytes;
	int w = 0, h = 0, comp = 0;
	if (!ReadBytes(src, bytes) || bytes.empty() ||
		!stbi_info_from_memory(bytes.data(), static_cast<int>(bytes.size()),
							   &w, &h, &comp) ||
		w <= 0 || h <= 0) {
		lua_pushnil(L);
		return 1;
	}
	auto ext = Lower(Utf8(src.extension()));
	std::string suffix;
	if (width > 0) {
		const int rh = std::max(
		  1, static_cast<int>(std::lround(static_cast<double>(h) * width / w)));
		suffix = " (res " + std::to_string(width) + "x" + std::to_string(rh) +
				 ")";
	}
	const std::string gameOut = dstNoExt + suffix + ext;
	if (!WriteBytes(NativePath(gameOut), bytes.data(), bytes.size())) {
		lua_pushnil(L);
		return 1;
	}
	const auto slash = gameOut.find_last_of('/');
	FILEMAN->FlushDirCache(gameOut.substr(0, slash + 1));
	lua_pushstring(L, gameOut.substr(slash + 1).c_str());
	lua_pushinteger(L, w);
	lua_pushinteger(L, h);
	return 3;
}

static int
LuaFunc_CompOskSheet(lua_State* L)
{
	const std::string dst = SArg(1);
	luaL_checktype(L, 2, LUA_TTABLE);
	const int n = static_cast<int>(lua_objlen(L, 2));
	if (n <= 0) {
		lua_pushnil(L);
		return 1;
	}
	struct Pic
	{
		unsigned char* px = nullptr;
		int w = 0, h = 0;
	};
	std::vector<Pic> pics(n);
	int cw = 1, ch = 1;
	for (int i = 0; i < n; ++i) {
		lua_rawgeti(L, 2, i + 1);
		const char* s = lua_tostring(L, -1);
		lua_pop(L, 1);
		if (s == nullptr || *s == '\0')
			continue;
		std::vector<unsigned char> bytes;
		if (!ReadBytes(NativePath(s), bytes) || bytes.empty())
			continue;
		int comp = 0;
		auto& p = pics[i];
		p.px = stbi_load_from_memory(bytes.data(), static_cast<int>(bytes.size()),
									 &p.w, &p.h, &comp, 4);
		if (p.px != nullptr) {
			cw = std::max(cw, p.w);
			ch = std::max(ch, p.h);
		}
	}
	std::vector<unsigned char> sheet(static_cast<size_t>(cw) * ch * n * 4, 0);
	for (int i = 0; i < n; ++i) {
		const auto& p = pics[i];
		if (p.px == nullptr)
			continue;
		const int ox = (cw - p.w) / 2;
		const int oy = i * ch + (ch - p.h) / 2;
		for (int y = 0; y < p.h; ++y)
			std::copy_n(p.px + static_cast<size_t>(y) * p.w * 4, p.w * 4,
						sheet.data() +
						  (static_cast<size_t>(oy + y) * cw + ox) * 4);
		stbi_image_free(p.px);
	}
	std::vector<unsigned char> png;
	stbi_write_png_to_func(
	  [](void* ctx, void* data, int size) {
		  auto* v = static_cast<std::vector<unsigned char>*>(ctx);
		  auto* b = static_cast<unsigned char*>(data);
		  v->insert(v->end(), b, b + size);
	  },
	  &png, cw, ch * n, 4, sheet.data(), cw * 4);
	const bool ok = !png.empty() && WriteBytes(NativePath(dst), png.data(), png.size());
	FILEMAN->FlushDirCache(dst.substr(0, dst.find_last_of('/') + 1));
	if (ok)
		lua_pushboolean(L, 1);
	else
		lua_pushnil(L);
	return 1;
}

namespace {

auto
NextPow2(int v) -> int
{
	int p = 1;
	while (p < v)
		p <<= 1;
	return p;
}

// "#RRGGBB" -> true and the colour; anything else (e.g. "") -> false
auto
ParseHex(const char* s, unsigned char rgb[3]) -> bool
{
	if (s == nullptr || s[0] != '#' || std::strlen(s) < 7)
		return false;
	for (int i = 0; i < 3; ++i) {
		const char hex[3] = { s[1 + i * 2], s[2 + i * 2], 0 };
		char* end = nullptr;
		const auto v = std::strtol(hex, &end, 16);
		if (end != hex + 2)
			return false;
		rgb[i] = static_cast<unsigned char>(v);
	}
	return true;
}

auto
WritePng(const std::string& gamePath, int w, int h,
		 const std::vector<unsigned char>& rgba) -> bool
{
	std::vector<unsigned char> png;
	stbi_write_png_to_func(
	  [](void* ctx, void* data, int size) {
		  auto* v = static_cast<std::vector<unsigned char>*>(ctx);
		  auto* b = static_cast<unsigned char*>(data);
		  v->insert(v->end(), b, b + size);
	  },
	  &png, w, h, 4, rgba.data(), w * 4);
	const bool ok =
	  !png.empty() && WriteBytes(NativePath(gamePath), png.data(), png.size());
	FILEMAN->FlushDirCache(gamePath.substr(0, gamePath.find_last_of('/') + 1));
	return ok;
}

} // namespace

/* CompOskStrip(src, dstNoExt, {colour, ...}, width)
 *   -> file name, frame w, frame h, sheet w, sheet h | nil
 * One copy of the picture per colour, stacked top to bottom. A colour
 * "#RRGGBB" repaints the picture in that colour, keeping its shading
 * (brightness = the brightest channel); "" keeps it as it is.
 * More than one colour: the sheet is a power of two each way and every
 * copy starts at a multiple of 1/N of its height, so the noteskin can pick
 * a copy by moving texture coordinates (quantisation colours).
 * One colour: a plain picture; width > 0 adds "(res WxH)" like
 * CompOskImage. */
static int
LuaFunc_CompOskStrip(lua_State* L)
{
	const auto src = NativePath(SArg(1));
	const std::string dstNoExt = SArg(2);
	luaL_checktype(L, 3, LUA_TTABLE);
	const int width = static_cast<int>(luaL_optinteger(L, 4, 0));
	const int n = std::max(1, static_cast<int>(lua_objlen(L, 3)));

	std::vector<unsigned char> bytes;
	int w = 0, h = 0, comp = 0;
	unsigned char* px = nullptr;
	if (ReadBytes(src, bytes) && !bytes.empty())
		px = stbi_load_from_memory(
		  bytes.data(), static_cast<int>(bytes.size()), &w, &h, &comp, 4);
	if (px == nullptr || w <= 0 || h <= 0 || static_cast<size_t>(h) * n > 16384) {
		if (px != nullptr)
			stbi_image_free(px);
		lua_pushnil(L);
		return 1;
	}

	const int sw = n > 1 ? NextPow2(w) : w;
	const int sh = n > 1 ? NextPow2(h * n) : h;
	const int slot = sh / n;
	std::vector<unsigned char> sheet(static_cast<size_t>(sw) * sh * 4, 0);
	for (int i = 0; i < n; ++i) {
		lua_rawgeti(L, 3, i + 1);
		unsigned char rgb[3];
		const bool tint = ParseHex(lua_tostring(L, -1), rgb);
		lua_pop(L, 1);
		for (int y = 0; y < h; ++y) {
			const auto* in = px + static_cast<size_t>(y) * w * 4;
			auto* out = sheet.data() + (static_cast<size_t>(i * slot + y) * sw) * 4;
			if (!tint) {
				std::copy_n(in, static_cast<size_t>(w) * 4, out);
				continue;
			}
			for (int x = 0; x < w; ++x, in += 4, out += 4) {
				const int v = std::max({ in[0], in[1], in[2] });
				out[0] = static_cast<unsigned char>(rgb[0] * v / 255);
				out[1] = static_cast<unsigned char>(rgb[1] * v / 255);
				out[2] = static_cast<unsigned char>(rgb[2] * v / 255);
				out[3] = in[3];
			}
		}
	}
	stbi_image_free(px);

	std::string suffix;
	if (n == 1 && width > 0) {
		const int rh = std::max(
		  1, static_cast<int>(std::lround(static_cast<double>(h) * width / w)));
		suffix = " (res " + std::to_string(width) + "x" + std::to_string(rh) + ")";
	}
	const std::string gameOut = dstNoExt + suffix + ".png";
	if (!WritePng(gameOut, sw, sh, sheet)) {
		lua_pushnil(L);
		return 1;
	}
	lua_pushstring(L, gameOut.substr(gameOut.find_last_of('/') + 1).c_str());
	lua_pushinteger(L, w);
	lua_pushinteger(L, h);
	lua_pushinteger(L, sw);
	lua_pushinteger(L, sh);
	return 5;
}

/* CompOskCopyDir(srcGame, dstGame) -> true | nil
 * copies a skin folder (raw pictures in /Save/comp_osk/ or a comp skin's
 * folder in /NoteSkins/) to a new place under the same root */
static int
LuaFunc_CompOskCopyDir(lua_State* L)
{
	const std::string from = SArg(1), to = SArg(2);
	auto ok = [](const std::string& p) {
		const auto l = Lower(p);
		return (l.rfind("/save/comp_osk/", 0) == 0 || l.rfind("/noteskins/", 0) == 0) &&
			   l.find("..") == std::string::npos;
	};
	std::error_code ec;
	const auto src = NativePath(from), dst = NativePath(to);
	if (!ok(from) || !ok(to) || !fs::is_directory(src, ec)) {
		lua_pushnil(L);
		return 1;
	}
	fs::create_directories(dst, ec);
	fs::copy(src, dst,
			 fs::copy_options::recursive | fs::copy_options::overwrite_existing,
			 ec);
	FILEMAN->FlushDirCache(to);
	if (ec)
		lua_pushnil(L);
	else
		lua_pushboolean(L, 1);
	return 1;
}

/* CompOskRemove(gamePath) -> true | nil
 * deletes one picture comp made inside a comp skin's img folder; nothing
 * else can be removed */
static int
LuaFunc_CompOskRemove(lua_State* L)
{
	const std::string path = SArg(1);
	const auto lower = Lower(path);
	const bool allowed = lower.rfind("/noteskins/", 0) == 0 &&
						 lower.find("/img/") != std::string::npos &&
						 lower.find("..") == std::string::npos &&
						 lower.size() > 4 &&
						 lower.compare(lower.size() - 4, 4, ".png") == 0;
	std::error_code ec;
	if (!allowed || !fs::remove(NativePath(path), ec)) {
		lua_pushnil(L);
		return 1;
	}
	FILEMAN->FlushDirCache(path.substr(0, path.find_last_of('/') + 1));
	lua_pushboolean(L, 1);
	return 1;
}

/* CompOskRemoveDir(gamePath) -> true | nil
 * deletes a whole skin: only an imported skin's folder
 * (/NoteSkins/<game>/comp <name>, which must hold comp-skin.json) or its raw
 * pictures (/Save/comp_osk/<name>) */
static int
LuaFunc_CompOskRemoveDir(lua_State* L)
{
	std::string path = SArg(1);
	while (!path.empty() && path.back() == '/')
		path.pop_back();
	const auto lower = Lower(path);
	std::vector<std::string> parts;
	for (size_t at = 1, next; at <= lower.size(); at = next + 1) {
		next = lower.find('/', at);
		if (next == std::string::npos)
			next = lower.size();
		parts.push_back(lower.substr(at, next - at));
	}
	std::error_code ec;
	const auto dir = NativePath(path);
	const bool skin = parts.size() == 3 && parts[0] == "noteskins" &&
					  parts[2].rfind("comp ", 0) == 0 &&
					  fs::is_regular_file(dir / "comp-skin.json", ec);
	const bool raw = parts.size() == 3 && parts[0] == "save" &&
					 parts[1] == "comp_osk" && !parts[2].empty();
	if (lower.find("..") != std::string::npos || !(skin || raw) ||
		!fs::is_directory(dir, ec) || fs::remove_all(dir, ec) == 0 || ec) {
		lua_pushnil(L);
		return 1;
	}
	FILEMAN->FlushDirCache(path.substr(0, path.find_last_of('/') + 1));
	lua_pushboolean(L, 1);
	return 1;
}

static void
LuaFunc_Register_CompOsk(lua_State* L)
{
	lua_register(L, "CompOskStrip", LuaFunc_CompOskStrip);
	lua_register(L, "CompOskRemove", LuaFunc_CompOskRemove);
	lua_register(L, "CompOskRemoveDir", LuaFunc_CompOskRemoveDir);
	lua_register(L, "CompOskCopyDir", LuaFunc_CompOskCopyDir);
	lua_register(L, "CompOskFind", LuaFunc_CompOskFind);
	lua_register(L, "CompOskPick", LuaFunc_CompOskPick);
	lua_register(L, "CompOskUnpack", LuaFunc_CompOskUnpack);
	lua_register(L, "CompOskImage", LuaFunc_CompOskImage);
	lua_register(L, "CompOskSheet", LuaFunc_CompOskSheet);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompOsk);
