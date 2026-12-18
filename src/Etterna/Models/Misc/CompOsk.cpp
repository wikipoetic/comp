/* comp: comp skins, made from comp's own skin or from an installed noteskin.
 *
 * The C++ side only moves files and reads pictures. The theme (Scripts/
 * 44 comp_osk.lua) works out which pictures a noteskin uses and builds a
 * comp skin from them.
 *
 * Lua:
 *   CompOskUnpack(gameDir, replace) -> "/Save/comp_osk/<name>/", name | nil, err
 *       copies a skin folder (comp's own skin) into a new folder (or over
 *       the old one with replace); pictures and .ini only, names lower case
 *   CompOskCut(src, dst, cols, rows, frame, degrees) -> w, h | nil
 *       one frame of a CxR sprite sheet, turned clockwise by a multiple of
 *       90 degrees, saved as a picture in /Save/comp_osk/
 *   CompOskImage(src, dstNoExt, width) -> file name, w, h | nil
 *       copies a picture next to dstNoExt; width > 0 adds "(res WxH)" so
 *       the game draws it width units wide whatever its pixel size
 *   CompOskSheet(dst, {src, ...}) -> true | nil
 *       stacks pictures into one 1xN sprite sheet (judgment images)
 *   CompOskStrip(src, dstNoExt, {colour, ...}, width[, {src, ...}])
 *       -> file, w, h, sw, sh
 *       a picture repainted once per colour (the skin editor's note colours);
 *       the optional list gives each copy its own picture (a noteskin's
 *       own snap colours)
 *   CompOskCopyDir(srcGame, dstGame) -> true | nil
 *       copies a skin folder ("Save as a new skin", backups)
 *   CompOskRemove(gamePath) -> true | nil
 *       deletes a picture in a comp skin's img folder (old colour strips)
 *   CompOskRemoveDir(gamePath) -> true | nil
 *       deletes a comp skin's folder, its raw pictures or an old backup
 *
 * Paths given by Lua are game paths ("/Save/..."). */

#include "Etterna/Globals/global.h"

#include "Core/Services/Locator.hpp"
#include "Core/Platform/Platform.hpp"
#include "Etterna/Singletons/LuaManager.h"
#include "RageUtil/File/RageFileManager.h"

#include "RageUtil/File/RageFile.h"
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

} // namespace

static int
LuaFunc_CompOskUnpack(lua_State* L)
{
	const std::string arg = SArg(1);
	const auto src = NativePath(arg);
	std::error_code ec;
	if (arg.empty() || arg[0] != '/' || !fs::is_directory(src, ec)) {
		lua_pushnil(L);
		lua_pushstring(L, "folder not found");
		return 2;
	}
	// replace: over a folder of the same name (comp's own skin); otherwise
	// a new folder, "name (2)" etc., so other skins stay intact
	const bool replace = lua_toboolean(L, 2) != 0;
	const auto base = SafeFolderName(Utf8(src.filename()));
	auto name = base;
	for (int n = 2; !replace && fs::exists(NativePath("/Save/comp_osk/" + name + "/"), ec) && n < 1000; ++n)
		name = base + " (" + std::to_string(n) + ")";
	const std::string gameDir = "/Save/comp_osk/" + name + "/";
	const auto dst = NativePath(gameDir);
	fs::remove_all(dst, ec);
	fs::create_directories(dst, ec);
	std::string err;
	const bool ok = CopyFolder(src, dst, err);
	FILEMAN->FlushDirCache(gameDir);
	if (!ok) {
		Locator::getLogger()->warn("comp: skin {}: {}", arg, err);
		lua_pushnil(L);
		lua_pushstring(L, err.c_str());
		return 2;
	}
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
	const bool perCopy = lua_istable(L, 5);
	for (int i = 0; i < n; ++i) {
		lua_rawgeti(L, 3, i + 1);
		unsigned char rgb[3];
		const bool tint = ParseHex(lua_tostring(L, -1), rgb);
		lua_pop(L, 1);
		// this copy's own picture, when it has one of the same size
		const unsigned char* from = px;
		unsigned char* own = nullptr;
		if (perCopy) {
			lua_rawgeti(L, 5, i + 1);
			const char* s = lua_tostring(L, -1);
			lua_pop(L, 1);
			std::vector<unsigned char> b;
			int ow = 0, oh = 0, oc = 0;
			if (s != nullptr && *s != '\0' && ReadBytes(NativePath(s), b) && !b.empty())
				own = stbi_load_from_memory(b.data(), static_cast<int>(b.size()), &ow, &oh, &oc, 4);
			if (own != nullptr && ow == w && oh == h)
				from = own;
		}
		for (int y = 0; y < h; ++y) {
			const auto* in = from + static_cast<size_t>(y) * w * 4;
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
		if (own != nullptr)
			stbi_image_free(own);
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

/* CompOskCut(src, dst, cols, rows, frame, degrees) -> w, h | nil
 * frame (0-based, left to right, top to bottom) of a cols x rows sprite
 * sheet, turned clockwise by degrees (rounded to a multiple of 90), saved
 * as a PNG at dst, which must be in /Save/comp_osk/ */
static int
LuaFunc_CompOskCut(lua_State* L)
{
	const auto src = NativePath(SArg(1));
	const std::string dst = SArg(2);
	const int cols = std::max(1, static_cast<int>(luaL_optinteger(L, 3, 1)));
	const int rows = std::max(1, static_cast<int>(luaL_optinteger(L, 4, 1)));
	const int frame = std::max(0, static_cast<int>(luaL_optinteger(L, 5, 0))) % (cols * rows);
	const int turns = ((static_cast<int>(std::lround(luaL_optnumber(L, 6, 0) / 90.0)) % 4) + 4) % 4;
	const auto lower = Lower(dst);
	std::vector<unsigned char> bytes;
	int w = 0, h = 0, comp = 0;
	unsigned char* px = nullptr;
	if (lower.rfind("/save/comp_osk/", 0) == 0 && lower.find("..") == std::string::npos &&
		ReadBytes(src, bytes) && !bytes.empty())
		px = stbi_load_from_memory(bytes.data(), static_cast<int>(bytes.size()), &w, &h, &comp, 4);
	const int fw = w / cols, fh = h / rows;
	if (px == nullptr || fw <= 0 || fh <= 0) {
		if (px != nullptr)
			stbi_image_free(px);
		lua_pushnil(L);
		return 1;
	}
	const int fx = (frame % cols) * fw, fy = (frame / cols) * fh;
	const int ow = turns % 2 ? fh : fw, oh = turns % 2 ? fw : fh;
	std::vector<unsigned char> out(static_cast<size_t>(ow) * oh * 4);
	for (int y = 0; y < oh; ++y)
		for (int x = 0; x < ow; ++x) {
			int sx = x, sy = y; // in the frame
			switch (turns) {
				case 1: sx = y; sy = fh - 1 - x; break;
				case 2: sx = fw - 1 - x; sy = fh - 1 - y; break;
				case 3: sx = fw - 1 - y; sy = x; break;
				default: break;
			}
			std::copy_n(px + (static_cast<size_t>(fy + sy) * w + fx + sx) * 4, 4,
						out.data() + (static_cast<size_t>(y) * ow + x) * 4);
		}
	stbi_image_free(px);
	if (!WritePng(dst, ow, oh, out)) {
		lua_pushnil(L);
		return 1;
	}
	lua_pushinteger(L, ow);
	lua_pushinteger(L, oh);
	return 2;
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
		return (l.rfind("/save/comp_osk/", 0) == 0 || l.rfind("/noteskins/", 0) == 0 ||
				l.rfind("/save/comp_skin_backups/", 0) == 0) &&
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
 * (/NoteSkins/<game>/<name>, where /NoteSkins/dance/<name> holds
 * comp-skin.json; another game's folder may hold only the NoteSkin.lua and
 * metrics.ini comp writes there) or its raw pictures (/Save/comp_osk/<name>) */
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
	bool skin = parts.size() == 3 && parts[0] == "noteskins" &&
				!parts[2].empty() &&
				fs::is_regular_file(NativePath("/NoteSkins/dance/" +
											   path.substr(path.rfind('/') + 1)) /
									  "comp-skin.json",
									ec);
	if (skin && parts[1] != "dance") {
		for (const auto& e : fs::directory_iterator(dir, ec)) {
			const auto n = Lower(e.path().filename().string());
			if (!e.is_regular_file(ec) ||
				(n != "noteskin.lua" && n != "metrics.ini")) {
				skin = false;
				break;
			}
		}
	}
	const bool raw = parts.size() == 3 && parts[0] == "save" &&
					 parts[1] == "comp_osk" && !parts[2].empty();
	// an old backup: /Save/comp_skin_backups/<skin>/<time>
	const bool backup = parts.size() == 4 && parts[0] == "save" &&
						parts[1] == "comp_skin_backups" && !parts[2].empty() &&
						!parts[3].empty();
	if (lower.find("..") != std::string::npos || !(skin || raw || backup) ||
		!fs::is_directory(dir, ec) || fs::remove_all(dir, ec) == 0 || ec) {
		lua_pushnil(L);
		return 1;
	}
	FILEMAN->FlushDirCache(path.substr(0, path.find_last_of('/') + 1));
	lua_pushboolean(L, 1);
	return 1;
}

/* CompOpenSaveFile(gamePath) -> true | nil
 * opens a .txt file straight in /Save (e.g. /Save/comp_discord_lines.txt)
 * in the program Windows uses for it */
static int
LuaFunc_CompOpenSaveFile(lua_State* L)
{
	const std::string path = SArg(1);
	const auto lower = Lower(path);
	const bool ok = lower.rfind("/save/", 0) == 0 &&
					lower.find('/', 6) == std::string::npos &&
					lower.find("..") == std::string::npos &&
					lower.size() > 10 &&
					lower.compare(lower.size() - 4, 4, ".txt") == 0;
	std::error_code ec;
	const auto file = ok ? NativePath(path) : fs::path();
	if (!ok || !fs::is_regular_file(file, ec) ||
		!Core::Platform::openWebsite(file.string())) {
		lua_pushnil(L);
		return 1;
	}
	lua_pushboolean(L, 1);
	return 1;
}

static void
LuaFunc_Register_CompOsk(lua_State* L)
{
	lua_register(L, "CompOpenSaveFile", LuaFunc_CompOpenSaveFile);
	lua_register(L, "CompOskStrip", LuaFunc_CompOskStrip);
	lua_register(L, "CompOskRemove", LuaFunc_CompOskRemove);
	lua_register(L, "CompOskRemoveDir", LuaFunc_CompOskRemoveDir);
	lua_register(L, "CompOskCopyDir", LuaFunc_CompOskCopyDir);
	lua_register(L, "CompOskCut", LuaFunc_CompOskCut);
	lua_register(L, "CompOskUnpack", LuaFunc_CompOskUnpack);
	lua_register(L, "CompOskImage", LuaFunc_CompOskImage);
	lua_register(L, "CompOskSheet", LuaFunc_CompOskSheet);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompOsk);
