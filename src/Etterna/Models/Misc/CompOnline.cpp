/* comp: look up a player on EtternaOnline (public API, read only) to
 * estimate their dan. Scores are fetched on a background thread, newest
 * request wins; the theme polls for the result.
 *
 * Lua:
 *   CompEOLookup(username)      starts fetching that player's valid scores
 *   CompEOStatus() -> {running, done, error, pages, lastPage, user = {...},
 *                      scores = {{chartkey, rate, wife, keys, msd, ...}}}
 *                      (scores only once done) */

#include "Etterna/Globals/global.h"

#include "Core/Services/Locator.hpp"
#include "Etterna/Singletons/LuaManager.h"

#include "curl/curl.h"
#include "rapidjson/document.h"

#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace {

struct EOScore
{
	std::string chartkey, song, artist, difficulty, date, judge;
	double rate = 1, wife = 0, msd = 0, ssr[8] = {};
	int keys = 4;
	bool valid = false, cc = false;
};

struct EOState
{
	std::mutex m;
	unsigned generation = 0;
	bool running = false, done = false;
	std::string error, username, country, avatar;
	double rating = 0;
	int pages = 0, lastPage = 0;
	std::vector<EOScore> scores;
} eo;

const char* SKILLS[8] = { "overall", "stream",	 "jumpstream", "handstream",
						  "stamina", "jacks",	 "chordjacks", "technical" };

size_t
collect(char* data, size_t size, size_t n, void* out)
{
	static_cast<std::string*>(out)->append(data, size * n);
	return size * n;
}

// GET a URL; returns the HTTP status (0 on a network error)
long
get(const std::string& url, std::string& body, std::string& err)
{
	CURL* c = curl_easy_init();
	if (c == nullptr) {
		err = "network unavailable";
		return 0;
	}
	struct curl_slist* headers = curl_slist_append(nullptr, "Accept: application/json");
	curl_easy_setopt(c, CURLOPT_URL, url.c_str());
	curl_easy_setopt(c, CURLOPT_HTTPHEADER, headers);
	curl_easy_setopt(c, CURLOPT_USERAGENT, "comp (Etterna-based game)");
	curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, collect);
	curl_easy_setopt(c, CURLOPT_WRITEDATA, &body);
	curl_easy_setopt(c, CURLOPT_FOLLOWLOCATION, 1L);
	curl_easy_setopt(c, CURLOPT_TIMEOUT, 30L);
	// certificates from Windows' own store
	curl_easy_setopt(c, CURLOPT_SSL_OPTIONS, static_cast<long>(CURLSSLOPT_NATIVE_CA));
	const auto res = curl_easy_perform(c);
	long status = 0;
	if (res == CURLE_OK)
		curl_easy_getinfo(c, CURLINFO_RESPONSE_CODE, &status);
	else
		err = curl_easy_strerror(res);
	curl_slist_free_all(headers);
	curl_easy_cleanup(c);
	return status;
}

double
num(const rapidjson::Value& v, const char* k)
{
	if (!v.IsObject() || !v.HasMember(k))
		return 0;
	const auto& x = v[k];
	if (x.IsNumber())
		return x.GetDouble();
	if (x.IsString())
		return atof(x.GetString());
	return 0;
}

std::string
str(const rapidjson::Value& v, const char* k)
{
	if (v.IsObject() && v.HasMember(k) && v[k].IsString())
		return v[k].GetString();
	return "";
}

void
fetch(std::string username, unsigned gen)
{
	std::vector<EOScore> scores;
	std::string error, country, avatar;
	double rating = 0;
	CURL* esc = curl_easy_init();
	char* enc = esc ? curl_easy_escape(esc, username.c_str(), 0) : nullptr;
	const std::string user = enc ? enc : username;
	if (enc)
		curl_free(enc);
	if (esc)
		curl_easy_cleanup(esc);

	// valid scores, best first; 40 pages of 100 is plenty for a dan
	int lastPage = 1;
	for (int page = 1; page <= lastPage && page <= 40; ++page) {
		{
			std::lock_guard<std::mutex> lock(eo.m);
			if (eo.generation != gen)
				return; // a newer lookup started
			eo.pages = page - 1;
			eo.lastPage = std::min(lastPage, 40);
		}
		std::string body, err;
		const auto url = "https://api.etternaonline.com/api/users/" + user +
						 "/scores?page=" + std::to_string(page) +
						 "&limit=100&sort=-overall&filter%5Bvalid%5D=1";
		const auto status = get(url, body, err);
		if (status == 404) {
			error = "No player called " + username + " on EtternaOnline";
			break;
		}
		if (status != 200) {
			error = status == 0 ? "Couldn't reach EtternaOnline: " + err
								: "EtternaOnline answered " + std::to_string(status);
			break;
		}
		rapidjson::Document d;
		d.Parse(body.c_str());
		if (d.HasParseError() || !d.IsObject() || !d.HasMember("data") || !d["data"].IsArray()) {
			error = "EtternaOnline sent something unexpected";
			break;
		}
		if (d.HasMember("meta") && d["meta"].IsObject())
			lastPage = static_cast<int>(num(d["meta"], "last_page"));
		for (const auto& s : d["data"].GetArray()) {
			EOScore e;
			e.rate = num(s, "rate");
			e.wife = num(s, "wife") / 100.0;
			e.valid = s.HasMember("valid") && s["valid"].IsBool() && s["valid"].GetBool();
			e.cc = s.HasMember("chord_cohesion") && s["chord_cohesion"].IsBool() && s["chord_cohesion"].GetBool();
			e.judge = str(s, "judge");
			e.date = str(s, "datetime");
			for (int i = 0; i < 8; ++i)
				e.ssr[i] = num(s, SKILLS[i]);
			if (s.HasMember("chart") && s["chart"].IsObject()) {
				const auto& c = s["chart"];
				e.chartkey = str(c, "key");
				e.keys = static_cast<int>(num(c, "keys"));
				e.msd = num(c, "overall");
				e.difficulty = str(c, "difficulty");
			}
			if (s.HasMember("song") && s["song"].IsObject()) {
				e.song = str(s["song"], "name");
				e.artist = str(s["song"], "artist");
			}
			if (s.HasMember("user") && s["user"].IsObject() && rating == 0) {
				rating = num(s["user"], "overall");
				country = str(s["user"], "country");
				avatar = str(s["user"], "avatar_thumb");
			}
			if (!e.chartkey.empty())
				scores.push_back(std::move(e));
		}
	}
	std::lock_guard<std::mutex> lock(eo.m);
	if (eo.generation != gen)
		return;
	eo.running = false;
	eo.done = true;
	eo.error = error;
	eo.scores = std::move(scores);
	eo.rating = rating;
	eo.country = country;
	eo.avatar = avatar;
	eo.pages = eo.lastPage;
	Locator::getLogger()->info("comp: EtternaOnline lookup of {}: {} scores{}", username,
							   eo.scores.size(), error.empty() ? "" : " (" + error + ")");
}

} // namespace

static int
LuaFunc_CompEOLookup(lua_State* L)
{
	std::string user = SArg(1);
	while (!user.empty() && isspace(static_cast<unsigned char>(user.back())))
		user.pop_back();
	while (!user.empty() && isspace(static_cast<unsigned char>(user.front())))
		user.erase(0, 1);
	if (user.empty()) {
		lua_pushboolean(L, 0);
		return 1;
	}
	unsigned gen;
	{
		std::lock_guard<std::mutex> lock(eo.m);
		gen = ++eo.generation;
		eo.running = true;
		eo.done = false;
		eo.error.clear();
		eo.scores.clear();
		eo.username = user;
		eo.pages = eo.lastPage = 0;
	}
	std::thread(fetch, user, gen).detach();
	lua_pushboolean(L, 1);
	return 1;
}

static int
LuaFunc_CompEOStatus(lua_State* L)
{
	std::lock_guard<std::mutex> lock(eo.m);
	lua_newtable(L);
	lua_pushboolean(L, eo.running);
	lua_setfield(L, -2, "running");
	lua_pushboolean(L, eo.done);
	lua_setfield(L, -2, "done");
	lua_pushstring(L, eo.error.c_str());
	lua_setfield(L, -2, "error");
	lua_pushinteger(L, eo.pages);
	lua_setfield(L, -2, "pages");
	lua_pushinteger(L, eo.lastPage);
	lua_setfield(L, -2, "lastPage");
	lua_pushstring(L, eo.username.c_str());
	lua_setfield(L, -2, "username");
	lua_pushnumber(L, eo.rating);
	lua_setfield(L, -2, "rating");
	lua_pushstring(L, eo.country.c_str());
	lua_setfield(L, -2, "country");
	if (eo.done) {
		lua_newtable(L);
		int i = 1;
		for (const auto& s : eo.scores) {
			lua_newtable(L);
			auto setS = [&](const char* k, const std::string& v) { lua_pushstring(L, v.c_str()); lua_setfield(L, -2, k); };
			auto setN = [&](const char* k, double v) { lua_pushnumber(L, v); lua_setfield(L, -2, k); };
			setS("chartkey", s.chartkey);
			setS("song", s.song);
			setS("artist", s.artist);
			setS("difficulty", s.difficulty);
			setS("date", s.date);
			setS("judge", s.judge);
			setN("rate", s.rate);
			setN("wife", s.wife);
			setN("msd", s.msd);
			setN("keys", s.keys);
			lua_pushboolean(L, s.valid);
			lua_setfield(L, -2, "valid");
			lua_pushboolean(L, s.cc);
			lua_setfield(L, -2, "cc");
			lua_newtable(L);
			for (int k = 0; k < 8; ++k) {
				lua_pushnumber(L, s.ssr[k]);
				lua_rawseti(L, -2, k + 1);
			}
			lua_setfield(L, -2, "ssr");
			lua_rawseti(L, -2, i++);
		}
		lua_setfield(L, -2, "scores");
	}
	return 1;
}

static void
LuaFunc_Register_CompOnline(lua_State* L)
{
	lua_register(L, "CompEOLookup", LuaFunc_CompEOLookup);
	lua_register(L, "CompEOStatus", LuaFunc_CompEOStatus);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompOnline);
