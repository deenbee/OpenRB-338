---
id: TASK-247
title: Measure the WebAssembly runtime on the six targets in CI
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:50:01Z'
updated_date: '2026-12-22T01:25:22Z'
labels:
  - tools
  - engine
milestone: m-10
dependencies:
  - TASK-218
references:
  - .github/workflows/release.yml
  - docs/third_party_modules.md
priority: high
type: task
ordinal: 254000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Task-218 chose wasmtime 48.0.x (LTS) with Cranelift from measurements on **one** machine, x86_64
Windows. Its acceptance criterion 2 asks for the six targets of scripts/package.sh, and the other
five were never run. This task measures them on CI's native runners. It settles that criterion, and
the runtime task waits for it. The weak one is aarch64-pc-windows-msvc, a Tier 3 target of wasmtime
(no CI testing by its authors).

**The benchmark must be rebuilt.** Task-218's was a throwaway in a temporary folder; do not count on it.
Commit it this time, in its smallest form: tools/wasm_bench, a Cargo workspace of its own with its
Cargo.lock, so that orb's Cargo.toml and Cargo.lock do not change. About 450 lines in all:

| Crate | Lines | What |
|---|---|---|
| dsp | 86 | the two effects. The exact source is in this task's notes: copy it, so that the hashes compare |
| guest | 25 | cdylib for wasm32-unknown-unknown. Exports init(f64), in_ptr, out_ptr (two channels of 64 f64), and eq, delay, nop, oob (loads at 0xFFFF0000), unreach, spin, all (u32) -> i32. Linker arguments: --initial-memory=4194304 --max-memory=4194304 -zstack-size=65536 |
| common | 76 | a counting global allocator armed per thread, the timing loop, the hash |
| native | 13 | dsp without WebAssembly: the base for the size and the time |
| wasmtime host | 115 | wasmtime =48.0.12 (or the newest 48.0.x), default-features = false, features runtime, std, cranelift; the settings of section 1.4 |
| rack | 28 | ORB-EQ1 with everything on against an empty rack, 1024 frames, through a path dependency on crates/orb-engine |
| slow loops | 90 | the endless loops and the bulk-memory calls of section 2.3, as text modules (crate wat) |

**Timing**, as in section 1.1 of docs/third_party_modules.md: xorshift noise at 0.25, 1 s of warm-up,
then up to 400,000 blocks or 4 s, each block timed; a block copies the input in, calls, and copies the
output out. The hash is FNV-1a over the bits of 2000 blocks of output: task-218 got eq
4a16899850b6e1dd and delay e5c12006b67d449d, native and in every runtime. (The filters' coefficients
use sin, cos and powf, so the native hash can differ on another platform; the WebAssembly one should
not.)

**What to do**

- Use the dist profile (fat LTO, one codegen unit, stripped). Size is the host minus the native one;
  give it also after gzip -9, each program alone.
- Run at least five rounds, native and WebAssembly in turns. Report the median of the medians with
  the range of all rounds. CI machines are shared and noisy: say so, and drop no round. The time stamp
  counter used by task-218 is x86 only; use Instant over groups of blocks on ARM.
- Times on Windows fell into two groups almost 2x apart, with no cause found (section 1.1): look
  whether it happens on the other machines.
- A new workflow file with workflow_dispatch only, on the runners release.yml uses. No package, tag
  or release is touched.

If a target fails, do not work around it: record what fails, try wasmtime's Pulley and wasmi there,
and open a Decide task. Agents do not push: the supervisor starts the workflow, or asks the user.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A workflow started by hand runs the benchmark on the six native runners of release.yml and uploads the results
- [ ] #2 Per target: stripped size added, compile time, instance time, and median and p99 per 64-frame block against native code and ORB-EQ1, with the CPU named
- [ ] #3 Per target: a trap, an endless loop stopped by fuel, and no allocation while processing are checked
- [ ] #4 The hash of the output is the same on the six targets, or the difference is explained
- [ ] #5 On macOS the same binary is also run signed ad hoc with the hardened runtime, with and without the entitlement
- [ ] #6 Section 1.3 of docs/third_party_modules.md has the six measured columns and section 12 no longer lists them as missing
- [ ] #7 Per target: the time of each slow loop of section 2.3 with 650,000 units of fuel, and the fuel and time of a 16 MiB fill and copy
- [ ] #8 tools/wasm_bench is committed with its lock file, and orb's Cargo.toml and Cargo.lock are unchanged
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The source of the dsp crate as task-218 ran it (no dependencies, edition 2024):

```rust
//! Two workloads, the same source natively and in wasm.
//! Eq: what ORB-EQ1 does with everything on: 12 biquads per channel in f64 (SUB CLEAN 2, low
//! cut 2, high cut 2, 6 bands) and a smoothed output gain. Delay: a 1 s stereo feedback delay
//! with a modulated Hermite read and a soft clip (loads and stores at computed addresses).
use std::f64::consts::PI;
pub const MAX: usize = 64;

#[derive(Clone, Copy, Default)]
struct Biquad { b0: f64, b1: f64, b2: f64, a1: f64, a2: f64, z1: f64, z2: f64 }
impl Biquad {
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let out = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * out + self.z2;
        self.z2 = self.b2 * x - self.a2 * out;
        out
    }
    fn rbj(kind: u8, sr: f64, f: f64, q: f64, db: f64) -> Self {
        let w = 2.0 * PI * f / sr;
        let (s, c) = (w.sin(), w.cos());
        let al = s / (2.0 * q);
        let a = 10f64.powf(db / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            0 => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            1 => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            _ => (1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a),
        };
        Biquad { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0 }
    }
}

pub struct Eq { f: [[Biquad; 12]; 2], gain: f64, target: f64, k: f64 }
impl Eq {
    pub fn new(sr: f64) -> Self {
        let b = |k, f, q, db| Biquad::rbj(k, sr, f, q, db);
        let chain = [
            b(0, 25.0, 0.54, 0.0), b(0, 25.0, 1.31, 0.0),
            b(0, 40.0, 0.54, 0.0), b(0, 40.0, 1.31, 0.0),
            b(1, 16000.0, 0.54, 0.0), b(1, 16000.0, 1.31, 0.0),
            b(2, 90.0, 0.7, 3.0), b(2, 250.0, 1.0, -2.0), b(2, 700.0, 1.4, 2.5),
            b(2, 2200.0, 1.0, -3.0), b(2, 5200.0, 0.9, 2.0), b(2, 11000.0, 0.7, 1.5),
        ];
        Eq { f: [chain; 2], gain: 1.0, target: 10f64.powf(-1.0 / 20.0), k: 1.0 - (-1.0 / (0.010 * sr)).exp() }
    }
    pub fn process(&mut self, inp: &[[f64; MAX]; 2], out: &mut [[f64; MAX]; 2], n: usize) {
        let n = n.min(MAX);
        for i in 0..n {
            self.gain += self.k * (self.target - self.gain);
            for ch in 0..2 {
                let mut x = inp[ch][i];
                for b in &mut self.f[ch] { x = b.process(x); }
                out[ch][i] = x * self.gain;
            }
        }
    }
}

const LINE: usize = 65536;
pub struct Delay { line: Vec<f64>, pos: usize, phase: f64, inc: f64 }
impl Delay {
    pub fn new(sr: f64) -> Self { Delay { line: vec![0.0; 2 * LINE], pos: 0, phase: 0.0, inc: 0.7 / sr } }
    pub fn process(&mut self, inp: &[[f64; MAX]; 2], out: &mut [[f64; MAX]; 2], n: usize) {
        let n = n.min(MAX);
        for i in 0..n {
            self.phase += self.inc;
            if self.phase >= 1.0 { self.phase -= 1.0; }
            let tri = 4.0 * (self.phase - 0.5).abs() - 1.0;
            for ch in 0..2 {
                let d = 16000.0 + 200.0 * tri + 900.0 * ch as f64;
                let di = d as usize;
                let t = d - di as f64;
                let at = |k: usize| self.line[(ch + 2 * ((self.pos + LINE - di - k) & (LINE - 1))) & (2 * LINE - 1)];
                let (a, b, c, e) = (at(0), at(1), at(2), at(3));
                let c1 = 0.5 * (c - a);
                let c2 = a - 2.5 * b + 2.0 * c - 0.5 * e;
                let c3 = 0.5 * (e - a) + 1.5 * (b - c);
                let wet = ((c3 * t + c2) * t + c1) * t + b;
                let x = inp[ch][i];
                let y = x + 0.45 * wet;
                self.line[ch + 2 * self.pos] = y / (1.0 + y.abs());
                out[ch][i] = x * 0.7 + wet * 0.3;
            }
            self.pos = (self.pos + 1) & (LINE - 1);
        }
    }
}
```
<!-- SECTION:NOTES:END -->
