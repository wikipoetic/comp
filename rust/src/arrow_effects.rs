//! Port of ArrowEffects.cpp: where mods put notes and receptors, rendering-free.
//!
//! Units follow Etterna: "pixels" are notefield-local units at 64 px arrows in
//! the 480-tall player space, before the notefield's Mini/tilt zoom (see
//! `notefield_positioner`). `y_offset` is the distance past the receptor along
//! the scroll direction; `y_pos` is the notefield-local y (reverse applied),
//! measured from the notefield centre (midway between the standard and
//! reverse receptor rows); `x_pos` is the notefield-local x from the field centre.
#![allow(dead_code)]

use crate::config::modifiers::{Modifiers, ScrollSpeed};
use std::f32::consts::PI;

const ARROW_SIZE: f32 = 64.0;
const SCREEN_HEIGHT: f32 = 480.0;

// Themes/_fallback/metrics.ini [ArrowEffects] (no theme overrides them).
const ARROW_SPACING: f32 = 64.0; // ArrowSpacing
const QUANTIZE_ARROW_Y: bool = false; // QuantizeArrowYPosition
const HIDDEN_SUDDEN_PAST_RECEPTOR: bool = true; // DrawHiddenNotesAfterReceptor
const BLINK_MOD_FREQUENCY: f32 = 0.3333; // BlinkModFrequency
const BOOST_MOD_MIN_CLAMP: f32 = -400.0; // BoostModMinClamp
const BOOST_MOD_MAX_CLAMP: f32 = 400.0; // BoostModMaxClamp
const BRAKE_MOD_MIN_CLAMP: f32 = -400.0; // BrakeModMinClamp
const BRAKE_MOD_MAX_CLAMP: f32 = 400.0; // BrakeModMaxClamp
const WAVE_MOD_MAGNITUDE: f32 = 20.0; // WaveModMagnitude
const WAVE_MOD_HEIGHT: f32 = 38.0; // WaveModHeight
const BOOMERANG_PEAK_PERCENTAGE: f32 = 0.75; // BoomerangPeakPercentage
const EXPAND_MULTIPLIER_FREQUENCY: f32 = 3.0; // ExpandMultiplierFrequency
const EXPAND_MULTIPLIER_SCALE_FROM_LOW: f32 = -1.0; // ExpandMultiplierScaleFromLow
const EXPAND_MULTIPLIER_SCALE_FROM_HIGH: f32 = 1.0; // ExpandMultiplierScaleFromHigh
const EXPAND_MULTIPLIER_SCALE_TO_LOW: f32 = 0.75; // ExpandMultiplierScaleToLow
const EXPAND_MULTIPLIER_SCALE_TO_HIGH: f32 = 1.75; // ExpandMultiplierScaleToHigh
const EXPAND_SPEED_SCALE_FROM_LOW: f32 = 0.0; // ExpandSpeedScaleFromLow
const EXPAND_SPEED_SCALE_FROM_HIGH: f32 = 1.0; // ExpandSpeedScaleFromHigh
const EXPAND_SPEED_SCALE_TO_LOW: f32 = 1.0; // ExpandSpeedScaleToLow
const TIPSY_TIMER_FREQUENCY: f32 = 1.2; // TipsyTimerFrequency
const TIPSY_COLUMN_FREQUENCY: f32 = 1.8; // TipsyColumnFrequency
const TIPSY_ARROW_MAGNITUDE: f32 = 0.4; // TipsyArrowMagnitude
const TIPSY_OFFSET_TIMER_FREQUENCY: f32 = 1.2; // TipsyOffsetTimerFrequency
const TIPSY_OFFSET_COLUMN_FREQUENCY: f32 = 2.0; // TipsyOffsetColumnFrequency
const TIPSY_OFFSET_ARROW_MAGNITUDE: f32 = 0.4; // TipsyOffsetArrowMagnitude
const TORNADO_POSITION_SCALE_TO_LOW: f32 = -1.0; // TornadoPositionScaleToLow
const TORNADO_POSITION_SCALE_TO_HIGH: f32 = 1.0; // TornadoPositionScaleToHigh
const TORNADO_OFFSET_FREQUENCY: f32 = 6.0; // TornadoOffsetFrequency
const TORNADO_OFFSET_SCALE_FROM_LOW: f32 = -1.0; // TornadoOffsetScaleFromLow
const TORNADO_OFFSET_SCALE_FROM_HIGH: f32 = 1.0; // TornadoOffsetScaleFromHigh
const DRUNK_COLUMN_FREQUENCY: f32 = 0.2; // DrunkColumnFrequency
const DRUNK_OFFSET_FREQUENCY: f32 = 10.0; // DrunkOffsetFrequency
const DRUNK_ARROW_MAGNITUDE: f32 = 0.5; // DrunkArrowMagnitude
const BEAT_OFFSET_HEIGHT: f32 = 15.0; // BeatOffsetHeight
const BEAT_PI_HEIGHT: f32 = 2.0; // BeatPIHeight
const TINY_PERCENT_BASE: f32 = 0.5; // TinyPercentBase
const TINY_PERCENT_GATE: f32 = 1.0; // TinyPercentGate
const DIZZY_HOLD_HEADS: bool = false; // DizzyHoldHeads

// [NoteField] FadeBeforeTargetsPercent, [Player] DrawDistance*TargetsPixels.
pub const FADE_BEFORE_TARGETS_PERCENT: f32 = 0.0;
pub const DRAW_DISTANCE_BEFORE_TARGETS_PIXELS: f32 = SCREEN_HEIGHT;
pub const DRAW_DISTANCE_AFTER_TARGETS_PIXELS: f32 = -128.0;
/// [Player] ReceptorArrowsYReverse - ReceptorArrowsYStandard: Rebirth/Til Death 164 - -164.
pub const Y_REVERSE_OFFSET_PIXELS: f32 = 328.0;
/// Same for _fallback (144 - -144).
pub const Y_REVERSE_OFFSET_PIXELS_FALLBACK: f32 = 288.0;

const CENTER_LINE_Y: f32 = 160.0; // from fYOffset == 0
const FADE_DIST_Y: f32 = 40.0;

fn scale(x: f32, l1: f32, h1: f32, l2: f32, h2: f32) -> f32 {
    (x - l1) * (h2 - l2) / (h1 - l1) + l2
}

fn scale_i(x: i32, l1: i32, h1: i32, l2: i32, h2: i32) -> i32 {
    (x - l1) * (h2 - l2) / (h1 - l1) + l2
}

fn fast_sin(x: f32) -> f32 {
    x.sin()
}

fn fast_cos(x: f32) -> f32 {
    x.cos()
}

fn quantize(f: f32, interval: f32) -> f32 {
    ((f + interval / 2.0) / interval) as i32 as f32 * interval
}

/// The mod amounts ArrowEffects reads from PlayerOptions.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerOptions {
    /// 1 for C-mods, 0 otherwise.
    pub time_spacing: f32,
    pub scroll_speed: f32,
    pub scroll_bpm: f32,
    pub max_scroll_bpm: f32,
    pub random_speed: f32,
    // m_fAccels
    pub boost: f32,
    pub brake: f32,
    pub wave: f32,
    pub expand: f32,
    pub boomerang: f32,
    // m_fEffects
    pub drunk: f32,
    pub dizzy: f32,
    pub confusion: f32,
    pub mini: f32,
    pub tiny: f32,
    pub flip: f32,
    pub invert: f32,
    pub tornado: f32,
    pub tipsy: f32,
    pub bumpy: f32,
    pub beat: f32,
    pub xmode: f32,
    pub twirl: f32,
    pub roll: f32,
    // m_fAppearances
    pub hidden: f32,
    pub hidden_offset: f32,
    pub sudden: f32,
    pub sudden_offset: f32,
    pub stealth: f32,
    pub blink: f32,
    pub random_vanish: f32,
    // m_fScrolls
    pub reverse: f32,
    pub split: f32,
    pub alternate: f32,
    pub cross: f32,
    pub centered: f32,
    pub dark: f32,
    pub blind: f32,
    pub cover: f32,
    pub perspective_tilt: f32,
    pub skew: f32,
}

impl PlayerOptions {
    /// Reads every mod from `mods`; `mini` replaces the Mini effect so the
    /// caller decides (Rebirth: 2 - ReceptorSize/50).
    pub fn from_modifiers(mods: &Modifiers, mini: f32) -> Self {
        let g = |names: &[&str]| names.iter().find_map(|n| mods.extra(n)).unwrap_or(0.0);
        let (time_spacing, scroll_speed, scroll_bpm, max_scroll_bpm) = match mods.speed {
            ScrollSpeed::C(c) => (1.0, 1.0, c, 0.0),
            ScrollSpeed::X(x) => (0.0, x, 200.0, 0.0),
            ScrollSpeed::M(m) => (0.0, 1.0, 200.0, m),
        };
        // Overhead/Incoming/Space/Hallway/Distant, then Skew/Tilt
        let (mut skew, mut perspective_tilt) = (0.0, 0.0);
        if let Some(l) = mods.extra("Incoming") {
            (skew, perspective_tilt) = (l, -l);
        }
        if let Some(l) = mods.extra("Space") {
            (skew, perspective_tilt) = (l, l);
        }
        if let Some(l) = mods.extra("Hallway") {
            (skew, perspective_tilt) = (0.0, -l);
        }
        if let Some(l) = mods.extra("Distant") {
            (skew, perspective_tilt) = (0.0, l);
        }
        if let Some(l) = mods.extra("Skew") {
            skew = l;
        }
        if let Some(l) = mods.extra("Tilt") {
            perspective_tilt = l;
        }
        PlayerOptions {
            time_spacing,
            scroll_speed,
            scroll_bpm,
            max_scroll_bpm,
            random_speed: g(&["RandomSpeed"]),
            boost: g(&["Boost"]),
            brake: g(&["Brake", "Land"]),
            wave: g(&["Wave"]),
            expand: g(&["Expand", "DwiWave"]),
            boomerang: g(&["Boomerang"]),
            drunk: g(&["Drunk"]),
            dizzy: g(&["Dizzy"]),
            confusion: g(&["Confusion"]),
            mini,
            tiny: g(&["Tiny"]),
            flip: g(&["Flip"]),
            invert: g(&["Invert"]),
            tornado: g(&["Tornado"]),
            tipsy: g(&["Tipsy"]),
            bumpy: g(&["Bumpy"]),
            beat: g(&["Beat"]),
            xmode: g(&["XMode"]),
            twirl: g(&["Twirl"]),
            roll: g(&["Roll"]),
            hidden: g(&["Hidden"]),
            hidden_offset: g(&["HiddenOffset"]),
            sudden: g(&["Sudden"]),
            sudden_offset: g(&["SuddenOffset"]),
            stealth: g(&["Stealth"]),
            blink: g(&["Blink"]),
            random_vanish: g(&["RandomVanish"]),
            reverse: mods.reverse,
            split: g(&["Split"]),
            alternate: g(&["Alternate"]),
            cross: g(&["Cross"]),
            centered: g(&["Centered", "Converge"]),
            dark: g(&["Dark"]),
            blind: g(&["Blind"]),
            cover: g(&["Cover"]),
            perspective_tilt,
            skew,
        }
    }

    /// PlayerOptions::GetReversePercentForColumn: 0 = upscroll, 1 = downscroll.
    pub fn get_reverse_percent_for_column(&self, col: usize, num_cols: usize) -> f32 {
        let (col, n) = (col as i32, num_cols as i32);
        let mut f = 0.0;
        f += self.reverse;
        if col >= n / 2 {
            f += self.split;
        }
        if col % 2 == 1 {
            f += self.alternate;
        }
        let first_cross = n / 4;
        let last_cross = n - 1 - first_cross;
        if col >= first_cross && col <= last_cross {
            f += self.cross;
        }
        if f > 2.0 {
            f %= 2.0;
        }
        if f > 1.0 {
            f = scale(f, 1.0, 2.0, 1.0, 0.0);
        }
        f
    }
}

/// One entry of PlayerState::m_CacheDisplayedBeat (scroll segments).
#[derive(Debug, Clone, Copy)]
pub struct DisplayedBeat {
    pub beat: f32,
    pub displayed_beat: f32,
    pub velocity: f32,
}

/// GetYOffset's extra outputs (boomerang).
#[derive(Debug, Clone, Copy)]
pub struct YOffset {
    pub y_offset: f32,
    pub peak_y_offset: f32,
    pub is_past_peak: bool,
}

pub struct ArrowEffects {
    pub opts: PlayerOptions,
    cols: usize,
    /// Style fXOffset per column, player units.
    x_offsets: Vec<f32>,
    /// PlayerState::m_NotefieldZoom (1 unless the screen shrinks the field).
    pub field_zoom: f32,
    /// SongOptions music rate (C-mods).
    pub music_rate: f32,
    /// PlayerState::m_fReadBPM, the max BPM M-mods divide by (default 60).
    pub read_bpm: f32,
    /// GAMESTATE->m_iStageSeed (RandomSpeed).
    pub stage_seed: u32,
    /// Preference NoGlow.
    pub no_glow: bool,
    /// m_bFreeze && m_bDelay: Expand stops advancing.
    pub stopped: bool,
    /// TimingData::GetDisplayedSpeedPercent at the current position (speed segments).
    pub speed_percent: f32,
    /// Scroll segments; empty = displayed beat equals beat.
    pub displayed_beats: Vec<DisplayedBeat>,

    // g_EffectData
    min_tornado_x: Vec<f32>,
    max_tornado_x: Vec<f32>,
    invert_distance: Vec<f32>,
    tipsy_result: Vec<f32>,
    tipsy_offset_result: Vec<f32>,
    beat_factor: f32,
    expand_seconds: f32,
    last_time: f32,

    // GAMESTATE position and RageTimer, set by update
    song_beat: f32,
    music_seconds: f32,
    time: f32,
}

impl ArrowEffects {
    /// `x_offsets`: the style's column fXOffset in player units (64 apart in 4K).
    /// `mini`: the Mini amount (0 = full size, 1 = half).
    pub fn new(mods: &Modifiers, columns: usize, x_offsets: &[f32], mini: f32) -> Self {
        let mut xs = x_offsets.to_vec();
        xs.resize(columns, 0.0);
        ArrowEffects {
            opts: PlayerOptions::from_modifiers(mods, mini),
            cols: columns,
            x_offsets: xs,
            field_zoom: 1.0,
            music_rate: 1.0,
            read_bpm: 60.0,
            stage_seed: 0,
            no_glow: false,
            stopped: false,
            speed_percent: 1.0,
            displayed_beats: Vec::new(),
            min_tornado_x: vec![0.0; columns],
            max_tornado_x: vec![0.0; columns],
            invert_distance: vec![0.0; columns],
            tipsy_result: vec![0.0; columns],
            tipsy_offset_result: vec![0.0; columns],
            beat_factor: 0.0,
            expand_seconds: 0.0,
            last_time: 0.0,
            song_beat: 0.0,
            music_seconds: 0.0,
            time: 0.0,
        }
    }

    /// Per frame. `song_beat` / `music_seconds`: m_fSongBeatVisible /
    /// m_fMusicSecondsVisible. `time_since_start`: a steady clock in seconds
    /// (RageTimer::GetTimeSinceStart) driving Drunk, Tipsy, Blink, Expand.
    pub fn update(&mut self, song_beat: f32, music_seconds: f32, time_since_start: f32) {
        self.song_beat = song_beat;
        self.music_seconds = music_seconds;
        self.time = time_since_start;
        let f_time = time_since_start;
        let n = self.cols as i32;
        let o = &self.opts;

        if !self.stopped {
            self.expand_seconds += f_time - self.last_time;
            self.expand_seconds %= PI * 2.0;
        }

        // Tornado
        if o.tornado != 0.0 {
            for col in 0..n {
                // narrower tornado on wide fields
                let wide_field = n > 4;
                let tornado_width = if wide_field { 2 } else { 3 };
                let start_col = (col - tornado_width).clamp(0, n - 1);
                let end_col = (col + tornado_width).clamp(0, n - 1);
                let c = col as usize;
                self.min_tornado_x[c] = f32::MAX;
                // FLT_MIN as in the original
                self.max_tornado_x[c] = f32::MIN_POSITIVE;
                for i in start_col..=end_col {
                    let x = self.x_offsets[i as usize] * self.field_zoom;
                    self.min_tornado_x[c] = self.min_tornado_x[c].min(x);
                    self.max_tornado_x[c] = self.max_tornado_x[c].max(x);
                }
            }
        }

        // Invert
        if o.invert != 0.0 {
            for col in 0..n {
                let num_cols = n;
                let num_sides = 1;
                let cols_per_side = num_cols / num_sides;
                let side_index = col / cols_per_side;
                let col_on_side = col % cols_per_side;
                let left_of_middle = (cols_per_side - 1) / 2;
                let right_of_middle = (cols_per_side + 1) / 2;
                let (first, last) = if col_on_side <= left_of_middle {
                    (0, left_of_middle)
                } else if col_on_side >= right_of_middle {
                    (right_of_middle, cols_per_side - 1)
                } else {
                    (col_on_side / 2, col_on_side / 2)
                };
                let new_on_side = if first == last { 0 } else { scale_i(col_on_side, first, last, last, first) };
                let new_col = side_index * cols_per_side + new_on_side;
                let old_px = self.x_offsets[col as usize];
                let new_px = self.x_offsets[new_col as usize];
                self.invert_distance[col as usize] = new_px - old_px;
            }
        }

        // Tipsy
        if o.tipsy != 0.0 {
            let time = time_since_start;
            let time_times_timer = time * TIPSY_TIMER_FREQUENCY;
            let arrow_times_mag = ARROW_SIZE * TIPSY_ARROW_MAGNITUDE;
            let time_times_offset_timer = time * TIPSY_OFFSET_TIMER_FREQUENCY;
            let arrow_times_offset_mag = ARROW_SIZE * TIPSY_OFFSET_ARROW_MAGNITUDE;
            for col in 0..self.cols {
                self.tipsy_result[col] =
                    fast_cos(time_times_timer + (col as f32 * TIPSY_COLUMN_FREQUENCY)) * arrow_times_mag;
                self.tipsy_offset_result[col] = fast_cos(
                    time_times_offset_timer + (col as f32 * TIPSY_OFFSET_COLUMN_FREQUENCY),
                ) * arrow_times_offset_mag;
            }
        } else {
            self.tipsy_result.iter_mut().for_each(|c| *c = 0.0);
        }

        // Beat
        if o.beat != 0.0 {
            let (accel_time, total_time) = (0.2f32, 0.5f32);
            let mut beat = song_beat + accel_time;
            let even_beat = (beat as i32 % 2) != 0;
            self.beat_factor = 0.0;
            'b: {
                if beat < 0.0 {
                    break 'b;
                }
                // -100.2 -> -0.2 -> 0.2
                beat -= beat.trunc();
                beat += 1.0;
                beat -= beat.trunc();
                if beat >= total_time {
                    break 'b;
                }
                if beat < accel_time {
                    self.beat_factor = scale(beat, 0.0, accel_time, 0.0, 1.0);
                    self.beat_factor *= self.beat_factor;
                } else {
                    self.beat_factor = scale(beat, accel_time, total_time, 1.0, 0.0);
                    self.beat_factor = 1.0 - (1.0 - self.beat_factor) * (1.0 - self.beat_factor);
                }
                if even_beat {
                    self.beat_factor *= -1.0;
                }
                self.beat_factor *= 20.0;
            }
        }
        self.last_time = f_time;
    }

    fn get_note_field_height(&self) -> f32 {
        SCREEN_HEIGHT + self.opts.perspective_tilt.abs() * 200.0
    }

    /// GetDisplayedBeat: binary search of the scroll-segment cache.
    pub fn get_displayed_beat(&self, beat: f32) -> f32 {
        let data = &self.displayed_beats;
        if data.is_empty() {
            return beat;
        }
        let max = data.len() as i32 - 1;
        let (mut l, mut r) = (0i32, max);
        while l <= r {
            let m = (l + r) / 2;
            let d = data[m as usize];
            if (m == 0 || d.beat <= beat) && (m == max || beat < data[m as usize + 1].beat) {
                return d.displayed_beat + d.velocity * (beat - d.beat);
            }
            if d.beat <= beat {
                l = m + 1;
            } else {
                r = m - 1;
            }
        }
        beat
    }

    /// GetYOffset: pixels the note at `note_beat` (time `note_seconds`) sits
    /// past the receptor, scroll speed and Boost/Brake/Wave/Boomerang/Expand
    /// applied. Positive = not yet reached. `absolute` skips RandomSpeed.
    pub fn get_y_offset_ex(&self, col: usize, note_beat: f32, note_seconds: f32, absolute: bool) -> YOffset {
        let o = &self.opts;
        let mut peak_y_offset = f32::MAX;
        let mut is_past_peak = true;
        let mut y_offset = 0.0f32;

        if o.time_spacing != 1.0 {
            y_offset = self.get_displayed_beat(note_beat) - self.get_displayed_beat(self.song_beat);
            y_offset *= self.speed_percent;
            y_offset *= 1.0 - o.time_spacing;
        }
        if o.time_spacing != 0.0 {
            let seconds_until_step = note_seconds - self.music_seconds;
            let bps = o.scroll_bpm / 60.0 / self.music_rate;
            let y_offset_time_spacing = seconds_until_step * bps;
            y_offset += y_offset_time_spacing * o.time_spacing;
        }
        y_offset *= ARROW_SPACING;

        let mut scroll_speed = o.scroll_speed;
        if o.max_scroll_bpm != 0.0 {
            scroll_speed = o.max_scroll_bpm / self.read_bpm;
        }

        // don't mess with the arrows after they've crossed 0
        if y_offset < 0.0 {
            return YOffset { y_offset: y_offset * scroll_speed, peak_y_offset, is_past_peak };
        }

        let mut y_adjust = 0.0f32;
        if o.boost != 0.0 {
            let effect_height = self.get_note_field_height();
            let new_y_offset = y_offset * 1.5 / ((y_offset + effect_height / 1.2) / effect_height);
            let accel_y_adjust =
                (o.boost * (new_y_offset - y_offset)).clamp(BOOST_MOD_MIN_CLAMP, BOOST_MOD_MAX_CLAMP);
            y_adjust += accel_y_adjust;
        }
        if o.brake != 0.0 {
            let effect_height = self.get_note_field_height();
            let s = scale(y_offset, 0.0, effect_height, 0.0, 1.0);
            let new_y_offset = y_offset * s;
            let brake_y_adjust =
                (o.brake * (new_y_offset - y_offset)).clamp(BRAKE_MOD_MIN_CLAMP, BRAKE_MOD_MAX_CLAMP);
            y_adjust += brake_y_adjust;
        }
        if o.wave != 0.0 {
            y_adjust += o.wave * WAVE_MOD_MAGNITUDE * fast_sin(y_offset / WAVE_MOD_HEIGHT);
        }
        y_offset += y_adjust;

        if o.boomerang != 0.0 {
            let peak_at = SCREEN_HEIGHT * BOOMERANG_PEAK_PERCENTAGE;
            peak_y_offset = (-1.0 * peak_at * peak_at / SCREEN_HEIGHT) + 1.5 * peak_at;
            is_past_peak = y_offset < peak_at;
            y_offset = (-1.0 * y_offset * y_offset / SCREEN_HEIGHT) + 1.5 * y_offset;
        }

        if o.random_speed > 0.0 && !absolute {
            let row = (note_beat * 48.0).round() as i32;
            let mut seed = self
                .stage_seed
                .wrapping_add((row << 8) as u32)
                .wrapping_add((col as u32).wrapping_mul(100));
            for _ in 0..3 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            }
            let random = seed as f32 / 4294967296.0;
            scroll_speed *= scale(random, 0.0, 1.0, 1.0, o.random_speed + 1.0);
        }

        if o.expand != 0.0 {
            let expand_multiplier = scale(
                fast_cos(self.expand_seconds * EXPAND_MULTIPLIER_FREQUENCY),
                EXPAND_MULTIPLIER_SCALE_FROM_LOW,
                EXPAND_MULTIPLIER_SCALE_FROM_HIGH,
                EXPAND_MULTIPLIER_SCALE_TO_LOW,
                EXPAND_MULTIPLIER_SCALE_TO_HIGH,
            );
            scroll_speed *= scale(
                o.expand,
                EXPAND_SPEED_SCALE_FROM_LOW,
                EXPAND_SPEED_SCALE_FROM_HIGH,
                EXPAND_SPEED_SCALE_TO_LOW,
                expand_multiplier,
            );
        }

        y_offset *= scroll_speed;
        peak_y_offset *= scroll_speed;
        YOffset { y_offset, peak_y_offset, is_past_peak }
    }

    /// `get_y_offset_ex(..).y_offset`, with RandomSpeed.
    pub fn get_y_offset(&self, col: usize, note_beat: f32, note_seconds: f32) -> f32 {
        self.get_y_offset_ex(col, note_beat, note_seconds, false).y_offset
    }

    /// Notefield-local y shift and scale for reverse: (shift, scale).
    /// `y_reverse_offset_pixels`: ReceptorArrowsYReverse - Standard (328 in Rebirth).
    fn arrow_get_reverse_shift_and_scale(&self, col: usize, y_reverse_offset_pixels: f32) -> (f32, f32) {
        // the reverse shift is scaled by the Mini zoom
        let mut zoom = 1.0 - self.opts.mini * 0.5;
        if zoom.abs() < 0.01 {
            zoom = 0.01;
        }
        let percent_reverse = self.get_reverse_percent_for_column(col);
        let mut shift = scale(
            percent_reverse,
            0.0,
            1.0,
            -y_reverse_offset_pixels / zoom / 2.0,
            y_reverse_offset_pixels / zoom / 2.0,
        );
        shift = scale(self.opts.centered, 0.0, 1.0, shift, 0.0);
        let s = scale(percent_reverse, 0.0, 1.0, 1.0, -1.0);
        (shift, s)
    }

    pub fn get_reverse_percent_for_column(&self, col: usize) -> f32 {
        self.opts.get_reverse_percent_for_column(col, self.cols)
    }

    /// GetYPos: notefield-local y (pixels, +down, 0 = notefield centre) for
    /// `y_offset`. With reverse: receptor at -y_reverse_offset/2/zoom
    /// upscroll, +... downscroll, 0 with Centered. Tipsy added.
    pub fn get_y_pos(&self, col: usize, y_offset: f32, y_reverse_offset_pixels: f32, with_reverse: bool) -> f32 {
        let mut f = y_offset;
        if with_reverse {
            let (shift, s) = self.arrow_get_reverse_shift_and_scale(col, y_reverse_offset_pixels);
            f *= s;
            f += shift;
        }
        f += self.opts.tipsy * self.tipsy_result.get(col).copied().unwrap_or(0.0);
        if QUANTIZE_ARROW_Y {
            f.floor()
        } else {
            f
        }
    }

    /// GetYOffsetFromYPos: inverse of `get_y_pos` (uses the Tipsy offset table, as the original).
    pub fn get_y_offset_from_y_pos(&self, col: usize, y_pos: f32, y_reverse_offset_pixels: f32) -> f32 {
        let mut f = y_pos;
        f += self.opts.tipsy * self.tipsy_offset_result.get(col).copied().unwrap_or(0.0);
        let (shift, s) = self.arrow_get_reverse_shift_and_scale(col, y_reverse_offset_pixels);
        f -= shift;
        if s != 0.0 {
            f /= s;
        }
        f
    }

    /// GetXPos: notefield-local x (pixels from the field centre), including
    /// the column's own fXOffset * field_zoom. Tornado, Drunk, Flip, Invert,
    /// Beat, Tiny.
    pub fn get_x_pos(&self, col: usize, y_offset: f32) -> f32 {
        let o = &self.opts;
        let xs = &self.x_offsets;
        let mut px = 0.0f32;

        if o.tornado != 0.0 {
            let real = xs[col] * self.field_zoom;
            let position_between = scale(
                real,
                self.min_tornado_x[col],
                self.max_tornado_x[col],
                TORNADO_POSITION_SCALE_TO_LOW,
                TORNADO_POSITION_SCALE_TO_HIGH,
            );
            let mut rads = position_between.acos();
            rads += y_offset * TORNADO_OFFSET_FREQUENCY / SCREEN_HEIGHT;
            let adjusted = scale(
                fast_cos(rads),
                TORNADO_OFFSET_SCALE_FROM_LOW,
                TORNADO_OFFSET_SCALE_FROM_HIGH,
                self.min_tornado_x[col],
                self.max_tornado_x[col],
            );
            px += (adjusted - real) * o.tornado;
        }
        if o.drunk != 0.0 {
            px += o.drunk
                * (fast_cos(
                    self.time
                        + col as f32 * DRUNK_COLUMN_FREQUENCY
                        + y_offset * DRUNK_OFFSET_FREQUENCY / SCREEN_HEIGHT,
                ) * ARROW_SIZE
                    * DRUNK_ARROW_MAGNITUDE);
        }
        if o.flip != 0.0 {
            let (first, last) = (0i32, self.cols as i32 - 1);
            let new_col = if last == first { col as i32 } else { scale_i(col as i32, first, last, last, first) };
            let old_px = xs[col] * self.field_zoom;
            let new_px = xs[new_col as usize] * self.field_zoom;
            px += (new_px - old_px) * o.flip;
        }
        if o.invert != 0.0 {
            px += self.invert_distance[col] * o.invert;
        }
        if o.beat != 0.0 {
            let shift = self.beat_factor * fast_sin(y_offset / BEAT_OFFSET_HEIGHT + PI / BEAT_PI_HEIGHT);
            px += o.beat * shift;
        }
        // XMode is dead in the original

        px += xs[col] * self.field_zoom;

        if o.tiny != 0.0 {
            // Tiny pulls tracks together, never apart
            let tiny_percent = TINY_PERCENT_BASE.powf(o.tiny).min(TINY_PERCENT_GATE);
            px *= tiny_percent;
        }
        px
    }

    /// `get_x_pos` minus the column's base offset: what the mods add, in the
    /// same units as fXOffset (Tiny's pull on the base included).
    pub fn get_x_shift(&self, col: usize, y_offset: f32) -> f32 {
        self.get_x_pos(col, y_offset) - self.x_offsets[col] * self.field_zoom
    }

    /// GetRotationX (Roll), degrees; 3D only.
    pub fn get_rotation_x(&self, y_offset: f32) -> f32 {
        if self.opts.roll != 0.0 {
            self.opts.roll * y_offset / 2.0
        } else {
            0.0
        }
    }

    /// GetRotationY (Twirl), degrees; 3D only.
    pub fn get_rotation_y(&self, y_offset: f32) -> f32 {
        if self.opts.twirl != 0.0 {
            self.opts.twirl * y_offset / 2.0
        } else {
            0.0
        }
    }

    /// GetRotationZ: note spin in degrees (Confusion + Dizzy), clockwise-positive as Actor rotationz.
    pub fn get_rotation_z(&self, note_beat: f32, is_hold_head: bool) -> f32 {
        let o = &self.opts;
        let mut rotation = 0.0;
        if o.confusion != 0.0 {
            rotation += self.receptor_get_rotation_z();
        }
        if o.dizzy != 0.0 && (DIZZY_HOLD_HEADS || !is_hold_head) {
            let mut dizzy = note_beat - self.song_beat;
            dizzy *= o.dizzy;
            dizzy %= 2.0 * PI;
            dizzy *= 180.0 / PI;
            rotation += dizzy;
        }
        rotation
    }

    /// ReceptorGetRotationZ (Confusion), degrees.
    pub fn receptor_get_rotation_z(&self) -> f32 {
        let mut rotation = 0.0;
        if self.opts.confusion != 0.0 {
            let mut conf = self.song_beat;
            conf *= self.opts.confusion;
            conf %= 2.0 * PI;
            conf *= -180.0 / PI;
            rotation += conf;
        }
        rotation
    }

    fn get_center_line(&self) -> f32 {
        // with Mini the centre line moves out (320 at full Mini)
        let zoom = 1.0 - self.opts.mini * 0.5;
        CENTER_LINE_Y / zoom
    }

    fn get_hidden_sudden(&self) -> f32 {
        self.opts.hidden * self.opts.sudden
    }

    // Lines are y_pos without reverse; hidden and sudden are pushed apart when both are on.
    pub fn get_hidden_end_line(&self) -> f32 {
        self.get_center_line()
            + FADE_DIST_Y * scale(self.get_hidden_sudden(), 0.0, 1.0, -1.0, -1.25)
            + self.get_center_line() * self.opts.hidden_offset
    }

    pub fn get_hidden_start_line(&self) -> f32 {
        self.get_center_line()
            + FADE_DIST_Y * scale(self.get_hidden_sudden(), 0.0, 1.0, 0.0, -0.25)
            + self.get_center_line() * self.opts.hidden_offset
    }

    pub fn get_sudden_end_line(&self) -> f32 {
        self.get_center_line()
            + FADE_DIST_Y * scale(self.get_hidden_sudden(), 0.0, 1.0, -0.0, 0.25)
            + self.get_center_line() * self.opts.sudden_offset
    }

    pub fn get_sudden_start_line(&self) -> f32 {
        self.get_center_line()
            + FADE_DIST_Y * scale(self.get_hidden_sudden(), 0.0, 1.0, 1.0, 1.25)
            + self.get_center_line() * self.opts.sudden_offset
    }

    /// ArrowGetPercentVisible: 0..1 from Hidden/Sudden/Stealth/Blink/RandomVanish.
    pub fn arrow_get_percent_visible(&self, y_pos_without_reverse: f32) -> f32 {
        let dist_from_center_line = y_pos_without_reverse - self.get_center_line();
        if y_pos_without_reverse < 0.0 && HIDDEN_SUDDEN_PAST_RECEPTOR {
            return 1.0;
        }
        let o = &self.opts;
        let mut visible_adjust = 0.0f32;
        if o.hidden != 0.0 {
            let a = scale(
                y_pos_without_reverse,
                self.get_hidden_start_line(),
                self.get_hidden_end_line(),
                0.0,
                -1.0,
            )
            .clamp(-1.0, 0.0);
            visible_adjust += o.hidden * a;
        }
        if o.sudden != 0.0 {
            let a = scale(
                y_pos_without_reverse,
                self.get_sudden_start_line(),
                self.get_sudden_end_line(),
                -1.0,
                0.0,
            )
            .clamp(-1.0, 0.0);
            visible_adjust += o.sudden * a;
        }
        if o.stealth != 0.0 {
            visible_adjust -= o.stealth;
        }
        if o.blink != 0.0 {
            let mut f = fast_sin(self.time * 10.0);
            f = quantize(f, BLINK_MOD_FREQUENCY);
            visible_adjust += scale(f, 0.0, 1.0, -1.0, 0.0);
        }
        if o.random_vanish != 0.0 {
            let real_fade_dist = 80.0;
            visible_adjust += scale(dist_from_center_line.abs(), real_fade_dist, 2.0 * real_fade_dist, -1.0, 0.0)
                * o.random_vanish;
        }
        (1.0 + visible_adjust).clamp(0.0, 1.0)
    }

    /// GetAlpha: note alpha 0..1. `percent_fade_to_fail`: None = -1.
    /// `draw_distance_before_targets`: pixels (see `draw_distances`);
    /// `fade_in_percent_of_draw_far`: FADE_BEFORE_TARGETS_PERCENT.
    pub fn get_alpha(
        &self,
        col: usize,
        y_offset: f32,
        percent_fade_to_fail: Option<f32>,
        y_reverse_offset_pixels: f32,
        draw_distance_before_targets: f32,
        fade_in_percent_of_draw_far: f32,
    ) -> f32 {
        let y_pos_without_reverse = self.get_y_pos(col, y_offset, y_reverse_offset_pixels, false);
        let mut percent_visible = self.arrow_get_percent_visible(y_pos_without_reverse);
        if let Some(p) = percent_fade_to_fail {
            percent_visible = 1.0 - p;
        }
        let full_alpha_y = draw_distance_before_targets * (1.0 - fade_in_percent_of_draw_far);
        if y_pos_without_reverse > full_alpha_y {
            return scale(y_pos_without_reverse, full_alpha_y, draw_distance_before_targets, 1.0, 0.0);
        }
        percent_visible
    }

    /// GetGlow: white glow alpha 0..1.3, strongest when half visible.
    pub fn get_glow(
        &self,
        col: usize,
        y_offset: f32,
        percent_fade_to_fail: Option<f32>,
        y_reverse_offset_pixels: f32,
        _draw_distance_before_targets: f32,
        _fade_in_percent_of_draw_far: f32,
    ) -> f32 {
        let y_pos_without_reverse = self.get_y_pos(col, y_offset, y_reverse_offset_pixels, false);
        let mut percent_visible = self.arrow_get_percent_visible(y_pos_without_reverse);
        if let Some(p) = percent_fade_to_fail {
            percent_visible = 1.0 - p;
        }
        let dist_from_half = (percent_visible - 0.5).abs();
        if !self.no_glow {
            return scale(dist_from_half, 0.0, 0.5, 1.3, 0.0);
        }
        0.0
    }

    /// GetBrightness: 1 until the note's beat, fading to 0 one beat after.
    pub fn get_brightness(&self, note_beat: f32) -> f32 {
        let beats_until_step = note_beat - self.song_beat;
        scale(beats_until_step, 0.0, -1.0, 1.0, 0.0).clamp(0.0, 1.0)
    }

    /// GetZPos (Bumpy), pixels toward the camera; 3D only.
    pub fn get_z_pos(&self, _col: usize, y_offset: f32) -> f32 {
        let mut z = 0.0;
        if self.opts.bumpy != 0.0 {
            z += self.opts.bumpy * 40.0 * fast_sin(y_offset / 16.0);
        }
        z
    }

    pub fn need_z_buffer(&self) -> bool {
        self.opts.bumpy != 0.0 || self.opts.twirl != 0.0
    }

    /// GetZoom: per-note zoom (field_zoom * Tiny). Mini is not here: it zooms
    /// the whole notefield (see `notefield_positioner`).
    pub fn get_zoom(&self) -> f32 {
        let mut zoom = 1.0f32;
        zoom *= self.field_zoom;
        let mut tiny_percent = self.opts.tiny;
        if tiny_percent != 0.0 {
            tiny_percent = 0.5f32.powf(tiny_percent);
            zoom *= tiny_percent;
        }
        zoom
    }

    /// Player::PlayerNoteFieldPositioner: (zoom, y shift, rotation x degrees)
    /// the notefield gets from Mini and perspective tilt, scaled about the
    /// notefield centre. Reverse = column 0 reverse percent > 0.5. The y
    /// shift is in player units.
    pub fn notefield_positioner(&self) -> (f32, f32, f32) {
        let tilt = self.opts.perspective_tilt;
        let reverse_mult = if self.get_reverse_percent_for_column(0) > 0.5 { -1.0 } else { 1.0 };
        let tilt_degrees = scale(tilt, -1.0, 1.0, 30.0, -30.0) * reverse_mult;
        let mut zoom = scale(self.opts.mini, 0.0, 1.0, 1.0, 0.5);
        let y_offset;
        if tilt > 0.0 {
            zoom *= scale(tilt, 0.0, 1.0, 1.0, 0.9);
            y_offset = scale(tilt, 0.0, 1.0, 0.0, -45.0) * reverse_mult;
        } else {
            zoom *= scale(tilt, 0.0, -1.0, 1.0, 0.9);
            y_offset = scale(tilt, 0.0, -1.0, 0.0, -20.0) * reverse_mult;
        }
        (zoom, y_offset, tilt_degrees)
    }

    /// NoteField::FieldRenderArgs: (pixels after targets, pixels before
    /// targets) in y_offset units, from the [Player] metrics.
    pub fn draw_distances(&self, after_px: f32, before_px: f32) -> (f32, f32) {
        let o = &self.opts;
        // draw earlier with Centered + Boomerang so notes don't pop in
        let centered_times_boomerang = o.centered * o.boomerang;
        let mut after = after_px + scale(centered_times_boomerang, 0.0, 1.0, 0.0, -SCREEN_HEIGHT / 2.0) as i32 as f32;
        let mut before = before_px;
        let mut draw_scale = 1.0;
        draw_scale *= 1.0 + 0.5 * o.perspective_tilt.abs();
        draw_scale *= 1.0 + o.mini.abs();
        after *= draw_scale;
        before *= draw_scale;
        (after, before)
    }

    /// Judgment/combo zoom (Player::UpdateVisibleParts).
    pub fn judgment_zoom(&self) -> f32 {
        0.5f32.powf(self.opts.mini + self.opts.tiny).min(1.0)
    }

    /// ReceptorArrowRow base alpha (Dark). `fade_to_fail`: None = -1.
    pub fn receptor_alpha(&self, fade_to_fail: Option<f32>) -> f32 {
        let mut a = 1.0 - self.opts.dark;
        if let Some(f) = fade_to_fail {
            a *= 1.0 - f;
        }
        a.clamp(0.0, 1.0)
    }

    /// Blind: judgments (tap and hold) and combo are not drawn.
    pub fn blind(&self) -> bool {
        self.opts.blind > 0.0
    }

    /// Cover: background brightness multiplier (Background: 1 - Cover).
    pub fn cover_brightness(&self) -> f32 {
        1.0 - self.opts.cover
    }

    pub fn song_beat(&self) -> f32 {
        self.song_beat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XS4: [f32; 4] = [-96.0, -32.0, 32.0, 96.0];

    fn ae(s: &str) -> ArrowEffects {
        let m = Modifiers::parse(s, &[]);
        let mut a = ArrowEffects::new(&m, 4, &XS4, 0.0);
        a.update(10.0, 5.0, 1.0);
        a
    }

    #[test]
    fn xmod_y_offset() {
        let a = ae("2x");
        assert!((a.get_y_offset(0, 12.0, 0.0) - 2.0 * 64.0 * 2.0).abs() < 1e-3);
        assert!((a.get_y_offset(0, 9.0, 0.0) + 64.0 * 2.0).abs() < 1e-3);
        let a = ae("C120");
        // 1 s ahead at 120 BPM = 2 beats
        assert!((a.get_y_offset(0, 0.0, 6.0) - 128.0).abs() < 1e-3);
    }

    #[test]
    fn reverse_percent() {
        let a = ae("1x, Reverse");
        assert!((0..4).all(|c| a.get_reverse_percent_for_column(c) == 1.0));
        let a = ae("1x, Split");
        let r: Vec<f32> = (0..4).map(|c| a.get_reverse_percent_for_column(c)).collect();
        assert_eq!(r, vec![0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn receptor_y_pos() {
        let a = ae("1x");
        assert!((a.get_y_pos(0, 0.0, Y_REVERSE_OFFSET_PIXELS, true) + 164.0).abs() < 1e-3);
        let a = ae("1x, Reverse");
        assert!((a.get_y_pos(0, 0.0, Y_REVERSE_OFFSET_PIXELS, true) - 164.0).abs() < 1e-3);
        assert!((a.get_y_pos(0, 64.0, Y_REVERSE_OFFSET_PIXELS, true) - 100.0).abs() < 1e-3);
        assert!((a.get_x_pos(2, 0.0) - 32.0).abs() < 1e-3);
    }
}
