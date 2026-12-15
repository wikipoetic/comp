/* comp: the curve behind the Live MSD playfield element.
 *
 * What a play is worth (its overall SSR) depends on the chart, the rate and
 * the wife%. A calc run takes tens of milliseconds on a long chart, far too
 * slow to repeat on every judgment, so the overall SSR is worked out once
 * per play at a fixed set of wife% goals on a worker thread with its own
 * calc, and the theme interpolates between them as the wife% moves.
 *
 * Lua:
 *   CompLiveMSDStart(steps, rate) -> true if started (drops any older job)
 *   CompLiveMSDCurve() -> nil while it runs, else
 *     {goals = {0.3, ..., 0.965}, ssr = {...}} (goals ascending; the calc
 *     caps goals at 0.965, so higher wife% is worth the last value) */

#include "Etterna/Globals/global.h"

#include "Etterna/MinaCalc/MinaCalc.h"
#include "Etterna/Models/Lua/LuaBinding.h"
#include "Etterna/Models/Misc/TimingData.h"
#include "Etterna/Models/NoteData/NoteData.h"
#include "Etterna/Models/StepsAndStyles/Steps.h"
#include "Etterna/Singletons/LuaManager.h"

#include <algorithm>
#include <atomic>
#include <memory>
#include <mutex>
#include <thread>
#include <vector>

namespace {

// wife% goals the curve is sampled at: denser near the top, where small
// accuracy changes move the SSR the most. Must end at the calc's cap.
constexpr float GOALS[] = { 0.30F, 0.40F, 0.50F, 0.60F, 0.70F, 0.75F,
							0.80F, 0.84F, 0.87F, 0.90F, 0.92F, 0.93F,
							0.94F, 0.95F, 0.955F, 0.96F, 0.965F };
constexpr size_t NUM_GOALS = sizeof(GOALS) / sizeof(GOALS[0]);

struct Job
{
	std::atomic<bool> cancelled{ false };
	std::atomic<bool> done{ false };
	std::vector<float> ssr; // written by the worker before `done`
};

std::shared_ptr<Job> current;
std::thread worker;

void
StopWorker()
{
	if (current)
		current->cancelled = true;
	if (worker.joinable())
		worker.join(); // at most one calc run left once cancelled
}

// joins the worker at shutdown so it never outlives the calc's statics
struct WorkerGuard
{
	~WorkerGuard() { StopWorker(); }
} guard;

void
Run(std::shared_ptr<Job> job,
	std::vector<NoteInfo> notes,
	float rate,
	unsigned keycount)
{
	const auto calc = std::make_unique<Calc>();
	std::vector<float> out;
	out.reserve(NUM_GOALS);
	for (const auto goal : GOALS) {
		if (job->cancelled)
			return;
		const auto ssrs = MinaSDCalc(notes, rate, goal, keycount, calc.get());
		out.push_back(ssrs.empty() ? 0.F : ssrs[Skill_Overall]);
	}
	job->ssr = std::move(out);
	job->done = true;
}

} // namespace

static int
LuaFunc_CompLiveMSDStart(lua_State* L)
{
	StopWorker();
	current.reset();
	auto* steps = Luna<Steps>::check(L, 1);
	const auto rate =
	  std::clamp(static_cast<float>(luaL_optnumber(L, 2, 1.0)), 0.05F, 3.F);
	if (steps == nullptr) {
		lua_pushboolean(L, 0);
		return 1;
	}
	// serialised here: note and timing data belong to the main thread
	auto nd = steps->GetNoteData();
	auto* td = steps->GetTimingData();
	const auto& nerv = nd.BuildAndGetNerv(td);
	const auto& etaner = td->BuildAndGetEtaner(nerv);
	auto notes = nd.SerializeNoteData(etaner);
	const auto keycount = static_cast<unsigned>(nd.GetNumTracks());
	if (notes.size() <= 1 || keycount == 0) {
		lua_pushboolean(L, 0);
		return 1;
	}
	current = std::make_shared<Job>();
	worker = std::thread(Run, current, std::move(notes), rate, keycount);
	lua_pushboolean(L, 1);
	return 1;
}

static int
LuaFunc_CompLiveMSDCurve(lua_State* L)
{
	if (!current || !current->done) {
		lua_pushnil(L);
		return 1;
	}
	lua_newtable(L);
	lua_newtable(L);
	for (size_t i = 0; i < NUM_GOALS; ++i) {
		lua_pushnumber(L, GOALS[i]);
		lua_rawseti(L, -2, static_cast<int>(i + 1));
	}
	lua_setfield(L, -2, "goals");
	lua_newtable(L);
	for (size_t i = 0; i < current->ssr.size(); ++i) {
		lua_pushnumber(L, current->ssr[i]);
		lua_rawseti(L, -2, static_cast<int>(i + 1));
	}
	lua_setfield(L, -2, "ssr");
	return 1;
}

static void
LuaFunc_Register_CompLiveMSD(lua_State* L)
{
	lua_register(L, "CompLiveMSDStart", LuaFunc_CompLiveMSDStart);
	lua_register(L, "CompLiveMSDCurve", LuaFunc_CompLiveMSDCurve);
}
REGISTER_WITH_LUA_FUNCTION(LuaFunc_Register_CompLiveMSD);
