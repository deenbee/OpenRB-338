//! acme.tapedelay: ABI 1.0 by hand, no SDK.
use std::ptr::{addr_of, addr_of_mut};

const BLOCK: usize = 256; // the largest max_block this build takes
const LINE: usize = 1 << 17; // frames per channel: 2.97 s at 44.1 kHz

#[repr(C)]
struct Layout { size: u32, audio_in: u32, audio_out: u32, controls: u32, meters: u32,
    transport: u32, message: u32, reserved: [u32; 5] }

static mut LAYOUT: Layout = Layout { size: 48, audio_in: 0, audio_out: 0, controls: 0,
    meters: 0, transport: 0, message: 0, reserved: [0; 5] };
static mut IN: [f64; 2 * BLOCK] = [0.0; 2 * BLOCK]; // left, then right at + max_block
static mut OUT: [f64; 2 * BLOCK] = [0.0; 2 * BLOCK];
static mut CONTROLS: [f64; 5] = [0.0; 5]; // manifest order: time, feedback, tone, mix, freeze
static mut METERS: [f64; 1] = [0.0; 1];
static mut TRANSPORT: [f64; 4] = [0.0; 4]; // 32 bytes, 8-aligned; not read here
static mut LINES: [[f32; LINE]; 2] = [[0.0; LINE]; 2];
static mut S: State = State { sr: 44100.0, max: 0, pos: 0, filled: 0, time: 0.0, lp: [0.0; 2],
    k_tone: 1.0 };

struct State { sr: f64, max: usize, pos: usize, filled: usize, time: f64, lp: [f64; 2],
    k_tone: f64 }

#[unsafe(no_mangle)]
pub extern "C" fn orb_abi() -> i32 { 0x0001_0000 } // 1.0

#[unsafe(no_mangle)]
pub extern "C" fn orb_init(sample_rate: f64, max_block: i32) -> i32 {
    if !(8000.0..=192000.0).contains(&sample_rate) { return -1; } // ORB_E_SAMPLE_RATE
    if !(1..=BLOCK as i32).contains(&max_block) { return -2; } // ORB_E_BLOCK
    unsafe {
        S.sr = sample_rate;
        S.max = max_block as usize;
        LAYOUT.audio_in = addr_of!(IN) as u32;
        LAYOUT.audio_out = addr_of!(OUT) as u32;
        LAYOUT.controls = addr_of!(CONTROLS) as u32;
        LAYOUT.meters = addr_of!(METERS) as u32;
        LAYOUT.transport = addr_of!(TRANSPORT) as u32;
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn orb_layout() -> i32 { addr_of!(LAYOUT) as i32 }

#[unsafe(no_mangle)]
pub extern "C" fn orb_reset() {
    // the lines are not cleared: `filled` says how much of them is this run's
    unsafe { S.pos = 0; S.filled = 0; S.time = 0.0; S.lp = [0.0; 2]; }
}

#[unsafe(no_mangle)]
pub extern "C" fn orb_controls(changed: i64) {
    if changed & (1 << 2) != 0 {
        unsafe { S.k_tone = 1.0 - (-std::f64::consts::TAU * CONTROLS[2] / S.sr).exp(); }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn orb_process(frames: i32) -> i32 {
    let s = unsafe { &mut *addr_of_mut!(S) };
    let (inp, out) = unsafe { (&*addr_of!(IN), &mut *addr_of_mut!(OUT)) };
    let lines = unsafe { &mut *addr_of_mut!(LINES) };
    let [time_ms, feedback, _, mix, freeze] = unsafe { CONTROLS };
    let target = time_ms * s.sr / 1000.0;
    if s.time == 0.0 { s.time = target; }
    let mut peak = 0f64;
    for i in 0..frames as usize {
        s.time += (target - s.time) * 0.0005; // the tape changes speed
        let (whole, t) = (s.time as usize, s.time.fract());
        for ch in 0..2 {
            let x = inp[ch * s.max + i];
            let read = |back: usize| {
                if back > s.filled { return 0.0; }
                lines[ch][(s.pos + LINE - back) & (LINE - 1)] as f64
            };
            let wet = read(whole) * (1.0 - t) + read(whole + 1) * t;
            s.lp[ch] += s.k_tone * (wet - s.lp[ch]) + 1e-25; // the offset keeps denormals out
            let into = if freeze != 0.0 { s.lp[ch] } else { x + feedback * s.lp[ch] };
            lines[ch][s.pos] = (into / (1.0 + 0.1 * into.abs())) as f32;
            peak = peak.max(wet.abs());
            out[ch * s.max + i] = x * (1.0 - mix) + wet * mix;
        }
        s.pos = (s.pos + 1) & (LINE - 1);
        s.filled = (s.filled + 1).min(LINE - 1);
    }
    unsafe { METERS[0] = peak; }
    0
}
