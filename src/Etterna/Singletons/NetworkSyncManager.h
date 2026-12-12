#ifndef NetworkSyncManager_H
#define NetworkSyncManager_H

#include "Etterna/Models/HighScore/HighScore.h"

#include <set>
#include <string>
#include <vector>

class LoadingWindow;
class PlayerStageStats;
struct lua_State;

/*
 * comp: multiplayer is removed. comp has no network transport, no rooms,
 * no chat and no online login, so this manager can never connect.
 *
 * It keeps the few names that core gameplay code still checks (all of them
 * are always "offline"), so those code paths stay inert until the stock
 * screens that use them are replaced (M2/M3), when the calls are deleted.
 */
class NetworkSyncManager
{
  public:
	NetworkSyncManager(LoadingWindow* ld = nullptr);
	~NetworkSyncManager();

	// gameplay reporting: no-ops
	void ReportHighScore(HighScore* hs, PlayerStageStats& pss) {}
	void ReportSongOver() {}
	void ReportReplayInput(bool isPress,
						   int col,
						   int row,
						   float fMusicSeconds,
						   float fNoteOffset,
						   int tapNoteType,
						   int tapNoteSubType)
	{
	}
	void ReportReplayMiss(int col, int row, int tapNoteType, int tapNoteSubType)
	{
	}
	void ReportReplayHold(int col, int row, int subType) {}
	void ReportReplayMine(int row, int col) {}
	void ReportV2Data(int col, int row, float offset, int tapNoteType) {}
	void SendMPLeaderboardUpdate(float wife, std::string& jdgstr) {}
	void StartRequest(short position) {}

	auto IsETTP() -> bool { return false; }
	void DisplayStartupStatus() const {}
	void Update(float fDeltaTime) {}

	// always offline
	const bool useSMserver = false;
	const bool isSMOnline = false;
	const bool loggedIn = false;

	// multiplayer pack filter: always empty
	std::vector<std::string> commonpacks;

	// multiplayer spectating: never active
	const bool spectating = false;
	const std::string spectatingWho{};

	// Lua
	void PushSelf(lua_State* L);
};

extern NetworkSyncManager* NSMAN;

#endif
