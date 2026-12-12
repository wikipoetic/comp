#include "Etterna/Globals/global.h"
#include "RageUtil/File/RageFileManager.h"
#include "ScreenManager.h"
#include "Etterna/Models/Misc/Preference.h"
#include "Core/Services/Locator.hpp"
#include "Core/Platform/Platform.hpp"
#include "Core/Misc/AppInfo.hpp"
#include "RageUtil/File/RageFile.h"
#include "RageUtil/Utils/RageUtil.h"
#include "DownloadManager.h"
#include "GameState.h"
#include "ScoreManager.h"
#include "Etterna/Models/Misc/GamePreferences.h"
#include "ProfileManager.h"
#include "SongManager.h"
#include "ScoreManager.h"
#include "Etterna/Screen/Others/ScreenInstallOverlay.h"
#include "Etterna/Screen/Others/ScreenSelectMusic.h"
#include "Etterna/Globals/SpecialFiles.h"
#include "Etterna/Models/Songs/Song.h"
#include "Etterna/Models/Misc/PlayerStageStats.h"
#include "Etterna/Models/Misc/PlayerOptions.h"
#include "Etterna/Models/Songs/SongOptions.h"
#include "RageUtil/Graphics/RageTextureManager.h"
#include "Etterna/Singletons/CryptManager.h"

#include "rapidjson/writer.h"
#include "rapidjson/error/en.h"
#include "rapidjson/stringbuffer.h"

#ifdef _WIN32
#include <intrin.h>
#endif

#include <cmath>
#include <regex>
#include <tuple>
#include <unordered_set>
#include <algorithm>

using namespace rapidjson;

std::shared_ptr<DownloadManager> DLMAN = nullptr;

static int imagesDownloaded = 0;

// comp: this file only handles pack search, pack/bundle downloads and pack
// thumbnails. Account login, score upload, leaderboards, replays, online
// favorites/goals/playlists and the version check were removed (comp is
// offline apart from pack downloads).

// Pack API Preferences
static Preference<unsigned int> maxDLPerSecond(
  "maximumBytesDownloadedPerSecond",
  0);
static Preference<unsigned int> maxDLPerSecondGameplay(
  "maximumBytesDownloadedPerSecondDuringGameplay",
  1000000);
static Preference<unsigned int> maxPacksToDownloadAtOnce(
  "parallelDownloadsAllowed",
  1);
static Preference<float> DownloadCooldownTime(
  "secondsBetweenConsecutiveDownloads",
  5.F);

// Pack list/search API (EtternaOnline). The only servers comp talks to.
static Preference<std::string> serverURL("BaseOnlineAPIUrl",
										 "https://api.etternaonline.com");
static Preference<std::string> searchURL("BaseOnlineAPISearchUrl",
										 "https://search.etternaonline.com");

static const std::string PROJECT_HOME_PAGE =
  "https://github.com/wikipoetic/comp";
static const std::string PROJECT_BUG_REPORTS =
  "https://github.com/wikipoetic/comp/issues";
static const std::string DL_DIR = SpecialFiles::CACHE_DIR + "Downloads/";

// endpoint construction constants
// all paths should begin with / and end without /
/// API root path
static constexpr std::string_view API_ROOT = "/api/client";
static constexpr std::string_view API_KEY =
  "CvsrvreCj5YnhxYcpFboFKZvCBf6wbNV2tAX4XAojD7mBFLVojCpEnhicLnRFy7wCqY2LRoocAhS"
  "uLcQxMWZvRDewJAzCgA82UFPKvWMQbXp6GjikqqRVNfqopwWk6nFy";
static constexpr std::string_view TYPESENSE_API_KEY =
  "uNVBQbmgvnet2LTpT6sE3XYe7JeD8xej";

static constexpr std::string_view API_TAGS = "/tags";
static constexpr std::string_view API_SEARCH = "/multi_search";

static constexpr bool DO_COMPRESS = true;
static constexpr bool DONT_COMPRESS = false;

inline std::string
APIROOT()
{
	return serverURL.Get() + std::string(API_ROOT);
}

inline std::string
SEARCHROOT()
{
	return searchURL.Get();
}

size_t
write_memory_buffer(void* contents, size_t size, size_t nmemb, void* userp)
{
	size_t realsize = size * nmemb;
	std::string tmp(static_cast<char*>(contents), realsize);
	static_cast<std::string*>(userp)->append(tmp);
	return realsize;
}
template<typename T>
inline void
curl_easy_setopt_log_err(CURL* handle, CURLoption option, T param)
{
	// TODO: Once we update curl replace "" with
	// curl_easy_option_by_id(option)->name
	CURLcode ret = curl_easy_setopt(handle, option, param);
	if (ret != CURLE_OK)
		//"Error setting curl option %d(%s): %s(%d)", option,
		// curl_easy_option_by_id(option)->name, curl_easy_strerror(ret), ret);
		Locator::getLogger()->warn("Error setting curl option {}({}): {}({})",
								   static_cast<int>(option),
								   "",
								   curl_easy_strerror(ret),
								   static_cast<int>(ret));
}

std::atomic<bool> QUIT_OTHER_THREADS_FLAG = false;
RageSemaphore THREAD_EXIT_COUNT("DLMAN thread exit semaphore", 0);

inline void
EmptyTempDLFileDir()
{
	std::vector<std::string> files;
	FILEMAN->GetDirListing(DL_DIR + "*", files, false, true);
	for (auto& file : files) {
		if (FILEMAN->IsAFile(file))
			FILEMAN->Remove(file);
	}
}

#pragma region curl
inline std::string
useragent()
{
	static auto agent = fmt::format("Etterna/{} ({})",
									GAMESTATE->GetEtternaVersion(),
									Core::Platform::getSystem());
	return agent;
}

inline CURL*
initBasicCURLHandle()
{
	CURL* curlHandle = curl_easy_init();
	curl_easy_setopt_log_err(
	  curlHandle, CURLOPT_USERAGENT, useragent().c_str());
	curl_easy_setopt_log_err(curlHandle, CURLOPT_ACCEPT_ENCODING, "");
	curl_easy_setopt_log_err(curlHandle, CURLOPT_SSL_VERIFYPEER, 0L);
	curl_easy_setopt_log_err(curlHandle, CURLOPT_SSL_VERIFYHOST, 0L);
	curl_easy_setopt_log_err(curlHandle, CURLOPT_FOLLOWLOCATION, 1L);
	return curlHandle;
}

inline CURL*
initCURLHandle(bool /*withBearer*/, bool acceptJson, bool compressed)
{
	// comp: no account, so requests never carry an Authorization header.
	CURL* curlHandle = initBasicCURLHandle();
	struct curl_slist* list = nullptr;
	if (acceptJson) {
		list = curl_slist_append(list, "Accept: application/json");
		list = curl_slist_append(list, "Content-Type: application/json");
		list = curl_slist_append(list, "charset: utf-8");
		list = curl_slist_append(
		  list, ("X-TYPESENSE-API-KEY: " + std::string(TYPESENSE_API_KEY)).c_str());
	}
	if (compressed) {
		// use compress_string on body
		list = curl_slist_append(list, "Content-Encoding: deflate");
		list = curl_slist_append(list, "Accept-Encoding: *");
	}
	curl_easy_setopt_log_err(curlHandle, CURLOPT_HTTPHEADER, list);
	curl_easy_setopt_log_err(curlHandle, CURLOPT_TIMEOUT, 120); // Seconds
	return curlHandle;
}

// Configurees a CURL handle so it writes it's output to a std::string
inline void
SetCURLResultsString(CURL* curlHandle, std::string* str)
{
	curl_easy_setopt_log_err(curlHandle, CURLOPT_WRITEDATA, str);
	curl_easy_setopt_log_err(
	  curlHandle, CURLOPT_WRITEFUNCTION, write_memory_buffer);
}

inline void
SetCURLHeadersString(CURL* curlHandle, std::string* str)
{
	curl_easy_setopt_log_err(curlHandle, CURLOPT_HEADERDATA, str);
	curl_easy_setopt_log_err(
	  curlHandle, CURLOPT_HEADERFUNCTION, write_memory_buffer);
}

inline void
SetCURLURL(CURL* curlHandle, std::string url)
{
	if (!(starts_with(url, "https://") || starts_with(url, "http://")))
		url = std::string("https://").append(url);
	curl_easy_setopt_log_err(curlHandle, CURLOPT_URL, url.c_str());
}

inline void
CURLAPIURL(CURL* curlHandle, std::string endpoint)
{
	SetCURLURL(curlHandle, APIROOT() + endpoint);
}

inline auto
CURLSEARCHURL(CURL* curlHandle, std::string endpoint)
{
	SetCURLURL(curlHandle, SEARCHROOT() + endpoint);
}

void
CURLFormPostField(curl_httppost*& form,
				  curl_httppost*& lastPtr,
				  const char* field,
				  const char* value)
{
	curl_formadd(&form,
				 &lastPtr,
				 CURLFORM_COPYNAME,
				 field,
				 CURLFORM_COPYCONTENTS,
				 value,
				 CURLFORM_END);
}

inline void
SetCURLFormPostField(curl_httppost*& form,
					 curl_httppost*& lastPtr,
					 char* field,
					 char* value)
{
	CURLFormPostField(form, lastPtr, field, value);
}

inline void
SetCURLFormPostField(curl_httppost*& form,
					 curl_httppost*& lastPtr,
					 const char* field,
					 std::string value)
{
	CURLFormPostField(form, lastPtr, field, value.c_str());
}

inline void
SetCURLFormPostField(curl_httppost*& form,
					 curl_httppost*& lastPtr,
					 std::string field,
					 std::string value)
{
	CURLFormPostField(form, lastPtr, field.c_str(), value.c_str());
}

template<typename T>
inline void
SetCURLFormPostField(curl_httppost*& form,
					 curl_httppost*& lastPtr,
					 std::string field,
					 T value)
{
	CURLFormPostField(
	  form, lastPtr, field.c_str(), std::to_string(value).c_str());
}
#pragma endregion curl

inline std::string
jsonObjectToString(Value& doc)
{
	StringBuffer buffer;
	Writer<StringBuffer> w(buffer);
	doc.Accept(w);
	return buffer.GetString();
}

inline float
getJsonFloat(Value& doc, const char* name)
{
	if (doc.HasMember(name)) {
		if (doc[name].IsFloat()) {
			return doc[name].GetFloat();
		} else if (doc[name].IsInt()) {
			return static_cast<float>(doc[name].GetInt());
		} else if (doc[name].IsString()) {
			try {
				return std::stof(doc[name].GetString());
			} catch (...) {
			}
		}
	}
	return 0.F;
}

inline std::string
getJsonString(Value& doc, const char* name)
{
	if (doc.HasMember(name)) {
		if (doc[name].IsString()) {
			return doc[name].GetString();
		} else if (doc[name].IsFloat()) {
			return std::to_string(doc[name].GetFloat());
		} else if (doc[name].IsInt()) {
			return std::to_string(doc[name].GetInt());
		} else if (doc[name].IsInt64()) {
			return std::to_string(doc[name].GetInt64());
		} else {
			return jsonObjectToString(doc[name]);
		}
	}
	return "";
}

inline int
getJsonInt(Value& doc, const char* name)
{
	if (doc.HasMember(name)) {
		if (doc[name].IsInt()) {
			return doc[name].GetInt();
		} else if (doc[name].IsFloat()) {
			return static_cast<int>(doc[name].GetFloat());
		} else if (doc[name].IsString()) {
			try {
				return std::stoi(doc[name].GetString());
			} catch (...) {
			}
		}
	}
	return 0;
}

inline int64_t
getJsonInt64(Value& doc, const char* name)
{
	if (doc.HasMember(name)) {
		if (doc[name].IsInt64()) {
			return doc[name].GetInt64();
		} else if (doc[name].IsFloat()) {
			return static_cast<int64_t>(doc[name].GetFloat());
		} else if (doc[name].IsString()) {
			try {
				return std::stol(doc[name].GetString());
			} catch (...) {
			}
		}
	}
	return 0;
}

inline bool
getJsonBool(Value& doc, const char* name)
{
	if (doc.HasMember(name)) {
		if (doc[name].IsBool()) {
			return doc[name].GetBool();
		} else if (doc[name].IsInt()) {
			return static_cast<bool>(doc[name].GetInt());
		} else if (doc[name].IsString()) {
			try {
				return EqualsNoCase(doc[name].GetString(), "true");
			} catch (...) {
			}
		}
	}
	return false;
}

inline bool
parseJson(Document& d, HTTPRequest& req, const char* reqName)
{
	if (d.Parse(req.result.c_str()).HasParseError()) {
		Locator::getLogger()->error("{} Parse Error: status {} | response: {}",
									reqName,
									req.response_code,
									req.result);
		return true;
	}
	return false;
}

inline Value
stringToVal(const std::string& str,
			Document::AllocatorType& allocator,
			std::string defaultVal = "")
{
	Value v;
	if (str.empty()) {
		v.SetString(defaultVal.c_str(), allocator);
	} else {
		v.SetString(str.c_str(), allocator);
	}
	return v;
}

std::string
UrlEncode(const std::string& str)
{
	char* escaped = curl_easy_escape(nullptr, str.data(), str.length());
	std::string ret(escaped);
	curl_free(escaped);
	return ret;
}

inline std::string
encodeDownloadUrl(const std::string& url)
{
	auto last_slash = url.find_last_of('/');
	auto base_url = url.substr(0, last_slash + 1);
	auto filename = url.substr(last_slash + 1);
	int outlength = 0;
	char* unescaped_c_char_filename = curl_easy_unescape(
	  nullptr, filename.c_str(), filename.length(), &outlength);
	std::string unescaped_filename(unescaped_c_char_filename, outlength);
	curl_free(unescaped_c_char_filename);
	return base_url + UrlEncode(unescaped_filename);
}

inline std::unordered_map<std::string, std::string>
extractHeaderMap(const std::string& headersStr)
{
	std::vector<std::string> lines{};
	split(headersStr, "\r\n", lines);
	std::unordered_map<std::string, std::string> o{};
	for (auto& x : lines) {
		std::vector<std::string> leftright{};
		split(x, ": ", leftright);
		if (leftright.size() >= 2) {
			o.emplace(leftright.at(0), leftright.at(1));
		}
		if (leftright.size() != 2) {
			Locator::getLogger()->debug(
			  "Header String line in unexpected form: {}", x);
		}
	}
	return o;
}

DownloadManager::DownloadManager()
{
	EmptyTempDLFileDir();
	curl_global_init(CURL_GLOBAL_ALL);
	// Register with Lua.
	{
		Lua* L = LUA->Get();
		lua_pushstring(L, "DLMAN");
		PushSelf(L);
		lua_settable(L, LUA_GLOBALSINDEX);
		LUA->Release(L);
	}
}

DownloadManager::~DownloadManager()
{
	QUIT_OTHER_THREADS_FLAG.store(true);
	THREAD_EXIT_COUNT.Wait();
	THREAD_EXIT_COUNT.Wait();
	EmptyTempDLFileDir();
	curl_global_cleanup();

	// for completeness, unregister with LUA
	// this is usually triggered at shutdown
	// technically both a leak and not a leak
	if (LUA != nullptr) {
		LUA->UnsetGlobal("DLMAN");
	}
}

enum class RequestResultStatus
{
	Done = 0,
	Failed = 1,
};
struct RequestResult
{
	RequestResultStatus status;
	long response_code;
};
std::mutex G_MTX_HTTP_REQS;
std::vector<CURL*> G_HTTP_REQS;
std::mutex G_MTX_HTTP_RESULT_HANDLES;
std::vector<std::pair<CURL*, RequestResult>> G_HTTP_RESULT_HANDLES;
void
AddHttpRequestHandle(CURL* handle)
{
	const std::lock_guard<std::mutex> lock(G_MTX_HTTP_REQS);
	G_HTTP_REQS.push_back(handle);
}
std::mutex G_MTX_PACK_REQS;
std::vector<CURL*> G_PACK_REQS;
std::mutex G_MTX_PACK_RESULT_HANDLES;
std::vector<std::pair<CURL*, RequestResult>> G_PACK_RESULT_HANDLES;
void
AddPackDlRequestHandle(CURL* handle)
{
	const std::lock_guard<std::mutex> lock(G_MTX_PACK_REQS);
	G_PACK_REQS.push_back(handle);
}
void
DownloadManager::Init()
{
	// comp: no version check and no request at startup. Pack tags are
	// fetched the first time something needs them (EnsurePackTags).
	initialized = true;
	pack_multi_handle = nullptr;
	std::thread([this]() {
		size_t maxDLSpeed = maxDLPerSecond;
		pack_multi_handle = curl_multi_init();
		int HandlesRunning = 0;
		std::vector<CURL*> local_http_reqs_tmp;
		std::vector<CURL*> local_http_reqs;
		std::vector<std::pair<CURL*, RequestResult>> result_handles;
		bool handle_count_changed = false;
		while (true) {
			if (QUIT_OTHER_THREADS_FLAG.load())
				break;
			{
				const std::lock_guard<std::mutex> lock(G_MTX_PACK_REQS);
				G_PACK_REQS.swap(local_http_reqs_tmp);
			}
			handle_count_changed =
			  handle_count_changed || !local_http_reqs_tmp.empty();
			for (auto& curl_handle : local_http_reqs_tmp) {
				curl_multi_add_handle(pack_multi_handle, curl_handle);
			}
			// Add all elements from local_http_reqs_tmp to local_http_reqs
			local_http_reqs.insert(
			  local_http_reqs.end(),
			  std::make_move_iterator(local_http_reqs_tmp.begin()),
			  std::make_move_iterator(local_http_reqs_tmp.end()));
			local_http_reqs_tmp.clear();
			if (handle_count_changed && maxDLSpeed != 0) {
				for (auto& handle : local_http_reqs)
					curl_easy_setopt_log_err(
					  handle,
					  CURLOPT_MAX_RECV_SPEED_LARGE,
					  static_cast<curl_off_t>(maxDLSpeed /
											  local_http_reqs.size()));
			}
			handle_count_changed = false;

			CURLMcode mc =
			  curl_multi_perform(pack_multi_handle, &HandlesRunning);
			if (HandlesRunning == 0)
				std::this_thread::sleep_for(std::chrono::milliseconds(10));
			else if (!mc)
				mc = curl_multi_poll(pack_multi_handle, NULL, 0, 10, NULL);

			// Check for finished downloads
			CURLMsg* msg;
			int msgs_left;
			while (
			  (msg = curl_multi_info_read(pack_multi_handle, &msgs_left))) {
				RequestResult res = {};
				res.status = msg->data.result != CURLE_PARTIAL_FILE &&
								 msg->msg == CURLMSG_DONE
							   ? RequestResultStatus::Done
							   : RequestResultStatus::Failed;
				curl_easy_getinfo(
				  msg->easy_handle, CURLINFO_RESPONSE_CODE, &res.response_code);
				result_handles.push_back(std::make_pair(msg->easy_handle, res));
				curl_multi_remove_handle(pack_multi_handle, msg->easy_handle);
				curl_easy_cleanup(msg->easy_handle);
			}
			if (!result_handles.empty()) {
				std::ignore = std::remove_if(
				  local_http_reqs.begin(),
				  local_http_reqs.end(),
				  [result_handles](CURL* x) {
					  return std::find_if(result_handles.begin(),
										  result_handles.end(),
										  [x](auto pair) {
											  return pair.first == x;
										  }) != result_handles.end();
				  });
				handle_count_changed = true;
				{
					const std::lock_guard<std::mutex> lock(
					  G_MTX_PACK_RESULT_HANDLES);
					G_PACK_RESULT_HANDLES.insert(
					  G_PACK_RESULT_HANDLES.end(),
					  std::make_move_iterator(result_handles.begin()),
					  std::make_move_iterator(result_handles.end()));
				}
				result_handles.clear();
			}
		}
		curl_multi_cleanup(pack_multi_handle);
		THREAD_EXIT_COUNT.Post();
	}).detach();

	http_req_handle = nullptr;
	std::thread([this]() {
		http_req_handle = curl_multi_init();
		int HandlesRunning = 0;
		std::vector<CURL*> local_http_reqs;
		std::vector<std::pair<CURL*, RequestResult>> result_handles;
		while (true) {
			if (QUIT_OTHER_THREADS_FLAG.load())
				break;
			{
				const std::lock_guard<std::mutex> lock(G_MTX_HTTP_REQS);
				G_HTTP_REQS.swap(local_http_reqs);

				auto now = std::chrono::steady_clock::now();
				for (auto& pair : endpointRatelimitTimestamps) {
					if (now > pair.second &&
						ratelimitedRequestQueue.count(pair.first) != 0u) {
						// no longer ratelimited, handle the queue
						auto& reqs = ratelimitedRequestQueue.at(pair.first);
						for (auto& req : reqs) {
							G_HTTP_REQS.push_back(req->handle);
							HTTPRequests.push_back(req);
						}
						ratelimitedRequestQueue.erase(pair.first);
					}
				}
			}
			for (auto& curl_handle : local_http_reqs) {
				curl_multi_add_handle(http_req_handle, curl_handle);
			}
			local_http_reqs.clear();

			CURLMcode mc = curl_multi_perform(http_req_handle, &HandlesRunning);
			if (HandlesRunning == 0)
				std::this_thread::sleep_for(std::chrono::milliseconds(10));
			else if (!mc)
				mc = curl_multi_poll(http_req_handle, NULL, 0, 10, NULL);

			// Check for finished http requests
			CURLMsg* msg;
			int msgs_left;
			while ((msg = curl_multi_info_read(http_req_handle, &msgs_left))) {
				RequestResult res = {};
				res.status = msg->data.result != CURLE_UNSUPPORTED_PROTOCOL &&
								 msg->msg == CURLMSG_DONE
							   ? RequestResultStatus::Done
							   : RequestResultStatus::Failed;
				curl_easy_getinfo(
				  msg->easy_handle, CURLINFO_RESPONSE_CODE, &res.response_code);
				result_handles.push_back(std::make_pair(msg->easy_handle, res));
				curl_multi_remove_handle(http_req_handle, msg->easy_handle);
				curl_easy_cleanup(msg->easy_handle);
			}
			if (!result_handles.empty()) {
				{
					const std::lock_guard<std::mutex> lock(
					  G_MTX_HTTP_RESULT_HANDLES);
					G_HTTP_RESULT_HANDLES.insert(
					  G_HTTP_RESULT_HANDLES.end(),
					  std::make_move_iterator(result_handles.begin()),
					  std::make_move_iterator(result_handles.end()));
				}
				result_handles.clear();
			}
		}
		curl_multi_cleanup(http_req_handle);
		THREAD_EXIT_COUNT.Post();
	}).detach();
}
void
DownloadManager::Update(float fDeltaSeconds)
{
	if (!initialized)
		Init();
	if (gameplay)
		return;
	UpdatePacks(fDeltaSeconds);
	UpdateHTTP(fDeltaSeconds);
}
void
DownloadManager::UpdateHTTP(float fDeltaSeconds)
{
	if (HTTPRequests.empty() || gameplay)
		return;

	static std::vector<std::pair<CURL*, RequestResult>> result_handles;
	{
		const std::lock_guard<std::mutex> lock(G_MTX_HTTP_RESULT_HANDLES);
		G_HTTP_RESULT_HANDLES.swap(result_handles);
	}
	for (auto& pair : result_handles) {
		CURL* handle = pair.first;
		RequestResultStatus res = pair.second.status;

		/* Find out which handle this message is about */
		int idx_to_delete = -1;
		for (size_t i = 0; i < HTTPRequests.size(); ++i) {
			if (handle == HTTPRequests[i]->handle) {
				// The CURL handle is freed by the other thread, for easier
				// debugging set it to null
				HTTPRequests[i]->handle = nullptr;
				HTTPRequests[i]->response_code = pair.second.response_code;

				switch (res) {
					case RequestResultStatus::Done:
						HTTPRequests[i]->Done(*(HTTPRequests[i]));
						break;
					case RequestResultStatus::Failed:
						HTTPRequests[i]->Failed(*(HTTPRequests[i]));
						break;

					default:
						Locator::getLogger()->warn(
						  "Unknown RequestResultStatus (This indicates a bug)");
				}

				if (HTTPRequests[i]->form != nullptr)
					curl_formfree(HTTPRequests[i]->form);
				HTTPRequests[i]->form = nullptr;
				delete HTTPRequests[i];
				idx_to_delete = i;
				break;
			}
		}
		// Delete this here instead of within the loop to avoid iterator
		// invalidation
		if (idx_to_delete != -1)
			HTTPRequests.erase(HTTPRequests.begin() + idx_to_delete);
	}
	result_handles.clear();
}
void
DownloadManager::UpdatePacks(float fDeltaSeconds)
{
	timeSinceLastDownload += fDeltaSeconds;
	for (auto& x : downloads) {
		/*if (x.second == nullptr) {
			Locator::getLogger()->warn("Pack download was null? URL: {}",
									   dl.first);
			continue;
		}*/
		x.second->Update(fDeltaSeconds);
	}
	if (!pendingInstallDownloads.empty() && !gameplay) {
		// Install all pending packs
		for (auto i = pendingInstallDownloads.begin();
			 i != pendingInstallDownloads.end();
			 i++) {
			i->second->Install();
			finishedDownloads[i->second->m_Url] = i->second;
		}
		pendingInstallDownloads.clear();
		// Reload
		auto screen = SCREENMAN->GetScreen(0);
		if (screen && screen->GetName() == "ScreenSelectMusic")
			static_cast<ScreenSelectMusic*>(screen)->DifferentialReload();
		else
			SONGMAN->DifferentialReload();
	}
	if (downloads.size() < maxPacksToDownloadAtOnce && !DownloadQueue.empty() &&
		timeSinceLastDownload > DownloadCooldownTime) {
		std::pair<DownloadablePack*, bool> pack = DownloadQueue.front();
		DownloadQueue.pop_front();
		DLMAN->DownloadAndInstallPack(pack.first, pack.second);
	}
	if (downloads.empty())
		return;

	static std::vector<std::pair<CURL*, RequestResult>> result_handles;
	{
		const std::lock_guard<std::mutex> lock(G_MTX_PACK_RESULT_HANDLES);
		G_PACK_RESULT_HANDLES.swap(result_handles);
	}
	bool finishedADownload = false;
	for (auto& pair : result_handles) {
		CURL* handle = pair.first;
		RequestResultStatus res = pair.second.status;

		/* Find out which handle this message is about */
		for (auto i = downloads.begin(); i != downloads.end(); i++) {
			auto& dl = i->second;
			if (handle == dl->handle) {
				if (dl->p_RFWrapper.stop) {
					dl->Failed();
					finishedDownloads[dl->m_Url] = dl;
				} else if (res == RequestResultStatus::Done) {
					timeSinceLastDownload = 0;
					pendingInstallDownloads[dl->m_Url] = dl;
				} else if (res == RequestResultStatus::Failed) {
					i->second->Failed();
					finishedDownloads[dl->m_Url] = dl;
				}
				finishedADownload = true;
				dl->p_RFWrapper.file.Flush();
				if (dl->p_RFWrapper.file.IsOpen())
					dl->p_RFWrapper.file.Close();
				dl->handle = nullptr;
				if (dl->p_Pack != nullptr)
					dl->p_Pack->downloading = false;
				downloads.erase(i);
				break;
			}
		}
	}
	result_handles.clear();

	if (finishedADownload && downloads.empty()) {
		MESSAGEMAN->Broadcast("AllDownloadsCompleted");
	}
}

void
DownloadManager::UpdateGameplayState(bool bGameplay)
{
	if (gameplay != bGameplay) {
		if (bGameplay)
			MESSAGEMAN->Broadcast("PausingDownloads");
		else
			MESSAGEMAN->Broadcast("ResumingDownloads");
	}
	gameplay = bGameplay;
}

std::shared_ptr<Download>
DownloadManager::DownloadAndInstallPack(DownloadablePack* pack, bool mirror)
{
	std::vector<std::string> packs;
	SONGMAN->GetSongGroupNames(packs);
	for (auto packName : packs) {
		if (packName == pack->name) {
			SCREENMAN->SystemMessage("Already have pack " + packName +
									 ", not downloading");
			return nullptr;
		}
	}
	if (downloads.size() >= maxPacksToDownloadAtOnce) {
		DownloadQueue.push_back(std::make_pair(pack, mirror));
		return nullptr;
	}
	std::string& url = mirror ? pack->mirror : pack->url;
	auto encoded_url = encodeDownloadUrl(url);

	auto dl = DownloadAndInstallPack(encoded_url, pack->name + ".zip");
	dl->p_Pack = pack;
	dl->p_Pack->downloading = true;
	return dl;
}

std::shared_ptr<Download>
DownloadManager::DownloadAndInstallPack(const std::string& url,
										std::string filename)
{
	auto dl = std::make_shared<Download>(url, filename);

	AddPackDlRequestHandle(dl->handle);
	downloads[url] = dl;

	SCREENMAN->SystemMessage(dl->StartMessage());

	return dl;
}

HTTPRequest*
DownloadManager::SendRequest(
  std::string requestName,
  std::vector<std::pair<std::string, std::string>> params,
  std::function<void(HTTPRequest&)> done,
  bool requireLogin,
  RequestMethod httpMethod,
  bool compressed,
  bool async,
  bool withBearer)
{
	return SendRequest(requestName,
					   requestName,
					   params,
					   done,
					   requireLogin,
					   httpMethod,
					   compressed,
					   async,
					   withBearer);
}

HTTPRequest*
DownloadManager::SendRequest(
  std::string requestName,
  std::string apiPath,
  std::vector<std::pair<std::string, std::string>> params,
  std::function<void(HTTPRequest&)> done,
  bool requireLogin,
  RequestMethod httpMethod,
  bool compressed,
  bool async,
  bool withBearer)
{
	return SendRequestToURL(APIROOT() + requestName,
							apiPath,
							params,
							done,
							requireLogin,
							httpMethod,
							compressed,
							async,
							withBearer);
}

HTTPRequest*
DownloadManager::SendRequestToURL(
  std::string url,
  std::string apiPath,
  std::vector<std::pair<std::string, std::string>> params,
  std::function<void(HTTPRequest&)> afterDone,
  bool requireLogin,
  RequestMethod httpMethod,
  bool compressed,
  bool async,
  bool withBearer)
{
	if (httpMethod == RequestMethod::GET && !params.empty()) {
		url += "?";
		for (auto& param : params)
			url += param.first + "=" + param.second + "&";
		url = url.substr(0, url.length() - 1);
	}
	auto done = [url,
				 params,
				 afterDone,
				 requireLogin,
				 httpMethod,
				 async,
				 withBearer,
				 this](auto& req) {
		if (afterDone)
			afterDone(req);
	};
	CURL* curlHandle = initCURLHandle(withBearer, false, compressed);
	SetCURLURL(curlHandle, url);
	HTTPRequest* req;
	if (httpMethod == RequestMethod::POST) {
		curl_httppost* form = nullptr;
		curl_httppost* lastPtr = nullptr;
		for (auto& param : params)
			CURLFormPostField(
			  form, lastPtr, param.first.c_str(), param.second.c_str());
		curl_easy_setopt_log_err(curlHandle, CURLOPT_HTTPPOST, form);
		req = new HTTPRequest(curlHandle, done, form);
	} else if (httpMethod == RequestMethod::PATCH) {
		// THIS PROBABLY DOESNT WORK
		// USE AT YOUR OWN RISK
		// PROBABLY DO IT ANOTHER WAY
		curl_httppost* form = nullptr;
		curl_httppost* lastPtr = nullptr;
		for (auto& param : params)
			CURLFormPostField(
			  form, lastPtr, param.first.c_str(), param.second.c_str());
		curl_easy_setopt_log_err(curlHandle, CURLOPT_HTTPPOST, form);
		curl_easy_setopt_log_err(curlHandle, CURLOPT_CUSTOMREQUEST, "PATCH");
		req = new HTTPRequest(curlHandle, done, form);
	} else if (httpMethod == RequestMethod::DEL) {
		req = new HTTPRequest(curlHandle, done);
		curl_easy_setopt_log_err(curlHandle, CURLOPT_CUSTOMREQUEST, "DELETE");
	} else {
		req = new HTTPRequest(curlHandle, done);
		curl_easy_setopt_log_err(curlHandle, CURLOPT_HTTPGET, 1L);
	}
	SetCURLResultsString(curlHandle, &(req->result));
	SetCURLHeadersString(curlHandle, &(req->headers));
	if (async) {
		if (req != nullptr) {
			req->requiresLogin = requireLogin;
		}
		if (!QueueRequestIfRatelimited(apiPath, *req)) {
			AddHttpRequestHandle(req->handle);
			HTTPRequests.push_back(req);
		}
	} else {
		Locator::getLogger()->debug("Waiting on synchronous curl call");
		CURLcode res = curl_easy_perform(req->handle);
		curl_easy_cleanup(req->handle);
		done(*req);
		Locator::getLogger()->debug("Synchronous curl call completed");
		delete req;
		return nullptr;
	}
	return req;
}

bool
DownloadManager::HandleRatelimitResponse(const std::string& endpoint,
										 HTTPRequest& req)
{
	const auto& status = req.response_code;
	if (status != 429) {
		return false;
	}

	const auto ratelimitHeader = "Retry-After";
	auto headers = extractHeaderMap(req.headers);

	auto waitSeconds = 60;
	if (headers.count(ratelimitHeader) != 0u) {
		try {
			waitSeconds = std::stoi(headers.at(ratelimitHeader));
		} catch (...) {
			Locator::getLogger()->warn("Failed to turn Retry-After from string "
									   "to number, defaulted to 60 - Value: {}",
									   headers.at(ratelimitHeader));
		}
	}

	Locator::getLogger()->warn("{} {} - Rate Limited. Requeueing request to "
							   "the endpoint after {} seconds",
							   endpoint,
							   status,
							   waitSeconds);

	auto newTimestamp =
	  std::chrono::steady_clock::now() + std::chrono::seconds(waitSeconds);

	{
		const std::lock_guard<std::mutex> lock(G_MTX_HTTP_REQS);
		endpointRatelimitTimestamps[endpoint] = newTimestamp;
	}

	// the calling function needs to call QueueRatelimitedRequest next
	// but with a new copy of the request

	return true;
}

bool
DownloadManager::QueueRequestIfRatelimited(const std::string& endpoint,
										   HTTPRequest& req)
{
	{
		const std::lock_guard<std::mutex> lock(G_MTX_HTTP_REQS);
		if (endpointRatelimitTimestamps.count(endpoint) == 0u) {
			return false;
		}

		auto ratelimitTimestamp = endpointRatelimitTimestamps.at(endpoint);
		if (std::chrono::steady_clock::now() > ratelimitTimestamp) {
			endpointRatelimitTimestamps.erase(endpoint);
			return false;
		}
	}

	QueueRatelimitedRequest(endpoint, req);

	return true;
}

void
DownloadManager::QueueRatelimitedRequest(const std::string& endpoint,
										 HTTPRequest& req)
{
	{
		const std::lock_guard<std::mutex> lock(G_MTX_HTTP_REQS);
		if (ratelimitedRequestQueue.count(endpoint) == 0u) {
			ratelimitedRequestQueue.emplace(endpoint,
											std::vector<HTTPRequest*>());
		}
		ratelimitedRequestQueue.at(endpoint).push_back(&req);
	}
}

bool
DownloadManager::HandleAuthErrorResponse(const std::string& endpoint,
										 HTTPRequest& req)
{
	const auto& status = req.response_code;
	if (status != 401 && status != 403) {
		return false;
	}

	if (status == 403) {
		Locator::getLogger()->warn(
		  "{} {} - Auth Error. You are probably banned", endpoint, status);
	} else {
		Locator::getLogger()->warn(
		  "{} {} - Auth Error", endpoint, status);
	}

	return true;
}

bool
DownloadManager::Handle401And429Response(const std::string& endpoint,
										 HTTPRequest& req,
										 std::function<void()> if401,
										 std::function<void()> if429)
{
	if (HandleAuthErrorResponse(endpoint, req)) {
		if (if401)
			if401();
		return true;
	}
	if (HandleRatelimitResponse(endpoint, req)) {
		if (if429)
			if429();
		return true;
	}
	return false;
}

bool
DownloadManager::OpenProjectPage(const std::string& path)
{
	auto url = fmt::format("{}{}", PROJECT_HOME_PAGE, path);
	Locator::getLogger()->info("Opening Project Page :: {}", url);
	if (path.find(":") != std::string::npos) {
		Locator::getLogger()->warn("You can't open any url with : in it");
		return false;
	}
	return Core::Platform::openWebsite(url);
}

bool
DownloadManager::ShowBugReportSite()
{
	return Core::Platform::openWebsite(PROJECT_BUG_REPORTS);
}

std::vector<DownloadablePack*>
DownloadManager::GetCoreBundle(const std::string& bundlename)
{
	RefreshPackTags(); // comp: tags load on first use, not at startup
	if (tagPacks.contains(bundlename)) {
		auto& packs = tagPacks.at(bundlename);
		std::vector<DownloadablePack*> o{};
		for (auto& p : packs) {
			// mapping pack ids to cached packs
			if (downloadablePacks.contains(p)) {
				o.push_back(&(downloadablePacks.at(p)));
			}
		}
		if (o.size() == 0) {
			Locator::getLogger()->warn(
			  "Tried to get bundle '{}' listing, but no packs were cached",
			  bundlename);
		}
		return o;
	} else {
		Locator::getLogger()->warn(
		  "Tried to get bundle '{}' listing, but no bundles were cached",
		  bundlename);
		return std::vector<DownloadablePack*>();
	}
}

void
DownloadManager::DownloadCoreBundle(const std::string& bundlename, bool mirror)
{
	auto bundle = GetCoreBundle(bundlename);
	sort(bundle.begin(),
		 bundle.end(),
		 [](DownloadablePack* x1, DownloadablePack* x2) {
			 return x1->size < x2->size;
		 });
	for (auto pack : bundle)
		DownloadQueue.push_back(std::make_pair(pack, mirror));
}

void
DownloadManager::RefreshPackList(const std::string& url)
{
	if (url.empty())
		return;

	/**
	*****
	*****
	*****
	THIS METHOD IS UNUSED
	*****
	*****
	*****
	*/

	const auto& CALL_ENDPOINT = url;
	const auto& CALL_PATH = url;

	Locator::getLogger()->info("Generating RefreshPackList via API: {}",
							   CALL_PATH);

	auto done = [url, &CALL_ENDPOINT, this](auto& req) {
		if (Handle401And429Response(
			  CALL_ENDPOINT,
			  req,
			  []() {},
			  [url, this]() { RefreshPackList(url); })) {
			return;
		}

		Document d;
		// return true if parse error
		auto parse = [&d, &req]() {
			return parseJson(d, req, "RefreshPackList");
		};

		const auto& response = req.response_code;
		if (response == 200) {
			parse();
			if (!d.HasMember("data") || !d["data"].IsArray()) {
				Locator::getLogger()->error(
				  "RefreshPackList Error: response data was missing or not an "
				  "array - content: {}",
				  jsonObjectToString(d));
				return;
			}

			auto& data = d["data"];
			auto& packlist = downloadablePacks;

			for (auto& pack : data.GetArray()) {
				try {
					DownloadablePack packDl;

					packDl.id = getJsonInt(pack, "id");
					packDl.name = getJsonString(pack, "name");
					packDl.url = getJsonString(pack, "download");
					packDl.mirror = getJsonString(pack, "mirror");
					if (packDl.url.empty()) {
						packDl.url = packDl.mirror;
					}
					if (packDl.mirror.empty()) {
						packDl.mirror = packDl.url;
					}
					packDl.avgDifficulty =
					  std::stof(getJsonString(pack, "overall"));
					packDl.size = getJsonInt(pack, "size");
					packDl.plays = getJsonInt(pack, "play_count");
					packDl.songs = getJsonInt(pack, "song_count");
					packDl.bannerUrl = getJsonString(pack, "banner_path");

					auto thumbnail = getJsonString(pack, "bannerTinyThumb");
					if (thumbnail.find("base64,") != std::string::npos) {
						packDl.thumbnail = thumbnail;
					} else {
						packDl.thumbnail = "";
					}

					if (packDl.name.empty()) {
						Locator::getLogger()->warn(
						  "RefreshPackList missing pack name: {}",
						  jsonObjectToString(pack));
						continue;
					}
					if (packDl.url.empty()) {
						Locator::getLogger()->warn(
						  "RefreshPackList missing pack download: {}",
						  jsonObjectToString(pack));
						continue;
					}

					if (!packlist.contains(packDl.id)) {
						packlist[packDl.id] = packDl;
					}
				} catch (std::exception& e) {
					Locator::getLogger()->error(
					  "RefreshPackList parse exception - {} - pack content: {}",
					  e.what(),
					  jsonObjectToString(pack));
				}
			}
			if (MESSAGEMAN != nullptr) {
				MESSAGEMAN->Broadcast("PackListRefreshed");
			}
		} else {
			parse();
			Locator::getLogger()->error(
			  "RefreshPackList unexpected response code {} - content: {}",
			  response,
			  jsonObjectToString(d));
		}
	};
	SendRequestToURL(CALL_PATH,
					 CALL_ENDPOINT,
					 {},
					 done,
					 false,
					 RequestMethod::GET,
					 DONT_COMPRESS,
					 true,
					 false);
}

inline std::string
ApiSearchCriteriaToJSONBody(const ApiSearchCriteria& criteria)
{
	Document d;
	Document::AllocatorType& allocator = d.GetAllocator();
	d.SetObject();

	Value arrDoc(kArrayType);

	std::string sortByField = "name";
	if (!criteria.sortBy.empty()) {
		if (criteria.sortBy != sortByField) {
			// this allows even further custom sorting
			// if you know what you are doing...
			sortByField =
			  fmt::format("{}:{},name:asc",
						  criteria.sortBy,
						  criteria.sortIsAscending ? "asc" : "desc");
		} else {
			// this is always "name:XXXX"
			sortByField =
			  fmt::format("{}:{}",
						  criteria.sortBy,
						  criteria.sortIsAscending ? "asc" : "desc");
		}
	}

	if (!criteria.packName.empty() || !criteria.packTags.empty()) {
		Document packSearchDoc;
		packSearchDoc.SetObject();

		packSearchDoc.AddMember("collection", "packs", allocator);
		packSearchDoc.AddMember(
		  "q", stringToVal(criteria.packName, allocator), allocator);
		packSearchDoc.AddMember("query_by", "name", allocator);
		packSearchDoc.AddMember("num_typos", "0", allocator);
		if (!sortByField.empty() && !sortByField.ends_with("asc") &&
			!sortByField.ends_with("desc")) {
			sortByField = fmt::format("{}:asc", sortByField);
		}
		if (!sortByField.empty()) {
			packSearchDoc.AddMember(
			  "sort_by", stringToVal(sortByField, allocator), allocator);
		}
		if (!criteria.packTags.empty()) {
			// this should produce tags:=[`4k`,`5k`] ....
			if (criteria.packTagsMatchAny) {
				auto tagstr =
				  "tags:=[`" + join("`,`", criteria.packTags) + "`]";
				packSearchDoc.AddMember(
				  "filter_by", stringToVal(tagstr, allocator), allocator);
			} else {
				std::string tagstr = "";
				for (auto& x : criteria.packTags) {
					tagstr += fmt::format("tags:=`{}` &&", x);
				}
				if (tagstr.ends_with("&&")) {
					// lol
					tagstr.pop_back();
					tagstr.pop_back();
				}
				if (!tagstr.empty()) {
					packSearchDoc.AddMember(
					  "filter_by", stringToVal(tagstr, allocator), allocator);
				}
			}
		}
		arrDoc.PushBack(packSearchDoc, allocator);
	}
	if (!criteria.songName.empty()) {
		Document songNameSearchDoc;
		songNameSearchDoc.SetObject();

		songNameSearchDoc.AddMember("collection", "songs", allocator);
		songNameSearchDoc.AddMember(
		  "q", stringToVal(criteria.songName, allocator), allocator);
		songNameSearchDoc.AddMember("query_by", "name", allocator);
		songNameSearchDoc.AddMember(
		  "sort_by", stringToVal(sortByField, allocator), allocator);
		arrDoc.PushBack(songNameSearchDoc, allocator);
	}
	if (!criteria.chartAuthor.empty()) {
		Document authorNameSearchDoc;
		authorNameSearchDoc.SetObject();

		authorNameSearchDoc.AddMember("collection", "songs", allocator);
		authorNameSearchDoc.AddMember(
		  "q", stringToVal(criteria.chartAuthor, allocator), allocator);
		authorNameSearchDoc.AddMember("query_by", "author", allocator);
		authorNameSearchDoc.AddMember(
		  "sort_by", stringToVal(sortByField, allocator), allocator);
		arrDoc.PushBack(authorNameSearchDoc, allocator);
	}
	if (!criteria.songArtist.empty()) {
		Document artistNameSearchDoc;
		artistNameSearchDoc.SetObject();

		artistNameSearchDoc.AddMember("collection", "songs", allocator);
		artistNameSearchDoc.AddMember(
		  "q", stringToVal(criteria.chartAuthor, allocator), allocator);
		artistNameSearchDoc.AddMember("query_by", "artist", allocator);
		artistNameSearchDoc.AddMember(
		  "sort_by", stringToVal(sortByField, allocator), allocator);
		arrDoc.PushBack(artistNameSearchDoc, allocator);
	}

	// if the criteria is empty, just return all packs
	if (arrDoc.Empty()) {
		Document unfilteredSearchDoc;
		unfilteredSearchDoc.SetObject();
		unfilteredSearchDoc.AddMember("collection", "packs", allocator);
		unfilteredSearchDoc.AddMember("q", "", allocator);
		unfilteredSearchDoc.AddMember("query_by", "name", allocator);
		unfilteredSearchDoc.AddMember(
		  "sort_by", stringToVal(sortByField, allocator), allocator);
		arrDoc.PushBack(unfilteredSearchDoc, allocator);
	}

	d.AddMember("searches", arrDoc, allocator);
	StringBuffer buffer;
	Writer<StringBuffer> w(buffer);
	d.Accept(w);
	return buffer.GetString();
}

void
DownloadManager::MultiSearchRequest(
  ApiSearchCriteria searchCriteria,
  std::function<void(Document&)> whenDoneParser)
{
	static constexpr auto CALL_ENDPOINT = API_SEARCH;
	static constexpr auto CALL_PATH = API_SEARCH;

	Locator::getLogger()->info("Generating MultiSearchRequest for {}",
							   searchCriteria.DebugString());

	std::vector<std::pair<std::string, std::string>> params = {
		std::make_pair("page", std::to_string(searchCriteria.page + 1)),
		std::make_pair("per_page", std::to_string(searchCriteria.per_page)),
	};

	auto url = std::string(CALL_PATH) + "?";
	for (auto& param : params)
		url += param.first + "=" + param.second + "&";
	url = url.substr(0, url.length() - 1);

	CURL* curlHandle = initCURLHandle(true, true, DONT_COMPRESS);
	CURLSEARCHURL(curlHandle, url);

	auto body = ApiSearchCriteriaToJSONBody(searchCriteria);
	curl_easy_setopt_log_err(curlHandle, CURLOPT_POST, 1L);
	curl_easy_setopt_log_err(curlHandle, CURLOPT_POSTFIELDSIZE, body.length());
	curl_easy_setopt_log_err(curlHandle, CURLOPT_COPYPOSTFIELDS, body.c_str());

	// Locator::getLogger()->info("url: {}", url);
	// Locator::getLogger()->info("body: {}", body);

	auto done = [searchCriteria, whenDoneParser, this](
				  auto& req) {
		if (Handle401And429Response(
			  CALL_ENDPOINT.data(),
			  req,
			  []() {},
			  [searchCriteria, whenDoneParser, this]() {
				  MultiSearchRequest(searchCriteria, whenDoneParser);
			  })) {
			return;
		}

		Document d;
		// return true if parse error
		auto parse = [&d, &req]() { return parseJson(d, req, "MultiSearch"); };

		parse();
		whenDoneParser(d);
	};

	HTTPRequest* req =
	  new HTTPRequest(curlHandle, done, nullptr, [whenDoneParser](auto& req) {
		  if (whenDoneParser) {
			  Document d;
			  whenDoneParser(d);
		  }
	  });
	SetCURLResultsString(curlHandle, &(req->result));
	SetCURLHeadersString(curlHandle, &(req->headers));
	if (!QueueRequestIfRatelimited(CALL_ENDPOINT.data(), *req)) {
		AddHttpRequestHandle(req->handle);
		HTTPRequests.push_back(req);
	}
	Locator::getLogger()->info("Finished creating MultiSearch request for {}",
							   searchCriteria.DebugString());
}

void
DownloadManager::RefreshPackTags()
{
	if (!packTags.empty() || packTagsRequested) {
		return;
	}
	Locator::getLogger()->info("Refreshing Pack Tags");
	packTagsRequested = true;
	GetPackTagsRequest();
}

void
DownloadManager::GetPackTagsRequest()
{
	static constexpr auto CALL_ENDPOINT = API_TAGS;
	static constexpr auto CALL_PATH = API_TAGS;

	Locator::getLogger()->info("Generating GetPackTagsRequest");

	auto done = [this](auto& req) {
		if (Handle401And429Response(
			  CALL_ENDPOINT.data(),
			  req,
			  []() {},
			  [this]() { GetPackTagsRequest(); })) {
			return;
		}

		Document d;
		// return true if parse error
		auto parse = [&d, &req]() { return parseJson(d, req, "GetPackTags"); };

		const auto& response = req.response_code;
		if (response == 200) {
			parse();
			if (!d.HasMember("data") || !d["data"].IsObject()) {
				Locator::getLogger()->error(
				  "GetPackTagsRequest Error: response data was missing or not "
				  "an "
				  "object - content: {}",
				  jsonObjectToString(d));
				return;
			}

			auto& data = d["data"];
			for (auto it = data.MemberBegin(); it != data.MemberEnd(); it++) {

				auto tagType = it->name.GetString();
				if (!it->value.IsArray()) {
					Locator::getLogger()->warn(
					  "Found tagType {} was not array. Data: {}",
					  tagType,
					  jsonObjectToString(it->value));
					continue;
				}

				auto tags = it->value.GetArray();
				packTags[tagType] = std::vector<std::string>();
				for (auto tit = tags.Begin(); tit != tags.End(); tit++) {
					packTags[tagType].push_back(tit->GetString());
				}

				Locator::getLogger()->info("Loaded tagType {} with {} tags",
										   tagType,
										   packTags[tagType].size());
			}

			if (packTags.contains("pack_bundle")) {
				for (auto& bundlename : packTags["pack_bundle"]) {
					CachePacksForTag(bundlename);
				}
			}

			if (MESSAGEMAN)
				MESSAGEMAN->Broadcast("PackTagsRefreshed");
		} else {
			packTagsRequested = false; // allow a retry on next use
			parse();
			Locator::getLogger()->error(
			  "GetPackTagsRequest unexpected response code {} - content: {}",
			  response,
			  jsonObjectToString(d));
		}
	};
	auto* req = SendRequest(CALL_PATH.data(),
							CALL_ENDPOINT.data(),
							{},
							done,
							false,
							RequestMethod::GET,
							DONT_COMPRESS,
							true,
							false);
	if (req != nullptr) {
		// network failure (offline): allow a retry on next use
		req->Failed = [this](HTTPRequest&) { packTagsRequested = false; };
	}
}

DownloadablePack
jsonToDownloadablePack(Value& pack)
{
	DownloadablePack packDl;
	packDl.id = getJsonInt(pack, "id");
	packDl.name = getJsonString(pack, "name");
	packDl.url = getJsonString(pack, "download");
	packDl.mirror = getJsonString(pack, "mirror");
	if (packDl.url.empty()) {
		packDl.url = packDl.mirror;
	}
	if (packDl.mirror.empty()) {
		packDl.mirror = packDl.url;
	}
	packDl.avgDifficulty = std::stof(getJsonString(pack, "overall"));
	packDl.size = getJsonInt64(pack, "bytes");
	packDl.plays = getJsonInt(pack, "play_count");
	packDl.songs = getJsonInt(pack, "song_count");
	packDl.bannerUrl = getJsonString(pack, "banner_path");
	packDl.nsfw = getJsonBool(pack, "nsfw");

	auto thumbnail = getJsonString(pack, "bannerTinyThumb");
	if (thumbnail.find("base64,") != std::string::npos) {
		packDl.thumbnail = thumbnail;
	} else {
		packDl.thumbnail = "";
	}

	if (packDl.name.empty()) {
		Locator::getLogger()->warn("PackPagination missing pack name: {}",
								   jsonObjectToString(pack));
	}
	if (packDl.url.empty()) {
		Locator::getLogger()->warn("PackPagination missing pack download: {}",
								   jsonObjectToString(pack));
	}
	return packDl;
}

void
DownloadManager::CachePacksForTag(const std::string& tag)
{

	Locator::getLogger()->info("Caching packs for tag '{}'", tag);

	std::vector<std::string> taglist = { tag };

	ApiSearchCriteria searchCriteria;
	searchCriteria.per_page = 100; // surely this is fine
	searchCriteria.packTags = taglist;
	searchCriteria.packTagsMatchAny = true;

	if (!tagPacks.contains(tag)) {
		tagPacks[tag] = std::set<int>();
	}

	auto parseFunc = [searchCriteria, tag](Document& d) {
		// Least Unsafe Json Traversal
		if (d.HasMember("results") && d["results"].IsArray()) {
			auto& resultArr = d["results"];
			auto& packlist = DLMAN->downloadablePacks;
			auto& localPacklist = DLMAN->tagPacks[tag];

			// Locator::getLogger()->info("{}", jsonObjectToString(d));

			for (auto& results : resultArr.GetArray()) {

				if (results.HasMember("hits") && results["hits"].IsArray()) {
					for (auto& docEntry : results["hits"].GetArray()) {
						if (docEntry.HasMember("document") &&
							docEntry["document"].IsObject()) {
							auto& pack = docEntry["document"];

							DownloadablePack packDl =
							  jsonToDownloadablePack(pack);

							if (!packlist.contains(packDl.id)) {
								packlist[packDl.id] = packDl;
							}
							localPacklist.insert(packDl.id);
							Locator::getLogger()->info(
							  "For tag '{}', cached pack {} (id {}): {}",
							  tag,
							  localPacklist.size(),
							  packDl.id,
							  packDl.name);
						}
					}
				} else {
					continue;
				}
			}
			Locator::getLogger()->info(
			  "For tag '{}', finished caching packs - {} total",
			  tag,
			  localPacklist.size());
			MESSAGEMAN->Broadcast("CoreBundlesRefreshed");
			Message msg("TagPacksRefreshed");
			msg.SetParam("tag", tag);
			MESSAGEMAN->Broadcast(msg);
		} else {
			Locator::getLogger()->warn(
			  "Pack search {} seemed to return no results? Content: {}",
			  searchCriteria.DebugString(),
			  jsonObjectToString(d));
		}
	};

	SearchForPacks(searchCriteria, parseFunc);
}

DownloadablePackPagination&
DownloadManager::GetPackPagination(const std::string& searchString,
								   std::set<std::string> tagFilters,
								   bool tagsMatchAny,
								   int perPage,
								   const std::string& sortBy,
								   bool sortIsAsc)
{
	auto key = DownloadablePackPaginationKey(
	  searchString, tagFilters, tagsMatchAny, perPage, sortBy, sortIsAsc);
	if (!downloadablePackPaginations.contains(key)) {
		downloadablePackPaginations[key] = DownloadablePackPagination(
		  searchString, tagFilters, tagsMatchAny, perPage, sortBy, sortIsAsc);
	}
	return downloadablePackPaginations[key];
}

void
DownloadablePackPagination::setPage(int page, LuaReference& whenDone)
{
	// first, see if the page is available. if it is, no work to be done
	// if the page is not cached, retrieve it.
	// when retrieving, queue further request attempts

	auto runLuaFunc = [this, whenDone]() {
		if (!whenDone.IsNil() && whenDone.IsSet()) {
			Locator::getLogger()->info("DownloadablePackPagination setPage "
									   "finished - running callback function");

			auto L = LUA->Get();
			whenDone.PushSelf(L);
			std::string error =
			  "Error running DownloadablePackPagination finish function";
			LuaHelpers::CreateTableFromArray(get(), L);

			// 1 args, 0 results
			LuaHelpers::RunScriptOnStack(L, error, 1, 0, true);
			LUA->Release(L);
		} else {
			Locator::getLogger()->info(
			  "DownloadablePackPagination setPage finished - no callback "
			  "function to run");
		}
	};

	if (noResults) {
		// no reason to make another request
		Locator::getLogger()->info("PackPagination can't repeat a search that "
								   "originally returned 0 results");
		runLuaFunc();
		return;
	}

	if (pendingRequest) {
		// cant request while already waiting for return
		Locator::getLogger()->info("PackPagination must wait for request "
								   "completion before making a new request");
		runLuaFunc();
		return;
	}

	if (finishedPageRequests.contains(page)) {
		// the page is already cached
		Locator::getLogger()->info("PackPagination returning cached page {}",
								   page);
		currentPage = page;
		initialized = true;
		pendingRequest = false;
		runLuaFunc();
		return;
	}

	bool pageIsInvalid = initialized && (page > getTotalPages() || page < 0);
	if (pageIsInvalid) {
		// we know the page couldnt have any results
		Locator::getLogger()->info(
		  "PackPagination returned early because page {} is invalid", page);
		pendingRequest = false;
		runLuaFunc();
		return;
	}

	ApiSearchCriteria searchCriteria;
	searchCriteria.page = page;
	searchCriteria.per_page = key.perPage;
	searchCriteria.packTags =
	  std::vector<std::string>(key.tagFilters.begin(), key.tagFilters.end());
	searchCriteria.packTagsMatchAny = key.tagsMatchAny;
	searchCriteria.packName = key.searchString;
	searchCriteria.sortBy = key.sortByField;
	searchCriteria.sortIsAscending = key.sortIsAsc;

	pendingRequest = true;

	auto parseFunc = [this, page, searchCriteria, runLuaFunc](Document& d) {
		// Locator::getLogger()->info("{}", jsonObjectToString(d));

		this->currentPage = page;
		this->initialized = true;
		this->pendingRequest = false;
		this->finishedPageRequests.insert(page);

		// Least Unsafe Json Traversal
		if (d.HasMember("results") && d["results"].IsArray()) {
			auto& resultArr = d["results"];
			auto& packlist = DLMAN->downloadablePacks;
			auto& localPacklist = this->results;
			auto packIndex = this->currentPageStartIndex();
			Locator::getLogger()->info("Starting at pack index {}", packIndex);
			for (auto& results : resultArr.GetArray()) {

				auto resultCount = getJsonInt(results, "found");
				if (resultCount > localPacklist.size()) {
					localPacklist.resize(resultCount);
					this->totalEntries = resultCount;
				}
				if (resultCount == 0 && localPacklist.size() == 0) {
					this->noResults = true;
				}

				if (results.HasMember("hits") && results["hits"].IsArray()) {
					for (auto& docEntry : results["hits"].GetArray()) {
						if (docEntry.HasMember("document") &&
							docEntry["document"].IsObject()) {
							auto& pack = docEntry["document"];

							DownloadablePack packDl =
							  jsonToDownloadablePack(pack);

							if (!packlist.contains(packDl.id)) {
								packlist[packDl.id] = packDl;
							}
							localPacklist.at(packIndex++) =
							  &packlist[packDl.id];
							Locator::getLogger()->info(
							  "Added pack {}: {}", packIndex - 1, packDl.name);
						}
					}
				} else {
					continue;
				}
			}
			Locator::getLogger()->info("Finished at pack index {}",
									   packIndex - 1);
		} else {
			Locator::getLogger()->warn(
			  "Pack search {} seemed to return no results? Content: {}",
			  searchCriteria.DebugString(),
			  jsonObjectToString(d));
		}
		runLuaFunc();
	};

	DLMAN->SearchForPacks(searchCriteria, parseFunc);
}

void
DownloadManager::DownloadImage(const std::string& url, LuaReference& callback)
{
	DownloadableImage* inst = nullptr;
	if (downloadableImages.count(url) > 0) {
		inst = downloadableImages.at(url);
	} else {
		inst = new DownloadableImage(url);
		downloadableImages[url] = inst;
	}

	// dont duplicate requests
	if (inst->inProgress) {
		Locator::getLogger()->warn(
		  "Skipped duplicate request for already downloading image url '{}' "
		  "and queued a callback",
		  url);
		inst->queuedLuaRefs.push_back(callback);
		return;
	}

	auto runCallbacks = [url](bool success,
							  std::string filename,
							  std::vector<LuaReference> callbacks) {
		for (LuaReference& callback : callbacks) {
			Locator::getLogger()->info("Image Download finished (url "
									   "'{}')- running {} callback functions",
									   url,
									   callbacks.size());
			if (!callback.IsNil() && callback.IsSet()) {
				auto L = LUA->Get();
				callback.PushSelf(L);
				std::string Error =
				  "Error running Image Download Finish Function: ";
				lua_pushboolean(L, success);

				RageTextureID texid = RageTextureID(filename);
				RageTexture* texresult = TEXTUREMAN->LoadTexture(texid);
				if (texresult == nullptr) {
					lua_pushnil(L);
				} else {
					texresult->PushSelf(L);
				}

				// 2 args, 0 results
				LuaHelpers::RunScriptOnStack(L, Error, 2, 0, true);
				LUA->Release(L);
			} else {
				Locator::getLogger()->info(
				  "Image Download finished (url '{}'), but no callback was set",
				  url);
			}
		}
	};

	if (!inst->finished) {
		auto onSuccess = [inst, runCallbacks](HTTPRequest& req) {
			inst->finished = true;
			inst->inProgress = false;
			inst->successful = true;
			inst->p_RFWrapper.file.Flush();
			if (inst->p_RFWrapper.file.IsOpen())
				inst->p_RFWrapper.file.Close();
			runCallbacks(true, inst->filename, inst->queuedLuaRefs);
		};
		auto onFail = [inst, runCallbacks](HTTPRequest& req) {
			inst->finished = true;
			inst->inProgress = false;
			inst->successful = false;
			inst->p_RFWrapper.file.Flush();
			if (inst->p_RFWrapper.file.IsOpen())
				inst->p_RFWrapper.file.Close();
			runCallbacks(false, inst->filename, inst->queuedLuaRefs);
		};

		HTTPRequest* req =
		  new HTTPRequest(inst->handle, onSuccess, nullptr, onFail);

		inst->queuedLuaRefs.push_back(callback);
		inst->inProgress = true;

		SetCURLHeadersString(inst->handle, &(req->headers));
		if (!QueueRequestIfRatelimited(url, *req)) {
			AddHttpRequestHandle(req->handle);
			HTTPRequests.push_back(req);
		}
		Locator::getLogger()->info("Queued Image Download at '{}'", url);
	} else {
		std::vector<LuaReference> refs{};
		refs.push_back(callback);
		runCallbacks(inst->successful, inst->filename, refs);
	}
}

DownloadableImage::DownloadableImage(std::string url)
{
	m_Url = url;
	filename = DL_DIR + "downloaded_image" + std::to_string(imagesDownloaded++);
	handle = initBasicCURLHandle();

	auto opened = p_RFWrapper.file.Open(filename, 2);

	curl_easy_setopt_log_err(handle, CURLOPT_WRITEDATA, &p_RFWrapper);
	curl_easy_setopt_log_err(
	  handle,
	  CURLOPT_WRITEFUNCTION,
	  static_cast<size_t (*)(char*, size_t, size_t, void*)>(
		[](char* dlBuffer, size_t size, size_t nmemb, void* pnf) -> size_t {
			auto RFW = static_cast<RageFileWrapper*>(pnf);
			if (RFW->stop) {
				return 0;
			}
			if (RFW->file.IsOpen()) {
				size_t b = RFW->file.Write(dlBuffer, size * nmemb);
				RFW->bytes += b;
				return b;
			}
			return 0;
		}));
	curl_easy_setopt_log_err(handle, CURLOPT_URL, m_Url.c_str());
	curl_easy_setopt_log_err(handle, CURLOPT_XFERINFODATA, &progress);
	curl_easy_setopt_log_err(
	  handle,
	  CURLOPT_XFERINFOFUNCTION,
	  static_cast<int (*)(
		void*, curl_off_t, curl_off_t, curl_off_t, curl_off_t)>(
		[](void* clientp,
		   curl_off_t dltotal,
		   curl_off_t dlnow,
		   curl_off_t ultotal,
		   curl_off_t ulnow) -> int {
			auto ptr = static_cast<ProgressData*>(clientp);
			ptr->total = dltotal;
			ptr->downloaded = dlnow;
			return 0;
		}));
	curl_easy_setopt_log_err(handle, CURLOPT_NOPROGRESS, 0);
	curl_easy_setopt_log_err(handle, CURLOPT_HTTPGET, 1L);
}

Download::Download(std::string url, std::string filename)
{
	// remove characters we cant accept
	std::regex remover("[^\\w\\s\\d.]");
	std::string cleanname = std::regex_replace(filename, remover, "_");
	auto tmpFilename =
	  DL_DIR + (!cleanname.empty() ? cleanname : MakeTempFileName(url));
	auto opened = p_RFWrapper.file.Open(tmpFilename, 2);
	m_Url = url;
	handle = initBasicCURLHandle();
	m_TempFileName = tmpFilename;

	// horrible force crash if somehow things still dont work
	ASSERT_M(opened, p_RFWrapper.file.GetError());

	curl_easy_setopt_log_err(handle, CURLOPT_WRITEDATA, &p_RFWrapper);
	curl_easy_setopt_log_err(
	  handle,
	  CURLOPT_WRITEFUNCTION,
	  static_cast<size_t (*)(char*, size_t, size_t, void*)>(
		[](char* dlBuffer, size_t size, size_t nmemb, void* pnf) -> size_t {
			auto RFW = static_cast<RageFileWrapper*>(pnf);
			if (RFW->stop) {
				return 0;
			}
			if (RFW->file.IsOpen()) {
				size_t b = RFW->file.Write(dlBuffer, size * nmemb);
				RFW->bytes += b;
				return b;
			}
			return 0;
		}));
	curl_easy_setopt_log_err(handle, CURLOPT_URL, m_Url.c_str());

	curl_easy_setopt_log_err(handle, CURLOPT_XFERINFODATA, &progress);
	curl_easy_setopt_log_err(
	  handle,
	  CURLOPT_XFERINFOFUNCTION,
	  static_cast<int (*)(
		void*, curl_off_t, curl_off_t, curl_off_t, curl_off_t)>(
		[](void* clientp,
		   curl_off_t dltotal,
		   curl_off_t dlnow,
		   curl_off_t ultotal,
		   curl_off_t ulnow) -> int {
			auto ptr = static_cast<ProgressData*>(clientp);
			ptr->total = dltotal;
			ptr->downloaded = dlnow;
			return 0;
		}));
	curl_easy_setopt_log_err(handle, CURLOPT_NOPROGRESS, 0);
	curl_easy_setopt_log_err(handle, CURLOPT_HTTPGET, 1L);
}

Download::~Download()
{
	FILEMAN->Remove(m_TempFileName);
}

void
Download::Update(float fDeltaSeconds)
{
	progress.time += fDeltaSeconds;
	if (progress.time > 1.0) {
		curl_off_t downloaded = progress.downloaded;
		speed = std::to_string(downloaded / 1024 - downloadedAtLastUpdate);
		progress.time = 0;
		downloadedAtLastUpdate = downloaded / 1024;
	}
}

void
Download::Install()
{
	Core::Platform::requestUserAttention();
	Message* msg;
	if (!SongManager::InstallSmzip(m_TempFileName))
		msg = new Message("DownloadFailed");
	else
		msg = new Message("PackDownloaded");
	msg->SetParam("pack", LuaReference::CreateFromPush(*p_Pack));
	MESSAGEMAN->Broadcast(*msg);
	delete msg;
}

std::string
Download::MakeTempFileName(std::string s)
{
	return Basename(s);
}

void
Download::Failed()
{
	Message msg("DownloadFailed");
	msg.SetParam("pack", LuaReference::CreateFromPush(*p_Pack));
	MESSAGEMAN->Broadcast(msg);
}

bool
DownloadablePack::isQueued()
{
	auto it = std::find_if(DLMAN->DownloadQueue.begin(),
						   DLMAN->DownloadQueue.end(),
						   [this](std::pair<DownloadablePack*, bool> pair) {
							   return pair.first == this;
						   });
	return it != DLMAN->DownloadQueue.end();
}

RageTexture*
DownloadablePack::GetThumbnailTexture()
{
	if (thumbnail.empty()) {
		return nullptr;
	}

	RageTextureID texid = RageTextureID(thumbnail);
	texid.base64 = true;

	return TEXTUREMAN->LoadTexture(texid);
}

// lua start
#include "Etterna/Models/Lua/LuaBinding.h"
#include "LuaManager.h"
/** @brief Allow Lua to have access to the ProfileManager. */
class LunaDownloadManager : public Luna<DownloadManager>
{
  public:
	// Pack search and downloads
	static int GetPackPagination(T* p, lua_State* L)
	{
		auto searchString = SArg(1);

		luaL_checktype(L, 2, LUA_TTABLE);
		lua_pushvalue(L, 2);
		std::vector<std::string> tagVec;
		LuaHelpers::ReadArrayFromTable(tagVec, L);
		lua_pop(L, 1);
		std::set<std::string> tags(tagVec.begin(), tagVec.end());

		auto tagsMatchAny = BArg(3);
		auto perPage = IArg(4);

		if (lua_isnoneornil(L, 5)) {
			auto& pagination = p->GetPackPagination(
			  searchString, tags, tagsMatchAny, perPage, "name", true);
			pagination.PushSelf(L);
		} else {
			auto& pagination = p->GetPackPagination(
			  searchString, tags, tagsMatchAny, perPage, SArg(5), BArg(6));
			pagination.PushSelf(L);
		}

		return 1;
	}
	static int GetAllPacks(T* p, lua_State* L)
	{
		auto& packs = p->downloadablePacks;
		lua_createtable(L, packs.size(), 0);
		auto it = packs.begin();
		for (unsigned i = 0; i < packs.size(); ++i) {
			it->second.PushSelf(L);
			it++;
			lua_rawseti(L, -2, i + 1);
		}
		return 1;
	}
	static int GetDownloadingPacks(T* p, lua_State* L)
	{
		auto& packs = p->downloadablePacks;
		std::vector<DownloadablePack*> dling;
		for (auto& pack : packs) {
			if (pack.second.downloading)
				dling.push_back(&pack.second);
		}
		lua_createtable(L, dling.size(), 0);
		for (unsigned i = 0; i < dling.size(); ++i) {
			dling[i]->PushSelf(L);
			lua_rawseti(L, -2, i + 1);
		}
		return 1;
	}
	static int GetQueuedPacks(T* p, lua_State* L)
	{
		lua_createtable(L, p->DownloadQueue.size(), 0);
		for (unsigned i = 0; i < p->DownloadQueue.size(); i++) {
			p->DownloadQueue[i].first->PushSelf(L);
			lua_rawseti(L, -2, i + 1);
		}
		return 1;
	}
	static int GetDownloads(T* p, lua_State* L)
	{
		std::map<std::string, std::shared_ptr<Download>>& dls = p->downloads;
		lua_createtable(L, dls.size(), 0);
		int j = 0;
		for (auto& dl : dls) {
			dl.second->PushSelf(L);
			lua_rawseti(L, -2, j + 1);
			j++;
		}
		return 1;
	}
	static int GetCoreBundle(T* p, lua_State* L)
	{
		// don't remove this yet or at all idk yet -mina
		auto bundle = p->GetCoreBundle(SArg(1));
		lua_createtable(L, bundle.size(), 0);
		for (size_t i = 0; i < bundle.size(); ++i) {
			bundle[i]->PushSelf(L);
			lua_rawseti(L, -2, i + 1);
		}

		size_t totalsize = 0;
		float avgpackdiff = 0.f;

		for (auto p : bundle) {
			totalsize += p->size / 1024 / 1024;
			avgpackdiff += p->avgDifficulty;
		}

		if (!bundle.empty())
			avgpackdiff /= bundle.size();

		// this may be kind of unintuitive but lets roll with it for now
		// -mina
		lua_pushnumber(L, totalsize);
		lua_setfield(L, -2, "TotalSize");
		lua_pushnumber(L, avgpackdiff);
		lua_setfield(L, -2, "AveragePackDifficulty");

		return 1;
	}
	static int DownloadCoreBundle(T* p, lua_State* L)
	{
		p->DownloadCoreBundle(SArg(1));
		return 0;
	}
	static int GetPackTags(T* p, lua_State* L)
	{
		p->RefreshPackTags(); // comp: tags load on first use

		lua_createtable(L, 0, p->packTags.size());
		for (auto& x : p->packTags) {
			LuaHelpers::CreateTableFromArray(x.second, L);
			lua_setfield(L, -2, x.first.c_str());
		}

		return 1;
	}
	static int ShowBugReportSite(T* p, lua_State* L)
	{
		lua_pushboolean(L, DLMAN->ShowBugReportSite());
		return 1;
	}
	static int ShowProjectReleases(T* p, lua_State* L)
	{
		lua_pushboolean(L, DLMAN->ShowProjectReleases());
		return 1;
	}
	static int ShowProjectSite(T* p, lua_State* L)
	{
		lua_pushboolean(L, DLMAN->ShowProjectSite());
		return 1;
	}

	// comp: offline stubs. Etterna's stock themes (Rebirth, Til Death) still
	// call these account/leaderboard/upload functions. They answer as a
	// logged-out, offline client. Remove them with the stock themes (M3).
	static int GetHomePage(T* p, lua_State* L)
	{
		lua_pushstring(L, PROJECT_HOME_PAGE.c_str());
		return 1;
	}
	static int GetProjectPage(T* p, lua_State* L)
	{
		lua_pushstring(L, PROJECT_HOME_PAGE.c_str());
		return 1;
	}
	static int GetUserCountryCode(T* p, lua_State* L)
	{
		lua_pushstring(L, "");
		return 1;
	}
	static int GetToken(T* p, lua_State* L)
	{
		lua_pushstring(L, "");
		return 1;
	}
	static int IsLoggedIn(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int Login(T* p, lua_State* L)
	{
		return 0;
	}
	static int LoginWithToken(T* p, lua_State* L)
	{
		return 0;
	}
	static int Logout(T* p, lua_State* L)
	{
		return 0;
	}
	static int GetUsername(T* p, lua_State* L)
	{
		lua_pushstring(L, "");
		return 1;
	}
	static int GetSkillsetRank(T* p, lua_State* L)
	{
		lua_pushnumber(L, 0);
		return 1;
	}
	static int GetSkillsetRating(T* p, lua_State* L)
	{
		lua_pushnumber(L, 0);
		return 1;
	}
	static int GetTopSkillsetScore(T* p, lua_State* L)
	{
		lua_pushnil(L);
		return 1;
	}
	static int GetTopChartScore(T* p, lua_State* L)
	{
		lua_pushnil(L);
		return 1;
	}
	static int GetTopChartScoreCount(T* p, lua_State* L)
	{
		lua_pushnumber(L, 0);
		return 1;
	}
	static int GetLastVersion(T* p, lua_State* L)
	{
		// same as the running version, so no "update available" notice
		lua_pushstring(L, Core::AppInfo::APP_VERSION);
		return 1;
	}
	static int RequestChartLeaderBoardFromOnline(T* p, lua_State* L)
	{
		// answer at once with an empty leaderboard
		if (lua_isfunction(L, 2)) {
			lua_pushvalue(L, 2);
			lua_newtable(L);
			std::string err = "Error running leaderboard callback: ";
			LuaHelpers::RunScriptOnStack(L, err, 1, 0, true);
		}
		return 0;
	}
	static int RequestOnlineScoreReplayData(T* p, lua_State* L)
	{
		return 0;
	}
	static int GetChartLeaderBoard(T* p, lua_State* L)
	{
		// nil = "no leaderboard for this chart"
		lua_pushnil(L);
		return 1;
	}
	static int DownloadMissingPlaylists(T* p, lua_State* L)
	{
		return 0;
	}
	static int ToggleRateFilter(T* p, lua_State* L)
	{
		return 0;
	}
	static int ToggleTopScoresOnlyFilter(T* p, lua_State* L)
	{
		return 0;
	}
	static int ToggleValidFilter(T* p, lua_State* L)
	{
		return 0;
	}
	static int GetCurrentRateFilter(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int GetTopScoresOnlyFilter(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int GetValidFilter(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int SendReplayDataForOldScore(T* p, lua_State* L)
	{
		return 0;
	}
	static int UploadScoresForChart(T* p, lua_State* L)
	{
		return 0;
	}
	static int UploadScoresForPack(T* p, lua_State* L)
	{
		return 0;
	}
	static int UploadAllScores(T* p, lua_State* L)
	{
		return 0;
	}
	static int GetQueuedScoreUploadsRemaining(T* p, lua_State* L)
	{
		lua_pushnumber(L, 0);
		return 1;
	}
	static int GetQueuedScoreUploadTotal(T* p, lua_State* L)
	{
		lua_pushnumber(L, 0);
		return 1;
	}
	static int ShowPackPage(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int ShowUserPage(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int ShowScorePage(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int ShowEditorSite(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}

	LunaDownloadManager()
	{
		ADD_METHOD(GetPackPagination);
		ADD_METHOD(GetAllPacks);
		ADD_METHOD(GetDownloadingPacks);
		ADD_METHOD(GetQueuedPacks);
		ADD_METHOD(GetDownloads);
		ADD_METHOD(GetCoreBundle);
		ADD_METHOD(DownloadCoreBundle);
		ADD_METHOD(GetPackTags);
		ADD_METHOD(ShowBugReportSite);
		ADD_METHOD(ShowProjectReleases);
		ADD_METHOD(ShowProjectSite);

		// offline stubs (see above)
		ADD_METHOD(GetHomePage);
		ADD_METHOD(GetProjectPage);
		ADD_METHOD(GetUserCountryCode);
		ADD_METHOD(GetToken);
		ADD_METHOD(IsLoggedIn);
		ADD_METHOD(Login);
		ADD_METHOD(LoginWithToken);
		ADD_METHOD(Logout);
		ADD_METHOD(GetUsername);
		ADD_METHOD(GetSkillsetRank);
		ADD_METHOD(GetSkillsetRating);
		ADD_METHOD(GetTopSkillsetScore);
		ADD_METHOD(GetTopChartScore);
		ADD_METHOD(GetTopChartScoreCount);
		ADD_METHOD(GetLastVersion);
		ADD_METHOD(RequestChartLeaderBoardFromOnline);
		ADD_METHOD(RequestOnlineScoreReplayData);
		ADD_METHOD(GetChartLeaderBoard);
		ADD_METHOD(DownloadMissingPlaylists);
		ADD_METHOD(ToggleRateFilter);
		ADD_METHOD(ToggleTopScoresOnlyFilter);
		ADD_METHOD(ToggleValidFilter);
		ADD_METHOD(GetCurrentRateFilter);
		ADD_METHOD(GetTopScoresOnlyFilter);
		ADD_METHOD(GetValidFilter);
		ADD_METHOD(SendReplayDataForOldScore);
		ADD_METHOD(UploadScoresForChart);
		ADD_METHOD(UploadScoresForPack);
		ADD_METHOD(UploadAllScores);
		ADD_METHOD(GetQueuedScoreUploadsRemaining);
		ADD_METHOD(GetQueuedScoreUploadTotal);
		ADD_METHOD(ShowPackPage);
		ADD_METHOD(ShowUserPage);
		ADD_METHOD(ShowScorePage);
		ADD_METHOD(ShowEditorSite);
	}
};
LUA_REGISTER_CLASS(DownloadManager)

class LunaDownloadablePack : public Luna<DownloadablePack>
{
  public:
	static int DownloadAndInstall(T* p, lua_State* L)
	{
		if (p->downloading) {
			p->PushSelf(L);
			return 1;
		}
		if (p->isQueued()) {
			p->PushSelf(L);
			return 1;
		}

		std::shared_ptr<Download> dl = DLMAN->DownloadAndInstallPack(p);
		if (dl) {
			dl->PushSelf(L);
		} else
			lua_pushnil(L);
		return 1;
	}
	static int DownloadExternally(T* p, lua_State* L)
	{
		auto result = Core::Platform::openWebsite(p->url);
		lua_pushboolean(L, result);
		return 1;
	}
	static int GetName(T* p, lua_State* L)
	{
		lua_pushstring(L, p->name.c_str());
		return 1;
	}
	static int GetSize(T* p, lua_State* L)
	{
		lua_pushinteger(L, p->size);
		return 1;
	}
	static int GetAvgDifficulty(T* p, lua_State* L)
	{
		lua_pushnumber(L, p->avgDifficulty);
		return 1;
	}
	static int GetPlayCount(T* p, lua_State* L)
	{
		lua_pushnumber(L, p->plays);
		return 1;
	}
	static int GetSongCount(T* p, lua_State* L)
	{
		lua_pushnumber(L, p->songs);
		return 1;
	}
	static int IsQueued(T* p, lua_State* L)
	{
		lua_pushboolean(L, p->isQueued());
		return 1;
	}
	static int RemoveFromQueue(T* p, lua_State* L)
	{
		auto it = std::find_if(DLMAN->DownloadQueue.begin(),
							   DLMAN->DownloadQueue.end(),
							   [p](std::pair<DownloadablePack*, bool> pair) {
								   return pair.first == p;
							   });
		if (it == DLMAN->DownloadQueue.end())
			// does not exist
			lua_pushboolean(L, false);
		else {
			DLMAN->DownloadQueue.erase(it);
			// success?
			lua_pushboolean(L, true);
		}
		return 1;
	}
	static int IsDownloading(T* p, lua_State* L)
	{
		lua_pushboolean(L, p->downloading == 0);
		return 1;
	}
	static int GetDownload(T* p, lua_State* L)
	{
		if (p->downloading) {
			// using GetDownload on a download started by a Mirror isn't keyed
			// by the Mirror url have to check both
			auto u = encodeDownloadUrl(p->url);
			auto m = encodeDownloadUrl(p->mirror);
			if (DLMAN->downloads.count(u))
				DLMAN->downloads[u]->PushSelf(L);
			else if (DLMAN->downloads.count(m))
				DLMAN->downloads[m]->PushSelf(L);
			else
				lua_pushnil(L); // this shouldnt happen
		} else
			lua_pushnil(L);
		return 1;
	}
	static int GetID(T* p, lua_State* L)
	{
		lua_pushnumber(L, p->id);
		return 1;
	}
	static int GetURL(T* p, lua_State* L)
	{
		lua_pushstring(L, p->url.c_str());
		return 1;
	}
	static int GetMirror(T* p, lua_State* L)
	{
		lua_pushstring(L, p->mirror.c_str());
		return 1;
	}
	static int IsNSFW(T* p, lua_State* L)
	{
		lua_pushboolean(L, p->nsfw);
		return 1;
	}
	/* // this was removed from the api
	static int GetThumbnailTexture(T* p, lua_State* L)
	{
		auto* pTexture = p->GetThumbnailTexture();
		if (pTexture != nullptr) {
			pTexture->PushSelf(L);
		} else
			lua_pushnil(L);
		return 1;
	}
	*/
	static int DownloadBanner(T* p, lua_State* L)
	{
		if (lua_isfunction(L, 1)) {
			// this function should take 2 args and return nothing
			// params (bool, RageTexture)
			LuaReference ref = GetFuncArg(1, L);
			DLMAN->DownloadImage(p->bannerUrl, ref);
		} else {
			// this is boring
			DLMAN->DownloadImage(p->bannerUrl);
		}
		return 0;
	}
	LunaDownloadablePack()
	{
		ADD_METHOD(DownloadAndInstall);
		ADD_METHOD(DownloadExternally);
		ADD_METHOD(IsDownloading);
		ADD_METHOD(IsQueued);
		ADD_METHOD(RemoveFromQueue);
		ADD_METHOD(GetAvgDifficulty);
		ADD_METHOD(GetPlayCount);
		ADD_METHOD(GetSongCount);
		ADD_METHOD(GetName);
		ADD_METHOD(GetSize);
		ADD_METHOD(GetDownload);
		ADD_METHOD(GetID);
		ADD_METHOD(GetURL);
		ADD_METHOD(GetMirror);
		ADD_METHOD(IsNSFW);
		ADD_METHOD(DownloadBanner);
		// ADD_METHOD(GetThumbnailTexture);
	}
};

LUA_REGISTER_CLASS(DownloadablePack)

class LunaDownload : public Luna<Download>
{
  public:
	static int GetKBDownloaded(T* p, lua_State* L)
	{
		lua_pushnumber(L, static_cast<int>(p->progress.downloaded));
		return 1;
	}
	static int GetKBPerSecond(T* p, lua_State* L)
	{
		lua_pushnumber(L, atoi(p->speed.c_str()));
		return 1;
	}
	static int GetTotalKB(T* p, lua_State* L)
	{
		lua_pushnumber(L, static_cast<int>(p->progress.total));
		return 1;
	}
	static int Stop(T* p, lua_State* L)
	{
		p->p_RFWrapper.stop = true;
		return 0;
	}
	LunaDownload()
	{
		ADD_METHOD(GetTotalKB);
		ADD_METHOD(GetKBDownloaded);
		ADD_METHOD(GetKBPerSecond);
		ADD_METHOD(Stop);
	}
};

LUA_REGISTER_CLASS(Download)

class LunaDownloadablePackPagination : public Luna<DownloadablePackPagination>
{
  public:
	static int GetResults(T* p, lua_State* L)
	{

		LuaReference func = GetFuncArg(1, L);

		if (!p->initialized) {
			p->initialize(func);
		} else {
			func.PushSelf(L);
			std::string error = "Error running GetResults callback";
			LuaHelpers::CreateTableFromArray(p->get(), L);

			// 1 args, 0 results
			LuaHelpers::RunScriptOnStack(L, error, 1, 0, true);
		}

		return 0;
	}
	static int GetCachedResults(T* p, lua_State* L)
	{
		LuaHelpers::CreateTableFromArray(p->getCache(), L);
		return 1;
	}
	static int GetTotalResults(T* p, lua_State* L)
	{
		lua_pushnumber(L, p->totalEntries);
		return 1;
	}
	static int SetPage(T* p, lua_State* L)
	{
		LuaReference func;
		if (lua_isfunction(L, 2))
			func = GetFuncArg(2, L);
		p->setPage(IArg(1), func);
		return 0;
	}
	static int NextPage(T* p, lua_State* L)
	{
		LuaReference func;
		if (lua_isfunction(L, 1))
			func = GetFuncArg(1, L);
		p->nextPage(func);
		return 0;
	}
	static int PrevPage(T* p, lua_State* L)
	{
		LuaReference func;
		if (lua_isfunction(L, 1))
			func = GetFuncArg(1, L);
		p->prevPage(func);
		return 0;
	}
	static int GetTotalPages(T* p, lua_State* L)
	{
		lua_pushnumber(L, p->getTotalPages());
		return 1;
	}
	static int GetCurrentPage(T* p, lua_State* L)
	{
		lua_pushnumber(L, p->currentPage + 1);
		return 1;
	}
	static int IsAwaitingRequest(T* p, lua_State* L)
	{
		lua_pushboolean(L, p->pendingRequest);
		return 1;
	}
	LunaDownloadablePackPagination()
	{
		ADD_METHOD(GetResults);
		ADD_METHOD(GetCachedResults);
		ADD_METHOD(GetTotalResults);
		ADD_METHOD(SetPage);
		ADD_METHOD(NextPage);
		ADD_METHOD(PrevPage);
		ADD_METHOD(GetTotalPages);
		ADD_METHOD(GetCurrentPage);
		ADD_METHOD(IsAwaitingRequest);
	}
};

LUA_REGISTER_CLASS(DownloadablePackPagination)
