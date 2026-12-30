# Third-party Master Rack modules: design (m-10)

How modules made by other developers run in the Master Rack: the runtime, the interface (ABI),
the manifest, the files, the panel and the tools. Written by task-218 before any code; the tasks
of section 11 implement it, and each one updates this document when it changes something fixed
here. It builds on `docs/modular_rack.md` (the modular rack, m-9) and `docs/master_rack.md`.

A module developer needs sections 3 (ABI), 4 (manifest), 7 (panel) and 9 (tools), with the budgets
of 2.3, the folder of 6.1 and the limits of 6.4. The rest is for orb's own developers.

**Marks.**

- **[U]**: the user's decision (task-217, 2026-12-17, or an earlier one named there).
- **[D]**: a design decision of this document.
- The runtime (task-244) and the modules folder (task-246) were decided on 2026-12-22, the license
  of the SDK (task-245) on 2026-12-26. No `Decide:` task is open.

**Fixed before this document** [U]:

- A module's code is WebAssembly in a sandbox. One folder per module: `module.toml`, `panel.svg`,
  `dsp.wasm`, `presets/`, `LICENSE` (task-217).
- The built-in modules stay compiled into orb-engine, and the default patch stays equal bit for
  bit (`master_rack/equivalence.rs`, `corpus_golden`).
- The audio thread allocates nothing and takes no lock (`crates/orb-player/tests/no_alloc.rs`).
- A song or a `.rbr` whose module is missing opens: the module passes the audio through, its
  data is kept, and the user is told.
- Out of scope: native libraries, source-only modules, a module store, downloads.

**The code before task-250** (main 50e7053), what this design starts from. Section 2 says what the
engine does since:

| What | Where |
|---|---|
| 12 movable kinds in a `Copy` enum, 4 copies of each, 24 in all; 15 kinds with MASTER IN, MASTER OUT and the four fixed machines (task-275), 60 nodes in a `u64` | `ModuleKind`, `MAX_COPIES`, `MAX_MODULES`, `NODES` in `crates/orb-engine/src/master_rack/patch.rs` |
| Static dispatch by `match` over a fixed array of 4 slots per kind | `RackModule`, `SliceCtx` in `master_rack/modules.rs`; `Slots`, `with_slot!` in `master_rack.rs` |
| Slices of at most 32 frames, stereo f64 between modules | `SLICE` = `LFO_BLOCK`, `StereoBuf` in `modules.rs` |
| A module's latency is a constant of its kind; lines of 2048 frames | `ModuleKind::latency`, `Timeline`, `COMP_LINE` |
| Settings and plan travel as one `Copy` value in a box; a plan change ducks 2 x 64 frames | `RackSettings`, `RackUpdate` (`patch.rs`), `MasterRack::update`, `Command::MasterRack` (`crates/orb-player/src/lib.rs`) |
| The player calls the rack with 1024 frames at a time | `Audio::call`, `CALL_FRAMES` |
| Controls in a static table with frozen keys, `eq#2.band3.freq` for a copy | `Param`, `ParamId`, `ParamRef` in `master_rack/params.rs` |
| `.rbr` **version 4** (task-235; task-218's text says 3), and **5** with third-party modules (task-252, 5.2); a version above 5 is refused | `crates/orb-cli/src/rack_file.rs`, `VERSION`, `migrate.rs`, `ext.rs` |
| SUB CLEAN is ORB-EQ1's input stage, no module of its own (task-235) | `EqModule` |
| The app's Export runs the rack; **`orb render`, `play` and `compare` do not know it** | `menu.rs` (`process_interleaved_*_keyed`); nothing in `crates/orb-cli` |
| The audio thread sets no flush-to-zero mode | no use in the workspace |

## 1. The runtime

### 1.1 What was measured, and how

A throwaway benchmark (not in the repository) ran the same Rust DSP natively and as
`wasm32-unknown-unknown` in each runtime, on 2026-12-21.

- **Machine**: AMD Ryzen 5 5600X (6 cores, 3.7 GHz), Windows 11, Rust 1.99.1. Every binary has
  the `dist` profile of the repository (`lto = "fat"`, one codegen unit, stripped).
- **EQ**: the work of ORB-EQ1 with everything on: 12 biquads per channel (two for SUB CLEAN, two
  for each cut, six bands) in f64, transposed direct form II as `Biquad::process`, and a smoothed
  output gain. **Delay**: a 1.5 s stereo delay with a modulated four-point read and a soft clip,
  which loads and stores at computed addresses.
- **A block** is 64 stereo f64 frames. Its time includes copying the input into the module's
  memory, the call, and copying the output back. Each run: 1 s of warm-up, then up to 400,000
  blocks (4 s) timed one by one with the CPU's time stamp counter, on one thread, under a global
  allocator that counts.
- **Rounds**: five, each running every program in turn, and each run starting with no compiler
  active. A figure is the median of the five rounds, with their range in brackets. None of the five
  was dropped.
- **What came before and after them.** One full pass and three rounds of native code and the chosen
  settings were run first and are **not** in the tables. The chosen settings gave EQ medians of
  4.82, 4.84 and 2.62 us in those three rounds. Because they disagreed, the rule above was fixed,
  and then the five rounds were run. Later a second set of five rounds, made to separate the
  settings, gave 2.62 us [2.61-2.62]: the first table of settings in 1.2.
- **Two groups.** In the first sets many figures fall into two groups almost a factor of 2 apart
  (the EQ in wasmtime: 2.6 or 4.9 us). Other work ran on the machine at times, but the cause was
  not found. Read the range, not only the median.

Three kinds of evidence are kept apart below: **measured** here, **built** (code generated or
compiled here, not run) and **documented** (by the runtime's project or by Apple).

### 1.2 Results on x86_64 Windows (measured)

| | Native | wasmtime 48.0.12 (chosen settings) | wasmi 2.0.6 with fuel | wasmtime's Pulley |
|---|---|---|---|---|
| Kind | | compiler (Cranelift) | interpreter | interpreter |
| Added to a stripped binary (MB = 10^6 bytes) | | 11.9 MB | 1.18 MB | 12.1 MB (52.0.0, with the compiler it still needs) |
| The same, each program compressed alone with gzip 1.13 -9 | | 3.83 MB | 0.43 MB | 3.99 MB |
| Load the 32 KB `dsp.wasm` | | 75 ms [56-101] | 0.19 ms [0.19-0.22] | 41 ms [37-52] |
| Load it already compiled | | 0.14 ms [0.12-0.18] | | 0.10 ms [0.09-0.11] |
| New instance and `init` | | 0.22 ms [0.21-0.29] | 0.22 ms [0.21-0.26] | 0.29 ms [0.26-0.33] |
| EQ, median per block (us) | 2.35 [2.34-2.58] | **4.92 [2.62-5.01]** | 52.2 [50.2-61.7] | 250 [241-342] |
| EQ, p99 per block (us) | 2.97 [2.51-3.12] | 7.69 [5.08-10.97] | 66.3 [61.1-74.5] | 390 [375-18406] |
| Delay, median per block (us) | 1.18 [1.18-1.68] | **2.35 [1.39-2.37]** | 14.9 [14.8-17.5] | 79.9 [77.4-83.4] |
| Delay, p99 per block (us) | 1.77 [1.67-1.86] | 2.48 [1.54-2.72] | 19.2 [18.8-23.8] | 110 [102-20136] |
| A call that does nothing, copies included (us) | | 0.08 [0.08-0.12] | 0.11 [0.11-0.17] | 0.23 [0.20-0.24] |
| Allocations while processing | 0 | 0 | 0 | 0 |

- **Against native code**, the same source timed in the same way: about 2 times the time by the
  medians, 1.1 to 1.2 times in the fastest round. wasmi takes 6 to 11 times as long as wasmtime by
  the medians.
- **Against the built-in module**, only a rough scale: ORB-EQ1 with everything on costs 1.7 us per
  64 frames inside orb's own rack. That is **another program and another method**: ORB-EQ1's code,
  not the benchmark's EQ, and the difference of two 1024-frame calls (40.1 us with it, 12.8 us
  without modules) divided by 16. The benchmark's EQ alone takes 2.35 us natively, so 4.92 against
  1.7 (about 3 times) is not the price of WebAssembly. That price is the line above.
- **The samples are the same**: a hash over 2000 blocks of output is equal in native code,
  wasmtime, wasmi and Pulley, for both effects, in every round.
- **In the player**: a 1024-frame call has 23.2 ms. The EQ takes about 0.08 ms of it in wasmtime,
  0.84 ms in wasmi.
- **wasmtime 52.0.0**, the newest version, adds 10.1 MB. Without any protection it runs the EQ in
  2.82 us [2.39-3.05], and 48.0.12 in 2.93 [2.37-3.05]: no difference. Its runtime without the
  compiler adds only 0.6 MB, but it runs nothing but machine code made beforehand (1.5 says why
  that is not used).

What each setting costs in wasmtime 48.0.12 (median per block, us). The settings add up from row to
row. This is the second set of five rounds, run later the same day with only these four rows, in an
order that rotates from round to round. No `rustc` ran before or after any run of either set; the
processor's total load was recorded only in the first. Why the choice took 2.62 us here and 4.92
there is not known. Compare its rows with each other, not with the table above:

| Setting | EQ | Delay |
|---|---|---|
| none | 2.43 [2.42-2.47] | 1.18 [1.18-1.19] |
| + fuel (a budget of instructions) | 2.50 [2.49-2.50] | 1.35 [1.35-1.35] |
| + no signal handlers | 2.62 [2.61-2.62] | 1.39 [1.39-1.40] |
| + the memory and backtrace settings: the choice of 1.4 | 2.62 [2.61-2.62] | 1.39 [1.39-2.39] |

Two more settings were run only in the first five rounds:

| Setting | EQ | Delay |
|---|---|---|
| epochs (a deadline by the clock) instead of fuel | 3.10 [2.52-3.14] | 2.17 [1.32-2.20] |
| fuel alone, same rounds | 3.14 [2.49-3.25] | 2.35 [1.35-2.36] |
| fuel, no signal handlers, **NaN canonicalization** | 11.60 [8.67-12.29] | 4.09 [4.08-5.54] |
| the choice of 1.4, same rounds | 4.92 [2.62-5.01] | 2.35 [1.39-2.37] |

So fuel costs 3 % (EQ) to 14 % (delay), doing without signal handlers 3 to 5 % more, the memory
settings nothing, and epochs about as much as fuel. NaN canonicalization takes about twice the
time: its fastest round is 1.7 times the slowest one of the choice. So it stays off (1.4).

**wasmer 7.6.0 is ruled out**, from its source on crates.io; there are no timings of it.

- None of its three compilers builds for Windows: the Cranelift, Singlepass and LLVM crates stop
  with `compile_error!` ("not supported on Windows. Use the V8 backend instead"). Singlepass is also
  under the Business Source License, which GPL-3.0-only code cannot ship.
- Its V8 backend downloads a prebuilt V8 while it builds (`build.rs`), and has one for only three of
  the six targets: x86_64 Windows, x86_64 Linux and aarch64 macOS. For the others the build panics.
  Its size was not measured.

### 1.3 The other five targets (built and documented, not measured)

Only x86_64 Windows was available. For the others there is no measured size, start time or speed.
task-247 measures all six on CI's own runners, and the runtime task (task-249) waits for it.

| Target | wasmtime's support tier (documented) | Machine code for it made here (built) |
|---|---|---|
| `x86_64-pc-windows-msvc` | 1 | yes, and run |
| `x86_64-unknown-linux-gnu` | 1 | yes |
| `x86_64-apple-darwin` | 1 | yes |
| `aarch64-unknown-linux-gnu` | 2: no continuous fuzzing | yes |
| `aarch64-apple-darwin` | 2: no continuous fuzzing | yes |
| `aarch64-pc-windows-msvc` | **3: no CI testing, no full-time maintainer** | yes |

- "Made here" means that Cranelift 52.0.0 on this machine compiled the benchmark's module for that
  target without an error (61 to 76 ms, 168 to 336 KB). It says that a code generator exists,
  not that the result runs. The runtime itself was not compiled for those targets: their Rust
  standard libraries are not installed here.
- On Linux and macOS wasmtime compiles a small C file, so the build needs a C compiler. The
  runners have one.
- **Windows on ARM is the weak one.** If task-247 finds it broken, that package ships Pulley or
  wasmi behind the same interface (1.4), or says that third-party modules are not available there.

**macOS.** The apps are signed ad hoc without the hardened runtime (`scripts/macos-app.sh`),
which leaves executable memory allowed. If orb is ever notarized, the hardened runtime becomes
mandatory (documented by Apple) and blocks wasmtime's memory: it maps the code writable and then
makes it executable, without `MAP_JIT` (its `runtime/vm/sys/unix/mmap.rs`). The app then needs
the entitlement `com.apple.security.cs.allow-unsigned-executable-memory`; the narrower
`allow-jit` is not enough until wasmtime issue 11989, open on 2026-12-21, is solved.

**A web version** is not planned: the user discarded it on 2026-12-25 (m-6 and its tasks are
archived). It could not embed a compiler, since the browser has its own WebAssembly engine.

### 1.4 The choice

**wasmtime, the LTS branch 48.0.x, with Cranelift** [U] (task-244, 2026-12-22).

- It is the only runtime tried that compiles modules on Windows, and takes 1.1 to 2.1 times the time
  of the same code natively. wasmi takes 13 to 22 times: one EQ would be bearable, a rack of them
  or a reverb might not.
- A version divisible by 12 is supported for 24 months; 48.0.0 is from 2026-08-20. The others get
  2 months. Security fixes come often (12 patch releases of 48 in four months), so each release
  of orb takes the newest 48.0.x (`docs/building.md`, "Cutting a release").
- Its license, Apache-2.0 with the LLVM exception, is compatible with GPL-3.0-only.

Settings [D], each measured or explained above:

| `wasmtime::Config` | Why |
|---|---|
| crate features `runtime`, `std`, `cranelift`, `reexport-wasmparser` only | no WASI, component model, GC, threads, async, cache. The last one adds no crate: it names wasmtime's own parser, which orb uses for check 1 of 3.4 |
| `signals_based_traps(false)` | no process-wide signal or exception handler, which would meet the crash hook (`crates/orb-ui/src/crash.rs`) and a plugin host's own (m-7); 3 to 5 % (1.2) |
| `consume_fuel(true)`, the default `operator_cost` | the instruction budget (2.3); bulk memory costs 1 unit per byte |
| `memory_reservation(16 MiB)`, `memory_guard_size(0)`, `memory_may_move(false)`, `memory_reservation_for_growth(0)` | 16 MiB of address space per instance instead of 4 GiB, never moved |
| `memory_init_cow(false)` | the same fuel on every system |
| `max_wasm_stack(64 KiB)` | an audio thread's stack can be small |
| `wasm_backtrace_max_frames(None)` | a trap allocates less (2.4) |
| `cranelift_nan_canonicalization(false)` | about 2 times slower with it; see below |
| `wasm_simd(true)`, `wasm_relaxed_simd(false)` | fixed SIMD gives the same bits everywhere, relaxed SIMD does not |

WebAssembly fixes the result of every float operation except the bits of a NaN. orb treats a NaN in
a module's output as a fault (2.4), so canonical NaNs would buy little.

**The memory and table limits** of 3.1 are kept by a `ResourceLimiter` on each instance's store
(`Store::limiter`), the only mechanism in wasmtime that sees every request. Tried with 48.0.12:

- **At load**, a module that asks for more than 256 pages or 10,000 table elements from the start is
  not instantiated ("memory minimum size of 257 pages exceeds memory limits"). The load fails with
  that text. While `orb_init` runs, a `memory.grow` or `table.grow` over the limit returns -1.
- **After `orb_init`** the limiter refuses every growth: both return -1, the module goes on, and
  nothing is allocated. It is not a fault. A module that cannot live with it traps by itself.
  (`table.grow` costs a unit of fuel for each element it asks for, also when it is refused, so
  asking for more elements than the call has fuel is a fault.)
- After `orb_init` the worker reads and writes back one byte of every page. Otherwise the first
  touch of new memory would cost the audio thread: filling 16 MiB took 2.1 to 2.4 ms the first
  time and 0.7 ms afterwards.

The runtime lives in the crate `orb-modules`, behind its Cargo feature `host` (off by default) and a
trait of orb-engine (2.1). orb-engine gets no dependency. Every setting, budget and limit is in
`crates/orb-modules/src/host/settings.rs`.

orb-player turns the feature on, always, and has no feature of its own for it [D] (task-251): so
`orb` and OpenRB-338 both have the runtime. Both are meant to run modules, and they are built by one
command (`scripts/build.sh`), in which Cargo gives a shared crate the features that either one asks
for. A build of one without the runtime would need a build of its own, for no user. The app grew by
11.5 MB with it; `orb` grows as much with the first command that uses it (`docs/building.md`).

### 1.5 No compiled code on disk [D]

A cache of compiled modules is a file of machine code that orb would run without any check. Whoever
can write to the cache leaves the sandbox. Compiling a module like those of 1.2 takes tens of
milliseconds, and orb's own rack as one module 0.6 s; the slowest code the limits of 3.1 let through
took 14 s. So orb compiles in memory. It remembers the last 64 modules by the hash of `dsp.wasm`, and
at most 128 MiB of compiled code; the one asked for longest ago goes first, and never one that an
instance or a running load uses. Of a refused module only the problem is kept. If the system had no
thread or memory for the load, that is not remembered, and the next one tries again.

- At start only the manifests are read (6.2). Nothing is compiled.
- A module is compiled on a worker thread the first time a rack needs it. Until it is ready it
  passes the audio through, and then it comes in with the usual duck.

## 2. The audio thread

Sections 2.1 to 2.5 are in the engine since task-250: `crates/orb-engine/src/master_rack/ext.rs`,
with `patch.rs`, `params.rs` and `master_rack.rs`. What needs wasmtime (the fuel, the threads'
set-up) is in orb-modules since task-249 (`Host` and `Instance`), and the player's part since
task-251 (`crates/orb-player/src/modules.rs`).

### 2.1 Slots and the trait [D]

orb-engine declares what a module looks like to the rack; orb-modules implements it over wasmtime.

```rust
/// A prepared third-party module instance: memory reserved, `orb_init` done.
pub trait ExtModule: Send {
    fn reset(&mut self) -> Result<(), ExtFault>;
    /// One value per control, with the CV cables in it; bit k of `changed` is control k.
    fn controls(&mut self, values: &[f64], changed: u64) -> Result<(), ExtFault>;
    /// Runs `io.frames` (1..=SLICE) from `io.inputs` into `io.outputs`.
    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault>;
}
```

No method allocates, frees, locks or panics. The rack calls `reset`, then `controls` with every bit
set, then `process`, with `controls` before it only when a value changed (once per slice at most).

| Type | What it holds |
|---|---|
| `ExtIo` | `frames`, `inputs: &[&StereoBuf]`, `outputs: &mut [StereoBuf]` (silent before the call), `meters: &mut [f64]`, `transport: ExtTransport { playing, tempo, ticks }` (beats per minute; 192 ticks per beat) |
| `ExtShape` | what the patch needs: the module's `ExtId` (an index into the registry the app loaded), its inputs (0 to 4), outputs (1 or 2) and latency. `ExtShape::new` returns none past a limit |
| `ExtInfo` | the shape, a `ControlSpec` per control (5.1) and an `ExtHold` (`Max`, `Last`) per meter |
| `ExtSlot` | an instance ready to run: `ExtSlot::new(&info, module)` makes, off the audio thread, every buffer it needs |
| `ExtFault` | `Trap`, `OutOfFuel`, `Returned(i32)`, `NotFinite`. It is `Copy` and has no text: the host passes a module's message to the UI on its own way |

- **Dynamic dispatch, for these modules only.** The built-in kinds keep their `match` and arrays.
- **Third-party slots.** The rack has `EXT_SLOTS` = 24 slots, one per movable place, each an
  `Option<Box<ExtSlot>>` (the instance, its input lines of 2.5, its dry line, its state). A
  module in the rack is `ModuleKind::Ext` with its slot number as `inst`, so `ModuleRef` stays
  `Copy`. `ModuleKind::COUNT`, `ALL` and `MOVABLE` are the built-in kinds only. Nodes go from 60
  (15 kinds x 4) to 84, `RunPlan::occupied` from `u64` to `u128`, and a plan's buffers from 31 to
  51 (MASTER IN's 3 and 2 per movable module).
- **Which module is in a slot, and which copy of it, is in the patch**: `RackPatch::ext(slot)`
  gives an `ExtPlace { shape, copy }`. So the patch knows the ports and the latency for its checks,
  and a plan with another module in the same slot is another plan. `RackPatch::insert_ext` takes
  the lowest free slot and the lowest free copy number of that module (four at most);
  `place_ext(shape, copy)` is for files. A module without inputs is a source: inserting it opens no
  cable, and its output only goes into a free input below it.
- **The settings stay `Copy`**: `RackSettings` gets `ext: [Option<ExtSettings>; 24]`, each with
  `active` and 64 control values. `RackSettings` goes from 4,436 to 17,320 bytes.

### 2.2 Who does what

| Thread | Work |
|---|---|
| Worker (never the UI's) | read, validate, compile, create the memory, `orb_abi`, `orb_init`, `orb_layout`, the checks of 3.4 |
| UI | send the prepared instances with the settings and the plan; free what comes back |
| Audio | `orb_reset`, `orb_controls`, `orb_process`; nothing else |

- **Coming in.** `RackUpdate::with_ext(settings, slots)` takes `ExtSlots`,
  `[Option<Box<ExtSlot>>; 24]`, for the slots that enter or start again with a new instance, and
  returns the update in its box; it refuses an instance of another module than the patch has there.
  `RackUpdate::new(settings)` brings none: the instances in the rack go on. An update is sent as
  before, but `MasterRack::update` now takes the box. The rack keeps it until the swap, as
  `docs/modular_rack.md` 6.3 first designed it, and swaps the slots by pointer.
- **An instance is sent once.** An update that replaces a waiting one takes over its instances, if
  their modules are still in the patch.
- **Going out.** `MasterRack::take_spent()` gives back the used boxes, each with the instances that
  left (`RackUpdate::into_ext`). The caller's part: ask until it returns none, after each `update`
  (two at most), after a call that processes and after a reset (one each), and free the boxes on
  another thread. The rack never frees one. It keeps those nobody asks for, however many, in a
  list through the boxes themselves, and they are freed with the rack. The player puts them in its
  garbage queue; `GARBAGE_PER_COMMAND` is 4 now, one of them for the update that a command leaves
  waiting.
- **A slot without an instance** (missing, or not compiled yet) passes its main input with no
  latency. Its status in the meters is `ExtStatus::Absent`.
- **Without the player**: `MasterRack::with_ext`, and `process_interleaved_f32_ext` and `_i16_ext`
  for an export, which return the audio and each slot's last `ExtMeter`.
- **Once per thread**: wasmtime prepares some state on a thread's first call. The audio thread
  runs `Host::prepare_audio_thread()` (`Engine::tls_eager_initialize()`) at the start of every
  engine call, before any module. After the first time on a thread that does nothing, and another
  output device has another thread.
- **A bug of the compiler** that panics becomes a problem of the module: the host compiles and
  prepares on threads of its own, named `LOAD_THREAD`, and joins them. The app's crash hook
  (`crates/orb-ui/src/crash.rs`) ends the process on a panic of any other thread. Of these it only
  writes the crash log.
- **What no code of orb can catch**: if the compiler runs out of memory or overflows its stack, the
  whole process ends, and work that was not saved is lost. The limits of 3.1, checked before the
  compile, are the only protection. The worst that passes them, of what was tried: 1.3 GB for one
  compile (and as much again for each one that runs beside it, so the app should load one module at
  a time), on a thread with 16 MiB of stack. If a module ends the app each time a song or a rack
  that has it is opened, the user takes its folder out of the modules folder (6.1): the module is
  then missing (5.4) and the file opens.
- **A load cannot be cancelled.** At worst it takes about 14 s to compile and 13 s more to start
  (2.3; the start again for each copy). `Host::begin` runs it on a thread of its own and returns a
  `Loading`, which the caller asks (`poll`, `wait`) or drops. Dropping it only stops the waiting: the
  thread goes on, what it made is freed, and what it compiled stays in the cache. Closing the app
  does not wait for it.
- `no_alloc.rs` has a module written in Rust in the rack: entering, playing, moving, failing, POWER,
  a song change, leaving (and orb-engine's `ext_no_alloc.rs` every kind of stop). It does the same
  with one in WebAssembly that the player loads from its folder, for each way to break off.

**What an application calls** (task-251). `orb_player::Player` does the UI's row of the table; none
of these waits for a load:

| Call | What it does |
|---|---|
| `install_module(id, &module)` | says which module an `ExtId` is, from a scan. It loads when a rack needs it. Again for a rescan: what runs goes on, what was missing or refused is tried again |
| `set_rack(settings)` | as before; what is new in the rack starts to load |
| `open_rack(settings)` | the same for the rack of a song or a file just opened: every module gets a new instance, also one that is there already or that stopped |
| `poll_modules()` | at each turn of the application's loop: sends what is ready, starts the next load. True while one is missing: call again soon |
| `module_state(slot)` | what the plate shows: `Empty`, `Missing`, `Loading`, `Running`, `Refused(Problem)` or `Stopped`, with the reason, the song's position and the text after "stopped: " |
| `restart_module(slot)` | RESTART |
| `module_host()` | the runtime, for an export's own instances (section 10), which are made on the export's thread |

- **One load at a time**, in the order of the slots. A load whose module left the rack goes on
  (above), and the next one waits for it. Only an export's load can run beside one of the player.
- **Every instance has a number** (`ExtSlot::number`), which comes back in its meter
  (`ExtMeter::number`). A load that ends late is recognized by it and freed on the UI thread, and
  the stop of an instance is never shown for the one that replaces it. A slot whose module changed
  or left always gets a new instance, also when the change is undone at once: the UI cannot know
  whether the audio thread saw it.
- **What is ready goes alone**, as `Command::RackModules`: the same settings, with the POWER the
  rack has at that moment. A song that became current while a module loaded has switched the rack
  off (`docs/master_rack.md`), and an instance that arrives must not switch it on.
- **With the command queue full** nothing is sent and nothing changes: the instances wait on the UI's
  side for the next call.
- **The garbage queue has room.** An instance comes back in the box of an update, and
  `GARBAGE_PER_COMMAND` counts that box already, also the one of an update that waits.
- **Closing.** cpal drops the callback, and all it holds, on its audio thread on Windows and Linux.
  So the callback gives its `Audio` back while it is dropped, and `output::Stream` frees it on the
  thread that closes the stream, instances and all.
- **The reset of a full rack.** When a song becomes current (`make_current`) the callback resets the
  rack, and every module's `orb_reset` runs in the next slice. With 24 modules, the worst of 100, in
  release on the machine of 1.2 (four runs): the reset 0.04 ms and the call after it 0.5 ms; if every
  `orb_reset` clears 1.9 MB, nearly all its fuel allows, that call takes 2.6 ms. A call of 1024 frames
  lasts 23.2 ms (`measure_the_reset_of_24_modules` in `crates/orb-player/tests/modules.rs`).

### 2.3 The time budget: fuel, and a clock for the whole rack [D]

Two limits work together: **fuel** ends every call and is the same everywhere, and the **overload
guard** keeps the rack in real time while it plays.

**Fuel** counts the instructions a module runs; when it runs out, the module traps. For the same
input and controls it gives the same verdict on every machine, live and in an export, and it needs
no timer thread. An epoch deadline watches the clock instead. In the benchmark an endless loop
under a deadline of three 1 ms ticks ran for 4.3 ms [4.1-55]; a million units of fuel stopped it
after 0.08 ms [0.06-0.17].

| Call | Budget |
|---|---|
| `orb_process(frames)` | 10,000 + 20,000 x frames (650,000 for 32 frames) |
| `orb_controls` | 500,000 |
| `orb_reset` | 2,000,000 |
| start function, `_initialize`, `orb_abi`, `orb_init`, `orb_layout` together | 1,000,000,000 (worker thread) |

For scale: the EQ of 1.2 uses 860 units per frame, about a 23rd of the budget. The
load of the example (3.6) uses 1,552 units, and that of orb's whole rack as one module, one of each
kind and a first block of 256 frames, 6.5 million: a 154th of its budget. A start function that
spends all of that budget in loads that each miss the cache took 10.8 to 12.6 s before it was stopped
(three runs, on a worker; `the_longest_start` in `crates/orb-modules/tests/host_compile.rs`).

**Bulk memory is inside the budget.** wasmtime 48 charges `memory.fill`, `memory.copy` and
`memory.init` 1 unit per byte, and the table versions 1 per element, **before** doing the work
(`VariableOperatorCost`, `wasmtime-environ` 48.0.12 `tunables.rs`). Measured with the settings of
1.4:

| One call | Fuel | Time, memory already touched |
|---|---|---|
| `memory.fill`, 16 MiB | 16,777,221 | 0.67 to 0.70 ms |
| `memory.copy`, 16 MiB less a byte, overlapping | 16,777,220 | 0.51 to 0.62 ms |
| either one with 650,000 units | trap | under 0.02 ms, and nothing written |

So bulk memory stays allowed, and the SDK needs no special compiler flag: it is on by default in
Rust's `wasm32-unknown-unknown` target. `orb_reset` cannot clear more than about 2 MB; a longer
line is cleared lazily, as the example of 3.6 does.

**Fuel does not bound the clock.** 32 frames of audio at 44,100 Hz last 0.73 ms by definition, and
the whole rack has to be ready within that time. Endless loops given the 650,000 units of one such
block ran for the times below before they trapped (measured: medians of three runs, and the range
of all 303 calls):

| Loop of | Time until the trap |
|---|---|
| additions | 0.14 to 0.15 ms [0.07-0.28] |
| fills of 1 byte | 0.67 to 0.98 ms [0.59-1.2] |
| square roots | 2.8 to 2.9 ms [2.8-3.7] |
| refused `memory.grow` | 6.1 to 7.1 ms [5.0-10.7] |
| loads that each miss the cache | **31 to 38 ms [10-64]** |

A loop that never ends is a fault by its fuel in its first call. The problem is a module that stays
just under the budget and returns, block after block. Higher prices for loads would punish every
honest delay line, so the clock is watched too. And even cheap instructions add up: 24 modules at
the full budget of additions need about 3.5 ms per block.

**The overload guard** watches the third-party modules of one rack together. It runs only when the
rack has a clock: a function that returns nanoseconds (`RackClock`), which the player gives it with
`MasterRack::set_clock`. orb-engine has none of its own, and an export gives none. The rule, with
all times in whole nanoseconds:

```
CAP   = 100_000_000                       // the most one module call counts
LIMIT = 200_000_000
debt: u64 = 0                             // one for the whole rack
used: [u64; 24] = 0                       // one for each third-party slot

module_call(m):                           // ONE orb_process, orb_controls or orb_reset of slot m
    t0 = clock();  result = the call;  t1 = clock()
    if result is a fault:                 // a trap, fuel, a negative return, a sample not finite
        fault(m, its reason);  forget(m);  return
    t = min(t1 - t0, CAP)                 // 0 if the clock went back
    debt += t;  used[m] += t
    if debt > LIMIT:
        w = the slot with the largest used; the lowest slot number of equals
        fault(w, "the rack ran out of time")
        debt = 0;  used = [0; 24]

end_of_slice(n):                          // ONCE per slice of n frames, after its last module
    debt = max(0, debt - n * 1_000_000_000 / 44_100)      // integer division: 725_623 for 32
    if debt == 0: used = [0; 24]

forget(m):                                // m faulted by itself, or left the rack
    debt = max(0, debt - used[m]);  used[m] = 0
    if debt == 0: used = [0; 24]

reset of the rack:  debt = 0;  used = [0; 24]             // before the modules' orb_reset
```

- **A call** is one entry into one module, not a callback of the audio device and not a 1024-frame
  call of the player. The cap keeps a computer that slept from looking like a slow module.
- **The audio counts once**: a slice of 32 frames pays 725,623 ns for the whole rack, however many
  modules ran in it.
- **After a stop** `w` is not called again. If its `orb_process` had already run in this slice, that
  output is good and is kept, and the dry signal starts with the next slice. If not, it starts
  with this one. The other modules go on in the same slice, with the debt at 0. If they are still
  too slow together, the debt grows again and a second one is stopped by the same rule.

Three examples, with slices of 32 frames and a clock that moves only inside `orb_process`:

| Modules, ms per slice | What happens |
|---|---|
| A takes 40 | after its call in slice 5 the debt is 197.1 ms, in slice 6 it is 236.4: A is stopped in slice 6, whose output is kept, and is dry from slice 7 |
| A 0.3, B 0.4, C 0.3, in that order | each slice adds 1.0 and pays 0.725623. In slice 727, after C's call, the debt is 200,197,702 ns. B has used the most (290.8 ms) and is stopped, although C ran last. A and C need 0.6 ms, so the debt is 0 after every later slice and nothing else is stopped |
| A takes 0.1, and once 3000 (the computer slept) | that call counts 100 ms. Nothing is stopped, and the debt is back at 0 after 160 slices, that one included |

- **What the user notices**: the sound breaks up while the debt builds, and comes back without that
  module. In real time, not audio time, that is about 0.24 s in the first example (6 slices of 40
  ms, which hold 4.4 ms of audio) and 0.73 s in the second (727 slices of 1.0 ms, which hold 0.53 s
  of audio). The module's plate shows FAULT with the reason and RESTART, and the status bar says
  `Tape Delay stopped: the modules need more time than there is`. A rack of 24 hostile
  modules needs up to 24 such rounds, about 6 s on the processor measured; the window works all
  the time, and changes to the rack are taken between two calls of 1024 frames.
- **The player's clock** is Rust's `Instant` from a first moment kept per thread: the system's
  monotonic counter (`QueryPerformanceCounter` on Windows, `clock_gettime` on Linux and macOS), with
  no allocation and no lock.
- **In real time** (`crates/orb-player/tests/modules.rs`, x86_64 Windows, 2026-12-30): a module that
  returns from every call with 603,000 of its 650,000 units used, nearly all of them loads that miss
  the cache, needs 12 to 41 ms per slice [11-75] and is stopped after 0.22 s, within the first call
  of 1024 frames; one of 0.0002 ms beside it goes on. Of two that last 0.45 ms each, one is stopped
  after about 1.0 s and the other goes on.
- A rack whose modules together need less time than the audio lasts, slice after slice, is not
  stopped, however high its load. An overload by the built-in modules is as today: the guard does
  not see them.
- **In an export or `orb render` there is no guard**: time does not matter there, and the result
  must not depend on the computer. So a module the guard stopped live does play in an export; the
  table of section 10 says where the user is told.
- Epochs are not used: checked after each call, the guard overshoots by one call at most, and epochs
  would need a thread that ticks.

The plate also shows the module's share of the call's time (**LOAD**, in percent): `ExtMeter::load`,
1.0 for all the time the call's audio lasts, and none without a clock.

### 2.4 Faults [D]

There are two kinds of **fault**:

- **Its own**: a trap (a bad memory access, `unreachable`, a division by zero, a stack overflow), an
  exhausted budget of fuel, a negative return from `orb_process` (the other two return nothing), or
  a sample that is not finite. A sample beyond the largest 32-bit float (3.4e38) counts as not
  finite: it would become infinite in a module after it.
- **A guard stop**: the overload guard of 2.3 took the module out. The module did nothing wrong, and
  its last output is good.

What follows is the same for both, except where it says otherwise:

1. The slice in which its own fault happens is replaced whole by the **dry signal**: the module's
   aligned main input (2.5), delayed by the module's latency. After a guard stop the
   dry signal starts where 2.3 says.
2. The module is not called again. It passes the dry signal with the same delay, so the rack's
   timeline does not move. Its other outputs are silent.
3. The state goes out with the meters (`ModuleMeters::ext`, by slot): `ExtStatus::Stopped` with the
   reason, `ExtReason::Fault(ExtFault)` or `ExtReason::Guard`, and the song's position. The plate
   shows `FAULT` with the reason and a **RESTART** button, and the status bar says it once: `Tape
   Delay stopped: it ran too long`.
4. RESTART makes a new instance on the worker and sends it as an update. In the player nothing
   restarts alone: not when the rack is reset, nor when the module is switched off and on. An
   export makes its own fresh instances (section 10).

- **The step.** Going from the module's output to the dry signal is a jump. The rack fades it over
  64 frames from the last output sample of each channel, which it keeps, with the curve of a plan
  change's duck. A module that fails before its first sample is dry at once.
- **Allocations.** Processing allocates nothing. A trap makes wasmtime allocate its error value
  (3 allocator events measured with these settings; the faulting call took 1 to 13 us). This
  happens at most once per instance and is the one exception to the rule, like the error text of
  the output's error callback. The value is freed on the UI thread with the instance. A guard stop
  allocates nothing.
  The rack's own part is tested: with modules in Rust, a fault makes 0 events (`ext_no_alloc.rs`,
  `no_alloc.rs`). With a WebAssembly module in a slot (`crates/orb-modules/tests/host_no_alloc.rs`)
  every kind of trap makes 3 events in the faulting call and 0 in every call after it; the test
  allows 4. Through the player it is the same (`no_alloc.rs`), and a negative return or a sample
  that is not finite makes none.
- **What the module says.** The meters carry a number only. `Instance::fault_note`, taken before
  the instance goes into its slot, is where the host writes the trap's name and the module's
  message (3.3), through atomics and without a lock; any thread reads it. A sample that is not
  finite is found by the rack, so there is no text for it.

### 2.5 Latency and several inputs [D]

- The latency of a module is a constant of its manifest, 0 to 4096 frames. It counts in the path as
  a built-in module's does (`docs/modular_rack.md` 5).
- `COMP_LINE` goes from 2048 to 8192 frames. The mixers' 16 lines and ORB-ClassComp's 4 grow
  from 640 KiB to 2.5 MiB. A patch in which some path could add up to more than 8,000 frames
  (`MAX_PATH_LATENCY`), with every module on, is refused with the new `PatchError::LatencyFull`,
  whether an insert, a move or a cable would make it; nothing changes then. The built-in modules
  alone reach 1,184 at most.
- A module with more than one input gets each input on a compensation line, as the mixer does, so
  they arrive in time with each other. The lines are in the slot, made off the audio thread.
- **ON/OFF.** Every module has a switch `active`, drawn by orb. Off, the module is out of the path:
  no call and no latency of its own. Its main output is its **aligned** main input bit for bit:
  with one input, the input as it comes; with several, the main input on its compensation line,
  so as late as the latest of the module's inputs. Switched on again it is reset
  first. With a CV cable on `active` the module stays in the path while the cable has it off: it
  is not called, and the dry signal goes through the same delay (`docs/modular_rack.md` 5.3).
- **Coming back on** in the middle of the audio, a module that was reset has nothing in its delay
  yet. The dry signal goes on for as many frames as the module's latency, and then fades to the
  module over 64. A module that comes into the rack plays at once: the duck covers it.
- The module starts again (`reset`) when it is switched on, when POWER is, and when the rack is
  reset for another song; one that stopped does not.

### 2.6 Denormals [D]

WebAssembly always computes denormals exactly, whatever the host thread's mode, and orb's audio
thread sets none. A filter that decays into denormals can get slower: with the EQ fed a signal of
1e-310, the slowest 1 % of the blocks took 14 us or more in wasmtime [10.5-15.2], against 7.7 us
with normal audio (the median did not rise). The module avoids them; the SDK has `flush(x)` and
filters that use it, and `orb module check` times a decaying tail (9.3). The rack puts a 0 in place
of each denormal sample a module puts out, so it does not slow the modules after it.

## 3. The ABI, version 1.0

This section is the whole contract between orb and `dsp.wasm`. A module that follows it needs
nothing from the SDK. **Must** is checked; a module that breaks it is not loaded or faults.

### 3.1 The file

- `dsp.wasm` is a core WebAssembly module (not a component) of at most 8 MiB.
- It **must not** import anything: no WASI, no functions, no memory.
- Allowed beyond WebAssembly 1.0: mutable globals, sign extension, saturating float-to-int, multiple
  values, bulk memory, reference types (`funcref` only) and fixed 128-bit SIMD. Not allowed:
  `externref` anywhere, threads, relaxed SIMD, 64-bit memory, several memories, tail calls,
  exceptions, garbage collection, and what is not named here (for example extended constant
  expressions and typed function references).
- It **must** export its linear memory as `memory`: one, 32-bit, not shared. Its size, now and at
  any later time, is at most **16 MiB** (256 pages). It may grow until `orb_init` returns. After
  that `memory.grow` returns -1.
- Its tables hold at most 10,000 elements, all of them together.
- Its code is within the limits of the table below, which bound the time and the memory of the
  compiler. A compiled module does not come near them: the code of orb's own rack, all kinds
  together, uses a fifth of the work and 54 KB for its largest function.
- Numbers in memory are little-endian. A **pointer** is a byte offset into `memory`, as `i32`
  (unsigned).

| Limit on the code [D] | |
|---|---|
| Functions / function types | 20,000 / 5,000 |
| Data segments / element segments | 5,000 / 5,000 |
| Bytes / parameters and locals of one function | 128 KiB / 2,000 |
| Units of work of one function / of all | 5,000,000 / 16,000,000 |

The size of the file does not bound the compiler. Before these limits 8 MB of loops in each
other, or of loads that each use the one before, took about two minutes, and the loads 1.6 GB.
So orb estimates the **work** before it compiles (`crates/orb-modules/src/host/check.rs`): 256
units for a function and 24 for an instruction; 1 for each local, operand and result; 8 instead of
1 for each value a call moves; every local again for each branch, block or `br_table` target; and
16 times the locals, the values and the depth of nesting for each loop. Of the modules
tried that pass, the slowest to compile (chained loads) took 14.4 s, with a peak of 583 MB, and the
one with the highest peak (chained conversions) took 1.27 GB and 12.7 s (x86_64 Windows, on a worker,
measured with `crates/orb-modules/tests/host_compile.rs`); orb's own rack as one module took 0.6 s.

### 3.2 Exports

All are required. Exports with other names are ignored; names that begin with `orb_` are reserved.

| Export | Type | Meaning |
|---|---|---|
| `orb_abi` | `() -> i32` | the ABI version it was built for: `major << 16 \| minor`, `0x00010000` for 1.0 |
| `orb_init` | `(f64 sample_rate, i32 max_block) -> i32` | prepares everything; 0, or an error of 3.5 |
| `orb_layout` | `() -> i32` | a pointer to the layout of 3.3 |
| `orb_reset` | `() -> ()` | back to the state right after `orb_init`: no tails, phases at their start |
| `orb_controls` | `(i64 changed) -> ()` | control values changed; bit `k` is control `k` |
| `orb_process` | `(i32 frames) -> i32` | runs one block; 0, or an error of 3.5 |

An export `_initialize` of type `() -> ()` is optional, for toolchains that run constructors there.
A WebAssembly **start function** is allowed too.

**The order of the calls.** The start function runs first, by itself, while the module is
instantiated. Then, once each: `_initialize`, `orb_abi`, `orb_init`, `orb_layout`, `orb_reset`.
All of these up to `orb_layout` share one budget of fuel (2.3), so a start function that never ends
fails the load. A module that has both must not do its set-up twice.
Then `orb_controls` with a bit set for every control, and from there any number of `orb_process`,
`orb_controls` and `orb_reset`. After an `orb_reset` the next call is `orb_controls` with every
bit set. orb never calls two functions of an instance at once. The thread can change between
calls. After a negative result of `orb_init` or a fault, the instance is thrown away.

**Arguments.**

- `sample_rate` is in Hz. orb's rack always runs at 44100. A module may refuse others with -1.
- `max_block` is the most frames `orb_process` will ever get, from 1 to 4096. orb passes 32 today.
  A module may refuse a value above 256 with -2, and must take every value up to 256.
- `frames` is 1 to `max_block`, and **changes from call to call**. With the controls still, cutting
  the same audio into other blocks **must not** change any output sample by more than **1e-9**
  (rounding, for example of a filter computed per block). `orb module check` tests it (9.3). The
  same audio in the same blocks gives the same bits.

### 3.3 The layout and the shared memory

`orb_layout` returns a pointer, aligned to 4, to this structure of twelve `u32`:

| Offset | Field | Points to |
|---|---|---|
| 0 | `size` | not a pointer: the size of this structure in bytes, 48 in ABI 1.0 |
| 4 | `audio_in` | the input buffers; 0 if the module has no input |
| 8 | `audio_out` | the output buffers |
| 12 | `controls` | `f64[number of controls]`; 0 if there are none |
| 16 | `meters` | `f64[number of meters]`; 0 if there are none |
| 20 | `transport` | the transport of the table below; 0 if the module does not want it |
| 24 | `message` | 256 bytes of text for errors; 0 if there is none |
| 28 to 47 | reserved | 0 |

Every pointer other than `message` **must** be a multiple of 8, and every region **must** lie inside
the memory. Regions **must not** overlap. orb reads the structure once, after `orb_init`: the
places are fixed for the life of the instance.

**Audio.** Samples are `f64`, full scale ±1.0, and values beyond it are legal. Every port is stereo.
Channel `c` (0 left, 1 right) of port `p` (its position in the manifest, from 0) begins at

```
audio_in  + 8 * max_block * (2 * p + c)
audio_out + 8 * max_block * (2 * p + c)
```

so a port takes `16 * max_block` bytes. Before a call orb writes the first `frames` samples of each
input channel; the module writes the first `frames` samples of each output channel. The rest of
a buffer is undefined. A port without a cable gets silence, and its output is ignored. The module
may use its input buffers as work space.

**Controls.** One `f64` per control, in the manifest's order, in the control's own unit and always
within its range. A switch is 0.0 or 1.0; a stepped control is the number of its step, from 0.0.
CV cables are already in the value. orb writes the changed values and then calls `orb_controls`
before the next `orb_process`. While a cable moves a control that is every 32 frames, so a module
smooths what would click. `active` is not in this list: the module never sees it.

**Meters.** One `f64` per meter, in the manifest's order, written by the module in `orb_process`.
orb reads them after each call and never writes them.

**Transport**, 32 bytes, written by orb before each `orb_process`:

| Offset | Type | Field |
|---|---|---|
| 0 | `u32` | flags: bit 0 set while the song plays; the others are 0 |
| 4 | `u32` | reserved, 0 |
| 8 | `f64` | tempo in beats per minute |
| 16 | `f64` | song position of the block's first frame in ticks: 192 per beat, 768 per bar |
| 24 | `f64` | reserved, 0 |

While the song is stopped the position stays and audio still runs.

**Message.** Text in UTF-8, ended by a zero byte, at most 255 bytes. orb reads it after a negative
result or a trap and shows it with the fault. After a negative result of `orb_init` orb calls
`orb_layout` only to find the message, so that function **must** work then. Nothing of the layout
has been checked at that point, so orb first checks that the 48 bytes of the structure and the 256
of the message lie inside the memory (added in 64 bits, so they cannot wrap). If not, or if this
call traps, there is no text and only the number is shown. Text without a zero byte ends at 255
bytes, and bytes that are not UTF-8 are replaced.

### 3.4 What orb checks when it loads a module

In this order; the first failure stops the load, and its reason goes to the module's cell (4.5):

1. The file's size, the WebAssembly validation, the allowed features, no imports, and the limits
   of 3.1 on the code. All of this before anything is compiled; then the compile.
2. The exports and their types, the limits of the memory and the tables (1.4), the data and element
   segments fit in them, and the start function ends within the budget. (An access out of bounds
   here is reported as `segments or start function`: the runtime does not say which it was.)
3. `orb_abi`: the same major as orb's, a minor not above orb's, and equal to the manifest's `abi`.
4. `orb_init(44100.0, 32)` returns 0, within its budget and the memory limit.
5. The layout: `size` at least 48, alignment, regions inside the memory and apart from each other,
   a non-zero pointer for everything the manifest declares.

### 3.5 Results and errors

| Value | Name | Meaning |
|---|---|---|
| 0 | `ORB_OK` | done |
| 1 and above | | reserved; orb 1.0 takes them as 0 |
| -1 | `ORB_E_SAMPLE_RATE` | `orb_init`: this sample rate is not supported |
| -2 | `ORB_E_BLOCK` | `orb_init`: this `max_block` is not supported |
| -3 | `ORB_E_MEMORY` | not enough memory |
| -4 | `ORB_E_INTERNAL` | anything else |
| -5 to -99 | | reserved |
| -100 and below | | the module's own; orb shows the number and the message |

### 3.6 A complete module without the SDK

`acme.tapedelay`, a stereo tape echo, in Rust. It was compiled with `cargo build --release --target
wasm32-unknown-unknown` (`crate-type = ["cdylib"]`, `panic = "abort"`) and run during task-218 by a
small host with the settings of 1.4. The host checked the exports and their types, no imports, the
major version, the refusal of a wrong sample rate, and the layout (alignment, limits, no overlap).
With blocks of 32, 7, 1 and 25 frames an impulse came back after 350 ms, and a frame cost at most
371 units of fuel. The manifest is in 4.4.

The `dsp.wasm` in the repository (`crates/orb-modules/tests/fixtures/acme.tapedelay`), which the
tests of the host run, was made from this code (`tapedelay.rs` beside that folder) by rustc 1.99.1
alone, without cargo:

```text
rustc --edition 2024 --target wasm32-unknown-unknown --crate-type cdylib \
    --crate-name tapedelay -C opt-level=3 -C panic=abort -C lto=fat -C codegen-units=1 \
    -C strip=symbols -o acme.tapedelay/dsp.wasm tapedelay.rs
```

```rust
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
```

### 3.7 How the ABI changes

- **Minor** (1.0 to 1.1): only additions a 1.0 module does not notice: optional exports, layout
  fields after the last one (the module's `size` says which it has), transport fields and flags in
  the reserved places, new positive results. An orb with ABI 1.n runs every module of 1.0 to 1.n.
- **Major**: anything else. An orb may keep running older majors. A module for an unknown major is
  listed as "needs a newer OpenRB-338" and treated as missing (5.4).
- The budgets of 2.3 and the limits of 6.4 can only grow within a major.

## 4. The manifest, `module.toml`

TOML in UTF-8, at most 64 KiB (read with the `toml` crate; a byte order mark is passed over). A
module author writes TOML 1.0. Where a number is asked for, an integer will do. A text that orb
shows (a name, a label, a step, a unit, the author, the description) has no control character and
no character that turns the direction of text, and one that is required is not only spaces.

### 4.1 Top level and `[module]`

| Key | Type | Rule |
|---|---|---|
| `format` | string | `"orb-module"` |
| `manifest` | integer | 1; the version of this file's layout. A higher one is refused |
| `module.id` | string | `vendor.name`, equal to the folder's name (4.2) |
| `module.name` | string | 1 to 24 characters, shown on the plate |
| `module.version` | string | `MAJOR.MINOR.PATCH`, Semantic Versioning 2.0, no suffix |
| `module.abi` | string | `"1.0"`: what `orb_abi` returns |
| `module.author` | string | 1 to 64 characters |
| `module.license` | string | an SPDX expression, or `"LicenseRef-..."`; the text is in `LICENSE`. With the SDK: GPL-3.0-only or compatible with it (9.4). A load checks only the expression's form, not its ids |
| `module.description` | string | optional, at most 200 characters |
| `module.homepage` | string | optional, an `https://` address; shown as text, never opened by orb alone |
| `module.latency` | integer | 0 to 4096 frames at 44100 Hz; 0 if left out |

### 4.2 The id

`vendor.name`: each part is 2 to 32 characters, starts with a lower-case letter, and has only
`a`-`z`, `0`-`9` and `-`. It never changes: songs find the module by it.

- **Reserved vendors**: every built-in key's first word (`lfo`, `input`, `eq`, `stereo`, `vinyl`,
  `bitcrush`, `rotary`, `saturation`, `compressor`, `classcomp`, `limiter`, `mixer`, `splitter`,
  `sub-clean` and `sub_clean`), the ports' and outputs' (`master-in`, `master-out`, `master_in`,
  `master_out`, `lfo1`, `lfo2`, `sum`), the
  four machine modules' (`machine`, `machine_303a`, `machine_303b`, `machine_808`,
  `machine_909`), and `orb`, which is this project's own. orb cannot tell who wrote a module, so
  it loads no `orb.` module at all.
- **Names Windows cannot have as a folder** are refused as a vendor: `con`, `prn`, `aux`, `nul`,
  `com1` to `com9`, `lpt1` to `lpt9`.

### 4.3 Ports, controls, meters, panel

The order of the entries is the order in the ABI. A **key** is 1 to 32 characters, starts with a
lower-case letter, and has only `a`-`z`, `0`-`9` and `_`. It is unique in its list and frozen once
published, as the built-in keys are.

**`[[input]]`** (0 to 4) and **`[[output]]`** (1 to 2): `key`, and `label` (1 to 12 characters,
printed at the jack). The first input and the first output are the **main** ones: auto-routing
cables them (`docs/modular_rack.md` 4), and with the module off the main input, aligned with the
others (2.5), goes to the main output. A sidechain is an input like any other: the user cables
MASTER IN's 808 or 909 key output to it, and orb keeps it in time. The manifest does not say that
an input is a key, so orb takes every input as audio: a machine cabled to one leaves ReBirth's mix,
also where the module only listens to it. Only the KEY IN of ORB-ClassComp leaves it there
(`docs/modular_rack.md` 15). A module without inputs is a source; off, it is silent.

The four fixed machine modules (303 A, 303 B, 808, 909; `docs/modular_rack.md` 13) are orb's own and
no third-party module can be or replace one. Their outputs go into any module's input like another
module's, clean and with no latency; auto-routing never uses them, so an inserted module is never
cabled to one.

**`[[control]]`** (0 to 64):

| Key | Kinds | Rule |
|---|---|---|
| `key` | all | not `active`, which is orb's switch |
| `label` | all | 1 to 10 characters, unique; printed at the control and its CV jack |
| `kind` | all | `"continuous"`, `"switch"` or `"stepped"` |
| `min`, `max` | continuous | finite, `min < max`, each at most 1e9 in size |
| `default` | all | in the range; `true`/`false` for a switch; a step's number from 0 for a stepped one |
| `curve` | continuous | `"linear"` (if left out) or `"log"` (needs `min > 0`): how the knob and CV move it |
| `steps` | stepped | 2 to 64 strings of 1 to 12 characters, the names of the positions |
| `unit` | continuous | optional, at most 6 characters, shown after the value |
| `scale` | continuous | optional, 1.0: the value is shown multiplied by it. The ABI gets the plain value |
| `decimals` | continuous | optional, 0 to 3; 1 if left out |
| `cv` | all | optional, `true`: `false` leaves the control without a CV jack |

CV follows the rule of the built-in controls (`params::apply_cv`): a cable moves a continuous
control by `cv * trim` of its whole range in its curve, a switch toggles, a stepped control steps.
Any LFO output can go to any control with a jack, and to `active`.

A step's name is used once (5.3 saves it by name). `scale` is not 0 and, like `min` and `max`, at
most 1e9 in size. A key of another kind (`min` on a switch) is an unknown key (4.5).

**`[[meter]]`** (0 to 8): `key`, `label`, `min`, `max` (as a control's) and `hold`: `"max"` shows
the largest value of a 1024-frame call, `"last"` the newest. All five are required, and a meter's
label is 1 to 10 characters, unique among the meters.

**`[panel]`**: `height`, and the parts, `[[panel.part]]`, of section 7. The whole table may be left
out when there is no `panel.svg` (7.1).

### 4.4 The example's manifest

```toml
format = "orb-module"           # always this text
manifest = 1                    # the version of this file's layout

[module]
id = "acme.tapedelay"           # the folder's name; never changes
name = "Tape Delay"             # on the plate, in the column and in messages
version = "1.2.0"               # of the module, semantic versioning
abi = "1.0"                     # the ABI it was built for
author = "Acme Audio"
license = "GPL-3.0-only"        # an SPDX expression; free software (9.4)
description = "A stereo tape echo with a soft, darkening repeat."
homepage = "https://example.com/tapedelay"
latency = 0                     # frames the output is late, at 44100 Hz

[[input]]
key = "in"
label = "AUDIO IN"

[[output]]
key = "out"
label = "AUDIO OUT"

[[control]]
key = "time_ms"
label = "TIME"
kind = "continuous"
min = 20.0
max = 2000.0
default = 350.0
curve = "log"
unit = "ms"
decimals = 0

[[control]]
key = "feedback"
label = "FEEDBACK"
kind = "continuous"
min = 0.0
max = 0.95
default = 0.4
unit = "%"
scale = 100.0                   # shown as value * 100
decimals = 0

[[control]]
key = "tone_hz"
label = "TONE"
kind = "continuous"
min = 500.0
max = 16000.0
default = 5000.0
curve = "log"
unit = "Hz"
decimals = 0

[[control]]
key = "mix"
label = "MIX"
kind = "continuous"
min = 0.0
max = 1.0
default = 0.3
unit = "%"
scale = 100.0
decimals = 0

[[control]]
key = "freeze"
label = "FREEZE"
kind = "switch"
default = false

[[meter]]
key = "wet"
label = "WET"
min = 0.0
max = 1.0
hold = "max"

[panel]
height = 104                    # of panel.svg: its viewBox is "0 0 840 104"

[[panel.part]]
kind = "knob"
control = "time_ms"
x = 60.0
y = 44.0
size = 42.0

[[panel.part]]
kind = "knob"
control = "feedback"
x = 150.0
y = 44.0
size = 42.0

[[panel.part]]
kind = "knob"
control = "tone_hz"
x = 240.0
y = 44.0
size = 42.0
body = "parts/tone_body.svg"    # its own art, instead of the rack's knob
pointer = "parts/tone_pointer.svg"

[[panel.part]]
kind = "knob"
control = "mix"
x = 330.0
y = 44.0
size = 42.0

[[panel.part]]
kind = "switch"
control = "freeze"
x = 430.0
y = 44.0

[[panel.part]]
kind = "meter"
meter = "wet"
x = 620.0
y = 44.0
w = 200.0
h = 12.0
```

The manifest names three drawings, `panel.svg` and the two files of the TONE knob. They are in 7.3.
task-248 uses this module as its test, and task-255 ships it, finished, as the example.

A stepped control looks like this:

```toml
[[control]]
key = "mode"
label = "MODE"
kind = "stepped"
steps = ["CLEAN", "WORN", "BROKEN"]
default = 1                     # WORN; the ABI gets 1.0
```

### 4.5 Validation, and what a bad manifest does [D]

- orb checks the whole file and reports **every** problem, each with its key, what was found and
  what was expected (as `orb song check` does). `orb module check` prints the same list.
- The list of one file is cut at **100 problems**. A warning is listed only while the list holds
  fewer than 50 lines, so that errors have room. When anything was left out, one more line says
  how many.
- An error leaves the module out of the rack. It keeps its cell in the module column, dimmed, with
  the first problem in the tooltip. A song that uses it treats it as missing (5.4). The app and
  the other modules are not affected.
- An unknown key is a **warning**, not an error, so a manifest can carry notes and later versions
  can add optional keys. A value of the wrong type or out of range is always an error.
- Two folders cannot have the same id: an id is lower case and must equal its folder's name byte for
  byte. A folder `Acme.TapeDelay` beside `acme.tapedelay` is an error by itself, for its name.

**Presets.** `presets/*.toml`, at most 64 files of 64 KiB: `format = "orb-module-preset"`, `id`,
`name`, and a table `controls` by control key. Missing controls take their default, unknown ones are
ignored. The plate lists them in a PRESET menu, as ORB-EQ1 and ORB-Vinyl have; `active` is not
part of a preset.

- `id` is the module's id and `name` is 1 to 24 characters, used by one preset only. A value is a
  number in the control's range, `true` or `false` for a switch, and for a stepped control the
  step's name or its number.
- A preset with an error is left out of the menu and reported; **the module still loads**. The
  files are read in the byte order of their names, the first 64 of them.
- A scan does not read the presets (6.2).

## 5. Keys and files

### 5.1 Instance keys [D]

| | First copy | Second copy |
|---|---|---|
| Instance | `acme.tapedelay` | `acme.tapedelay#2` |
| Control | `acme.tapedelay.time_ms` | `acme.tapedelay#2.time_ms` |
| Its switch | `acme.tapedelay.active` | `acme.tapedelay#2.active` |
| Port | `acme.tapedelay.in` | `acme.tapedelay#2.in` |

The rules are the built-in ones (`docs/modular_rack.md` 7.2): the first copy has no number, `#1` is
read and never written, and a number stays with its copy.

**No clash, now or later.** No built-in instance key has a dot and every third-party one has exactly
one, so an entry of `rack` tells them apart. In a control key, the first word decides: a built-in
unit's key means a built-in control, anything else a third-party one. A vendor cannot have an
underscore, so every built-in unit added from now on has a key **with** one (`orb_chorus`). The
frozen list (`FROZEN_KEYS`, `keys_never_change`) does not change. The word `sub-clean` is reserved
only to avoid confusion with version 3's `sub_clean`.

Third-party controls are not rows of `PARAMS`, which is static. A CV cable's target
(`RackCvCable::to`) is a `CvTarget`: a `ParamRef`, or an `ExtParam` with a slot and
`ExtControl::Active` or `Nth(k)`. `to_norm`, `from_norm` and `apply_cv` are in `ControlSpec`, a plain
description of a control (range, curve, kind) that both use. The engine knows no keys of these
modules: the files translate them (5.2).

Sections 5.2 to 5.4 are in `crates/orb-cli/src/rack_file.rs` and `rack_file/ext.rs` since task-252.
The reader takes a `Registry` of orb-modules (`from_text_with`, `read_rack_with`) and returns,
beside the settings, a `RackModules`: by slot, each module's keys, its state and what the file held
of it. The writer needs it (`to_text_with`, `write_rack_with`). In the app only the file browser
scans the folder, for the facts of the selected song (task-276). Opening a song does not until
task-253, so it reads every module as not installed.

### 5.2 `.rbr` version 5 [D]

Version 4 readers drop an unknown entry of `rack` with its cables, so saving again would lose the
module. A file with a third-party module is therefore **version 5**, which they refuse. A rack
without one is still written as version 4, so older versions of the app read it. In version 5
everything of version 4 stays, plus:

```toml
format = "OpenRB-F38 Master Rack"
version = 5
rack = ["lfo", "eq", "acme.tapedelay", "acme.tapedelay#2", "limiter"]

["acme.tapedelay"]                # one table per copy, by instance key
name = "Tape Delay"               # for the message if it is not installed
module_version = "1.2.0"          # the version that saved it
inputs = ["in"]                   # the ports' keys, in order
outputs = ["out"]
active = true
[ "acme.tapedelay".controls ]     # every control, by key, in its own unit
time_ms = 350.0
feedback = 0.4
tone_hz = 5000.0
mix = 0.3
freeze = false                    # a switch
# mode = "WORN"                   # a stepped control: the step's name

["acme.tapedelay#2"]
name = "Tape Delay"
module_version = "1.2.0"
inputs = ["in"]
outputs = ["out"]
active = false
[ "acme.tapedelay#2".controls ]
time_ms = 125.0
feedback = 0.6
tone_hz = 2500.0
mix = 1.0
freeze = false

[[audio]]
from = "eq.out"
to = "acme.tapedelay.in"

[[cv]]
from = "lfo1.out1"
to = "acme.tapedelay.time_ms"
trim = 0.2

[cv_trim]
"acme.tapedelay.time_ms" = 0.2
```

(The example leaves out the built-in modules' tables and the other cables.) Everything a module can
save is in its controls: ABI 1 has no other state.

- **Which version a file gets** depends on the rack alone: 5 while it has a third-party module,
  running or missing, else 4, byte for byte as before task-252. Taking the last module out makes
  the next save a version 4 file.
- **An older app** refuses a version 5 file (`the preset is version 5; this app reads up to 4`), and
  a song beside one plays with the rack in bypass. Such an app writes `NAME.rbr` again whenever it
  saves the song, over the file it could not read: the modules are then lost. Nothing in the file
  can prevent that.
- **The reader takes at most 4 MiB** (24 modules of 64 controls are under 1 MiB).

### 5.3 Reading, and another version of the module [D]

- Values are clamped to the installed manifest's ranges. A missing control takes its default.
- **The same major version** (for `0.x`, the same `0.x`), newer or older: the module runs. A control
  the installed version does not know is kept in the file and counted in the message.
- **Another major version**: controls may mean something else, so the module is not run. It is
  treated as missing, and the message names both versions. Its plate has a button **USE** with the
  number of the installed version (`USE 2.0.1`), which runs that one with the values it
  understands: known keys clamped to its ranges, the rest at their defaults. Undo takes it back.
- The step of a stepped control is saved by name, so steps can be reordered; an unknown name gives
  the default.
- **What the file holds stays until the control is moved.** A value out of the installed range, or
  a step the installed version does not have, is written back as long as the control still has what
  it was read as. A moved control is written as it is (not rounded to three decimals, as the
  built-in ones are).
- **A CV cable or a trim on a control the installed version lacks**, or has without a CV jack, is
  kept aside and written back, while its LFO is in the rack and nothing else is plugged into that
  output. It is not in the patch, so its output's jack shows as free. In the `cv` array a kept
  cable is written after the plugged ones: its place among them is not kept. If a new cable is
  plugged into its output, the file is saved without the kept one and the status bar says so
  (`1 kept CV cable not saved: its LFO output has another cable`); the app still holds it, so a
  save after the new cable is unplugged writes it again, until the rack is read anew.
- **Treated as missing for the same reason as another major version**: a file whose
  `module_version` is no version; a module with an audio cable on a port the installed version does
  not have (an older minor version can lack one); and, when a newer version's latency would make a
  cable of the file delay more than the limit of 6.4, every module with latency. So no cable is
  lost. A file without `module_version` runs.

### 5.4 A missing module [D]

- It keeps its place, its plate, its cables and its number. It passes the main input to the main
  output as it comes, without aligning it with the other inputs: the compensation lines belong to
  the instance. Its other outputs are silent.
- **It adds no latency**, like a module switched off (2.5), whatever the real module has. The `.rbr`
  therefore does not store the latency: it always comes from the installed manifest. (A module that
  faults while it plays does keep its delay, so the timeline does not jump: 2.4.)
- Its ports are the table's `inputs` and `outputs`; a table without them takes the ports its
  cables name. Its controls, for the CV cables, are the keys of its `controls` table and of the
  cables and trims that point at it.
- **Its ports and controls are limited** as an installed module's are: the first 4 names of
  `inputs` and the first 2 of `outputs`, and at most 64 controls. A module for which neither
  names an output has one, `out`. A cable to a port past the limit is dropped and counted; a CV
  cable or trim past the 64th control is kept aside as above.
- Its table is kept as it was read (a `toml::Table` beside the rack) and written back, with the CV
  cables and trims that point at it. The file it is saved to keeps every value and unknown key;
  comments and formatting are lost, as in any `.rbr` today.
- The plate is a plain one with the name, `NOT INSTALLED` and the version the file wants. It can be
  moved, cabled and removed. The status bar says it on load: `1 module not installed:
  acme.tapedelay 1.2.0`, or for another version `... acme.tapedelay 1.2.0 (2.0.1 is installed)`.
- **Export**: with a module missing the app asks before it exports, because the file will not sound
  like the song. Section 10 has the question, and what happens with a stopped module.

## 6. Where modules live and how they load

### 6.1 The folder [U] (task-246, 2026-12-22)

`ORB_MODULES_DIR` if set, else the folder `modules` beside `ui.toml` (`settings::default_file`:
`%APPDATA%\OpenRB-338\modules`, `~/Library/Application Support/OpenRB-338/modules`,
`~/.config/OpenRB-338/modules`). `--modules-dir` of the `orb` commands wins over both. The module
column has **OPEN FOLDER** and **RESCAN**. To install a module the user puts its folder there.

```
modules/
  acme.tapedelay/
    module.toml        required
    dsp.wasm           required
    LICENSE            required
    panel.svg          optional: the module's own panel (7.1)
    parts/*.svg        optional: the panel's own knobs (7.3)
    presets/*.toml     optional
```

The name differs from `ORB_MOD_DIR`, the folder of ReBirth **mods**, on purpose: mods change
ReBirth's drum samples and panel, modules are effects of the Master Rack.

### 6.2 Loading [D]

1. **At start**, on a worker thread: list the folders, read and check each `module.toml`, and look
   at the sizes of the other files. The registry, sorted by id, goes to the UI. The window never
   waits for it.
2. **At the first need of a module's art** (the column shows it, or a rack asks for the module,
   whichever comes first): read and check its drawings (7). A rack **never gets a module whose
   drawings were not checked**: a list shows only a module's id, name, author, version, license,
   problems and state (not checked yet, good or bad), and its manifest and drawings come only
   from `Registry::get` or `ModuleEntry::checked` of orb-modules, which do the check. A failure
   is remembered until the next scan; from then on the module is invalid like one with a bad
   manifest, and a song or rack that uses it treats it as **missing** (5.4), with the file's name.
3. **When a rack first needs a module**: after 2, compile and check it (3.4).

RESCAN repeats step 1. The modules in the rack keep the version they run until they are removed or
the song is opened again. A song opened during the scan waits for it before it calls a module
missing.

**No link is followed**, wherever it points (a symbolic link, or a Windows junction): a link in
place of a module's folder, of a file or of `parts/` or `presets/` is a problem of that module.
The modules folder itself may be a link. A file is also opened without following a link put in
its place after that check; a link put in the place of a folder above it (`parts/`) during a read
is not detected. Files in the modules folder and names that begin with a
dot are passed over. Of a modules folder or a `presets/` with more than 4,096 entries, the first
4,096 in byte order are listed. A default folder that is not there is an empty one; a folder
asked for by `--modules-dir` or `ORB_MODULES_DIR` must be there.

### 6.3 In the module column [D] (task-246)

After the built-in kinds comes a heading **THIRD PARTY** and one cell per module: the front drawn
small, the name, the author and the count, dragged like any other.

### 6.4 Limits [D]

| | Limit |
|---|---|
| Copies of one module | 4, as the built-in kinds |
| Modules in the rack | 24 in all, third-party ones included |
| Modules in the folder | 256; the rest are reported |
| `dsp.wasm` / `module.toml` / `panel.svg` / each part | 8 MiB / 64 KiB / 512 KiB / 128 KiB |
| The code of `dsp.wasm` | the table of 3.1 |
| Memory per copy | 16 MiB, so 384 MiB for a full rack at worst |
| Inputs / outputs / controls / meters | 4 / 2 / 64 / 8 |
| Panel parts / presets (of 64 KiB each) | 256 / 64 |
| Latency | 4096 frames a module, 8,000 a path |

## 7. The panel

### 7.1 The front

The plate is orb's: the frame, the screws, the texture the user chose, and the title row with the
name, the copy's number, PRESET, LOAD, and the ACTIVE switch (`unit_with`,
`crates/orb-ui/src/masterrack.rs`). So every module is moved, removed and switched the same way.
Under the title row the module has a **panel** of 840 units by its own height. A unit is a point
at a zoom of 1x. x goes right and y goes down from the panel's top left corner.

**Whose skin** [U] (the user, 2026-12-22). A module may bring its own art, all or in part, and what
it does not bring is the rack's:

| The module has | Its panel | Its knobs |
|---|---|---|
| `panel.svg` | its own, the same with every position of the SKIN button | see the next rows |
| no `panel.svg` | the rack's plate, as a built-in module's; the SKIN button changes it | see the next rows |
| a knob with `body` and `pointer` | | its own, the same with every skin |
| a knob without them | | the rack's own knob, which follows the skin and TEXTURE |
| orb's four machine plates (task-275) | their own, in the style of each machine's section of the default panel, the same with every position of the SKIN button | their own, the same with every skin |

The panel and each knob are independent: a module may have its own panel with the rack's knobs, or
its own knobs on the rack's plate. A `panel.svg` that breaks the rules of 7.2, or a knob's drawing
that is missing or breaks them, makes the module invalid: orb says which file, and does not fall
back to the rack's art in silence. The drawings are checked at the module's first need (6.2), so
a scan alone does not yet say that they are good.

**Without a layout** [D]. `[[panel.part]]` may be left out altogether, and only altogether, when there
is no `panel.svg`. orb then lays the controls out: a part per control in the manifest's order (a knob
of 42, a switch if it is on or off), then a `meter` per meter, in rows from left to right, each row
centered and wrapped at 840 units; `panel.height` is left out too and follows from the rows, also
above the 480 of 7.2 (64 knobs take 6 rows, 528 units). So a module can be made without drawing or
placing anything. A `panel.svg` of a module with no control and no meter needs no part.

### 7.2 `panel.svg`

Optional (7.1). The fixed art under the controls. Its root's `viewBox` **must** be `0 0 840 H`, where `H` is
`panel.height`, 40 to 480. What it leaves transparent shows the plate.

orb draws it with resvg, as its own art, and accepts a static subset of SVG 1.1. What it accepts
is a list: `<svg>` (the root only), `<g>`, `<defs>`, `<symbol>`, `<use>`, `<path>`, `<rect>`,
`<circle>`, `<ellipse>`, `<line>`, `<polyline>`, `<polygon>`, `<linearGradient>`,
`<radialGradient>`, `<stop>`, `<clipPath>`, `<mask>`, and `<title>`, `<desc>`, `<metadata>` with
text only, all in the SVG namespace (export "plain SVG"). So there is no `<image>`, `<feImage>`,
`<text>`, `<script>`, `<style>`, `<foreignObject>`, `<filter>` or animation, and also no
`<pattern>` or `<marker>`, whose drawing cost has no bound. It also refuses:

- `href` or `xlink:href` to anything but `#id` in the same file, `url(...)` to anything but `#id`
  in any attribute (`fill`, `clip-path`, `mask` and the others) **and inside `style="..."`**;
  a CSS escape or comment in `style`; event handlers (`on...`); `@import` anywhere in the file;
- a `DOCTYPE`, a processing instruction, an id used twice;
- more than 20,000 elements or a depth of more than 32, **counting what each reference pulls
  in**, and references that lead back to themselves;
- more than 256 stops in a gradient, 256 attributes on a tag or 32 `xmlns` in the file.

The app has no fonts for SVG text, so letters in the art are paths. The names of the controls need
no art: orb prints them. A renderer takes the drawing as the checks read it (orb-modules'
`Module::art`), never the file again.

### 7.3 `[[panel.part]]`

`x` and `y` are the part's **center**. A part must lie inside the panel, and every control must have
exactly one `knob`, `switch` or `selector`, unless the module leaves the layout to orb (7.1). A
`value` may show a control besides it, and a meter needs no part. Inside the panel means the
part's box: a knob's cell (below), `w` by `h` of a meter, `size` of a led, the width of a value,
and the center alone of a switch or a selector. `led` needs its `size`, and `value` has a
`control` or a `meter`, not both. A part's drawing is `parts/<name>.svg`, the name 1 to 64 of
`a`-`z`, `0`-`9`, `_` and `-`, and not a Windows device name (`con`, `com1` and the like).

| `kind` | Other keys | Draws |
|---|---|---|
| `knob` | `control`, `size` (24 to 96, 42 if left out), `body`, `pointer` | a knob with its label and value under it; for continuous and stepped controls |
| `switch` | `control` | an LED switch with its label |
| `selector` | `control` | a row of buttons with the steps' names; for stepped controls |
| `meter` | `meter`, `w` (above 0, at most 840), `h` (above 0, at most 480) | a bar, vertical if `h > w` |
| `led` | `meter`, `size` (6 to 24, required) | a light as bright as the meter's position in its range |
| `value` | `control` or `meter`, `w` (above 0, at most 840) | the value as text |

- A knob uses the rack's own knob, which follows the skin and TEXTURE. With `body` and `pointer`,
  both or neither, it uses the module's art: two square SVG files under `parts/`, by the rules of
  7.2, with a `viewBox` of `0 0 S S`. orb turns the pointer about the center; drawn straight up it
  is the middle of the range, and it turns 135 degrees to each side.
- Dragging, `Shift`, the wheel, a double click for the default, the live ring of a CV cable and the
  tooltips are those of the built-in knobs.
- A knob takes `size` + 28 units across and `size` + 46 down with its texts (the rack's `CELL` for
  a knob of 42). Knobs may not overlap by that measure, their boxes centered on `x`, `y` (touching
  is allowed): an error of the manifest, which `orb module check` shows. The other kinds have no
  such measure and are not checked against each other.

The drawings of the example (4.4). orb-modules' checks accept them (its tests read them from this
document); orb has not drawn them yet.

`panel.svg`:

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 840 104">
  <rect x="8" y="6" width="368" height="92" rx="6" fill="#101113" fill-opacity="0.55"/>
  <path d="M400 12V92" stroke="#44474d" stroke-width="1"/>
</svg>
```

`parts/tone_body.svg`:

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
  <circle cx="20" cy="20" r="18" fill="#2f5d62"/>
</svg>
```

`parts/tone_pointer.svg`:

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
  <path d="M20 4V14" stroke="#e9e2d0" stroke-width="3" stroke-linecap="round"/>
</svg>
```

### 7.4 The back

The back is all orb's, from the manifest: vents, the name and the author, the BYPASS light, a stereo
pair of jacks per port with its label, and the CV strip with a jack and a trim knob per control
and one for `active` (`masterrack/back.rs`, `masterrack/patch.rs`). Inputs start at the
left column of the built-in plates and outputs end at the right one (30 % and 68 % of the width).
The front grows to the height the back needs, as today.

### 7.5 Sharpness

Panels and parts go through the texture cache of the built-in art (`app::part_texture`), asked for
at their size in physical pixels with the zoom (`app::layer_pixels_per_point`), and texts are laid
out again at the zoom (`masterrack/zoom.rs`), as task-209 did. Two changes: the cache takes art that
is not `'static`, and its key has the module's id, its version and the file's hash. The art is
rasterized on a worker, never on the audio thread, with the preview that exists. A panel is at most
4096 pixels wide.

## 8. Security

**What a module can reach**: its own memory and what 3.3 puts there. It has no files, network,
clock, random numbers, threads, environment, other modules or parts of the app, because it can
import nothing. It cannot tell on which computer it runs.

| Threat | Answer |
|---|---|
| Reads or writes outside its memory | the sandbox: every access is checked; a trap (2.4) |
| Never returns, or is too slow | fuel ends each call; the overload guard stops the module that used the most time in a rack that cannot keep up (2.3) |
| Takes all the memory or the disk | the limits of 6.4; it writes no file |
| Takes a long time or much memory to compile | the limits on the code (3.1), checked before the compile, and nothing else. On a worker, so the window works meanwhile and need not wait for it, but a load cannot be cancelled. **If the compiler runs out of memory or overflows its stack, the app ends** (2.2, with the worst cases and what the user can do) |
| Makes the compiler panic | a problem of that module (2.2) |
| A bug in wasmtime | the LTS branch, updated with each release; no signal handler, few features (1.4) |
| Tampered compiled code | never on disk (1.5) |
| Hostile SVG or TOML | the subset and limits of 4 and 7.2, checked before resvg sees the file |
| Paths that leave the folder (`../`, absolute, links) | `body` and `pointer` must match `parts/<name>.svg`; no link is followed (6.2) |
| Very loud or broken output | a sample that is not finite is a fault. A loud one is allowed, as in any effect; MASTER OUT is clamped to 16 bits as today |
| Misleading names | the id and the author are on the back and in the tooltip; `orb` and built-in names are reserved |

orb hands pointers to nothing: it copies. It reads the module's memory only at the places checked in
3.4. orb-modules has no unsafe code of its own. This is a sandbox against careless and
ordinary hostile modules, not a promise against every attack on the processor (Spectre).

## 9. The SDK and the tools

### 9.1 `orb-module-sdk` [D]

A crate of this repository, `crates/orb-module-sdk`, without dependencies at run time, published
on crates.io when the user says so. A module written with it has no `unsafe` code:

```rust
use orb_module_sdk::prelude::*;

pub struct TapeDelay { line: [DelayLine; 2], tone: [OnePole; 2], time: Smooth }

impl Module for TapeDelay {
    fn new(cx: &Init) -> Result<Self, Error> { /* reserve memory for cx.sample_rate */ }
    fn reset(&mut self) { /* ... */ }
    fn controls(&mut self, c: &Controls, changed: Changed) {
        if changed.tone_hz() { /* c.tone_hz is an f64 */ }
    }
    fn process(&mut self, io: &mut Io) -> Result<(), Error> {
        let (input, output) = (io.input::<0>(), io.output::<0>());
        /* ... */
        io.meters.wet = 0.5;
        Ok(())
    }
}

orb_module!(TapeDelay, "module.toml");
```

- **The macro** reads `module.toml` when the crate compiles. It makes the types `Controls`,
  `Changed` and `Meters` with a field per key, the static buffers, the exports of 3.2 and a panic
  hook that writes the text to `message`. So the manifest is written once and cannot disagree with
  the code.
- **Helpers**: `Smooth`, `OnePole`, `Biquad`, `DelayLine` (cleared lazily), `flush` for denormals,
  `db_to_gain`.
- **Tests**: `orb_module_sdk::test::Host` runs a `Module` natively, so `cargo test` needs no
  WebAssembly.
- Other languages use section 3 directly. The SDK has a C header, `orb_module.h`, with the layout,
  the error codes and the six prototypes.

**The example** in the repository is `examples/modules/acme.tapedelay` (the vendor `orb` is
reserved, 4.2): the one of 3.6 written with
the SDK, with its panel and two presets. CI builds and checks it; it is not in the packages.

### 9.2 `orb module new` and `pack`

- `orb module new acme.tapedelay [--dir DIR]` writes a crate that builds and passes `check`: a gain
  with one knob. It refuses a folder that is not empty.
- `orb module pack [DIR] [-o FILE]` runs `cargo build --release --target wasm32-unknown-unknown` if
  the folder is a crate, then `check`, and writes `acme.tapedelay-1.2.0.zip` with the folder of
  6.1 and nothing else. The same input gives the same bytes. The user unzips it into the modules
  folder; orb reads no zip.

### 9.3 `orb module check`

`orb module check DIR [--json]` loads the module as the app does and runs it. Exit 0 without
errors, 1 with one.

| Check | Error if | How |
|---|---|---|
| The manifest and the art | anything of 4 and 7 | |
| Its license is free (9.4) | `module.license` is not on the list of free licenses compatible with GPL-3.0-only, or `LICENSE` is missing or empty | the list is in the check (`orb_modules::license::check_free`); `LicenseRef-...` is an error, unless an `OR` offers a free one |
| It loads | 3.4 fails | |
| Its memory is fixed | warning: `memory.grow` or `table.grow` is called after `orb_init` | reported only. It is allowed: the call returns -1, as when the module plays (3.1) |
| No faults | any | 10 s of noise, a sine sweep, impulses, silence and full-scale squares; controls at their defaults, all at `min`, all at `max`, and 200 random sets with a fixed seed, changed every 32 frames |
| It is repeatable | two runs differ, or a run after `orb_reset` | bit for bit |
| Block sizes do not matter (3.2) | outputs differ by more than 1e-9 with blocks of 32 and of mixed sizes 1 to 32, controls still | |
| Its latency is true | the strongest peak of the correlation between main input and output is above 0.5 and more than 1 frame from the declared one | with an effect that hides the dry signal it is a warning, "cannot be verified" |
| Silence stays silent | warning: above -80 dBFS after 10 s of silence, or an offset above -60 dBFS | |
| Denormals | warning: the tail of an impulse costs over twice the normal time | |
| Cost | warning above half of the fuel budget, or above 10 % of real time on this computer | prints the fuel per frame and the time per 32 frames |

`check` cannot prove that a module allocates nothing on the audio thread. It does not have to: the
module's memory is fixed, and a grow inside `orb_process` just fails. orb's side is proved by
`no_alloc.rs`.

### 9.4 The license: modules are free software [U]

The user decided on 2026-12-26 (task-245) that modules made with the kit have to be free, not
closed. So the SDK, its C header, the template and the example are **GPL-3.0-only**, like the rest
of the program. The SDK's code ends up in every module built with it, so such a module is passed on
under the GPL, with its source. Its author may still charge for it: the GPL is about the freedom to
use, study, change and share, not about the price.

- `orb module new` writes `license = "GPL-3.0-only"` and the text of the GPL in `LICENSE`.
- `orb module check` refuses a license that is not free, so `orb module pack` packs no such module.
- The app shows a module's license in its tooltip, with its author. It cannot tell how a module was
  built, so it refuses none for its license when it loads.
- Somebody can write a module from section 3 without the SDK. Whether the GPL reaches it is a legal
  question that this document does not answer. The README asks that all modules be free software.

## 10. Rendering and exporting

- **The app's Export** runs the same rack (`process_interleaved_*_keyed`) with fresh instances of
  every module, also of those that are stopped in the player. The rack's latency compensation
  covers third-party modules without a change. What it does with each:

  | In the player the module is | Before the export | In the file |
  |---|---|---|
  | missing | the app asks: `Tape Delay is not installed. The export will pass the audio through it. Export anyway?` | the audio passes through |
  | stopped by its own fault | the app asks: `Tape Delay stopped (it ran too long). The export starts it again, and it may stop again. Export anyway?` | it plays; if it faults again, dry from there |
  | stopped by the guard | no question: the file will sound as the song should | it plays. The user is told twice: the stopped module's plate says that an export will play it, and when the export ends the app says that Tape Delay, stopped live for lack of time, is in the file |

  With several of them there is one question that lists them. If a module faults during the export,
  the file is written, and the app says which one and at what bar.
- **Its own faults repeat, guard stops do not.** The same instance history, input, controls and
  blocks run out of fuel, trap or return an error at the same frame on every computer. That holds
  between two exports. Playing live has another history (where the song started, knobs moved by
  hand), so a fault heard live need not come in the export, nor the reverse.
- **The same samples everywhere**: for the same blocks, a module's output depends only on its input,
  its controls and the transport, and an export always cuts the blocks the same way. Float results
  are fixed by WebAssembly except a NaN's bits, and a NaN is a fault. So a song with modules
  renders to the same samples on every platform, as far as orb's own rack does. The built-in units
  call the platform's `sin`, `exp` and `powf`, which can differ in the last bit.
- **`orb render` and `orb play` get `--rack FILE.rbr` and `--modules-dir DIR`** [D]. Without
  `--rack` they stay the original's sound, as today, even with a `.rbr` beside the song; then `orb`
  prints one line that says so. With `--rack`, `orb render` gives the app's export sample for
  sample when no module is missing or faults.
- **A missing module, or one that faults during the render**, makes `orb render` fail (exit 1,
  nothing written), with the module's name. The app writes the file and tells the user instead: a
  person can judge the file, a script needs a clear failure. `--allow-missing-modules` goes on in
  both cases with the audio passing through, and warns; the samples are then the app's again.
  There is no guard here.
- **`orb play`** plays live, so it has the guard. A missing module stops it at the start unless
  `--allow-missing-modules` is given. A module that stops while it plays, for either reason, is one
  line on the terminal, and the song goes on.
- **`orb compare`** checks orb against the original, which has no rack, so it takes no `--rack`. The
  reference corpus never contains a rack.
- For this, `rack_file.rs` and `migrate.rs` are in the library of orb-cli (task-252), which orb-ui
  uses (as `info.rs`). Instances are made only for modules whose state is `Installed`.
- **The plugin (m-7)** uses the same crates. That orb-modules installs no signal handler matters
  most there.

## 11. The tasks

| Task | What | Needs |
|---|---|---|
| task-244 | `Decide:` the runtime and the size it adds | |
| task-245 | Decided: the SDK, the template and the example are GPL-3.0-only (9.4) | |
| task-246 | `Decide:` the modules folder and the look of the column | |
| task-247 | Measure the runtime on the six targets in CI | |
| task-248 | `orb-modules`: manifest, art checks, folder scan | 246 |
| task-249 | `orb-modules`: the wasmtime host, ABI 1.0 | 244, 247, 248, 250 |
| task-250 | Engine: third-party slots, keys, CV, latency, faults | |
| task-251 | Player: prepared instances in and out, `no_alloc` with a real module | 249, 250 |
| task-252 | `.rbr` version 5, missing modules, `rack_file` to orb-cli | 248, 250 |
| task-253 | UI: the front, the column, faults and missing modules | 251, 252 |
| task-254 | UI: the back, jacks and CV | 253 |
| task-255 | `orb-module-sdk`, the C header and the example | 245, 249 |
| task-256 | `orb module new`, `check`, `pack` | 255 |
| task-257 | `orb render` and `play` with `--rack` and modules | 249, 252 |

## 12. Not verified

- Nothing was measured on Linux, macOS or ARM (1.3). The six-target numbers are task-247's.
- The size of 1.2 was measured against a small program. The app grows by 11.6 MB (3.7 MB compressed)
  and `orb` by 11.7 MB (3.8 MB) when they link the host (task-249, docs/building.md), on x86_64
  Windows only.
- Why the times fall into two groups (1.1) is not known. task-247 repeats them on other machines.
- The effect of the hardened runtime on wasmtime comes from its source and issue 11989, not from a
  signed build.
- The budgets and the slow loops of 2.3 come from one processor. task-247 repeats them on each
  target.
- The host (task-249) ran on x86_64 Windows only. What task-247 may change is in one file,
  `crates/orb-modules/src/host/settings.rs`: the budgets of fuel, the stack of 64 KiB, and the
  limits on the code of 3.1, whose units were weighed on that machine. That the limits bound every
  module's compile is not proved: they were set against the slowest kinds of code that were tried.
  CI has steps for the feature on Linux, Windows and macOS, but they have not run yet.
- The overload guard ran in real time without an audio device (task-251, 2.3), so nobody has heard
  what 2.3 says the user notices. Its 200 ms and 100 ms are judgment, like the limits of 2.5 and 6.4.
- That a closed output stream gives its `Audio` back (2.2) is tested with the callback's own object
  on another thread, not with a device.
- The SDK, the commands and the panel rules are designs: only the ABI and the manifest of the
  example were run. `.rbr` version 5 is tested with made-up manifests (task-252), not with a module
  that runs.

**Sources** (read on 2026-12-21): wasmtime's
[tiers](https://docs.wasmtime.dev/stability-tiers.html),
[releases](https://docs.wasmtime.dev/stability-release.html),
[interruption](https://docs.wasmtime.dev/examples-interrupting-wasm.html) and
[issue 11989](https://github.com/bytecodealliance/wasmtime/issues/11989); Apple's
[Hardened Runtime](https://developer.apple.com/documentation/security/hardened-runtime); the
sources of wasmtime 48.0.12 and 52.0.0 and of wasmer 7.6.0 from crates.io.
