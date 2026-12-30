//! What `orb_module!` makes, through `test::Host` and through the functions orb calls. As
//! WebAssembly it is tested by `crates/orb-modules/tests/sdk.rs`.

#![forbid(unsafe_code)]

use orb_module_sdk::abi::Instance;
use orb_module_sdk::prelude::*;
use orb_module_sdk::test::{Host, write_wav};

/// Main input times `loop` to the main output, the side input to the copy.
pub struct Ports {
    calls: f64,
    all: bool,
    changes: Vec<[bool; 3]>,
}

impl Module for Ports {
    fn new(cx: &Init) -> Result<Self, Error> {
        if cx.sample_rate != 44_100.0 {
            return Err(Error::with_code(-123, format!("not {} Hz", cx.sample_rate)));
        }
        Ok(Ports {
            calls: 0.0,
            all: false,
            changes: Vec::new(),
        })
    }

    fn reset(&mut self) {
        self.calls = 0.0;
        self.all = true;
    }

    fn controls(&mut self, c: &Controls, changed: Changed) {
        let marks = [changed.r#loop(), changed.any(), changed.mode()];
        // after a reset orb marks them all
        assert!(!self.all || marks == [true; 3]);
        self.all = false;
        self.changes.push(marks);
        assert!(c.mode < 3);
    }

    fn process(&mut self, io: &mut Io) -> Result<(), Error> {
        self.calls += 1.0;
        io.meters.calls = self.calls;
        io.meters.r#type = f64::from(u8::from(io.controls.any));
        if io.controls.mode == 2 {
            return Err(Error::new("mode THREE is not written yet"));
        }
        let gain = io.controls.r#loop;
        let ([left, right], side) = (io.input::<0>(), io.input::<1>());
        assert_eq!(io.frames(), left.len());
        let [main, copy] = io.outputs();
        for i in 0..left.len() {
            main[0][i] = left[i] * gain;
            main[1][i] = right[i] * gain;
            copy[0][i] = side[0][i];
        }
        Ok(())
    }
}

orb_module!(Ports, "tests/ports.toml",);

#[test]
fn ports_controls_and_meters() {
    let mut host = Host::<Ports>::new().unwrap();
    let ramp: Vec<[f64; 2]> = (0..70).map(|i| [f64::from(i), -f64::from(i)]).collect();
    let side = [[7.0, 7.0]; 40];
    let out = host.run_ports(&[&ramp, &side], 70, &[32, 5]).unwrap();
    assert!((0..70).all(|i| out[0][i] == [ramp[i][0] * 0.5, ramp[i][1] * 0.5]));
    // too short an input is silent, and so is a channel that is not written
    assert!((0..70).all(|i| out[1][i] == [if i < 40 { 7.0 } else { 0.0 }, 0.0]));
    // 32 + 5 + 32 + 1
    assert_eq!((host.meter("calls"), host.meter("type")), (4.0, 1.0));

    host.set("loop", -1.0);
    host.set("any", 0.0);
    assert_eq!(host.run(&ramp[..3]).unwrap()[2], [-2.0, 2.0]);
    assert_eq!((host.meter("calls"), host.meter("type")), (5.0, 0.0));
    host.reset();
    // a meter stays until it is set again
    assert_eq!(host.meter("calls"), 5.0);
    assert_eq!(host.run(&ramp[..3]).unwrap()[2], [-2.0, 2.0]);
    assert_eq!(host.meter("calls"), 1.0);

    host.set("mode", 2.0);
    let e = host.run(&ramp).unwrap_err();
    assert_eq!(
        (e.code(), e.message()),
        (-4, "mode THREE is not written yet")
    );
    let e = Host::<Ports>::with(48_000.0, 32).err().unwrap();
    assert_eq!((e.code(), e.message()), (-123, "not 48000 Hz"));
    assert_eq!(
        Host::<Ports>::with(f64::NAN, 32).err(),
        Some(Error::SAMPLE_RATE)
    );
    assert_eq!(Host::<Ports>::with(44_100.0, 0).err(), Some(Error::BLOCK));
}

#[test]
fn defaults_are_the_manifests() {
    let c = Controls::default();
    assert_eq!((c.r#loop, c.any, c.mode), (0.5, true, 1));
}

#[test]
#[should_panic(expected = "module.toml has no control \"gian\"")]
fn a_wrong_key_is_told() {
    Host::<Ports>::new().unwrap().set("gian", 0.0);
}

#[test]
#[should_panic(expected = "mode: 1.5 is not a value of 0 to 2")]
fn a_wrong_value_is_told() {
    Host::<Ports>::new().unwrap().set("mode", 1.5);
}

/// The functions orb calls, as far as they go without WebAssembly: there the buffers are written
/// at their addresses, here they stay at 0.
#[test]
fn orbs_calls() {
    let i = Instance::<Ports>::new();
    assert_eq!(i.process(32), -4); // before orb_init
    assert_eq!(i.init(48_000.0, 32), -123);
    assert_eq!(i.init(44_100.0, -1), -2);
    assert_eq!(i.init(44_100.0, 4097), -2);
    assert_eq!(i.init(44_100.0, 4096), 0);
    i.reset();
    i.controls(-1);
    for frames in [4096, 1, 0, -5, i32::MAX] {
        assert_eq!(i.process(frames), 0);
    }
}

mod steady {
    use super::*;

    pub struct Phase(Transport);

    impl Module for Phase {
        fn new(_: &Init) -> Result<Self, Error> {
            Ok(Phase(Transport::default()))
        }

        fn reset(&mut self) {}

        fn process(&mut self, io: &mut Io) -> Result<(), Error> {
            self.0 = io.transport;
            let [left, right] = io.output::<0>();
            left.fill(self.0.ticks);
            // not finite when it plays backwards
            right.fill(1.0 / (1.0 + self.0.tempo.signum()));
            Ok(())
        }
    }

    orb_module!(Phase, "tests/gain.toml");

    #[test]
    fn the_position_moves_while_it_plays() {
        let mut host = Host::<Phase>::new().unwrap();
        let silence = [[0.0; 2]; 64];
        host.transport.ticks = 5.0;
        assert_eq!(host.run(&silence).unwrap()[63][0], 5.0);
        host.transport.playing = true;
        // 22050 frames at 120 beats per minute are a beat, 192 ticks
        host.transport.tempo = 120.0;
        host.run(&[[0.0; 2]; 22_050]).unwrap();
        assert!((host.transport.ticks - 197.0).abs() < 1e-9);
        host.transport.tempo = -1.0;
        let e = host.run(&silence).unwrap_err();
        assert!(e.message().starts_with("the output of frame 0 is ["), "{e}");
    }
}

#[test]
fn a_wav_file() {
    let path = std::env::temp_dir().join(format!("orb-module-sdk-{}.wav", std::process::id()));
    write_wav(&path, &[[0.5, -0.5], [2.0, -2.0]]).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(bytes.len(), 52);
    assert_eq!(
        (&bytes[..4], &bytes[4..8]),
        (&b"RIFF"[..], &[44, 0, 0, 0][..])
    );
    assert_eq!(
        &bytes[40..],
        [8, 0, 0, 0, 0, 0x40, 0, 0xc0, 0xff, 0x7f, 0, 0x80]
    );
}
