//! The VU meters of ORB-TKR (task-225): a dB scale over the mixer channels' meter bytes, the
//! display ballistics (PEAK and AVG) and the peak hold.
//!
//! The meter byte of a mixer channel (`ChannelState::meter`, the mixer update
//! `sub_10012C14`) is `T[level] * peak` as an integer 0..=127, so a linear amplitude with 0x7F
//! as full scale (a peak above 1.0 saturates it). The panel maps it linearly onto ten segments
//! (`link::meter_state`, untouched), which puts a mix that peaks at -18 to -10 dB in the first
//! two or three segments. The tracker maps it in decibels instead:
//!
//! | segment | 1   | 2   | 3   | 4   | 5   | 6  | 7  | 8  | 9  | 10 |
//! |---------|-----|-----|-----|-----|-----|----|----|----|----|----|
//! | from dB | -36 | -30 | -24 | -18 | -12 | -9 | -6 | -3 | -1 | 0  |
//!
//! ([`THRESHOLDS_DB`]; 0x7F is 0 dB, the clip). Green up to segment 5, yellow from -9 dB (6),
//! orange from -3 dB (8), red at the clip (10) ([`YELLOW_FROM`], [`ORANGE_FROM`],
//! [`RED_FROM`]). The byte's resolution (1/127, -42 dB for 1) is enough for the -36 dB floor, so
//! the player's byte is used as it is, with nothing new on the audio thread.
//!
//! What is shown ([`VuState`], one per mixer channel, advanced once a frame with the frame's
//! time, so the result does not depend on the frame rate):
//! - PEAK: the level rises at once and falls at [`FALL_DB_PER_S`] (20 dB per second).
//! - AVG: the level, in amplitude, follows the meter with a one-pole average of [`AVG_TAU_S`] (300
//!   ms) both rising and falling, and is shown on the same dB scale. The meter byte is already a
//!   decaying peak, so this is an average of the channel's meter, not a true RMS of the signal.
//! - Both keep a peak-hold mark at the highest level shown: it stays [`HOLD_S`] (1 s), then falls
//!   at the same rate, never below the level. The drum channels' LEDs have no hold: they light on a
//!   hit only, so a held light would show a hit that is not playing.
//! - A machine that is off, a mixer channel muted or at level 0, and a stopped player show nothing:
//!   the state of that channel is cleared at once.
//!
//! The mode is the setting `tracker_vu_mode` (`peak` or `avg`; a missing or bad value gives
//! `peak`).

use serde::Serialize;

/// The dB level each segment lights from, segment 1 first (the last is the clip).
pub const THRESHOLDS_DB: [f32; 10] = [
    -36.0, -30.0, -24.0, -18.0, -12.0, -9.0, -6.0, -3.0, -1.0, 0.0,
];
/// The first segment drawn yellow (-9 dB).
pub const YELLOW_FROM: u8 = 6;
/// The first segment drawn orange (-3 dB).
pub const ORANGE_FROM: u8 = 8;
/// The first segment drawn red: the clip (0 dB).
pub const RED_FROM: u8 = 10;
/// The level of silence, in dB: what a zero byte is, and the bottom of every state.
pub const FLOOR_DB: f32 = -60.0;
/// How fast the shown level and the hold mark fall, in dB per second.
pub const FALL_DB_PER_S: f32 = 20.0;
/// How long the hold mark stays at the highest level, in seconds.
pub const HOLD_S: f32 = 1.0;
/// The time constant of AVG, in seconds.
pub const AVG_TAU_S: f32 = 0.3;
/// A level this close under a threshold lights its segment: an average only comes to 0 dB
/// asymptotically, and the byte 126 (-0.07 dB) is not the clip.
const SEGMENT_SLACK_DB: f32 = 0.05;
/// A gap between two frames longer than this clears the state (the window was closed).
const MAX_GAP_S: f64 = 1.0;

/// The ballistics of the tracker's meters (the setting `tracker_vu_mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VuMode {
    /// Rises at once, falls at 20 dB per second.
    #[default]
    Peak,
    /// A 300 ms average of the meter, on the same dB scale.
    Avg,
}

impl VuMode {
    /// The name in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            VuMode::Peak => "peak",
            VuMode::Avg => "avg",
        }
    }

    /// The mode a settings value names: `None` for anything but `peak` and `avg`.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "peak" => Some(VuMode::Peak),
            "avg" => Some(VuMode::Avg),
            _ => None,
        }
    }
}

/// The level of a linear amplitude (1.0 full scale) in dB, held at [`FLOOR_DB`].
pub fn amp_db(amp: f32) -> f32 {
    if amp <= 0.0 {
        FLOOR_DB
    } else {
        (20.0 * amp.log10()).max(FLOOR_DB)
    }
}

/// The level of a meter byte in dB: 127 is 0 dB, 0 is [`FLOOR_DB`].
pub fn byte_db(byte: u8) -> f32 {
    amp_db(byte.min(127) as f32 / 127.0)
}

/// The segments (0..=10) lit by a level in dB.
pub fn segments(db: f32) -> u8 {
    THRESHOLDS_DB
        .iter()
        .filter(|&&t| db + SEGMENT_SLACK_DB >= t)
        .count() as u8
}

/// What the four mixer channels show.
#[derive(Clone, Debug, PartialEq)]
pub struct VuState {
    /// The shown level in dB.
    shown: [f32; 4],
    /// The average in amplitude (AVG).
    avg: [f32; 4],
    /// The hold mark in dB.
    hold: [f32; 4],
    /// Seconds since the level last reached the hold mark.
    age: [f32; 4],
    /// The time of the last update.
    last: Option<f64>,
}

impl Default for VuState {
    fn default() -> Self {
        Self {
            shown: [FLOOR_DB; 4],
            avg: [0.0; 4],
            hold: [FLOOR_DB; 4],
            age: [0.0; 4],
            last: None,
        }
    }
}

impl VuState {
    fn clear_channel(&mut self, c: usize) {
        self.shown[c] = FLOOR_DB;
        self.avg[c] = 0.0;
        self.hold[c] = FLOOR_DB;
        self.age[c] = 0.0;
    }

    /// Clears every meter and hold (stop).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Advances to the time `now` (seconds, any origin) with the channels' meter `bytes`.
    /// A channel in `silent` shows nothing, and so does everything while not `playing`.
    pub fn update(
        &mut self,
        now: f64,
        mode: VuMode,
        bytes: [u8; 4],
        silent: [bool; 4],
        playing: bool,
    ) {
        if !playing {
            self.clear();
            return;
        }
        let mut dt = self.last.map_or(0.0, |l| now - l);
        if !(0.0..=MAX_GAP_S).contains(&dt) {
            self.clear();
            dt = 0.0;
        }
        self.last = Some(now);
        let dt = dt as f32;
        for c in 0..4 {
            if silent[c] {
                self.clear_channel(c);
                continue;
            }
            let byte = bytes[c].min(127);
            self.shown[c] = match mode {
                VuMode::Peak => {
                    let target = byte_db(byte);
                    if target >= self.shown[c] {
                        target
                    } else {
                        (self.shown[c] - FALL_DB_PER_S * dt).max(target)
                    }
                }
                VuMode::Avg => {
                    let k = 1.0 - (-dt / AVG_TAU_S).exp();
                    self.avg[c] += (byte as f32 / 127.0 - self.avg[c]) * k;
                    amp_db(self.avg[c])
                }
            };
            if self.shown[c] >= self.hold[c] {
                self.hold[c] = self.shown[c];
                self.age[c] = 0.0;
            } else {
                self.age[c] += dt;
                let falling = (self.age[c] - HOLD_S).clamp(0.0, dt);
                self.hold[c] = (self.hold[c] - FALL_DB_PER_S * falling).max(self.shown[c]);
            }
        }
    }

    /// The lit segments (0..=10) of each channel.
    pub fn levels(&self) -> [u8; 4] {
        self.shown.map(segments)
    }

    /// The segment (1..=10, 0: none) of each channel's hold mark.
    pub fn holds(&self) -> [u8; 4] {
        self.hold.map(segments)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAY: bool = true;
    const AUDIBLE: [bool; 4] = [false; 4];

    /// Runs `seconds` of frames of `dt` with the same bytes, from `now`; returns the new time.
    fn run(s: &mut VuState, mode: VuMode, now: f64, seconds: f64, dt: f64, bytes: [u8; 4]) -> f64 {
        let n = (seconds / dt).round() as usize;
        let mut t = now;
        for _ in 0..n {
            t += dt;
            s.update(t, mode, bytes, AUDIBLE, PLAY);
        }
        t
    }

    #[test]
    fn the_segments_follow_the_thresholds() {
        assert_eq!(segments(-60.0), 0);
        assert_eq!(segments(-36.1), 0);
        for (i, &t) in THRESHOLDS_DB.iter().enumerate() {
            assert_eq!(segments(t), i as u8 + 1, "at {t} dB");
            assert_eq!(segments(t - 0.1), i as u8, "just under {t} dB");
        }
        assert_eq!(segments(12.0), 10);
        // a channel at -12 dB lights at least five segments
        assert!(segments(-12.0) >= 5);
        // the byte's scale: 127 is 0 dB, 0 is silence
        assert_eq!(segments(byte_db(127)), 10);
        assert_eq!(segments(byte_db(126)), 9);
        assert_eq!(segments(byte_db(32)), 5);
        assert_eq!(segments(byte_db(0)), 0);
        assert_eq!(segments(byte_db(3)), 1);
        // the colors start where the table says
        assert_eq!(THRESHOLDS_DB[YELLOW_FROM as usize - 1], -9.0);
        assert_eq!(THRESHOLDS_DB[ORANGE_FROM as usize - 1], -3.0);
        assert_eq!(THRESHOLDS_DB[RED_FROM as usize - 1], 0.0);
    }

    #[test]
    fn peak_rises_at_once_and_falls_at_20_db_a_second_at_any_frame_rate() {
        for dt in [1.0 / 120.0, 1.0 / 60.0, 1.0 / 15.0] {
            let mut s = VuState::default();
            s.update(0.0, VuMode::Peak, [127, 0, 0, 0], AUDIBLE, PLAY);
            assert_eq!(s.levels(), [10, 0, 0, 0], "rises at once");
            // 0 dB falls to -36 dB in 1.8 s
            let t = run(&mut s, VuMode::Peak, 0.0, 1.7, dt, [0; 4]);
            assert_eq!(s.levels()[0], 1, "dt {dt}: still lit at 1.7 s");
            run(&mut s, VuMode::Peak, t, 0.2, dt, [0; 4]);
            assert_eq!(s.levels()[0], 0, "dt {dt}: dark at 1.9 s");
            // and rises at once again
            s.update(5.0 + dt, VuMode::Peak, [0, 32, 0, 0], AUDIBLE, PLAY);
            assert_eq!(s.levels()[1], 5);
        }
    }

    #[test]
    fn the_hold_stays_a_second_then_falls() {
        let mut s = VuState::default();
        s.update(0.0, VuMode::Peak, [127, 0, 0, 0], AUDIBLE, PLAY);
        assert_eq!(s.holds()[0], 10);
        // the level falls away; the mark stays 1 s at the top
        let t = run(&mut s, VuMode::Peak, 0.0, 0.95, 0.05, [0; 4]);
        assert!(s.levels()[0] < 10);
        assert_eq!(s.holds()[0], 10, "held at 0.95 s");
        // then it falls at 20 dB/s: -36 dB (segment 1) at 1 s + 1.8 s
        let t = run(&mut s, VuMode::Peak, t, 0.65, 0.05, [0; 4]);
        assert!((1..10).contains(&s.holds()[0]), "falling at 1.6 s");
        let t = run(&mut s, VuMode::Peak, t, 1.15, 0.05, [0; 4]);
        assert_eq!(s.holds()[0], 1, "2.75 s");
        run(&mut s, VuMode::Peak, t, 0.2, 0.05, [0; 4]);
        assert_eq!(s.holds()[0], 0, "gone at 2.95 s");
        // a new peak takes the mark at once
        s.update(10.0, VuMode::Peak, [64, 0, 0, 0], AUDIBLE, PLAY);
        assert_eq!(s.holds()[0], segments(byte_db(64)));
    }

    #[test]
    fn avg_follows_with_300_ms_both_ways_at_any_frame_rate() {
        let mut ends = Vec::new();
        for dt in [1.0 / 100.0, 1.0 / 50.0, 1.0 / 20.0] {
            let mut s = VuState::default();
            s.update(0.0, VuMode::Avg, [127, 0, 0, 0], AUDIBLE, PLAY);
            assert_eq!(s.levels()[0], 0, "it does not rise at once");
            // one time constant: 63 % of full scale = -4 dB (segment 7)
            let t = run(&mut s, VuMode::Avg, 0.0, 0.3, dt, [127, 0, 0, 0]);
            assert_eq!(s.levels()[0], 7, "dt {dt}");
            let t = run(&mut s, VuMode::Avg, t, 2.2, dt, [127, 0, 0, 0]);
            assert_eq!(s.levels()[0], 10, "dt {dt}: 2.5 s");
            // the fall: 0 dB to -36 dB takes ln(63) * 0.3 = 1.24 s
            let t = run(&mut s, VuMode::Avg, t, 1.1, dt, [0; 4]);
            assert_eq!(s.levels()[0], 1, "dt {dt}: falling");
            run(&mut s, VuMode::Avg, t, 0.2, dt, [0; 4]);
            assert_eq!(s.levels()[0], 0, "dt {dt}: dark");
            ends.push(s.avg[0]);
        }
        // the same average whatever the frame rate
        assert!((ends[0] - ends[1]).abs() < 1e-5 && (ends[1] - ends[2]).abs() < 1e-5);
        // the hold is kept in AVG too
        let mut s = VuState::default();
        s.update(0.0, VuMode::Avg, [127; 4], AUDIBLE, PLAY);
        let t = run(&mut s, VuMode::Avg, 0.0, 1.0, 0.05, [127; 4]);
        let top = s.holds()[0];
        assert!(top >= 9);
        run(&mut s, VuMode::Avg, t, 0.5, 0.05, [0; 4]);
        assert_eq!(s.holds()[0], top, "held 0.5 s after the level fell");
    }

    #[test]
    fn stop_a_silent_channel_and_a_gap_clear_the_meters_and_the_holds() {
        for mode in [VuMode::Peak, VuMode::Avg] {
            let mut s = VuState::default();
            let t = run(&mut s, mode, 0.0, 1.0, 0.05, [127; 4]);
            assert!(s.levels().iter().all(|&l| l > 0) && s.holds().iter().all(|&h| h > 0));
            // channel 3 (the 909) is off: its meter and hold go at once, the others stay
            s.update(t + 0.05, mode, [127; 4], [false, false, false, true], PLAY);
            assert_eq!(s.levels()[3], 0);
            assert_eq!(s.holds()[3], 0);
            assert!(s.levels()[0] > 0 && s.holds()[0] > 0);
            // stop
            s.update(t + 0.1, mode, [127; 4], AUDIBLE, false);
            assert_eq!(s.levels(), [0; 4]);
            assert_eq!(s.holds(), [0; 4]);
            assert_eq!(s, VuState::default());
            // a gap over a second (the window was closed) starts again
            let t = run(&mut s, mode, 10.0, 1.0, 0.05, [127; 4]);
            s.update(t + 5.0, mode, [0; 4], AUDIBLE, PLAY);
            assert_eq!(s.levels(), [0; 4]);
            assert_eq!(s.holds(), [0; 4]);
        }
    }

    #[test]
    fn the_mode_names_round_trip_and_anything_else_is_none() {
        for m in [VuMode::Peak, VuMode::Avg] {
            assert_eq!(VuMode::parse(m.name()), Some(m));
        }
        assert_eq!(VuMode::parse("PEAK"), None);
        assert_eq!(VuMode::parse(""), None);
        assert_eq!(VuMode::default(), VuMode::Peak);
    }
}
