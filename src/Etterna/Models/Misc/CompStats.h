#ifndef COMP_STATS_H
#define COMP_STATS_H

#include <string>

struct HighScore;

/** @brief comp's local stats store: one SQLite file per profile
 * (Save/LocalProfiles/<id>/comp_stats.db).
 *
 * Every live play is recorded with its J4-normalised Wife3, SSRs, judgments,
 * offset spread and per-column early/late bias, plus a snapshot of the
 * player rating after the play. Scores that already exist in the profile are
 * backfilled the first time the store is opened (without offsets unless a
 * replay is on disk). The theme reads it with read-only SQL through Lua
 * (CompStatsQuery) and builds the stats page and exports from that.
 *
 * Everything here is local: nothing is ever uploaded. */
namespace CompStats {
/** Record a play that was just saved to the profile. Call after AddScore. */
void
RecordPlay(HighScore& hs);

/** Add any profile scores that aren't in the store yet. Returns how many. */
auto
Sync() -> int;

/** Close the open database (profile change, shutdown). */
void
Close();
} // namespace CompStats

#endif
