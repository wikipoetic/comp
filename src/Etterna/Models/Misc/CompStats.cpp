#include "Etterna/Globals/global.h"
#include "CompStats.h"

#include "Core/Services/Locator.hpp"
#include "Etterna/MinaCalc/MinaCalc.h"
#include "Etterna/MinaCalc/MinaCalcHelpers.h"
#include "Etterna/Models/HighScore/HighScore.h"
#include "Etterna/Models/Misc/Difficulty.h"
#include "Etterna/Models/Misc/GameConstantsAndTypes.h"
#include "Etterna/Models/Misc/Grade.h"
#include "Etterna/Models/Misc/Profile.h"
#include "Etterna/Models/Songs/Song.h"
#include "Etterna/Models/StepsAndStyles/Steps.h"
#include "Etterna/Singletons/GameManager.h"
#include "Etterna/Singletons/LuaManager.h"
#include "Etterna/Singletons/ProfileManager.h"
#include "Etterna/Singletons/ScoreManager.h"
#include "Etterna/Singletons/SongManager.h"
#include "RageUtil/File/RageFileManager.h"

#include "sqlite3.h"
#include <SQLiteCpp/SQLiteCpp.h>

#include <algorithm>
#include <array>
#include <cmath>
#include <ctime>
#include <map>
#include <memory>
#include <unordered_set>
#include <vector>

namespace {

// bump when the schema changes; older stores are migrated in Open()
constexpr int SCHEMA_VERSION = 1;

// offsets at or past this are misses (Etterna stores misses as 1000 ms)
constexpr float MAX_HIT_OFFSET = 0.18F;

const char* const SKILL_COLUMNS[NUM_Skillset] = {
	"overall",	 "stream",	   "jumpstream", "handstream",
	"stamina",	 "jackspeed", "chordjack",	 "technical",
};

std::unique_ptr<SQLite::Database> db;	  // read and write: records plays
std::unique_ptr<SQLite::Database> reader; // read only: Lua queries
std::string openProfileID;
std::unordered_set<std::string> knownScores;

auto
DateTimeToUnix(const DateTime& dt) -> long long
{
	tm t{};
	t.tm_sec = dt.tm_sec;
	t.tm_min = dt.tm_min;
	t.tm_hour = dt.tm_hour;
	t.tm_mday = dt.tm_mday;
	t.tm_mon = dt.tm_mon;
	t.tm_year = dt.tm_year;
	t.tm_isdst = -1;
	return static_cast<long long>(mktime(&t));
}

void
CreateSchema(SQLite::Database& d)
{
	d.exec("CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT)");

	std::string plays =
	  "CREATE TABLE IF NOT EXISTS plays ("
	  "scorekey TEXT PRIMARY KEY, chartkey TEXT, title TEXT, artist TEXT, "
	  "pack TEXT, difficulty TEXT, keys INTEGER, rate REAL, "
	  "wife REAL, wife_j4 REAL, judge REAL, grade TEXT, failed INTEGER, "
	  "valid INTEGER, cc INTEGER, msd REAL, ";
	for (auto* s : SKILL_COLUMNS)
		plays += std::string("ssr_") + s + " REAL, ";
	plays += "marv INTEGER, perf INTEGER, great INTEGER, good INTEGER, "
			 "bad INTEGER, miss INTEGER, mines INTEGER, holds_ok INTEGER, "
			 "holds_dropped INTEGER, max_combo INTEGER, played_at TEXT, "
			 "unix INTEGER, seconds REAL, mean_offset REAL, sd_offset REAL, "
			 "live INTEGER)";
	d.exec(plays);
	d.exec("CREATE INDEX IF NOT EXISTS plays_unix ON plays(unix)");
	d.exec("CREATE INDEX IF NOT EXISTS plays_chart ON plays(chartkey, rate)");

	d.exec("CREATE TABLE IF NOT EXISTS columns ("
		   "scorekey TEXT, col INTEGER, hits INTEGER, mean REAL, sd REAL, "
		   "early INTEGER, late INTEGER, PRIMARY KEY (scorekey, col))");

	std::string ratings =
	  "CREATE TABLE IF NOT EXISTS ratings (unix INTEGER PRIMARY KEY, ";
	for (auto* s : SKILL_COLUMNS)
		ratings += std::string(s) + " REAL, ";
	ratings += "source TEXT)";
	d.exec(ratings);

	// filled by the dan estimate (M5): one row per chart and rate
	d.exec("CREATE TABLE IF NOT EXISTS chart_dan ("
		   "chartkey TEXT, rate REAL, dan REAL, skill TEXT, version INTEGER, "
		   "PRIMARY KEY (chartkey, rate))");

	SQLite::Statement v(
	  d, "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema', ?)");
	v.bind(1, SCHEMA_VERSION);
	v.exec();
}

auto
CurrentProfile() -> Profile*
{
	if (PROFILEMAN == nullptr)
		return nullptr;
	auto* p = PROFILEMAN->GetProfile(PLAYER_1);
	if (p == nullptr || p->m_sProfileID.empty())
		return nullptr;
	return p;
}

// open (or create) the store of the current profile
auto
Open() -> bool
{
	auto* profile = CurrentProfile();
	if (profile == nullptr)
		return false;
	if (db != nullptr && openProfileID == profile->m_sProfileID)
		return true;

	CompStats::Close();
	const auto& dir = PROFILEMAN->GetProfileDir(ProfileSlot_Player1);
	if (dir.empty())
		return false;
	const auto path = FILEMAN->ResolvePath(dir + "comp_stats.db");
	try {
		db = std::make_unique<SQLite::Database>(
		  path, SQLite::OPEN_READWRITE | SQLite::OPEN_CREATE);
		db->exec("PRAGMA journal_mode=WAL");
		CreateSchema(*db);
		reader =
		  std::make_unique<SQLite::Database>(path, SQLite::OPEN_READONLY);

		knownScores.clear();
		SQLite::Statement q(*db, "SELECT scorekey FROM plays");
		while (q.executeStep())
			knownScores.insert(q.getColumn(0).getString());
		openProfileID = profile->m_sProfileID;
		Locator::getLogger()->info("comp stats: opened {} ({} plays)",
								   path,
								   knownScores.size());
		return true;
	} catch (std::exception& e) {
		Locator::getLogger()->warn("comp stats: could not open {}: {}",
								   path,
								   e.what());
		db.reset();
		reader.reset();
		openProfileID.clear();
		return false;
	}
}

struct OffsetSummary
{
	double mean = 0.0;
	double sd = 0.0;
	int hits = 0;
	struct Column
	{
		int hits = 0;
		double sum = 0.0;
		double sumSq = 0.0;
		int early = 0;
		int late = 0;
	};
	std::map<int, Column> columns;
};

auto
SummariseOffsets(const std::vector<float>& offsets,
				 const std::vector<int>& tracks) -> OffsetSummary
{
	OffsetSummary out;
	double sum = 0.0;
	double sumSq = 0.0;
	for (size_t i = 0; i < offsets.size(); ++i) {
		const auto o = offsets[i];
		if (std::abs(o) >= MAX_HIT_OFFSET)
			continue;
		const double ms = o * 1000.0;
		sum += ms;
		sumSq += ms * ms;
		out.hits++;
		if (i < tracks.size()) {
			auto& c = out.columns[tracks[i]];
			c.hits++;
			c.sum += ms;
			c.sumSq += ms * ms;
			// Etterna offsets are positive when the hit was late
			if (ms < 0)
				c.early++;
			else if (ms > 0)
				c.late++;
		}
	}
	if (out.hits > 0) {
		out.mean = sum / out.hits;
		out.sd = std::sqrt(
		  std::max(0.0, sumSq / out.hits - out.mean * out.mean));
	}
	return out;
}

void
InsertPlay(HighScore& hs, bool live, const OffsetSummary* offsets)
{
	const auto& ck = hs.GetChartKey();
	auto* steps = SONGMAN->GetStepsByChartkey(ck);
	auto* song = SONGMAN->GetSongByChartkey(ck);
	const auto rate = hs.GetMusicRate();

	SQLite::Statement ins(
	  *db,
	  "INSERT OR REPLACE INTO plays VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,"
	  "?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)");
	int i = 1;
	ins.bind(i++, hs.GetScoreKey());
	ins.bind(i++, ck);
	ins.bind(i++, song != nullptr ? song->GetDisplayMainTitle() : "");
	ins.bind(i++, song != nullptr ? song->GetDisplayArtist() : "");
	ins.bind(i++, song != nullptr ? song->m_sGroupName : "");
	if (steps != nullptr) {
		ins.bind(i++, DifficultyToString(steps->GetDifficulty()));
		ins.bind(
		  i++, GAMEMAN->GetStepsTypeInfo(steps->m_StepsType).iNumTracks);
	} else {
		ins.bind(i++);
		ins.bind(i++);
	}
	ins.bind(i++, static_cast<double>(rate));
	ins.bind(i++, static_cast<double>(hs.GetWifeScore()));
	ins.bind(i++, static_cast<double>(hs.GetSSRNormPercent()));
	ins.bind(i++, static_cast<double>(hs.GetJudgeScale()));
	ins.bind(i++, GradeToString(hs.GetWifeGrade()));
	ins.bind(i++, hs.GetGrade() == Grade_Failed ? 1 : 0);
	ins.bind(i++, hs.GetEtternaValid() ? 1 : 0);
	ins.bind(i++, hs.GetChordCohesion() ? 1 : 0);
	if (steps != nullptr)
		ins.bind(i++, static_cast<double>(steps->GetMSD(rate, Skill_Overall)));
	else
		ins.bind(i++);
	FOREACH_ENUM(Skillset, ss)
	ins.bind(i++, static_cast<double>(hs.GetSkillsetSSR(ss)));
	ins.bind(i++, hs.GetTapNoteScore(TNS_W1));
	ins.bind(i++, hs.GetTapNoteScore(TNS_W2));
	ins.bind(i++, hs.GetTapNoteScore(TNS_W3));
	ins.bind(i++, hs.GetTapNoteScore(TNS_W4));
	ins.bind(i++, hs.GetTapNoteScore(TNS_W5));
	ins.bind(i++, hs.GetTapNoteScore(TNS_Miss));
	ins.bind(i++, hs.GetTapNoteScore(TNS_HitMine));
	ins.bind(i++, hs.GetHoldNoteScore(HNS_Held));
	ins.bind(i++,
			 hs.GetHoldNoteScore(HNS_LetGo) + hs.GetHoldNoteScore(HNS_Missed));
	ins.bind(i++, static_cast<int>(hs.GetMaxCombo()));
	ins.bind(i++, hs.GetDateTime().GetString());
	ins.bind(i++, static_cast<int64_t>(DateTimeToUnix(hs.GetDateTime())));
	ins.bind(i++, static_cast<double>(hs.GetPlayedSeconds()));
	if (offsets != nullptr && offsets->hits > 0) {
		ins.bind(i++, offsets->mean);
		ins.bind(i++, offsets->sd);
	} else {
		ins.bind(i++);
		ins.bind(i++);
	}
	ins.bind(i++, live ? 1 : 0);
	ins.exec();

	if (offsets != nullptr) {
		SQLite::Statement col(
		  *db, "INSERT OR REPLACE INTO columns VALUES (?,?,?,?,?,?,?)");
		for (const auto& [track, c] : offsets->columns) {
			const auto mean = c.sum / c.hits;
			col.reset();
			col.bind(1, hs.GetScoreKey());
			col.bind(2, track);
			col.bind(3, c.hits);
			col.bind(4, mean);
			col.bind(5, std::sqrt(std::max(0.0, c.sumSq / c.hits - mean * mean)));
			col.bind(6, c.early);
			col.bind(7, c.late);
			col.exec();
		}
	}
	knownScores.insert(hs.GetScoreKey());
}

void
InsertRating(long long unix, const float* skills, const char* source)
{
	SQLite::Statement ins(
	  *db, "INSERT OR REPLACE INTO ratings VALUES (?,?,?,?,?,?,?,?,?,?)");
	ins.bind(1, static_cast<int64_t>(unix));
	for (int ss = 0; ss < NUM_Skillset; ++ss)
		ins.bind(2 + ss, static_cast<double>(skills[ss]));
	ins.bind(10, source);
	ins.exec();
}

// counts toward rating the same way Etterna's player rating does
auto
CountsForRating(const HighScore* hs) -> bool
{
	return hs->GetEtternaValid() && !hs->GetChordCohesion() &&
		   hs->GetSSRCalcVersion() == GetCalcVersion() &&
		   hs->GetGrade() != Grade_Failed;
}

// rebuild a day-by-day rating history from the profile's scores, using the
// same aggregation as Etterna (best SSR per chart, per skillset)
void
ReconstructRatings(std::vector<HighScore*> scores)
{
	std::sort(scores.begin(), scores.end(), [](HighScore* a, HighScore* b) {
		return a->GetDateTime() < b->GetDateTime();
	});
	std::map<std::string, std::array<float, NUM_Skillset>> best;
	auto snapshot = [&](long long unix) {
		float skills[NUM_Skillset]{};
		float sum = 0.F;
		for (int ss = 1; ss < NUM_Skillset; ++ss) {
			std::vector<float> v;
			v.reserve(best.size());
			for (const auto& b : best)
				if (b.second[ss] > 0.F)
					v.push_back(b.second[ss]);
			skills[ss] = std::clamp(
			  aggregate_skill(v, 0.1L, 1.05F, 0.0, 10.24F), 0.F, 100.F);
			sum += skills[ss];
		}
		skills[Skill_Overall] = sum / static_cast<float>(NUM_Skillset - 1);
		InsertRating(unix, skills, "rebuilt");
	};

	int lastDay = -1;
	long long lastUnix = 0;
	for (auto* hs : scores) {
		if (!CountsForRating(hs))
			continue;
		const auto unix = DateTimeToUnix(hs->GetDateTime());
		const auto& when = hs->GetDateTime();
		const int day = (when.tm_year * 12 + when.tm_mon) * 32 + when.tm_mday;
		if (lastDay != -1 && day != lastDay)
			snapshot(lastUnix);
		auto& b = best[hs->GetChartKey()];
		FOREACH_ENUM(Skillset, ss)
		b[ss] = std::max(b[ss], hs->GetSkillsetSSR(ss));
		lastDay = day;
		lastUnix = unix;
	}
	if (lastDay != -1)
		snapshot(lastUnix);
}

void
PushColumn(lua_State* L, SQLite::Column c)
{
	if (c.isInteger())
		lua_pushnumber(L, static_cast<lua_Number>(c.getInt64()));
	else if (c.isFloat())
		lua_pushnumber(L, c.getDouble());
	else if (c.isText())
		lua_pushstring(L, c.getText());
	else
		lua_pushnil(L);
}

} // namespace

void
CompStats::Close()
{
	reader.reset();
	db.reset();
	openProfileID.clear();
	knownScores.clear();
}

void
CompStats::RecordPlay(HighScore& hs)
{
	if (!Open())
		return;
	try {
		const auto offsets =
		  SummariseOffsets(hs.GetOffsetVector(), hs.GetTrackVector());
		SQLite::Transaction tx(*db);
		InsertPlay(hs, true, &offsets);
		if (CountsForRating(&hs)) {
			auto* profile = CurrentProfile();
			float rating = 0.F;
			float skills[NUM_Skillset]{};
			SCOREMAN->CalcPlayerRating(rating, skills, profile->m_sProfileID);
			InsertRating(DateTimeToUnix(hs.GetDateTime()), skills, "live");
		}
		tx.commit();
	} catch (std::exception& e) {
		Locator::getLogger()->warn("comp stats: could not record play: {}",
								   e.what());
	}
}

auto
CompStats::Sync() -> int
{
	if (!Open())
		return 0;
	int added = 0;
	try {
		const auto& scores = SCOREMAN->GetAllProfileScores(openProfileID);
		SQLite::Transaction tx(*db);
		for (auto* hs : scores) {
			if (hs == nullptr || knownScores.count(hs->GetScoreKey()) != 0)
				continue;
			InsertPlay(*hs, false, nullptr);
			added++;
		}
		SQLite::Statement count(*db, "SELECT COUNT(*) FROM ratings");
		count.executeStep();
		if (count.getColumn(0).getInt() == 0 && !scores.empty())
			ReconstructRatings(scores);
		tx.commit();
	} catch (std::exception& e) {
		Locator::getLogger()->warn("comp stats: sync failed: {}", e.what());
	}
	if (added > 0)
		Locator::getLogger()->info("comp stats: added {} older scores", added);
	return added;
}

// Lua -----------------------------------------------------------------------

/* CompStatsQuery(sql [, {params}]) -> array of rows (column name -> value).
 * Runs on a read-only connection, so it can't change the store. */
static int
LuaFunc_CompStatsQuery(lua_State* L)
{
	const std::string sql = SArg(1);
	lua_newtable(L);
	if (!Open())
		return 1;
	try {
		SQLite::Statement q(*reader, sql);
		if (lua_istable(L, 2)) {
			const int n = static_cast<int>(lua_objlen(L, 2));
			for (int i = 1; i <= n; ++i) {
				lua_rawgeti(L, 2, i);
				if (lua_type(L, -1) == LUA_TNUMBER)
					q.bind(i, lua_tonumber(L, -1));
				else if (lua_type(L, -1) == LUA_TSTRING)
					q.bind(i, std::string(lua_tostring(L, -1)));
				else
					q.bind(i);
				lua_pop(L, 1);
			}
		}
		int row = 0;
		const int resultIndex = lua_gettop(L);
		while (q.executeStep()) {
			lua_newtable(L);
			for (int c = 0; c < q.getColumnCount(); ++c) {
				lua_pushstring(L, q.getColumnName(c));
				PushColumn(L, q.getColumn(c));
				lua_settable(L, -3);
			}
			lua_rawseti(L, resultIndex, ++row);
		}
	} catch (std::exception& e) {
		Locator::getLogger()->warn("comp stats: query failed: {} ({})",
								   e.what(),
								   sql);
	}
	return 1;
}

/* CompStatsSync() -> number of older scores added */
static int
LuaFunc_CompStatsSync(lua_State* L)
{
	lua_pushnumber(L, CompStats::Sync());
	return 1;
}

/* CompStatsSetChartDan(chartkey, rate, dan, skill, version): dan cache */
static int
LuaFunc_CompStatsSetChartDan(lua_State* L)
{
	if (!Open()) {
		lua_pushboolean(L, 0);
		return 1;
	}
	try {
		SQLite::Statement ins(
		  *db, "INSERT OR REPLACE INTO chart_dan VALUES (?,?,?,?,?)");
		ins.bind(1, std::string(SArg(1)));
		ins.bind(2, static_cast<double>(FArg(2)));
		ins.bind(3, static_cast<double>(FArg(3)));
		ins.bind(4, std::string(SArg(4)));
		ins.bind(5, IArg(5));
		ins.exec();
		lua_pushboolean(L, 1);
	} catch (std::exception& e) {
		Locator::getLogger()->warn("comp stats: dan cache write failed: {}",
								   e.what());
		lua_pushboolean(L, 0);
	}
	return 1;
}

/* CompStatsFile() -> the store's path, or nil without a profile */
static int
LuaFunc_CompStatsFile(lua_State* L)
{
	if (CurrentProfile() == nullptr) {
		lua_pushnil(L);
		return 1;
	}
	lua_pushstring(
	  L,
	  (PROFILEMAN->GetProfileDir(ProfileSlot_Player1) + "comp_stats.db")
		.c_str());
	return 1;
}

static void
LuaFunc_Register_CompStats(lua_State* L)
{
	lua_register(L, "CompStatsQuery", LuaFunc_CompStatsQuery);
	lua_register(L, "CompStatsSync", LuaFunc_CompStatsSync);
	lua_register(L, "CompStatsSetChartDan", LuaFunc_CompStatsSetChartDan);
	lua_register(L, "CompStatsFile", LuaFunc_CompStatsFile);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompStats);
