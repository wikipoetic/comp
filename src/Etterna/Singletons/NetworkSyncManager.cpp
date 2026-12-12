#include "Etterna/Globals/global.h"
#include "NetworkSyncManager.h"
#include "Etterna/Singletons/LuaManager.h"

NetworkSyncManager* NSMAN;

// comp: multiplayer removed. See NetworkSyncManager.h.

NetworkSyncManager::NetworkSyncManager(LoadingWindow* /*ld*/)
{
	NSMAN = this;

	// Register with Lua.
	{
		Lua* L = LUA->Get();
		lua_pushstring(L, "NSMAN");
		this->PushSelf(L);
		lua_settable(L, LUA_GLOBALSINDEX);
		LUA->Release(L);
	}
}

NetworkSyncManager::~NetworkSyncManager() = default;

// Global Lua functions the stock themes call. comp is never connected.
LuaFunction(ConnectToServer, false)
LuaFunction(IsSMOnlineLoggedIn, false)
LuaFunction(IsNetConnected, false)
LuaFunction(IsNetSMOnline, false)
LuaFunction(GetServerName, std::string())
LuaFunction(CloseConnection, true)

// lua start
#include "Etterna/Models/Lua/LuaBinding.h"

// comp: offline stubs for the stock themes (remove with them in M3).
class LunaNetworkSyncManager : public Luna<NetworkSyncManager>
{
  public:
	static int IsETTP(T* p, lua_State* L)
	{
		lua_pushboolean(L, false);
		return 1;
	}
	static int GetMPLeaderboard(T* p, lua_State* L)
	{
		lua_newtable(L);
		return 1;
	}
	static int RemoveChartRequest(T* p, lua_State* L) { return 0; }
	static int GetChartRequests(T* p, lua_State* L)
	{
		lua_newtable(L);
		return 1;
	}
	static int GetChatMsg(T* p, lua_State* L)
	{
		lua_pushstring(L, "");
		return 1;
	}
	static int GetCurrentRoomName(T* p, lua_State* L)
	{
		lua_pushstring(L, "");
		return 1;
	}
	static int SendChatMsg(T* p, lua_State* L) { return 0; }
	static int Logout(T* p, lua_State* L) { return 0; }
	static int Login(T* p, lua_State* L) { return 0; }
	static int GetEvalScores(T* p, lua_State* L)
	{
		lua_newtable(L);
		return 1;
	}
	static int GetLoggedInUsername(T* p, lua_State* L)
	{
		lua_pushstring(L, "");
		return 1;
	}
	static int GetLobbyUserList(T* p, lua_State* L)
	{
		lua_newtable(L);
		return 1;
	}
	LunaNetworkSyncManager()
	{
		ADD_METHOD(GetEvalScores);
		ADD_METHOD(GetMPLeaderboard);
		ADD_METHOD(GetChartRequests);
		ADD_METHOD(RemoveChartRequest);
		ADD_METHOD(GetChatMsg);
		ADD_METHOD(SendChatMsg);
		ADD_METHOD(Login);
		ADD_METHOD(Logout);
		ADD_METHOD(IsETTP);
		ADD_METHOD(GetCurrentRoomName);
		ADD_METHOD(GetLobbyUserList);
		ADD_METHOD(GetLoggedInUsername);
	}
};

LUA_REGISTER_CLASS(NetworkSyncManager)
