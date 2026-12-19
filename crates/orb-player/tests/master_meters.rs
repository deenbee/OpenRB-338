//! Task-211: ReBirth's master meters ([`Snapshot::master_meters`]) show what is heard. In bypass
//! they are the engine's own, byte for byte; with the Master Rack active they measure the rack's
//! output by the engine's meter rule and timing ([`MasterMeters`]). The preview sound goes
//! after the rack and its meters (task-214).

mod common;

use common::{manifest, samples, send, song, tables};
use orb_engine::frame::{MasterMeters, MeterClock};
use orb_engine::master_rack::MasterRackSettings;
use orb_engine::master_rack::params::ParamId;
use orb_engine::samples::STARTUP_ID;
use orb_player::{Audio, CALL_FRAMES, Command, Player, mix_preview};

/// The units with an ON switch, by the prefix of its key (SUB CLEAN is ORB-EQ1's, task-235).
const UNITS: [&str; 10] = [
    "eq.sub_clean",
    "eq",
    "stereo",
    "vinyl",
    "bitcrush",
    "rotary",
    "saturation",
    "compressor",
    "classcomp",
    "limiter",
];

/// The rack on with every unit off and the input trim at `trim_db`: a gain and nothing else.
fn rack_trim(trim_db: f32) -> MasterRackSettings {
    let mut s = MasterRackSettings {
        active: true,
        input_trim_db: trim_db,
        ..MasterRackSettings::default()
    };
    for unit in UNITS {
        let key = format!("{unit}.enabled");
        ParamId::from_key(&key).unwrap().param().set(&mut s, 0.0);
    }
    s
}

/// The corpus song `full_mix`, playing.
fn playing() -> (Player, Audio) {
    let s = samples();
    let (mut p, a) = Player::new(tables(), Some(s.clone()));
    assert!(
        p.load(&song(&manifest()["diag"]["full_mix"]), Some(s))
            .is_ok()
    );
    send(&mut p, Command::Play);
    (p, a)
}

/// One call: the snapshot's master meters, the engine's, the output's frames as f32 (`x /
/// 32768`) and the engine's meter clock before and after it.
struct Call {
    shown: [u8; 2],
    engine: [u8; 2],
    l: Vec<f32>,
    r: Vec<f32>,
    before: MeterClock,
    after: MeterClock,
}

fn call(p: &mut Player, a: &mut Audio) -> Call {
    let before = a.current().meter_clock();
    let mut out = vec![0i16; 2 * CALL_FRAMES];
    a.render_i16(&mut out);
    let after = a.current().meter_clock();
    let f = |c: usize| {
        out.iter()
            .skip(c)
            .step_by(2)
            .map(|&x| x as f32 / 32768.0)
            .collect()
    };
    Call {
        shown: p.snapshot().master_meters,
        engine: a.current().frame.state.master_meter,
        l: f(0),
        r: f(1),
        before,
        after,
    }
}

fn close(a: [u8; 2], b: [u8; 2]) -> bool {
    a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 1)
}

/// AC #2: with the rack in bypass the snapshot shows the engine's master meters exactly.
#[test]
fn in_bypass_the_master_meters_are_the_engines() {
    let (mut p, mut a) = playing();
    let mut lit = false;
    for i in 0..60 {
        let c = call(&mut p, &mut a);
        assert_eq!(c.shown, c.engine, "call {i}");
        lit |= c.engine[0] > 0;
    }
    assert!(lit, "the song moves the meters");
}

/// AC #1: with the rack active and a +6 dB input trim, the master meters follow the rack's
/// output (the engine's rule over what is heard), about twice the engine's.
#[test]
fn with_the_rack_active_the_master_meters_follow_its_output() {
    let (mut p, mut a) = playing();
    for _ in 0..4 {
        call(&mut p, &mut a);
    }
    assert!(p.set_master_rack(rack_trim(6.0)).is_ok());
    // the meters over the heard int16 output, from the engine's peaks at the switch (the
    // rack's f32 output, which the player measures, rounds to it: within one step)
    let mut heard = MasterMeters::of(&a.current().frame.state);
    let (mut louder, mut calls) = (0, 0);
    for i in 0..80 {
        let c = call(&mut p, &mut a);
        heard.follow(c.before, c.after, false, &c.l, &c.r);
        assert!(
            close(c.shown, heard.meter),
            "call {i}: {:?} {:?}",
            c.shown,
            heard.meter
        );
        if c.engine[0] >= 8 && c.engine[0] < 60 {
            calls += 1;
            // +6 dB: twice the engine's level, give or take the truncation and the decay
            if c.shown[0] as u32 * 10 >= c.engine[0] as u32 * 17 {
                louder += 1;
            }
        }
    }
    assert!(calls >= 20, "{calls} calls in the meters' middle range");
    assert!(
        louder * 10 >= calls * 9,
        "{louder} of {calls} calls about twice the engine's"
    );
}

/// Switching the rack on and off mid-song: with a rack that changes nothing the meters go on
/// across both switches as the engine's, within the rounding of the rack's int16 input.
#[test]
fn switching_the_rack_shows_no_jump() {
    let (mut p, mut a) = playing();
    for i in 0..90 {
        if i == 30 {
            assert!(p.set_master_rack(rack_trim(0.0)).is_ok());
        }
        if i == 60 {
            assert!(p.set_master_rack(MasterRackSettings::default()).is_ok());
        }
        let c = call(&mut p, &mut a);
        assert!(
            close(c.shown, c.engine),
            "call {i}: {:?} {:?}",
            c.shown,
            c.engine
        );
        if i >= 60 {
            assert_eq!(c.shown, c.engine, "call {i}: bypass again");
        }
    }
}

/// Task-214: the preview sound is mixed after the Master Rack and after its master meters, as
/// the original mixes it after the song: with the rack active (+6 dB) a playing startup sound
/// moves neither the master meters nor the rack's processing, and is heard as the plain
/// preview over the rack's output.
#[test]
fn the_preview_goes_after_the_rack_and_its_meters() {
    let s = samples();
    let audio = s.get(STARTUP_ID).audio().to_vec();
    let calls = audio.len().div_ceil(CALL_FRAMES) + 3;
    let run = |with_preview: bool| {
        let (mut p, mut a) = playing();
        assert!(p.set_master_rack(rack_trim(6.0)).is_ok());
        for _ in 0..4 {
            call(&mut p, &mut a);
        }
        if with_preview {
            assert!(p.startup_sound(&s).is_ok());
        }
        let mut out = Vec::new();
        let mut meters = Vec::new();
        for _ in 0..calls {
            let mut buf = vec![0i16; 2 * CALL_FRAMES];
            a.render_i16(&mut buf);
            out.extend(buf);
            meters.push(p.snapshot().master_meters);
        }
        assert_eq!(a.preview_position(), None);
        (out, meters)
    };
    let (base, base_meters) = run(false);
    let (got, got_meters) = run(true);
    assert_eq!(got_meters, base_meters, "the preview moves no master meter");
    assert!(base_meters.iter().any(|m| m[0] > 0));
    // the heard output: the rack's, with the preview mixed in call by call
    let mut want = base.clone();
    let mut pos = 0;
    for c in want.chunks_mut(2 * CALL_FRAMES) {
        pos = mix_preview(c, &audio, pos);
    }
    assert_eq!(pos, audio.len());
    assert_eq!(got, want);
    assert_ne!(got, base);
}
