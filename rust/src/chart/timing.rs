//! Port of TimingData's beat↔time walk (TimingData.cpp: FindEvent,
//! GetBeatInternal, GetElapsedTimeInternal). Kept in f32 like the original so
//! note times come out the same.

pub const ROWS_PER_BEAT: i32 = 48;

pub fn beat_to_row(beat: f32) -> i32 {
    (beat * ROWS_PER_BEAT as f32).round_ties_even() as i32
}
pub fn row_to_beat(row: i32) -> f32 {
    row as f32 / ROWS_PER_BEAT as f32
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub row: i32,
    /// BPM for bpm segments, seconds for stops/delays, beats for warps/fakes.
    pub value: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimingData {
    /// `#OFFSET`; beat 0 is at `-offset` seconds.
    pub offset: f32,
    pub bpms: Vec<Segment>,
    pub stops: Vec<Segment>,
    pub delays: Vec<Segment>,
    pub warps: Vec<Segment>,
    pub fakes: Vec<Segment>,
    pub labels: Vec<(i32, String)>,
    /// `#TIMESIGNATURES`: (row, numerator, denominator).
    pub time_sigs: Vec<(i32, i32, i32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ev {
    WarpDest,
    Bpm,
    Stop,
    Delay,
    StopDelay,
    Marker,
    Warp,
    None,
}

#[derive(Clone, Copy, Default)]
struct Starts {
    bpm: usize,
    warp: usize,
    stop: usize,
    delay: usize,
    last_row: i32,
    last_time: f32,
    warp_destination: f32,
    is_warping: bool,
}

/// TimingData::AddSegment applied to `input` in order. `indefinite`: BPM-like
/// segments (redundant changes are dropped); otherwise row/range segments,
/// where a non-notable value deletes a segment on its row.
fn add_segments(input: &[Segment], indefinite: bool, notable: impl Fn(f32) -> bool) -> Vec<Segment> {
    let mut v: Vec<Segment> = Vec::with_capacity(input.len());
    for &seg in input {
        if v.is_empty() {
            if notable(seg.value) {
                v.push(seg);
            }
            continue;
        }
        // GetSegmentIndexAtRow: the last segment at or before the row
        let index = v.iter().rposition(|s| s.row <= seg.row).unwrap_or(0);
        let same_row = v[index].row == seg.row;
        let is_notable = notable(seg.value);
        if !is_notable && !same_row {
            continue;
        }
        if indefinite {
            let prev = if same_row && index > 0 { index - 1 } else { index };
            if index + 1 < v.len() && v[index + 1].value == seg.value {
                // the next segment becomes redundant
                if v[prev].value == seg.value {
                    v.remove(index + 1);
                    if prev != index {
                        v.remove(index);
                    }
                } else {
                    v[index + 1].row = seg.row;
                    if prev != index {
                        v.remove(index);
                    }
                }
                continue;
            }
            if v[prev].value == seg.value {
                if prev != index {
                    v.remove(index);
                }
                continue;
            }
        } else if same_row && !is_notable {
            v.remove(index);
            continue;
        }
        if same_row {
            v[index] = seg;
        } else {
            let at = v.iter().position(|s| s.row > seg.row).unwrap_or(v.len());
            v.insert(at, seg);
        }
    }
    v
}

impl TimingData {
    pub fn normalize(&mut self) {
        // Rebuild each list the way TimingData::AddSegment adds segments in
        // file order: a later one on the same row replaces the earlier one,
        // a BPM equal to the one in effect is dropped.
        self.bpms.retain(|s| s.value != 0.0);
        self.bpms = add_segments(&self.bpms, true, |_| true);
        self.stops = add_segments(&self.stops, false, |v| v != 0.0);
        self.delays = add_segments(&self.delays, false, |v| v != 0.0);
        self.warps = add_segments(&self.warps, false, |v| v > 0.0);
        self.fakes = add_segments(&self.fakes, false, |v| v > 0.0);
        self.time_sigs.sort_by_key(|s| s.0);
        self.time_sigs.dedup_by_key(|s| s.0);
        if self.bpms.is_empty() {
            self.bpms.push(Segment { row: 0, value: 60.0 });
        }
        // Etterna treats the first BPM as starting at row 0.
        self.bpms[0].row = 0;
    }

    /// Beats where measure bars go, up to `end_beat` (NoteField::DrawBeatBars).
    /// Etterna spaces bars `den/4` beats apart and a measure every `num`
    /// bars, so a measure is `num * den / 4` beats; with no signature, 4/4.
    pub fn measure_beats(&self, end_beat: f32) -> Vec<f32> {
        let default = [(0, 4, 4)];
        let sigs: &[(i32, i32, i32)] = if self.time_sigs.is_empty() { &default } else { &self.time_sigs };
        let end_row = beat_to_row(end_beat);
        let mut out = Vec::new();
        for (i, &(row, num, den)) in sigs.iter().enumerate() {
            let seg_end = sigs.get(i + 1).map_or(end_row, |s| s.0.min(end_row));
            let step = (beat_to_row(den as f32 / 4.0) / 4).max(1) * 4 * num;
            let mut r = row;
            while r < seg_end {
                out.push(row_to_beat(r));
                r += step;
            }
        }
        out
    }

    pub fn bpm_at_row(&self, row: i32) -> f32 {
        let mut bpm = self.bpms.first().map(|s| s.value).unwrap_or(60.0);
        for s in &self.bpms {
            if s.row <= row {
                bpm = s.value;
            } else {
                break;
            }
        }
        bpm
    }

    pub fn min_max_bpm(&self) -> (f32, f32) {
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for s in &self.bpms {
            lo = lo.min(s.value);
            hi = hi.max(s.value);
        }
        (lo, hi)
    }

    fn in_range(segs: &[Segment], row: i32) -> bool {
        let beat = row_to_beat(row);
        let mut found: Option<&Segment> = None;
        for s in segs {
            if s.row <= row {
                found = Some(s);
            } else {
                break;
            }
        }
        match found {
            Some(s) => row_to_beat(s.row) <= beat && beat < row_to_beat(s.row) + s.value,
            None => false,
        }
    }

    pub fn is_warp_at_row(&self, row: i32) -> bool {
        if !Self::in_range(&self.warps, row) {
            return false;
        }
        if self.stops.is_empty() && self.delays.is_empty() {
            return true;
        }
        let has = |v: &[Segment]| v.iter().any(|s| s.row == row && s.value != 0.0);
        !(has(&self.stops) || has(&self.delays))
    }

    pub fn is_fake_at_row(&self, row: i32) -> bool {
        Self::in_range(&self.fakes, row)
    }

    pub fn is_judgable_at_row(&self, row: i32) -> bool {
        !self.is_warp_at_row(row) && !self.is_fake_at_row(row)
    }

    fn find_event(&self, s: &Starts, marker_row: Option<i32>) -> (i32, Ev) {
        let mut row = i32::MAX;
        let mut ev = Ev::None;
        if s.is_warping {
            let r = beat_to_row(s.warp_destination);
            if r < row {
                row = r;
                ev = Ev::WarpDest;
            }
        }
        if s.bpm < self.bpms.len() && self.bpms[s.bpm].row < row {
            row = self.bpms[s.bpm].row;
            ev = Ev::Bpm;
        }
        if s.delay < self.delays.len() && self.delays[s.delay].row < row {
            row = self.delays[s.delay].row;
            ev = Ev::Delay;
        }
        if let Some(m) = marker_row {
            if m < row {
                row = m;
                ev = Ev::Marker;
            }
        }
        if s.stop < self.stops.len() && self.stops[s.stop].row < row {
            let tmp = row;
            row = self.stops[s.stop].row;
            ev = if tmp == row { Ev::StopDelay } else { Ev::Stop };
        }
        if s.warp < self.warps.len() && self.warps[s.warp].row < row {
            row = self.warps[s.warp].row;
            ev = Ev::Warp;
        }
        (row, ev)
    }

    /// Seconds of music time at `beat`, without the global offset.
    pub fn time_at_beat(&self, beat: f32) -> f32 {
        let mut s = Starts {
            last_time: -self.offset,
            ..Default::default()
        };
        let mut bps = self.bpm_at_row(0) / 60.0;
        let marker = beat_to_row(beat);
        loop {
            let (row, ev) = self.find_event(&s, Some(marker));
            let dt = if s.is_warping { 0.0 } else { row_to_beat(row - s.last_row) / bps };
            s.last_time += dt;
            match ev {
                Ev::WarpDest => s.is_warping = false,
                Ev::Bpm => {
                    bps = self.bpms[s.bpm].value / 60.0;
                    s.bpm += 1;
                }
                Ev::Stop | Ev::StopDelay => {
                    s.last_time += self.stops[s.stop].value;
                    s.stop += 1;
                }
                Ev::Delay => {
                    s.last_time += self.delays[s.delay].value;
                    s.delay += 1;
                }
                Ev::Marker => return s.last_time,
                Ev::Warp => {
                    s.is_warping = true;
                    let w = self.warps[s.warp];
                    let sum = w.value + row_to_beat(w.row);
                    if sum > s.warp_destination {
                        s.warp_destination = sum;
                    }
                    s.warp += 1;
                }
                Ev::None => return s.last_time,
            }
            s.last_row = row;
        }
    }

    pub fn time_at_row(&self, row: i32) -> f32 {
        self.time_at_beat(row_to_beat(row))
    }

    /// Beat at `time` seconds (no global offset). Returns (beat, bps, frozen).
    pub fn beat_at_time(&self, time: f32) -> (f32, f32, bool) {
        let mut s = Starts {
            last_time: -self.offset,
            ..Default::default()
        };
        let mut bps = self.bpm_at_row(0) / 60.0;
        loop {
            let (row, ev) = self.find_event(&s, None);
            if ev == Ev::None {
                break;
            }
            let dt = if s.is_warping { 0.0 } else { row_to_beat(row - s.last_row) / bps };
            let next = s.last_time + dt;
            if time < next {
                break;
            }
            s.last_time = next;
            match ev {
                Ev::WarpDest => s.is_warping = false,
                Ev::Bpm => {
                    bps = self.bpms[s.bpm].value / 60.0;
                    s.bpm += 1;
                }
                Ev::Delay | Ev::StopDelay => {
                    let d = self.delays[s.delay];
                    let next = s.last_time + d.value;
                    if time < next {
                        return (row_to_beat(d.row), bps, true);
                    }
                    s.last_time = next;
                    s.delay += 1;
                    if ev == Ev::StopDelay {
                        let st = self.stops[s.stop];
                        let next = s.last_time + st.value;
                        if time < next {
                            return (row_to_beat(st.row), bps, true);
                        }
                        s.last_time = next;
                        s.stop += 1;
                    }
                }
                Ev::Stop => {
                    let st = self.stops[s.stop];
                    let next = s.last_time + st.value;
                    if time < next {
                        return (row_to_beat(st.row), bps, true);
                    }
                    s.last_time = next;
                    s.stop += 1;
                }
                Ev::Warp => {
                    s.is_warping = true;
                    let w = self.warps[s.warp];
                    let sum = w.value + row_to_beat(w.row);
                    if sum > s.warp_destination {
                        s.warp_destination = sum;
                    }
                    s.warp += 1;
                }
                Ev::Marker | Ev::None => {}
            }
            s.last_row = row;
        }
        (row_to_beat(s.last_row) + (time - s.last_time) * bps, bps, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn td(bpms: &[(f32, f32)], stops: &[(f32, f32)], offset: f32) -> TimingData {
        let mut t = TimingData {
            offset,
            bpms: bpms.iter().map(|&(b, v)| Segment { row: beat_to_row(b), value: v }).collect(),
            stops: stops.iter().map(|&(b, v)| Segment { row: beat_to_row(b), value: v }).collect(),
            ..Default::default()
        };
        t.normalize();
        t
    }
    #[test]
    fn constant_bpm() {
        let t = td(&[(0.0, 120.0)], &[], 0.1);
        assert!((t.time_at_beat(0.0) + 0.1).abs() < 1e-6);
        assert!((t.time_at_beat(4.0) - 1.9).abs() < 1e-5);
        assert!((t.beat_at_time(1.9).0 - 4.0).abs() < 1e-4);
    }
    #[test]
    fn stops_apply_after_note() {
        let t = td(&[(0.0, 60.0)], &[(2.0, 1.0)], 0.0);
        assert!((t.time_at_beat(2.0) - 2.0).abs() < 1e-6);
        assert!((t.time_at_beat(3.0) - 4.0).abs() < 1e-6);
        let (b, _, frozen) = t.beat_at_time(2.5);
        assert!(frozen && (b - 2.0).abs() < 1e-6);
    }
    #[test]
    fn bpm_change() {
        let t = td(&[(0.0, 60.0), (4.0, 120.0)], &[], 0.0);
        assert!((t.time_at_beat(8.0) - 6.0).abs() < 1e-5);
        assert!((t.beat_at_time(5.0).0 - 6.0).abs() < 1e-5);
    }

    #[test]
    fn add_segment_rules() {
        // later change on the same row wins; repeats of the current BPM vanish
        let t = td(&[(0.0, 60.0), (4.0, 90.0), (4.0, 120.0), (8.0, 120.0), (12.0, 60.0)], &[], 0.0);
        let rows: Vec<(i32, f32)> = t.bpms.iter().map(|s| (s.row, s.value)).collect();
        assert_eq!(rows, vec![(0, 60.0), (beat_to_row(4.0), 120.0), (beat_to_row(12.0), 60.0)]);
        // a zero stop on a stop's row deletes it
        let t = td(&[(0.0, 60.0)], &[(4.0, 1.0), (4.0, 0.0), (8.0, 0.5)], 0.0);
        assert_eq!(t.stops.len(), 1);
        assert_eq!(t.stops[0].row, beat_to_row(8.0));
    }
}
