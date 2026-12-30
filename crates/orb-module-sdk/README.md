# Make a module for the Master Rack

With this kit you write an effect for the Master Rack of OpenRB-338 in Rust. A module is a folder
with its sound processing (`dsp.wasm`, WebAssembly that runs in a sandbox), a description
(`module.toml`) and a license. You need no `unsafe` code, no drawing and no account anywhere.

**What works today.** You can write, test, listen to and build a module, as below. **The app does
not play modules made by others yet**, and there is no command to check or pack one; both are being
built. The format of a module (ABI 1.0) is written down in
[docs/third_party_modules.md](../../docs/third_party_modules.md).

- [Your first module](#your-first-module)
- [The parts of a module](#the-parts-of-a-module)
- [Rules that keep it playing](#rules-that-keep-it-playing)
- [Give it a face](#give-it-a-face)
- [In C](#in-c)
- [License](#license)

## Your first module

A distortion with one knob, from nothing.

**1. Rust.** Install it from [rustup.rs](https://rustup.rs), and then its WebAssembly target. The kit
is made with Rust 1.99.1; an older one may not do.

```sh
rustup target add wasm32-unknown-unknown
```

**2. The kit.** It is not on crates.io: it comes with the program's source. Get that and make a
folder for your module beside it. A module is called `vendor.name`, in lower case; take a vendor
of your own instead of `acme`.

```sh
git clone https://github.com/deenbee/OpenRB-338
cargo new --lib acme.drive --name drive
cd acme.drive
```

**3. `Cargo.toml`.** Replace what is in it:

```toml
[package]
name = "drive"
version = "1.0.0"
edition = "2024"
license = "GPL-3.0-only"
publish = false

[lib]
crate-type = ["cdylib"]

[dependencies]
orb-module-sdk = { path = "../OpenRB-338/crates/orb-module-sdk" }

[profile.release]
lto = true
codegen-units = 1
strip = true
```

**4. `module.toml`.** Beside it, a new file: what the rack must know. The knob's `key` is its name in
the code and in songs, so it never changes later; the `label` is printed under it.

```toml
format = "orb-module"
manifest = 1

[module]
id = "acme.drive"
name = "Drive"
version = "1.0.0"
abi = "1.0"
author = "Acme Audio"
license = "GPL-3.0-only"

[[input]]
key = "in"
label = "AUDIO IN"

[[output]]
key = "out"
label = "AUDIO OUT"

[[control]]
key = "drive_db"
label = "DRIVE"
kind = "continuous"
min = 0.0
max = 36.0
default = 18.0
unit = "dB"
```

**5. `src/lib.rs`.** Replace what is in it:

```rust
use orb_module_sdk::prelude::*;

pub struct Drive {
    gain: Smooth,
}

impl Module for Drive {
    fn new(cx: &Init) -> Result<Self, Error> {
        // 10 ms, so that turning the knob makes no click
        Ok(Drive {
            gain: Smooth::new(0.01, cx.sample_rate),
        })
    }

    fn reset(&mut self) {
        self.gain.reset();
    }

    fn controls(&mut self, c: &Controls, changed: Changed) {
        if changed.drive_db() {
            self.gain.set(db_to_gain(c.drive_db));
        }
    }

    fn process(&mut self, io: &mut Io) -> Result<(), Error> {
        let [in_left, in_right] = io.input::<0>();
        let [out_left, out_right] = io.output::<0>();
        for i in 0..in_left.len() {
            let gain = self.gain.step();
            out_left[i] = (in_left[i] * gain).tanh() * 0.5;
            out_right[i] = (in_right[i] * gain).tanh() * 0.5;
        }
        Ok(())
    }
}

orb_module!(Drive, "module.toml");

#[cfg(test)]
mod tests {
    use super::*;
    use orb_module_sdk::test::{Host, write_wav};

    /// Four notes, two seconds.
    fn notes() -> Vec<[f64; 2]> {
        let frame = |i: usize| {
            let (note, t) = (i / 22_050, (i % 22_050) as f64 / 44_100.0);
            let hz = [55.0, 110.0, 82.5, 65.4][note];
            let x = (t * hz * std::f64::consts::TAU).sin() * (-6.0 * t).exp() * 0.5;
            [x, x]
        };
        (0..88_200).map(frame).collect()
    }

    #[test]
    fn listen() {
        let mut host = Host::<Drive>::new().unwrap();
        let clean = host.run(&notes()).unwrap();
        host.set("drive_db", 36.0);
        let hot = host.run(&notes()).unwrap();
        assert_ne!(clean, hot);
        write_wav("drive.wav", &[clean, hot].concat()).unwrap();
    }
}
```

**6. `LICENSE`.** Modules are free software ([why](#license)); the program's own license will do:

```sh
cp ../OpenRB-338/LICENSE LICENSE
```

**7. Listen.** The test runs your module on this computer, without WebAssembly or the app, and writes
`drive.wav`: the four notes with the knob at 18 dB, and again at 36 dB. Play it.

```sh
cargo test
```

**8. Build it** and put the result beside `module.toml` under the name orb wants:

```sh
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/drive.wasm dsp.wasm
```

(The error ``can't find crate for `core` `` means that the Rust of this folder has no WebAssembly
target yet: run the command of step 1 here.)

Your module is `module.toml`, `dsp.wasm` and `LICENSE`. Once the app plays modules, you install it by
putting those three into a folder `acme.drive` in the `modules` folder beside the app's settings
([where that is](../../docs/third_party_modules.md#61-the-folder-u-task-246-2026-12-22)).

Two whole modules to read next are in
[examples/modules](../../examples/modules): `acme.tremolo`, which follows the song and draws nothing,
and `acme.tapedelay`, with a panel, a knob of its own and presets.

## The parts of a module

`orb_module!(Drive, "module.toml")` reads the manifest while your code compiles. A manifest that orb
would refuse does not compile, and the error names the key:

```text
error: module.toml: control[0].max: found 0.0; expected more than min
```

A key orb does not know, such as `defualt`, is a warning. All the keys are in
[section 4](../../docs/third_party_modules.md#4-the-manifest-moduletoml).

**The macro makes these types:**

| Type | What it holds |
|---|---|
| `Controls` | a field for each control: an `f64` in your own unit, a `bool` for a switch, the number of the step (from 0) for a stepped one. The values are always in range, and CV cables are already in them |
| `Changed` | a method for each control: whether it changed |
| `Meters` | an `f64` for each meter |
| `Io` | one block: `input::<0>()`, `output::<0>()`, `controls`, `meters`, `transport` |

Copy what you need of `io` before you take an output, and set the meters after the last use of it.
The inputs and outputs are numbered as in the manifest; a sidechain is just a second input.

**Helpers:**

| Helper | For |
|---|---|
| `Smooth` | a value that glides to its target, so a knob makes no click |
| `OnePole`, `Biquad` with `Coefficients` | filters: low-pass, high-pass, band-pass, peak, shelves |
| `DelayLine` | delays, also between two samples; it starts again without clearing its memory |
| `flush`, `db_to_gain` | small numbers |

**The song:** `io.transport` has `playing`, `tempo` and `ticks`, the position (192 to a beat).

**Tests:** `orb_module_sdk::test::Host` sets controls, runs audio in any block sizes, reads meters and
moves the song.

`cargo doc --open` in your folder shows all of it.

## Rules that keep it playing

orb runs a module in real time beside others, so it stops one that breaks these, and the rack goes
on without it.

- **Take all the memory in `new`.** A module has 16 MiB, and after `new` it cannot get more. Do not
  use `Vec::push`, `format!` or `Box` in `process`. `DelayLine::new` returns `Error::MEMORY` when it
  does not fit; a `vec!` that does not fit stops the module without a text.
- **Any block size sounds the same.** Blocks have 1 to `max_block` frames (32 today) and change all
  the time. Work out per frame what moves, not per block. To test it, run the same input through
  `Host::run_blocks` twice, with other sizes, and compare the two results.
- **Say how late the sound is.** If your module delays the sound itself (a look-ahead, an FFT), set
  `latency` under `[module]` to the frames at 44,100 Hz, 4096 at most, and orb keeps the other paths
  in time with it. An echo beside the dry sound is no latency: leave it out.
- **No click from a knob.** A CV cable moves a control every 32 frames: use `Smooth`.
- **No endless work.** `process` may run 20,000 instructions for each frame, `reset` 2 million: enough
  to clear about 2 MB. `DelayLine::reset` is at once.
- **No denormals.** A tail that fades to numbers near 1e-310 makes the processor slow. The helpers
  take care of theirs; put `flush` around the state of a filter you write.
- **Only samples that fit a 32-bit float.** A NaN, an infinity or a sample beyond `f32::MAX`
  (3.4e38) in an output stops the module.
- **Say what went wrong.** Return `Err(Error::new("..."))`, or panic: orb shows the text, and of a
  panic the line too.

A module cannot reach files, the network, the clock or random numbers. Make noise with a generator of
your own that `reset` starts again, so that a song sounds the same each time.

The limits of everything are in [6.4](../../docs/third_party_modules.md#64-limits-d).

## Give it a face

You need none: **a module without drawings gets the rack's plate and knobs**, laid out by orb, and
they change with the SKIN button. `acme.tremolo` is one.

You may bring your own, all or in part. Your drawings then stay the same with every skin:

- `panel.svg`, the art under the controls, with the place of each control in `[[panel.part]]`;
- `parts/*.svg`, a body and a pointer for any knob. The others stay the rack's.

They are plain SVG without text, pictures or filters
([section 7](../../docs/third_party_modules.md#7-the-panel) has the rules). Leave the names of the
controls out of them: orb writes each control's `label` at its place, over your drawing too.
`orb_module!` checks the drawings each time they change; after you add a `panel.svg`, save
`module.toml` once more, or the check waits for the next change. `acme.tapedelay` has both.

`presets/*.toml` holds presets ([4.5](../../docs/third_party_modules.md#45-validation-and-what-a-bad-manifest-does-d)).

## In C

[include/orb_module.h](include/orb_module.h) has the structures, the numbers and the six functions of
ABI 1.0. The contract is [section 3](../../docs/third_party_modules.md#3-the-abi-version-10), which is
all that a module in any other language needs. A test compiles the header and compares it with the
kit; a whole module in C has not been tried yet.

## License

This kit, its C header and the examples are free software under the **GNU GPL, version 3 only**
([LICENSE](LICENSE)). The kit's code becomes part of every module built with it, so when you pass your
module on, you pass it on under the GPL, with its source.

**You may charge for it.** The GPL is about the freedom to use, study, change and share a program, not
about its price.

You can write a module without this kit, from section 3 of the document alone. We ask that all
modules be free software, those too.
