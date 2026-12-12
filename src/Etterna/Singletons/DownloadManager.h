#pragma once
#ifndef SM_DOWNMANAGER
#define SM_DOWNMANAGER

#include "Etterna/Globals/global.h"
#include "RageUtil/File/RageFile.h"
#include "Etterna/Models/HighScore/HighScore.h"
#include "ScreenManager.h"
#include "RageUtil/File/RageFileManager.h"
#include "Etterna/Models/Misc/Difficulty.h"

#include "curl/curl.h"
#include "rapidjson/document.h"

#include <deque>
#include <unordered_set>
#include <unordered_map>
#include <math.h>

class DownloadablePack;
class RageTexture;

class ProgressData
{
  public:
	/// total bytes
	std::atomic<curl_off_t> total{ 0 };
	/// bytes downloaded
	std::atomic<curl_off_t> downloaded{ 0 };
	/// seconds passed
	float time{ 0 };
};

class RageFileWrapper
{
  public:
	RageFile file;
	std::atomic<size_t> bytes{ 0 };
	std::atomic<bool> stop{ false };
};

class Download
{
  public:
	Download(
	  std::string url,
	  std::string filename = "");
	~Download();
	void Install();
	void Update(float fDeltaSeconds);
	void Failed();
	std::string StartMessage()
	{
		auto str = "Downloading: " + m_TempFileName;
		if (str.length() > 64) {
			str = str.substr(0, 60) + "...";
		}
		return str;
	};
	std::string Status()
	{
		return m_TempFileName + "\n" + speed + " KB/s\n" + "Downloaded " +
			   std::to_string((progress.downloaded.load() > 0
								 ? progress.downloaded.load()
								 : p_RFWrapper.bytes.load()) /
							  1024) +
			   (progress.total.load() > 0
				  ? "/" + std::to_string(progress.total.load() / 1024) + " (KB)"
				  : "");
	}
	CURL* handle{ nullptr };
	int running{ 1 };
	ProgressData progress;
	std::string speed{ "" };
	curl_off_t downloadedAtLastUpdate{ 0 };
	curl_off_t lastUpdateDone{ 0 };
	std::string m_Url{ "" };
	RageFileWrapper p_RFWrapper;
	DownloadablePack* p_Pack{ nullptr };
	std::string m_TempFileName{ "" };
	// Lua
	void PushSelf(lua_State* L);

  protected:
	std::string MakeTempFileName(std::string s);
};

class DownloadableImage
{
  public:
	DownloadableImage(std::string url);
	~DownloadableImage();
	std::string m_Url{ "" };
	std::string filename{ "" };
	bool finished = false;
	bool inProgress = false;
	bool successful = false;

	CURL* handle{ nullptr };
	ProgressData progress;
	RageFileWrapper p_RFWrapper;
	std::vector<LuaReference> queuedLuaRefs{};
};

class DownloadablePack
{
  public:
	std::string name{ "" };
	int64_t size{ 0 };
	int id{ 0 };
	float avgDifficulty{ 0 };
	int plays{ 0 };
	int songs{ 0 };
	bool nsfw{ false };
	std::string url{ "" };
	std::string mirror{ "" };
	std::string bannerUrl{ "" };
	std::string thumbnail{ "" };
	bool downloading{ false };
	bool isQueued();
	RageTexture* GetThumbnailTexture();
	// Lua
	void PushSelf(lua_State* L);
};

class DownloadablePackPaginationKey
{
  public:
	DownloadablePackPaginationKey(const std::string& searchString,
								  std::set<std::string>& tagFilters,
								  bool tagsMatchAny,
								  int perPage,
								  const std::string& sortField,
								  bool ascendingSort)
	  : searchString(searchString)
	  , tagFilters(tagFilters)
	  , tagsMatchAny(tagsMatchAny)
	  , perPage(perPage)
	  , sortByField(sortField)
	  , sortIsAsc(ascendingSort)
	{
	}
	DownloadablePackPaginationKey()
	  : searchString("")
	  , tagFilters({})
	  , tagsMatchAny(true)
	  , perPage(0)
	  , sortByField("")
	  , sortIsAsc(true)
	{
	}

	bool operator==(const DownloadablePackPaginationKey& other) const
	{
		return (perPage == other.perPage) &&
			   (searchString == other.searchString) &&
			   (tagFilters == other.tagFilters) &&
			   (tagsMatchAny == other.tagsMatchAny) &&
			   (sortByField == other.sortByField) &&
			   (sortIsAsc == other.sortIsAsc);
	}

	std::string searchString{};
	std::set<std::string> tagFilters{};
	int perPage = 0;
	std::string sortByField{};
	bool sortIsAsc = true;
	bool tagsMatchAny = true;
};

class DownloadablePackPagination
{
  public:
	DownloadablePackPagination(const std::string& searchString,
							   std::set<std::string>& tagFilters,
							   bool tagsMatchAny,
							   int perPage,
							   const std::string& sortByField,
							   bool sortIsAsc)
	  : key(searchString,
			tagFilters,
			tagsMatchAny,
			perPage,
			sortByField,
			sortIsAsc)
	{
	}
	DownloadablePackPagination(const DownloadablePackPaginationKey& key)
	  : key(key)
	{
	}
	DownloadablePackPagination()
	  : key({}) // ??
	{
	}

	bool operator==(const DownloadablePackPagination& other)
	{
		// under normal circumstances no two paginations
		// with the same key and different data
		// should exist
		return key == other.key;
	}

	DownloadablePackPaginationKey key;

	int currentPage = 0;
	int totalEntries = 0;
	std::vector<DownloadablePack*> results{};

	// if true, page can't move
	bool pendingRequest = false;

	// if true, a request was made and got no results
	bool noResults = false;

	bool initialized = false;

	void initialize(LuaReference& whenDone = EMPTY_REFERENCE) {
		setPage(0, whenDone);
	}

	// get the cached packs on the current page
	std::vector<DownloadablePack*> get() {
		auto it = results.begin();
		if (results.size() > currentPageStartIndex()) {
			// make sure the start iterator is valid
			it += currentPageStartIndex();
		}

		std::vector<DownloadablePack*> o{};

		while (it != results.end()) {
			o.push_back(*it);
			it++;
		}
		return o;
	}

	// get all the packs that are cached
	std::vector<DownloadablePack*> getCache() { return results; }

	// move to n page and send packs to lua function
	// possibly invoking a search request
	void setPage(int page, LuaReference& whenDone = EMPTY_REFERENCE);

	// move to next page and send packs to lua function
	// possibly invoking a search request
	void nextPage(LuaReference& whenDone = EMPTY_REFERENCE)
	{
		setPage(getNextPageNbr(), whenDone);
	}
	// move to prev page and send packs to lua function
	// possibly invoking a search request
	void prevPage(LuaReference& whenDone = EMPTY_REFERENCE)
	{
		setPage(getPrevPageNbr(), whenDone);
	}

	// number of pages, so "1" has only a page "0"
	int getTotalPages() {
		return static_cast<int>(ceilf(static_cast<float>(totalEntries) /
									  static_cast<float>(key.perPage)));
	}

	// Lua
	void PushSelf(lua_State* L);

  private:
	/// Default empty reference for calls allowing Lua functions to be passed
	static LuaReference EMPTY_REFERENCE;

	std::set<int> finishedPageRequests{};

	// return inclusive starting index of page
	int currentPageStartIndex() {
		return key.perPage * currentPage;
	}

	int getNextPageNbr() {
		if (key.perPage >= totalEntries) {
			return 0;
		}
		if (currentPage == getTotalPages() - 1) {
			return 0;
		} else {
			return currentPage + 1;
		}
	}
	int getPrevPageNbr() {
		if (key.perPage >= totalEntries) {
			return 0;
		}
		if (currentPage == 0) {
			return getTotalPages() - 1;
		} else {
			return currentPage - 1;
		}
	}

	bool mustRequestPage(int page) {
		const auto ind = key.perPage * page;
		if (results.size() <= ind) {
			// dont make requests out of range
			return false;
		}
		// if null, need to request it
		return results.at(ind) == nullptr;
	}
};

// required to actually use the key as a key
// in unordered containers
template<>
struct std::hash<DownloadablePackPaginationKey>
{
	std::size_t operator()(const DownloadablePackPaginationKey& k) const {
		size_t r = 17;
		r = r * 31 + std::hash<int>()(k.perPage);
		r = r * 31 + std::hash<std::string>()(k.searchString);
		size_t s = 0;
		for (const auto& tag : k.tagFilters) {
			std::hash<std::string> h;
			s ^= h(tag) + 0x9e3779b9 + (s << 6) + (s >> 2);
		}
		r = r * 31 + s;
		r = r * 31 + std::hash<std::string>()(k.sortByField);
		r = r * 31 + std::hash<bool>()(k.sortIsAsc);
		r = r * 31 + std::hash<bool>()(k.tagsMatchAny);
		return r;
	}
};

struct ApiSearchCriteria
{
	// request body
	std::string packName{};
	std::string songName{};
	std::string chartAuthor{};
	std::string songArtist{};
	std::vector<std::string> packTags{};
	bool packTagsMatchAny = true;

	std::string sortBy{};
	bool sortIsAscending = true;

	// request params (actual names)
	int page = 0;
	int per_page = 0;

	auto DebugString() const -> std::string
	{
		std::string o = "(ApiSearchCriteria ";
		o += fmt::format("page: {}, per_page: {}", page, per_page);
		if (!packName.empty()) {
			o += fmt::format(", packName: {}", packName);
		}
		if (!songName.empty()) {
			o += fmt::format(", songName: {}", songName);
		}
		if (!chartAuthor.empty()) {
			o += fmt::format(", chartAuthor: {}", chartAuthor);
		}
		if (!songArtist.empty()) {
			o += fmt::format(", songArtist: {}", songArtist);
		}
		if (!packTags.empty()) {
			o += fmt::format(", tags (matchAny={}): [", packTagsMatchAny);
			for (auto& s : packTags) {
				o += fmt::format("'{}'", s);
			}
			o += "]";
		}
		if (!sortBy.empty()) {
			o += fmt::format(
			  ", sortBy: {}:{}", sortBy, sortIsAscending ? "asc" : "desc");
		}
		return o + ")";
	}
};


class HTTPRequest
{
  public:
	HTTPRequest(
	  CURL* h,
	  std::function<void(HTTPRequest&)> done = [](HTTPRequest& req) {},
	  curl_httppost* postform = nullptr,
	  std::function<void(HTTPRequest&)> fail = [](HTTPRequest& req) {},
	  bool requiresLogin = false)
	  : handle(h)
	  , form(postform)
	  , Done(done)
	  , Failed(fail)
	  , requiresLogin(requiresLogin){};
	long response_code{ 0 };
	CURL* handle{ nullptr };
	curl_httppost* form{ nullptr };
	std::string result;
	std::string headers;
	std::function<void(HTTPRequest&)> Done;
	std::function<void(HTTPRequest&)> Failed;
	bool requiresLogin = false;
};
enum class RequestMethod
{
	GET = 0,
	POST = 1,
	PATCH = 2,
	DEL = 3,
};
class DownloadManager
{
	// comp: pack search, pack/bundle downloads and pack thumbnails only.
	// Online accounts, score upload, leaderboards, replays and the online
	// favorites/goals/playlists sync were removed.
  public:
	DownloadManager();
	~DownloadManager();

	/////
	// Upkeep
	void Init();
	void Update(float fDeltaSeconds);
	void UpdatePacks(float fDeltaSeconds);
	void UpdateHTTP(float fDeltaSeconds);
	void UpdateGameplayState(bool gameplay);

	/////
	// Lua external access
	void PushSelf(lua_State* L);

	/////
	// State getters
	bool InGameplay() { return gameplay; }

	/////
	// Pack API
	// Loads pack tags (and bundle listings) once, the first time they are
	// needed. Never called at startup.
	void RefreshPackTags();
	void SearchForPacks(ApiSearchCriteria searchCriteria,
						std::function<void(rapidjson::Document&)> packSearchParser)
	{
		MultiSearchRequest(searchCriteria, packSearchParser);
	}

	DownloadablePackPagination& GetPackPagination(
	  const std::string& searchString,
	  std::set<std::string> tagFilters,
	  bool tagsMatchAny,
	  int perPage,
	  const std::string& sortBy,
	  bool sortIsAsc);
	std::shared_ptr<Download> DownloadAndInstallPack(const std::string& url,
													 std::string filename = "");
	std::shared_ptr<Download> DownloadAndInstallPack(DownloadablePack* pack,
													 bool mirror = false);

	void DownloadCoreBundle(const std::string& bundlename, bool mirror = false);
	std::vector<DownloadablePack*> GetCoreBundle(const std::string& bundlename);

	void DownloadImage(const std::string& url,
					   LuaReference& callback = EMPTY_REFERENCE);

	// Opens comp's GitHub pages in the browser
	bool OpenProjectPage(const std::string& path);
	bool ShowBugReportSite();
	bool ShowProjectReleases() {
		return OpenProjectPage("/releases");
	}
	bool ShowProjectSite() {
		return OpenProjectPage("");
	}

	/////
	// Pack downloads
	// Active downloads
	std::map<std::string, std::shared_ptr<Download>> downloads;
	// (pack,isMirror)
	std::deque<std::pair<DownloadablePack*, bool>> DownloadQueue;
	std::map<std::string, std::shared_ptr<Download>> finishedDownloads;
	std::map<std::string, std::shared_ptr<Download>> pendingInstallDownloads;
	std::map<int, DownloadablePack> downloadablePacks;
	std::unordered_map<std::string, std::vector<std::string>> packTags;
	std::unordered_map<DownloadablePackPaginationKey,
					   DownloadablePackPagination>
	  downloadablePackPaginations{};
	// (tag_name, list of pack ids) -- we use this for bundles
	std::unordered_map<std::string, std::set<int>> tagPacks;

  private:
	// Checks for generic response codes where we have consistent behavior
	// status 401/403 - log it
	bool HandleAuthErrorResponse(const std::string& endpoint, HTTPRequest& req);
	// status 429 - requeue the request, wait a while
	bool HandleRatelimitResponse(const std::string& endpoint, HTTPRequest& req);
	bool QueueRequestIfRatelimited(const std::string& endpiont,
								   HTTPRequest& req);
	void QueueRatelimitedRequest(const std::string& endpoint, HTTPRequest& req);
	// basically returns HandleAuthErrorResponse || HandleRatelimitResponse
	// and runs the given lambda for the 401 or the 429. Won't run the 429
	// if a 401 is given first.
	bool Handle401And429Response(
	  const std::string& endpoint,
	  HTTPRequest& req,
	  std::function<void()> if401 = []() {},
	  std::function<void()> if429 = []() {});

	void GetPackTagsRequest();
	void CachePacksForTag(const std::string& tag);

	void MultiSearchRequest(ApiSearchCriteria searchCriteria,
							std::function<void(rapidjson::Document&)> whenDoneParser);

	// To send a request to API base URL and ratelimit at that URL
	HTTPRequest* SendRequest(
	  std::string requestName,
	  std::vector<std::pair<std::string, std::string>> params,
	  std::function<void(HTTPRequest&)> done,
	  bool requireLogin = false,
	  RequestMethod httpMethod = RequestMethod::GET,
	  bool compressed = false,
	  bool async = true,
	  bool withBearer = false);
	// To send a request to API based URL, ratelimit at different path
	HTTPRequest* SendRequest(
	  std::string requestName,
	  std::string apiPath,
	  std::vector<std::pair<std::string, std::string>> params,
	  std::function<void(HTTPRequest&)> done,
	  bool requireLogin = false,
	  RequestMethod httpMethod = RequestMethod::GET,
	  bool compressed = false,
	  bool async = true,
	  bool withBearer = false);
	// Send a request directly to a given URL, ratelimit at other path
	HTTPRequest* SendRequestToURL(
	  std::string url,
	  std::string apiPath,
	  std::vector<std::pair<std::string, std::string>> params,
	  std::function<void(HTTPRequest&)> done,
	  bool requireLogin,
	  RequestMethod httpMethod,
	  bool compressed,
	  bool async,
	  bool withBearer);

	// Active HTTP requests (async, curlMulti)
	std::vector<HTTPRequest*> HTTPRequests;

	CURLM* pack_multi_handle = nullptr;
	CURLM* http_req_handle = nullptr;

	// Currently in gameplay y/n
	bool gameplay{ false };
	bool initialized{ false };
	// Pack tag request sent and not failed yet
	bool packTagsRequested{ false };

	float timeSinceLastDownload = 0.F;

	std::unordered_map<std::string, std::chrono::steady_clock::time_point>
	  endpointRatelimitTimestamps{};
	std::unordered_map<std::string, std::vector<HTTPRequest*>>
	  ratelimitedRequestQueue{};

	std::unordered_map<std::string, DownloadableImage*> downloadableImages{};

  public:
	void RefreshPackList(const std::string& url);
};

extern std::shared_ptr<DownloadManager> DLMAN;

#endif
