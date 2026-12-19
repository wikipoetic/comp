//! Turn and Transform note mods (NoteDataUtil::TransformNoteData and the turn
//! track mappings), plus the PlayerOptions / StageStats checks that decide
//! whether they invalidate a score. Mirror is applied by PlayState itself.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::chart::timing::{TimingData, ROWS_PER_BEAT};
use crate::chart::{Note, NoteKind};
use crate::config::modifiers::Modifiers;

const MAX_ROW: i32 = 1 << 30;
const MAX_TRACKS: usize = 16;

/// Turns other than Mirror, in PlayerOptions::Turn order.
const TURNS: [&str; 7] =
    ["Backwards", "Left", "Right", "Shuffle", "SoftShuffle", "SuperShuffle", "HRanShuffle"];
/// Transforms from TRANSFORM_LITTLE on, in PlayerOptions::Transform order.
const TRANSFORMS: [&str; 23] = [
    "Little", "Wide", "Big", "Quick", "BMRize", "Skippy", "Mines", "AttackMines", "Echo", "Stomp",
    "JackJS", "AnchorJS", "IcyWorld", "Planted", "Floored", "Twister", "HoldRolls", "NoJumps",
    "NoHands", "NoLifts", "NoFakes", "NoQuads", "NoStretch",
];
/// Removal transforms that don't invalidate by themselves.
const REMOVALS: [&str; 3] = ["NoHolds", "NoRolls", "NoMines"];

/// Boolean mods are on above 50%, as in FromOneModString.
fn on(mods: &Modifiers, name: &str) -> bool {
    mods.extra(name).is_some_and(|v| v > 0.5)
}

/// PlayerOptions::ContainsTransformOrTurn.
pub fn contains_transform_or_turn(mods: &Modifiers) -> bool {
    TRANSFORMS.iter().filter(|t| **t != "AttackMines").any(|t| on(mods, t))
        || TURNS.iter().any(|t| on(mods, t))
        || mods.extra("Invert").is_some_and(|v| v != 0.0)
}

/// The mod checks of DetermineScoreEligibility.
pub fn score_valid(mods: &Modifiers, file_has_mines: bool, file_has_holds: bool) -> bool {
    if on(mods, "NoMines") && file_has_mines {
        return false;
    }
    if (on(mods, "NoHolds") || on(mods, "NoRolls")) && file_has_holds {
        return false;
    }
    !TRANSFORMS.iter().chain(TURNS.iter()).any(|t| on(mods, t))
        && !mods.extra("Invert").is_some_and(|v| v != 0.0)
}

/// Whether `apply` has anything to do.
pub fn any(mods: &Modifiers) -> bool {
    REMOVALS
        .iter()
        .chain(TRANSFORMS.iter().filter(|t| **t != "AttackMines"))
        .chain(TURNS.iter())
        .any(|t| on(mods, t))
}

/// Applies transforms then turns in TransformNoteData's order. `seed` stands
/// in for the stage seed. Mirror is left to the caller.
pub fn apply(notes: &mut Vec<Note>, columns: usize, mods: &Modifiers, td: &TimingData, seed: u64) {
    if columns == 0 || !any(mods) {
        return;
    }
    let st = St::from_columns(columns);
    let mut nd = Nd::from_notes(notes, columns);
    let o = |n: &str| on(mods, n);

    // Removals first so inserted notes survive; NoRolls before NoHolds.
    if o("Little") {
        little(&mut nd);
    }
    if o("NoRolls") {
        set_roll(&mut nd, true, false);
    }
    if o("NoHolds") {
        remove_holds(&mut nd);
    }
    if o("NoMines") {
        nd.remove_where(|ty| ty == Ty::Mine);
    }
    if o("NoJumps") {
        remove_simultaneous(&mut nd, 1);
    }
    if o("NoLifts") {
        nd.remove_where(|ty| ty == Ty::Lift);
    }
    if o("NoFakes") {
        remove_fakes(&mut nd, td);
    }
    if o("NoHands") {
        remove_simultaneous(&mut nd, 2);
    }
    if o("NoQuads") {
        remove_simultaneous(&mut nd, 3);
    }
    if o("NoStretch") {
        remove_stretch(&mut nd, st);
    }

    // Inserts.
    if o("Big") {
        big(&mut nd);
    }
    if o("Quick") {
        quick(&mut nd);
    }
    if o("BMRize") {
        big(&mut nd);
        quick(&mut nd);
    }
    if o("Skippy") {
        insert_intelligent_taps(&mut nd, ROWS_PER_BEAT, ROWS_PER_BEAT * 3 / 4, ROWS_PER_BEAT, true);
    }
    if o("Mines") {
        add_mines(&mut nd);
    }
    if o("Echo") {
        echo(&mut nd);
    }
    if o("Wide") {
        wide(&mut nd);
    }
    if o("Stomp") {
        stomp(&mut nd, st);
    }
    if o("JackJS") {
        js(&mut nd, false);
    }
    if o("AnchorJS") {
        js(&mut nd, true);
    }
    if o("IcyWorld") {
        js(&mut nd, true);
    }
    // Hold-adding transforms last, since tap inserts skip holds.
    if o("Planted") {
        taps_to_holds(&mut nd, 1);
    }
    if o("Floored") {
        taps_to_holds(&mut nd, 2);
    }
    if o("Twister") {
        taps_to_holds(&mut nd, 3);
    }
    if o("HoldRolls") {
        set_roll(&mut nd, false, true);
    }

    // Turns last so they affect inserts.
    for (name, map) in [
        ("Backwards", Map::Backwards),
        ("Left", Map::Left),
        ("Right", Map::Right),
        ("Shuffle", Map::Shuffle),
        ("SoftShuffle", Map::SoftShuffle),
        ("SuperShuffle", Map::SuperShuffle),
        ("HRanShuffle", Map::HRanShuffle),
    ] {
        if o(name) {
            turn(&mut nd, st, map, seed);
        }
    }

    *notes = nd.into_notes();
}

/// splitmix64; stands in for RandomGen (mt19937), so shuffles differ from Etterna's.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

/// The StepsTypes whose track mappings differ, guessed from the column count.
#[derive(Clone, Copy, PartialEq)]
enum St {
    DanceSingle,
    DanceDouble,
    DanceSolo,
    PumpSingle,
    PumpDouble,
    Other,
}

impl St {
    fn from_columns(n: usize) -> St {
        match n {
            4 => St::DanceSingle,
            8 => St::DanceDouble,
            6 => St::DanceSolo,
            5 => St::PumpSingle,
            10 => St::PumpDouble,
            _ => St::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Ty {
    Tap,
    Hold { dur: i32, roll: bool },
    Mine,
    Lift,
    Fake,
    Keysound,
}

/// Per-track row maps, like NoteData's TrackMap; a hold is its head with a length.
struct Nd {
    tracks: Vec<BTreeMap<i32, Ty>>,
}

impl Nd {
    fn from_notes(notes: &[Note], n: usize) -> Nd {
        let mut tracks = vec![BTreeMap::new(); n];
        for note in notes.iter().filter(|x| (x.col as usize) < n) {
            let ty = match note.kind {
                NoteKind::Tap => Ty::Tap,
                NoteKind::Hold { end_row, roll } => Ty::Hold { dur: (end_row - note.row).max(0), roll },
                NoteKind::Mine => Ty::Mine,
                NoteKind::Lift => Ty::Lift,
                NoteKind::Fake => Ty::Fake,
                NoteKind::AutoKeysound => Ty::Keysound,
            };
            tracks[note.col as usize].insert(note.row, ty);
        }
        Nd { tracks }
    }

    /// Back to sorted notes, dropping anything that starts inside an earlier hold.
    fn into_notes(self) -> Vec<Note> {
        let mut out = Vec::new();
        for (c, tr) in self.tracks.into_iter().enumerate() {
            let mut busy_until = i32::MIN;
            for (row, ty) in tr {
                if row <= busy_until {
                    continue;
                }
                let kind = match ty {
                    Ty::Tap => NoteKind::Tap,
                    Ty::Hold { dur, roll } => {
                        busy_until = row + dur;
                        NoteKind::Hold { end_row: row + dur, roll }
                    }
                    Ty::Mine => NoteKind::Mine,
                    Ty::Lift => NoteKind::Lift,
                    Ty::Fake => NoteKind::Fake,
                    Ty::Keysound => NoteKind::AutoKeysound,
                };
                out.push(Note { row, col: c as u8, kind });
            }
        }
        out.sort_by_key(|x| (x.row, x.col));
        out
    }

    fn n(&self) -> usize {
        self.tracks.len()
    }
    fn get(&self, t: usize, r: i32) -> Option<Ty> {
        self.tracks[t].get(&r).copied()
    }
    fn set(&mut self, t: usize, r: i32, ty: Option<Ty>) {
        match ty {
            Some(ty) => {
                self.tracks[t].insert(r, ty);
            }
            None => {
                self.tracks[t].remove(&r);
            }
        }
    }
    fn is(&self, t: usize, r: i32, f: fn(Ty) -> bool) -> bool {
        self.get(t, r).is_some_and(f)
    }

    /// GetNextTapNoteRowForAllTracks: first non-empty row after `after`.
    fn next_row(&self, after: i32) -> Option<i32> {
        self.tracks.iter().filter_map(|tr| tr.range(after + 1..).next().map(|(r, _)| *r)).min()
    }
    fn prev_row(&self, before: i32) -> Option<i32> {
        self.tracks.iter().filter_map(|tr| tr.range(..before).next_back().map(|(r, _)| *r)).max()
    }
    /// Any non-empty row in `[a, b)`.
    fn any_row_in(&self, a: i32, b: i32) -> bool {
        self.next_row(a - 1).is_some_and(|r| r < b)
    }
    fn track_has_in(&self, t: usize, a: i32, b: i32) -> bool {
        a < b && self.tracks[t].range(a..b).next().is_some()
    }

    /// IsHoldNoteAtRow: a hold that started before `row` reaches it (tail inclusive).
    fn is_hold_at(&self, t: usize, row: i32) -> bool {
        for (&r, ty) in self.tracks[t].range(..row).rev() {
            match *ty {
                Ty::Hold { dur, .. } => return r + dur >= row,
                Ty::Keysound => continue,
                _ => return false,
            }
        }
        false
    }
    fn held_tracks(&self, row: i32) -> Vec<usize> {
        (0..self.n()).filter(|&t| self.is_hold_at(t, row)).collect()
    }
    fn held_count(&self, row: i32) -> usize {
        (0..self.n()).filter(|&t| self.is_hold_at(t, row)).count()
    }
    fn num_nonempty(&self, row: i32) -> usize {
        (0..self.n()).filter(|&t| self.get(t, row).is_some()).count()
    }
    fn first_nonempty(&self, row: i32) -> Option<usize> {
        (0..self.n()).find(|&t| self.get(t, row).is_some())
    }
    /// GetNumTracksWithTap: taps and lifts.
    fn num_with_tap(&self, row: i32) -> usize {
        (0..self.n()).filter(|&t| self.is(t, row, is_tap)).count()
    }
    fn first_with_tap(&self, row: i32) -> i32 {
        (0..self.n()).find(|&t| self.is(t, row, is_tap)).map_or(-1, |t| t as i32)
    }
    fn num_tap_or_head(&self, row: i32) -> usize {
        (0..self.n()).filter(|&t| self.is(t, row, |x| is_tap(x) || is_hold(x))).count()
    }
    fn last_row(&self) -> i32 {
        self.tracks
            .iter()
            .filter_map(|tr| {
                tr.iter().next_back().map(|(&r, ty)| match *ty {
                    Ty::Hold { dur, .. } => r + dur,
                    _ => r,
                })
            })
            .fold(0, i32::max)
    }
    fn remove_where(&mut self, f: impl Fn(Ty) -> bool) {
        for tr in &mut self.tracks {
            tr.retain(|r, ty| *r < 0 || !f(*ty));
        }
    }

    /// AddHoldNote: merges overlapping or adjacent holds and clears the span.
    fn add_hold(&mut self, t: usize, start: i32, end: i32) {
        let tr = &mut self.tracks[t];
        let mut hit: Vec<i32> = tr.range(start..end).map(|(r, _)| *r).collect();
        if let Some((&r, &Ty::Hold { dur, .. })) = tr.range(..start).next_back() {
            if r + dur + 1 > start {
                hit.push(r);
            }
        }
        if let Some(Ty::Hold { .. }) = tr.get(&end) {
            hit.push(end);
        }
        let (mut s, mut e) = (start, end);
        for r in hit {
            if let Some(Ty::Hold { dur, .. }) = tr.remove(&r) {
                s = s.min(r);
                e = e.max(r + dur);
            }
        }
        tr.remove(&e);
        tr.insert(s, Ty::Hold { dur: e - s, roll: false });
    }

    /// LoadTransformed: new track `t` copies old track `take[t]`.
    fn remap(&mut self, take: &[usize]) {
        let old = std::mem::take(&mut self.tracks);
        let n = old.len();
        self.tracks = (0..n)
            .map(|t| if take[t] < n { old[take[t]].clone() } else { BTreeMap::new() })
            .collect();
    }
}

fn is_tap(ty: Ty) -> bool {
    matches!(ty, Ty::Tap | Ty::Lift)
}
fn is_hold(ty: Ty) -> bool {
    matches!(ty, Ty::Hold { .. })
}

/// Visits each non-empty row in `[start, last)`, re-querying after `f` so rows
/// added ahead are visited too (FOREACH_NONEMPTY_ROW_ALL_TRACKS_RANGE).
fn for_rows(nd: &mut Nd, start: i32, last: i32, mut f: impl FnMut(&mut Nd, i32)) {
    let mut r = start - 1;
    while let Some(row) = nd.next_row(r) {
        if row >= last {
            break;
        }
        r = row;
        f(nd, row);
    }
}

fn little(nd: &mut Nd) {
    for tr in &mut nd.tracks {
        tr.retain(|r, _| *r < 0 || r % ROWS_PER_BEAT == 0);
    }
}

/// ChangeRollsToHolds (`from_roll`) / ChangeHoldsToRolls.
fn set_roll(nd: &mut Nd, from_roll: bool, to_roll: bool) {
    for tr in &mut nd.tracks {
        for ty in tr.values_mut() {
            if let Ty::Hold { roll, .. } = ty {
                if *roll == from_roll {
                    *roll = to_roll;
                }
            }
        }
    }
}

/// RemoveHoldNotes: holds (not rolls) become taps.
fn remove_holds(nd: &mut Nd) {
    for tr in &mut nd.tracks {
        for ty in tr.values_mut() {
            if let Ty::Hold { roll: false, .. } = ty {
                *ty = Ty::Tap;
            }
        }
    }
}

fn remove_simultaneous(nd: &mut Nd, max: usize) {
    for_rows(nd, 0, MAX_ROW, |nd, r| {
        let total = nd.num_tap_or_head(r) + nd.held_count(r);
        let mut remove = total.saturating_sub(max);
        for t in 0..nd.n() {
            if remove == 0 {
                break;
            }
            if nd.is(t, r, |x| matches!(x, Ty::Tap | Ty::Hold { .. })) {
                nd.set(t, r, None);
                remove -= 1;
            }
        }
    });
}

fn remove_fakes(nd: &mut Nd, td: &TimingData) {
    nd.remove_where(|ty| ty == Ty::Fake);
    for tr in &mut nd.tracks {
        tr.retain(|r, _| *r < 0 || td.is_judgable_at_row(*r));
    }
}

/// RemoveStretch: jumps must fit one of g_ValidRows' masks (doubles only).
fn remove_stretch(nd: &mut Nd, st: St) {
    let masks: &[&[u8]] = match st {
        St::DanceDouble => &[b"11110000", b"01111000", b"00011110", b"00001111"],
        St::PumpDouble => &[b"1111100000", b"0011111100", b"0000011111"],
        _ => return,
    };
    for_rows(nd, 0, MAX_ROW, |nd, r| {
        if nd.num_nonempty(r) < 2 {
            return;
        }
        let n = nd.n();
        let passes = masks.iter().any(|m| (0..n).all(|t| m[t] == b'1' || nd.get(t, r).is_none()));
        if passes {
            return;
        }
        // RemoveAllButOneTap
        if let Some(first) = (0..n).find(|&t| nd.get(t, r) == Some(Ty::Tap)) {
            for t in first + 1..n {
                if nd.get(t, r) == Some(Ty::Tap) {
                    nd.set(t, r, None);
                }
            }
        }
    });
}

/// Big: 8ths between 4ths.
fn big(nd: &mut Nd) {
    insert_intelligent_taps(nd, ROWS_PER_BEAT, ROWS_PER_BEAT / 2, ROWS_PER_BEAT, false);
}

/// Quick: 16ths between 8ths.
fn quick(nd: &mut Nd) {
    insert_intelligent_taps(nd, ROWS_PER_BEAT / 2, ROWS_PER_BEAT / 4, ROWS_PER_BEAT, false);
}

fn insert_intelligent_taps(nd: &mut Nd, window: i32, offset: i32, stride: i32, skippy: bool) {
    let n = nd.n() as i32;
    for_rows(nd, 0, MAX_ROW, |nd, i| {
        if i % stride != 0 {
            return;
        }
        let (earlier, later) = (i, i + window);
        if !skippy && (nd.num_nonempty(earlier) != 1 || nd.num_tap_or_head(earlier) != 1) {
            return;
        }
        if nd.num_nonempty(later) != 1 || nd.num_tap_or_head(later) != 1 {
            return;
        }
        // The original's range check stops one row short of `later`.
        if (0..nd.n()).any(|t| nd.is_hold_at(t, earlier + 1))
            || nd.any_row_in(earlier + 1, later - 1)
        {
            return;
        }
        let first_e = nd.first_nonempty(earlier);
        let te = first_e.map_or(-1, |t| t as i32);
        let tl = nd.first_nonempty(later).map_or(-1, |t| t as i32);
        let to_add = if skippy && te != tl && first_e.is_some() {
            te
        } else if (te - tl).abs() >= 2 {
            te.min(tl) + 1
        } else if te.min(tl) - 1 >= 0 {
            te.min(tl) - 1
        } else if te.max(tl) + 1 < n {
            te.max(tl) + 1
        } else {
            0
        };
        nd.set(to_add as usize, i + offset, Some(Ty::Tap));
    });
}

fn add_mines(nd: &mut Nd) {
    let (mut count, mut every) = (0, 6);
    for_rows(nd, 0, MAX_ROW, |nd, r| {
        count += 1;
        if count >= every {
            for t in 0..nd.n() {
                if nd.get(t, r) == Some(Ty::Tap) {
                    nd.set(t, r, Some(Ty::Mine));
                }
            }
            count = 0;
            every = if every == 6 { 7 } else { 6 };
        }
    });
    // A mine half a beat after each hold so the player must lift.
    let half = ROWS_PER_BEAT / 2;
    for t in 0..nd.n() {
        let mut r = -1;
        while let Some((&row, &ty)) = nd.tracks[t].range(r + 1..).next() {
            r = row;
            let Ty::Hold { dur, .. } = ty else { continue };
            let mine = row + dur + half;
            if !(0..=MAX_ROW).contains(&mine) || nd.track_has_in(t, mine - half + 1, mine + half - 1) {
                continue;
            }
            nd.set(t, mine, Some(Ty::Mine));
            for c in 0..nd.n() {
                if nd.get(c, mine) == Some(Ty::Tap) {
                    nd.set(c, mine, Some(Ty::Mine));
                }
            }
        }
    }
}

fn echo(nd: &mut Nd) {
    let step = ROWS_PER_BEAT / 2;
    let end = nd.last_row().min(MAX_ROW) + 1;
    let mut track = -1;
    for_rows(nd, 0, end, |nd, r| {
        if r % step != 0 {
            return;
        }
        let first = nd.first_with_tap(r);
        if first != -1 {
            track = first;
        }
        if track == -1 || nd.any_row_in(r + 1, r + step * 2 - 1) {
            return;
        }
        let row = r + step;
        let held = nd.held_tracks(row);
        if held.len() >= 2 || held.contains(&(track as usize)) {
            return;
        }
        nd.set(track as usize, row, Some(Ty::Tap));
    });
}

/// Wide: lone taps on even beats become jumps.
fn wide(nd: &mut Nd) {
    let n = nd.n() as i32;
    let two = ROWS_PER_BEAT * 2;
    for_rows(nd, 0, MAX_ROW, |nd, i| {
        if i % two != 0
            || (0..nd.n()).any(|t| nd.is_hold_at(t, i))
            || nd.num_with_tap(i) != 1
        {
            return;
        }
        let half = ROWS_PER_BEAT / 2;
        let mut j = i - half;
        while let Some(row) = nd.next_row(j) {
            if row >= i + half {
                break;
            }
            if row != i {
                return;
            }
            j = row;
        }
        let beat = i / ROWS_PER_BEAT;
        let tn = nd.first_with_tap(i);
        let mut add = (tn + beat % 5 - 2).clamp(0, n - 1);
        if add == tn {
            add = (add + 1).clamp(0, n - 1);
        }
        if add == tn {
            add = (add - 1).clamp(0, n - 1);
        }
        if nd.get(add as usize, i).is_some_and(|x| x != Ty::Fake) {
            add = (add + 1) % n;
        }
        nd.set(add as usize, i, Some(Ty::Tap));
    });
}

/// Stomp: lone taps with room around them get the opposite foot added.
fn stomp(nd: &mut Nd, st: St) {
    let map = track_mapping(st, Map::Stomp, nd.n(), 0);
    let half = ROWS_PER_BEAT / 2;
    for_rows(nd, 0, MAX_ROW, |nd, r| {
        if nd.num_with_tap(r) != 1 {
            return;
        }
        for t in 0..nd.n() {
            if nd.get(t, r) != Some(Ty::Tap) {
                continue;
            }
            let mut crowded = false;
            let mut j = r - half;
            while let Some(row) = nd.next_row(j) {
                if row >= r + half {
                    break;
                }
                if row != r && nd.first_with_tap(row) != -1 {
                    crowded = true;
                    break;
                }
                j = row;
            }
            if crowded || nd.held_count(r) >= 1 {
                continue;
            }
            if map[t] < nd.n() {
                nd.set(map[t], r, Some(Ty::Tap));
            }
        }
    });
}

/// JackJS (`anchor` false) and AnchorJS / IcyWorld (identical in Etterna):
/// every second single-tap row gets a second tap. Hardcoded to the first
/// four columns like the original.
fn js(nd: &mut Nd, anchor: bool) {
    let mut rows: Vec<(i32, i32)> = Vec::new();
    for_rows(nd, 0, MAX_ROW, |nd, r| {
        let count = nd.num_with_tap(r);
        if count != 1 {
            return;
        }
        // The original leaves the count (1) here when the tap is past column 3.
        let col = (0..nd.n().min(4)).find(|&q| nd.get(q, r) == Some(Ty::Tap)).map_or(1, |q| q as i32);
        rows.push((r, col));
    });
    let (mut last_tap, mut flip, mut skip_line) = (-1, false, true);
    for (i, &(row, col)) in rows.iter().enumerate() {
        if !skip_line {
            if nd.held_count(row) >= 1 {
                continue;
            }
            let next = rows[(i + 1).min(rows.len() - 1)].1;
            let order: [i32; 4] = if flip { [3, 2, 1, 0] } else { [0, 1, 2, 3] };
            if let Some(c) = order.into_iter().find(|&c| {
                (c as usize) < nd.n() && c != last_tap && c != col && (!anchor || c != next)
            }) {
                nd.set(c as usize, row, Some(Ty::Tap));
            }
            flip = !flip;
        } else {
            last_tap = col;
        }
        skip_line = !skip_line;
    }
}

/// ConvertTapsToHolds (Planted 1, Floored 2, Twister 3).
fn taps_to_holds(nd: &mut Nd, simultaneous: i64) {
    for_rows(nd, 0, MAX_ROW, |nd, r| {
        let mut added = 0;
        for t in 0..nd.n() {
            if added > simultaneous {
                break;
            }
            if nd.get(t, r) != Some(Ty::Tap) {
                continue;
            }
            let mut left = simultaneous;
            let (mut r2, mut add) = (r + 1, true);
            let mut j = r;
            while let Some(next) = nd.next_row(j) {
                j = next;
                r2 = next;
                if nd.get(t, r2).is_some() {
                    add = false;
                    break;
                }
                let mut down: BTreeSet<usize> = nd.held_tracks(r2).into_iter().collect();
                down.extend((0..nd.n()).filter(|&c| nd.get(c, r2).is_some()));
                left -= down.len() as i64;
                if left == 0 {
                    break;
                }
                if left < 0 {
                    add = false;
                    break;
                }
            }
            if !add {
                continue;
            }
            if r2 == r + 1 {
                r2 = r + ROWS_PER_BEAT;
            }
            nd.add_hold(t, r, r2);
            added += 1;
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Map {
    Mirror,
    Backwards,
    Left,
    Right,
    Shuffle,
    SoftShuffle,
    SuperShuffle,
    HRanShuffle,
    Stomp,
}

/// GetTrackMapping: new track `t` takes from old track `take[t]`.
fn track_mapping(st: St, map: Map, n: usize, seed: u64) -> Vec<usize> {
    let mut take: Vec<usize> = (0..MAX_TRACKS.max(n)).collect();
    let fill = |take: &mut Vec<usize>, v: &[usize]| take[..v.len()].copy_from_slice(v);
    match map {
        Map::Left | Map::Right => {
            match st {
                St::DanceSingle | St::DanceDouble => fill(&mut take, &[2, 0, 3, 1, 6, 4, 7, 5]),
                St::DanceSolo => fill(&mut take, &[5, 4, 0, 3, 1, 2]),
                St::PumpSingle => fill(&mut take, &[1, 3, 2, 4, 0, 6, 8, 7, 9, 5]),
                St::PumpDouble => fill(&mut take, &[8, 9, 7, 5, 6, 3, 4, 2, 0, 1]),
                St::Other => {}
            }
            if map == Map::Right {
                let orig = take.clone();
                for (t, &to) in orig.iter().enumerate() {
                    take[to] = t;
                }
            }
        }
        Map::Backwards => match st {
            St::PumpSingle => fill(&mut take, &[3, 4, 2, 0, 1, 8, 9, 2, 5, 6]),
            St::PumpDouble => fill(&mut take, &[8, 9, 7, 5, 6, 3, 4, 2, 0, 1]),
            _ => return track_mapping(st, Map::Mirror, n, seed),
        },
        Map::Mirror => {
            for (t, v) in take.iter_mut().enumerate().take(n) {
                *v = n - t - 1;
            }
        }
        Map::Shuffle | Map::SuperShuffle | Map::HRanShuffle => {
            // Reshuffled until it differs from the identity.
            if n >= 2 {
                let mut rng = Rng(seed);
                rng.shuffle(&mut take[..n]);
                while take[..n].iter().enumerate().all(|(i, &v)| i == v) {
                    rng.shuffle(&mut take[..n]);
                }
            }
        }
        Map::SoftShuffle => match Rng(seed).next() % 4 {
            choice @ (1 | 2) => {
                let lr = choice == 1;
                match st {
                    St::DanceSingle if lr => take.swap(0, 3),
                    St::DanceSingle => take.swap(1, 2),
                    St::DanceDouble if lr => {
                        take.swap(0, 3);
                        take.swap(4, 7);
                    }
                    St::DanceDouble => {
                        take.swap(1, 2);
                        take.swap(5, 6);
                    }
                    St::DanceSolo => fill(&mut take, &[5, 4, 0, 3, 1, 2]),
                    St::PumpSingle => fill(&mut take, &[3, 4, 2, 0, 1, 8, 9, 7, 5, 6]),
                    St::PumpDouble => fill(&mut take, &[8, 9, 7, 5, 6, 3, 4, 2, 0, 1]),
                    St::Other => {}
                }
            }
            3 => return track_mapping(st, Map::Mirror, n, seed),
            _ => {}
        },
        Map::Stomp => match st {
            St::DanceSingle => fill(&mut take, &[3, 2, 1, 0, 7, 6, 5, 4]),
            St::DanceDouble => fill(&mut take, &[1, 0, 3, 2, 5, 4, 7, 6]),
            _ => {}
        },
    }
    take
}

fn turn(nd: &mut Nd, st: St, map: Map, seed: u64) {
    let take = track_mapping(st, map, nd.n(), seed);
    nd.remap(&take);
    match map {
        Map::SuperShuffle => super_shuffle_taps(nd, seed),
        Map::HRanShuffle => hran_shuffle_taps(nd, seed),
        _ => {}
    }
}

fn shufflable(ty: Ty) -> bool {
    matches!(ty, Ty::Tap | Ty::Mine | Ty::Lift | Ty::Fake)
}

/// SuperShuffleTaps: per row, swap each tap with a random free column.
fn super_shuffle_taps(nd: &mut Nd, seed: u64) {
    let mut rng = Rng(seed);
    let n = nd.n();
    for_rows(nd, 0, MAX_ROW, |nd, r| {
        let mut order: Vec<usize> = (0..n).collect();
        rng.shuffle(&mut order);
        for t1 in order {
            let Some(tn1) = nd.get(t1, r).filter(|x| shufflable(*x)) else { continue };
            let mut tried = vec![false; n];
            for _ in 0..4 {
                let t2 = rng.below(n);
                if tried[t2] {
                    continue;
                }
                tried[t2] = true;
                if t1 == t2 {
                    break;
                }
                let tn2 = nd.get(t2, r);
                if tn2.is_some_and(|x| !shufflable(x)) || nd.is_hold_at(t2, r) {
                    continue;
                }
                nd.set(t1, r, tn2);
                nd.set(t2, r, Some(tn1));
                break;
            }
        }
    });
}

/// HRanShuffleTaps: like super shuffle but avoids making jacks where it can.
/// Walks rows backwards, keeping each row off the columns of the row after it.
fn hran_shuffle_taps(nd: &mut Nd, seed: u64) {
    let mut rng = Rng(seed);
    let n = nd.n();
    let mut last: BTreeSet<usize> = BTreeSet::new();
    let mut r = MAX_ROW;
    while let Some(row) = nd.prev_row(r) {
        if row < 0 {
            break;
        }
        r = row;
        let mut garbage = BTreeSet::new();
        let mut notes = BTreeSet::new();
        for c in 0..n {
            match nd.get(c, row) {
                Some(x) if shufflable(x) => {
                    notes.insert(c);
                }
                Some(_) => {
                    garbage.insert(c);
                }
                None => {}
            }
            if nd.is_hold_at(c, row) {
                garbage.insert(c);
            }
        }
        if notes.len() == n {
            last = (0..n).collect();
            continue;
        }
        let avoid = !last.is_empty()
            && notes.len() as i64 <= n as i64 - (last.len() + garbage.len()) as i64;
        let mut choices: Vec<usize> = (0..n)
            .filter(|c| !garbage.contains(c) && !(avoid && last.contains(c)))
            .collect();
        if choices.len() < notes.len() {
            // The original asserts here; leave the row alone.
            last = notes.union(&garbage).copied().collect();
            continue;
        }
        let moved: Vec<Ty> = notes.iter().filter_map(|&c| nd.tracks[c].remove(&row)).collect();
        rng.shuffle(&mut choices);
        let mut new = garbage;
        for ty in moved {
            let c2 = choices.pop().expect("enough columns");
            new.insert(c2);
            nd.set(c2, row, Some(ty));
        }
        last = new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(row: i32, col: u8) -> Note {
        Note { row, col, kind: NoteKind::Tap }
    }
    fn mods(s: &str) -> Modifiers {
        Modifiers::parse(s, &[])
    }
    fn run(notes: &[Note], m: &str) -> Vec<Note> {
        let mut v = notes.to_vec();
        apply(&mut v, 4, &mods(m), &TimingData::default(), 42);
        v
    }

    #[test]
    fn left_rotates_4k() {
        let out = run(&[tap(0, 0), tap(48, 1), tap(96, 2), tap(144, 3)], "Left");
        let cols: Vec<u8> = out.iter().map(|n| n.col).collect();
        assert_eq!(cols, vec![1, 3, 0, 2]);
        let back = run(&out, "Right");
        assert_eq!(back.iter().map(|n| n.col).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
    }

    #[test]
    fn no_mines_and_no_holds() {
        let notes = [
            Note { row: 0, col: 0, kind: NoteKind::Hold { end_row: 48, roll: false } },
            Note { row: 0, col: 1, kind: NoteKind::Hold { end_row: 48, roll: true } },
            Note { row: 24, col: 2, kind: NoteKind::Mine },
        ];
        let out = run(&notes, "NoMines, NoHolds");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].kind, NoteKind::Tap);
        assert_eq!(out[1].kind, NoteKind::Hold { end_row: 48, roll: true });
        let out = run(&notes, "NoRolls, NoHolds");
        assert!(out[..2].iter().all(|n| n.kind == NoteKind::Tap));
    }

    #[test]
    fn little_keeps_quarters() {
        let out = run(&[tap(0, 0), tap(12, 1), tap(24, 2), tap(48, 3)], "Little");
        assert_eq!(out.iter().map(|n| n.row).collect::<Vec<_>>(), vec![0, 48]);
    }

    #[test]
    fn shuffle_is_a_permutation() {
        let notes: Vec<Note> = (0..32).map(|i| tap(i * 12, (i % 4) as u8)).collect();
        for m in ["Shuffle", "SuperShuffle", "HRanShuffle", "SoftShuffle"] {
            let out = run(&notes, m);
            assert_eq!(out.len(), notes.len(), "{m}");
            assert!(out.windows(2).all(|w| (w[0].row, w[0].col) < (w[1].row, w[1].col)));
        }
    }

    #[test]
    fn planted_makes_holds() {
        let out = run(&[tap(0, 0), tap(48, 1), tap(96, 2)], "Planted");
        assert!(matches!(out[0].kind, NoteKind::Hold { .. }));
    }

    #[test]
    fn validity() {
        assert!(score_valid(&mods("NoMines"), false, true));
        assert!(!score_valid(&mods("NoMines"), true, true));
        assert!(!score_valid(&mods("NoHolds"), false, true));
        assert!(!score_valid(&mods("Shuffle"), false, false));
        assert!(score_valid(&mods("Mirror"), true, true));
        assert!(!contains_transform_or_turn(&mods("NoMines, Mirror")));
        assert!(contains_transform_or_turn(&mods("Little")));
        assert!(!any(&mods("Mirror")));
    }
}
