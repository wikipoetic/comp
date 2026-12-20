//! Steps::GetCDGraphVectors: notes per second-long bin of real time, the
//! chord density graph Rebirth draws (chordDensityGraph.lua) and comp's
//! select-music density graph.

use crate::chart::timing::TimingData;
use crate::chart::{Note, NoteKind};

/// One non-empty row (nerv) with its time (etaner).
#[derive(Debug, Clone, Copy)]
struct Row {
    time: f32,
    taps: u32,
    mines: u32,
}

/// A chart's rows, ready to bin at any rate.
#[derive(Debug, Clone, Default)]
pub struct NoteRows {
    rows: Vec<Row>,
    /// time of NoteData::GetLastRow (hold ends count)
    last_time: f32,
}

impl NoteRows {
    pub fn new(notes: &[Note], td: &TimingData) -> Self {
        let mut rows: Vec<(i32, Row)> = Vec::new();
        let mut last_row = 0;
        for n in notes {
            let end = match n.kind {
                NoteKind::Hold { end_row, .. } => end_row,
                _ => n.row,
            };
            last_row = last_row.max(end);
            if rows.last().map(|r| r.0) != Some(n.row) {
                rows.push((n.row, Row { time: td.time_at_row(n.row), taps: 0, mines: 0 }));
            }
            let r = &mut rows.last_mut().unwrap().1;
            match n.kind {
                NoteKind::Tap | NoteKind::Hold { .. } => r.taps += 1,
                NoteKind::Mine => r.mines += 1,
                _ => {}
            }
        }
        // notes come sorted by row; merge any stragglers
        rows.sort_by_key(|r| r.0);
        rows.dedup_by(|b, a| {
            if a.0 == b.0 {
                a.1.taps += b.1.taps;
                a.1.mines += b.1.mines;
                true
            } else {
                false
            }
        });
        let last_time = if rows.is_empty() { 0.0 } else { td.time_at_row(last_row) };
        NoteRows { rows: rows.into_iter().map(|r| r.1).collect(), last_time }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Chart seconds of the last row (Steps::GetLastSecond, holds included).
    pub fn last_time(&self) -> f32 {
        self.last_time
    }

    /// Count per `int(time / rate)` bin, padded out to the last row.
    fn bin(&self, rate: f32, count: impl Fn(&Row) -> u32) -> Vec<u32> {
        let rate = rate.clamp(0.05, 3.0);
        let mut out: Vec<u32> = Vec::new();
        let mut max_itv = -1i32;
        for r in &self.rows {
            let c = count(r);
            if c == 0 {
                continue;
            }
            let itv = (r.time / rate) as i32;
            max_itv = max_itv.max(itv);
            if itv < 0 {
                continue;
            }
            if out.len() <= itv as usize {
                out.resize(itv as usize + 1, 0);
            }
            out[itv as usize] += c;
        }
        let size = ((self.last_time / rate) as i32).max(max_itv) + 1;
        out.resize(size.max(0) as usize, 0);
        out
    }

    /// GetNPSVector: taps and hold heads per second.
    pub fn nps(&self, rate: f32) -> Vec<u32> {
        self.bin(rate, |r| r.taps)
    }

    /// GetCNPSVector: notes in chords of exactly `size` per second.
    pub fn chord_nps(&self, size: u32, rate: f32) -> Vec<u32> {
        self.bin(rate, |r| if r.taps == size { r.taps } else { 0 })
    }

    /// GetNPSVectorForType(TapNoteType_Mine).
    pub fn mines(&self, rate: f32) -> Vec<u32> {
        self.bin(rate, |r| r.mines)
    }

    /// GetCDGraphVectors(rate): every note, then chords of 2..=columns.
    pub fn cd_graph(&self, columns: usize, rate: f32) -> Vec<Vec<u32>> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut v = vec![self.nps(rate)];
        for size in 2..=columns as u32 {
            v.push(self.chord_nps(size, rate));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::timing::Segment;

    fn td() -> TimingData {
        // 120 BPM: a beat (48 rows) every half second
        let mut t = TimingData { bpms: vec![Segment { row: 0, value: 120.0 }], ..Default::default() };
        t.normalize();
        t
    }
    fn n(row: i32, col: u8, kind: NoteKind) -> Note {
        Note { row, col, kind }
    }

    #[test]
    fn bins_by_real_seconds() {
        let notes = [
            n(0, 0, NoteKind::Tap),
            n(0, 1, NoteKind::Tap),
            n(48, 2, NoteKind::Hold { end_row: 288, roll: false }),
            n(96, 3, NoteKind::Mine),
            n(96, 0, NoteKind::Lift),
            n(120, 1, NoteKind::Tap),
        ];
        let r = NoteRows::new(&notes, &td());
        // rows at 0, 0.5, 1.0, 1.25 s; the hold ends at 3 s
        assert_eq!(r.nps(1.0), vec![3, 1, 0, 0]);
        assert_eq!(r.mines(1.0), vec![0, 1, 0, 0]);
        assert_eq!(r.chord_nps(2, 1.0), vec![2, 0, 0, 0]);
        // at 2x a bin holds two seconds of chart time
        assert_eq!(r.nps(2.0), vec![4, 0]);
        let g = r.cd_graph(4, 1.0);
        assert_eq!(g.len(), 4);
        assert_eq!(g[0], r.nps(1.0));
        assert!(NoteRows::new(&[], &td()).cd_graph(4, 1.0).is_empty());
    }
}
