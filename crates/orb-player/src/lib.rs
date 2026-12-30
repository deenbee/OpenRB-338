//! The real-time player (task-043): the engine of `orb-engine` rendered in an audio callback,
//! driven by commands from the UI thread.
//!
//! # Threads
//!
//! [`Player::new`] returns two halves:
//!
//! - [`Player`], the UI side: it builds songs ([`Player::load`]), sends [`Command`]s, drops what
//!   the callback hands back, and reads the [`Snapshot`] the callback publishes.
//! - [`Audio`], the callback side: [`Audio::render_i16`] and [`Audio::render_f32`] are the body of
//!   the audio callback at 44.1 kHz; [`output::start`] runs them in a cpal output stream (resampled
//!   when the device does not offer 44.1 kHz).
//!
//! The halves share nothing but three lock-free single-producer single-consumer channels, all
//! allocated up front: the command queue and the garbage queue (`rtrb`), and the snapshot
//! (`triple_buffer`). The callback takes no lock and does not allocate or free memory: every box
//! it lets go (a replaced song, a data block) goes back to the UI thread through the garbage
//! queue, and the engine's own state is lock-free ([`orb_engine::process`]). The
//! `no_alloc` test checks it with a counting allocator.
//!
//! # Timing, as the original
//!
//! The engine renders in calls of [`CALL_FRAMES`] = 1024 frames, the frames of one MME buffer of
//! the original (`docs/export_state.md` section 2.1), into a buffer the callback drains; the
//! commands queued so far are applied at the start of each call, before it renders, as
//! `SafeSoundCallback` drains the panel's messages before it renders (section 2.3). So a command
//! takes effect at the next 64-frame block after the 1024-frame call that is playing, and the
//! device's own buffer size does not change the engine's output. The original drains with a
//! time budget (at least one message per call); the player drains every queued command.
//!
//! # Songs
//!
//! A song is built on the UI thread ([`Player::build`]: the song constructor, then the load's
//! messages, [`orb_engine::frame::Engine::load`]), sharing the process globals of the songs
//! before it (the drum counters and the delay line, which the original keeps in the DLL), and
//! sent with [`Command::Load`]. The callback makes it current as top-level msg 53 does
//! (`sub_1001BDA4`, `docs/export_state.md` section 3): when the current song is stopped, slot 6
//! runs on the current song (which refills the shared delay line) and the new song becomes
//! current at once; when it plays, the new song is only pending (not rendered), and it becomes
//! current when it is played: msg 35 `{1,1}` on the pending song (`sub_1001BF50` →
//! `sub_1001BE74`) halts the old song, runs its slot 6, starts the new one and makes it
//! current. (The other path into `sub_1001BE74`, `sub_1001C524`, runs only on a MIDI Start
//! message, out of scope.) Every command addresses the newest song, current or pending, as the
//! original's panel addresses its own song.
//!
//! # Mods
//!
//! A song is built with the sample set of its mod. The Mods menu changes the mod of the open
//! song in place, as song msg 19 does (`docs/rbm.md` section 14): [`Player::set_mod`] sends
//! [`Command::Mod`], and the callback runs [`Engine::set_samples`] on the newest song: the 808's
//! and the 909's voices are silenced (slot 6) and their sample table replaced; the song keeps
//! playing from where it is, and nothing else changes. The old tables and the samples the
//! voices held come back to the UI thread in the command's own box.
//!
//! # The preview player
//!
//! The DLL mixes one mono sample after the song, its preview player (`docs/export_state.md`
//! section 8): the exe starts it with top-level msg 58 to play a mod's startup sound (slot 46,
//! `Startup.aif`) when a mod is opened and the logo is clicked, and msg 57 clears it.
//! [`Player::startup_sound`] sends [`Command::Preview`] with the startup sample of a sample set;
//! [`Command::PreviewStop`] is the clear. The callback mixes it into each call's int16 output
//! after the song ([`mix_preview`]), so it does not touch the engine's state.
//!
//! The panel's own device messages (task-055, `docs/song_load.md` section 4.10) have their
//! commands: the knobs and switches ([`Command::DeviceParam`], [`Command::MixerGlobal`],
//! [`Command::MixerChannel`]) and the pattern edits ([`Command::PatternField`],
//! [`Command::PatternHeader`], [`Command::Pattern`], [`Command::StepField`], [`Command::Step`]).
//!
//! # Recording
//!
//! [`Command::Record`] is the transport's Record button (song msg 35 `{2,v}`, task-057): in song
//! mode with record on, the panel's controller messages above record into the song's tracks
//! (the record hook, [`orb_engine::seq::Sequencer::record_hook`]), and the loop wrap, record off
//! and the song end merge the recording into them. The recorded events go into lists whose
//! capacity is reserved when the song is built (`orb_engine::seq`'s module doc: one node pool
//! per song, shared by its lists, as many nodes as the original's pool has), so the callback
//! never grows them;
//! [`Snapshot::recording`] follows the record byte, which the song end clears, and
//! [`Player::tracks`] gives the UI the current song's tracks ([`Tracks`], copied by the callback
//! into a second triple buffer whenever they change), which is what a save of a recorded song
//! writes.
//!
//! # Third-party modules
//!
//! [`modules`] says how an application uses them. The instances are made on threads of their own,
//! go to the callback in the box of a rack update, are swapped in there by pointer, and come back
//! in such a box ([`Command::MasterRack`], [`Command::RackModules`]). A closed player frees them
//! on the thread that drops the [`output::Stream`] or the [`Player`], never in the callback. The
//! rack has a clock here, for the overload guard (docs/third_party_modules.md 2.3).

// A command that cannot be queued is given back to the caller (`Result<(), Command>`), and the
// Master Rack's settings (a parametric EQ, a compressor, a limiter) make `Command` larger than
// clippy's 128 byte limit for an error. The commands are sent a few times a second at most.
#![allow(clippy::result_large_err)]

pub mod modules;
pub mod output;

use std::cell::Cell;
use std::sync::Arc;
use std::time::Instant;

use orb_engine::frame::edit::PatternShape;
use orb_engine::frame::export::REALTIME_FRAMES;
use orb_engine::frame::{Devices, Engine, LoadRefused, MasterMeters, MixerParams};
use orb_engine::master_rack::{
    ExtId, MACHINES, MachineIn, MasterRack, MasterRackMeters, MasterRackSettings, RackSettings,
    RackUpdate,
};
use orb_engine::process::ProcessState;
use orb_engine::samples::{Retired, STARTUP_ID, Sample, SampleSet};
use orb_engine::seq::Pool;
use orb_engine::song::{Device, Song};
use orb_engine::tables::Tables;
use orb_modules::Module;

use modules::{Host, ModuleState, Modules, Source};

/// The engine's output rate.
pub const RATE: u32 = 44_100;
/// The frames of one engine call: one MME buffer of the original.
pub const CALL_FRAMES: usize = REALTIME_FRAMES;
/// The command queue's capacity.
pub const COMMANDS: usize = 1024;
/// The garbage queue's capacity. Each command lets go of at most [`GARBAGE_PER_COMMAND`]
/// boxes, and the callback takes a command only when that many slots are free, so nothing is
/// ever dropped in the callback; a UI that does not collect stalls its commands, not the audio.
pub const GARBAGE: usize = 64;
/// The boxes one command can hand back: a load replaces the pending song and the current one and
/// ends the Master Rack's update that waits for its duck; one more, which the update a command
/// leaves waiting takes when a later call takes it in.
pub const GARBAGE_PER_COMMAND: usize = 4;

/// Why [`Player::load`] did not queue a song.
// `Queue` gives the command back by value (see `Command`)
#[allow(clippy::large_enum_variant)]
pub enum LoadError {
    /// The node pool refused a batch of the song's events.
    Refused(LoadRefused),
    /// The command queue was full; the command is given back.
    Queue(Command),
}

impl std::fmt::Debug for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Refused(r) => write!(f, "Refused({r:?})"),
            LoadError::Queue(_) => write!(f, "Queue(..)"),
        }
    }
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Refused(r) => r.fmt(f),
            LoadError::Queue(_) => write!(f, "the player's command queue is full"),
        }
    }
}

/// What the UI sends to the newest song (current, or pending: see the crate doc). Each variant
/// names the engine message it stands for.
pub enum Command {
    /// Song msg 35 `{1,1}`: play (on a pending song, the switch of `sub_1001BE74`).
    Play,
    /// Song msg 35 `{1,0}`: stop, then locate to the start of the bar.
    Stop,
    /// Song msg 35 `{8,tick}`: locate.
    Locate(u32),
    /// Song msg 35 `{0,m}`: song mode (`true`) or pattern mode.
    SongMode(bool),
    /// Song msg 35 `{2,v}`: record on or off ([`Engine::set_record`]; off merges the recording).
    Record(bool),
    /// Song msg 35 `{3,v}`.
    LoopOn(bool),
    /// Song msg 35 `{12,v}`, ticks.
    LoopStart(u32),
    /// Song msg 35 `{16,v}`, ticks.
    LoopEnd(u32),
    /// Song msg 35 `{4,v}`, BPM*1000.
    Tempo(u32),
    /// Song msg 35 `{20,v}`.
    Shuffle(u8),
    /// Song msg 35 `{21,v}`: the Vintage sound model.
    Vintage(bool),
    /// A device controller as a track event sets it (slot 11; [`Engine::set_param`]); for the
    /// controllers it takes, the same store as the panel's messages ([`Command::DeviceParam`],
    /// [`Command::MixerGlobal`] ids 1 and 2, [`Command::MixerChannel`] fields 1..4). The pattern
    /// (controller 1) and the on/off switch (0) of a 303, 808 or 909 are latched by the device
    /// at the next bar line.
    Param { device: Device, ctrl: u8, value: u8 },
    /// The mixer's master level (msg 145 `{0,v}`), not a controller.
    Master(u8),
    /// A mixer channel's on/off (mute) switch (msg 147 `{c,0,v}`), not a controller.
    ChannelEnabled { channel: u8, on: bool },
    /// A device's whole data block (song msg 41, [`Song::device_payload`]): the parameters and
    /// the patterns. It goes into the pattern-mode copy, and live only in pattern mode (so in
    /// pattern mode it also resets the live parameters to the block's: a pattern edit goes as
    /// one of the pattern commands below).
    DeviceData { device: Device, payload: Box<[u8]> },
    /// The panel's knob or switch message `{ctrl, v}` of a 303, 808, 909 or effect
    /// ([`Engine::device_param`]: 303 msg 41 sub 40, 808 57, 909 74, delay 84, dist 92,
    /// compressor 102, PCF 114). The same as [`Command::Param`] for the controllers slot 11
    /// takes, plus the device's one extra live byte. Ignored for the mixer.
    DeviceParam { device: Device, ctrl: u8, value: u8 },
    /// Mixer msg 145 `{id, v}` ([`Engine::mixer_global`]): 0 the master, 1 the compressor id,
    /// 2 the PCF id.
    MixerGlobal { id: u8, value: u8 },
    /// Mixer msg 147 `{c, k, v}` ([`Engine::mixer_channel`]): channel c's field k, 0 enabled,
    /// 1 level, 2 pan, 3 delay send, 4 dist.
    MixerChannel { channel: u8, field: u8, value: u8 },
    /// A pattern's shuffle flag (field 0) or length (1) ([`Engine::pattern_field`]: 303 sub 42,
    /// 808 59, 909 76).
    PatternField {
        device: Device,
        pattern: u8,
        field: u8,
        value: u8,
    },
    /// Both header bytes of a pattern ([`Engine::pattern_header`]: 303 sub 43, 808 60, 909 77).
    PatternHeader {
        device: Device,
        pattern: u8,
        header: [u8; 2],
    },
    /// A whole pattern, 98 bytes for a 303, 194 for a drum machine ([`Engine::pattern`]: 303
    /// sub 44, 808 61, 909 78). The box goes back through the garbage queue.
    Pattern {
        device: Device,
        pattern: u8,
        bytes: Box<[u8]>,
    },
    /// One byte of a step ([`Engine::step_field`]: 303 sub 45, field 0 note .. 5 rest; 808 62
    /// and 909 79, field = instrument).
    StepField {
        device: Device,
        pattern: u8,
        step: u8,
        field: u8,
        value: u8,
    },
    /// A whole step ([`Engine::step`]: 303 sub 46, the first 6 bytes; 808 63 and 909 80, all
    /// 12).
    Step {
        device: Device,
        pattern: u8,
        step: u8,
        bytes: [u8; 12],
    },
    /// Make a song built by [`Player::build`] current (top-level msg 53).
    Load(Box<Engine>),
    /// Song msg 19 `{u16 mod}`, the Mods menu's mod change (`sub_426FB3` → `sub_4259FF`;
    /// [`Engine::set_samples`]). Built by [`Player::set_mod`]; the box goes back through the
    /// garbage queue with what the change let go of.
    Mod(Box<ModSwap>),
    /// Top-level msg 58 `{u16 mod}` (`sub_1001DC14`): the preview player plays `sample` from
    /// its start, replacing what it played. Built by [`Player::startup_sound`]; the box it
    /// replaces goes back through the garbage queue.
    Preview(Box<Preview>),
    /// Top-level msg 57's clear of the preview player (`sub_1001DB60`, 0x1001DBA4: whatever
    /// mod it frees).
    PreviewStop,
    /// Deletes track events in tick range `[tick_start, tick_end)` for track `track`.
    DeleteEvents {
        track: usize,
        tick_start: i32,
        tick_end: i32,
        ctrl: Option<u8>,
    },
    /// Inserts track events into track `track`.
    InsertEvents {
        track: usize,
        events: Box<[orb_engine::song::TrackEvent]>,
    },
    /// Updates the Master Rack: its settings and the plan compiled from their patch, together
    /// ([`MasterRack::update`], docs/modular_rack.md 6.2). Boxed: inline they made every slot
    /// of the command queue as large as the whole rack's settings. The box goes back through
    /// the garbage queue once the rack has taken it, with the third-party instances that left
    /// (docs/third_party_modules.md 2.2).
    MasterRack(Box<RackUpdate>),
    /// The same rack with instances of third-party modules that are ready now
    /// ([`Player::poll_modules`]). It keeps the POWER the rack has: a song that became current
    /// meanwhile switched it off.
    RackModules(Box<RackUpdate>),
}

/// A sample for the preview player ([`Command::Preview`]).
pub struct Preview {
    sample: Arc<Sample>,
}

impl Preview {
    pub fn new(sample: Arc<Sample>) -> Self {
        Preview { sample }
    }

    pub fn sample(&self) -> &Sample {
        &self.sample
    }
}

/// Mixes the preview `audio` from frame `pos` into the interleaved stereo int16 `buf`, as
/// `SafeSoundCallback` does after the song (0x1001AF15..0x1001B037): `min(len - pos, frames)`
/// frames, each sample halved toward zero (`add 80000000h; adc 80000000h; sar 1`, 0x1001AF7E)
/// and added to L and R, each saturated to int16. Returns the new position; the preview ends
/// when it equals `audio.len()`.
pub fn mix_preview(buf: &mut [i16], audio: &[i16], pos: usize) -> usize {
    let n = audio.len().saturating_sub(pos).min(buf.len() / 2);
    for (k, &s) in audio[pos..pos + n].iter().enumerate() {
        // Rust's division truncates toward zero, as the add/adc/sar sequence
        let h = s as i32 / 2;
        for c in &mut buf[2 * k..2 * k + 2] {
            *c = (*c as i32 + h).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        }
    }
    pos + n
}

/// A mod change, built on the UI thread ([`Player::set_mod`]): the new sample set and the room
/// for what the change lets go of.
pub struct ModSwap {
    samples: Arc<SampleSet>,
    retired: Retired,
}

impl ModSwap {
    /// What the change let go of: the old sample tables and the samples the voices held (empty
    /// before it ran, or when the song's drum machines were silent placeholders).
    pub fn retired(&self) -> &Retired {
        &self.retired
    }
}

/// What the callback hands back to the UI thread to be dropped there.
pub enum Garbage {
    Engine(Box<Engine>),
    Bytes(Box<[u8]>),
    TrackEvents(Box<[orb_engine::song::TrackEvent]>),
    Mod(Box<ModSwap>),
    Preview(Box<Preview>),
    MasterRack(Box<RackUpdate>),
}

/// One device's live parameter block ([`orb_engine::frame::SongDevice::live`]), inline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveBlock {
    len: u8,
    bytes: [u8; LiveBlock::MAX],
}

impl Default for LiveBlock {
    fn default() -> Self {
        LiveBlock {
            len: 0,
            bytes: [0; LiveBlock::MAX],
        }
    }
}

impl LiveBlock {
    /// The longest block, the TR-909's.
    pub const MAX: usize = 33;

    fn set(&mut self, b: &[u8]) {
        let n = b.len().min(Self::MAX);
        self.bytes[..n].copy_from_slice(&b[..n]);
        self.len = n as u8;
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

/// What the UI reads back: the current song's state after the last engine call.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Snapshot {
    /// The frames the engine has rendered (44.1 kHz), a multiple of [`CALL_FRAMES`].
    pub frames: u64,
    /// The songs made current so far (0: the initial empty song).
    pub generation: u32,
    /// A loaded song waits for Play (the current one is playing).
    pub pending: bool,
    /// The song position in ticks (768 per bar).
    pub tick: i32,
    pub playing: bool,
    /// Record (globals byte 2): set by [`Command::Record`], cleared by it and by the song end.
    pub recording: bool,
    pub song_mode: bool,
    pub loop_on: bool,
    pub loop_start: u32,
    pub loop_end: u32,
    /// BPM*1000.
    pub tempo: u32,
    pub shuffle: u8,
    pub vintage: bool,
    /// The mixer's live parameters (what the mixer update reads, automation included).
    pub mixer: MixerParams,
    /// The channel meter bytes (0..127) of the last mixer update.
    pub channel_meters: [u8; 4],
    /// The master meter bytes, left and right: the engine's while the Master Rack is in bypass,
    /// the rack's output by the same rule and timing while it is active
    /// ([`orb_engine::frame::MasterMeters`]).
    pub master_meters: [u8; 2],
    /// The pattern each channel device plays (303 #1, 303 #2, 808, 909).
    pub patterns: [Option<u8>; 4],
    /// Every device's live block, by device id (index 0, the mixer, is empty: see `mixer`).
    /// The playing step of the 303s, the 808 and the 909 is their byte 9, 29 and 30.
    pub live: [LiveBlock; 9],
    /// What the original's save would write for each device's parameters now
    /// ([`orb_engine::frame::SongDevice::saved_block`], by device id; index 0 is empty: see
    /// `saved_mixer`): the live block in pattern mode, the pattern-mode copy in song mode.
    pub saved: [LiveBlock; 9],
    /// The mixer's ([`orb_engine::frame::MixerDevice::saved`]).
    pub saved_mixer: MixerParams,
    /// The engine calls that faulted (the PCF's division by zero); a faulting call outputs
    /// silence here (the original leaves the MME buffer as it was).
    pub faulted_calls: u64,
    /// The device callbacks whose resampler failed and that output silence instead
    /// ([`output::Output`]); counted up to the last engine call.
    pub output_errors: u64,
    /// Live feedback meters from the master rack.
    pub master_rack_meters: MasterRackMeters,
}

/// The current song's track events (task-057), as the callback last copied them: after a song
/// becomes current and whenever its lists change ([`orb_engine::seq::Sequencer::revision`]: a
/// merge of the recording, a stop's prune). This is what the original's save reads from the DLL
/// (the exe's TRAK writer `sub_437CFF` asks with song msg 22, 0x437DE6). The lists are in a
/// node pool of their own, whose capacity holds every node a song can have, so the copy never
/// allocates in the callback.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tracks {
    /// The [`Snapshot::generation`] of the song copied.
    pub generation: u32,
    /// Its [`orb_engine::seq::Sequencer::revision`].
    pub revision: u64,
    /// Its [`orb_engine::seq::Sequencer::merges`]: non-zero when recording changed the tracks.
    pub merges: u64,
    /// Tracks 0..8 (by device id), in list order: `events[i]` is track i's list (the recording
    /// lists, 9..17, are empty). Its clone reserves the pool again (the triple buffer's three
    /// copies).
    pub events: Pool,
}

/// The UI side.
pub struct Player {
    commands: rtrb::Producer<Command>,
    garbage: rtrb::Consumer<Garbage>,
    snapshot: triple_buffer::Output<Snapshot>,
    tracks: triple_buffer::Output<Tracks>,
    tables: Arc<Tables>,
    process: ProcessState,
    modules: Modules,
}

/// The callback side.
pub struct Audio {
    current: Box<Engine>,
    pending: Option<Box<Engine>>,
    commands: rtrb::Consumer<Command>,
    garbage: rtrb::Producer<Garbage>,
    snapshot: triple_buffer::Input<Snapshot>,
    tracks: triple_buffer::Input<Tracks>,
    /// The generation and revision of the last tracks published.
    tracks_published: Option<(u32, u64)>,
    /// The int16 output of the last engine call.
    buf: Box<[i16; 2 * CALL_FRAMES]>,
    /// The frames of `buf` already handed out.
    pos: usize,
    frames: u64,
    generation: u32,
    output_errors: u64,
    /// The preview player's sample (engine `+0x428`), kept after it ends or is stopped until a
    /// new one replaces it (the callback frees nothing).
    preview: Option<Box<Preview>>,
    /// Its position (engine `+0x42C`), frames.
    preview_pos: usize,
    /// It plays (engine `+0x428` not null).
    preview_on: bool,
    master_rack: MasterRack,
    master_l: Box<[f32; CALL_FRAMES]>,
    master_r: Box<[f32; CALL_FRAMES]>,
    /// The sidechain key of the call: the TR-808's and the TR-909's channel
    /// ([`Engine::render_keyed`]).
    key: [Box<[f32; CALL_FRAMES]>; 2],
    /// The clean outputs of the machines that are out of the mix ([`MasterRack::direct`]), left
    /// and right.
    machines: Box<[[[f32; CALL_FRAMES]; 2]; MACHINES]>,
    /// The same of the machines that something in the rack listens to, in the mix or out of it.
    taps: Box<[[[f32; CALL_FRAMES]; 2]; MACHINES]>,
    /// ReBirth's master meters over what is heard: the Master Rack's output by the engine's
    /// meter rule while the rack is active, the engine's own meters while it is in bypass
    /// ([`Snapshot::master_meters`]).
    master_meters: MasterMeters,
}

impl Player {
    /// A player whose current song is a new empty song (the song constructor, as the app's
    /// "Untitled song" before a song is opened), with the drum samples `samples` (`None`: silent
    /// drum machines).
    pub fn new(tables: Arc<Tables>, samples: Option<Arc<SampleSet>>) -> (Player, Audio) {
        let process = ProcessState::new();
        let current = Box::new(Engine::new(
            tables.clone(),
            Devices::implemented_with(samples, process.clone()),
        ));
        let (cp, cc) = rtrb::RingBuffer::new(COMMANDS);
        let (gp, gc) = rtrb::RingBuffer::new(GARBAGE);
        let (si, so) = triple_buffer::triple_buffer(&Snapshot::default());
        let (ti, to) = triple_buffer::triple_buffer(&Tracks::default());
        let master_meters = MasterMeters::of(&current.frame.state);
        let mut master_rack = MasterRack::new();
        master_rack.set_clock(Some(clock));
        let mut audio = Audio {
            current,
            pending: None,
            commands: cc,
            garbage: gp,
            snapshot: si,
            tracks: ti,
            tracks_published: None,
            buf: Box::new([0; 2 * CALL_FRAMES]),
            pos: CALL_FRAMES,
            frames: 0,
            generation: 0,
            output_errors: 0,
            preview: None,
            preview_pos: 0,
            preview_on: false,
            master_rack,
            master_l: Box::new([0.0; CALL_FRAMES]),
            master_r: Box::new([0.0; CALL_FRAMES]),
            key: [Box::new([0.0; CALL_FRAMES]), Box::new([0.0; CALL_FRAMES])],
            machines: Box::new([[[0.0; CALL_FRAMES]; 2]; MACHINES]),
            taps: Box::new([[[0.0; CALL_FRAMES]; 2]; MACHINES]),
            master_meters,
        };
        audio.publish();
        let player = Player {
            commands: cp,
            garbage: gc,
            snapshot: so,
            tracks: to,
            tables,
            process,
            modules: Modules::default(),
        };
        (player, audio)
    }

    /// The process globals every song of this player shares.
    pub fn process(&self) -> &ProcessState {
        &self.process
    }

    /// A song as the original makes it when a file is opened: the song constructor (msg 52),
    /// then the load's messages (msgs 36, 41, 37, 32), on this player's process globals.
    ///
    /// A load whose msg-37 batch the node pool refuses gives the [`LoadRefused`], not the
    /// engine (which would hold the batches before it, as the DLL's song does). The exe shows
    /// [`LoadRefused::ALERT`] then and opens no window (docs/song_load.md section 5.2).
    pub fn build(
        &self,
        song: &Song,
        samples: Option<Arc<SampleSet>>,
    ) -> Result<Box<Engine>, LoadRefused> {
        let mut e = Box::new(Engine::new(
            self.tables.clone(),
            Devices::implemented_with(samples, self.process.clone()),
        ));
        e.load(song)?;
        Ok(e)
    }

    /// A new empty song as the song constructor makes it, without a load: the state of the
    /// player's first song ([`Player::new`]), on this player's process globals.
    pub fn build_new(&self, samples: Option<Arc<SampleSet>>) -> Box<Engine> {
        Box::new(Engine::new(
            self.tables.clone(),
            Devices::implemented_with(samples, self.process.clone()),
        ))
    }

    /// [`Player::build`] and [`Command::Load`]. A refused song is not queued.
    pub fn load(&mut self, song: &Song, samples: Option<Arc<SampleSet>>) -> Result<(), LoadError> {
        let e = self.build(song, samples).map_err(LoadError::Refused)?;
        self.send(Command::Load(e)).map_err(LoadError::Queue)
    }

    /// [`Command::Mod`] with `samples`: the newest song's drum machines take them (song msg 19).
    pub fn set_mod(&mut self, samples: Arc<SampleSet>) -> Result<(), Command> {
        self.send(Command::Mod(Box::new(ModSwap {
            samples,
            retired: Retired::default(),
        })))
    }

    /// [`Command::Preview`] with the startup sound of `samples` (slot 46, resource ID 1024, the
    /// mod record's `+184` that msg 58 plays: `sub_1001A030`, 0x1001A178 and 0x1001A2EB).
    pub fn startup_sound(&mut self, samples: &SampleSet) -> Result<(), Command> {
        self.send(Command::Preview(Box::new(Preview::new(
            samples.shared(STARTUP_ID),
        ))))
    }

    /// Renders a short TB-303 note with the song's parameters and sends it to the preview mixer.
    /// This runs on the UI side and leaves the playing engine and song state untouched.
    pub fn preview_tb303_note(
        &mut self,
        params: [u8; 12],
        step: [u8; 6],
        vintage: bool,
    ) -> Result<(), Command> {
        use orb_engine::frame::{BLOCK, BlockContext, ChannelDevice};
        use orb_engine::tb303::Tb303;

        let mut synth = Tb303::new();
        synth.params = params;
        synth.live = params;
        synth.vintage = vintage;
        synth.note_on(step);

        let gate_blocks = (RATE as usize * 120 / 1000).div_ceil(BLOCK);
        let total_blocks = (RATE as usize * 450 / 1000).div_ceil(BLOCK);
        let context = BlockContext {
            tables: &self.tables,
            meter_index: 0,
            tempo: 120_000,
            tick: 0,
            stack_word: None,
        };
        let mut audio = Vec::with_capacity(total_blocks * BLOCK);
        for block in 0..total_blocks {
            if block == gate_blocks {
                synth.note_off();
            }
            let mut bus = [0.0; BLOCK];
            synth.process(&mut bus, &context);
            audio.extend(bus.map(|sample| {
                (sample as f64 * 32768.0)
                    .round()
                    .clamp(i16::MIN as f64, i16::MAX as f64) as i16
            }));
        }
        let sample = Arc::new(Sample::from_audio(&audio));
        self.send(Command::Preview(Box::new(Preview::new(sample))))
    }

    /// Updates the Master Rack in the real-time audio callback with the single-bank panel's
    /// settings: the default patch ([`RackSettings::from_panel`]).
    pub fn set_master_rack(&mut self, settings: MasterRackSettings) -> Result<(), Command> {
        self.set_rack(RackSettings::from_panel(&settings))
    }

    /// Updates the Master Rack in the real-time audio callback: the plan of `settings.patch` is
    /// compiled here, off the audio thread (docs/modular_rack.md 6.2). A plan change ducks the
    /// rack's output for a moment; a settings change does not.
    ///
    /// The third-party modules that are new in it load, one after the other, and come in with
    /// [`Player::poll_modules`]. With the command queue full nothing changes, not the modules
    /// either.
    pub fn set_rack(&mut self, settings: RackSettings) -> Result<(), Command> {
        self.send_rack(settings, false)
    }

    /// [`Player::set_rack`] for the rack of a song or a file just opened: every third-party
    /// module starts with a new instance of what is installed now, also one that is in the rack
    /// already, or that stopped.
    pub fn open_rack(&mut self, settings: RackSettings) -> Result<(), Command> {
        self.send_rack(settings, true)
    }

    fn send_rack(&mut self, settings: RackSettings, anew: bool) -> Result<(), Command> {
        self.collect_garbage();
        // (only this side fills the queue: a free place stays free)
        let full = self.commands.is_full();
        let ready = if full {
            Default::default()
        } else {
            self.modules.take(&settings, anew);
            self.modules.send_ready()
        };
        let update = RackUpdate::with_ext(settings, ready)
            .expect("a RackPatch is valid by construction, and the instances are of its modules");
        self.push(Command::MasterRack(update))
    }

    /// Says that the third-party module `id` of the racks to come is `module`. It is compiled
    /// when a rack first needs it, or now if the one there does. Installed again, the instances
    /// in the rack go on: the new one is for those made from now on.
    pub fn install_module(&mut self, id: ExtId, module: &Module) {
        self.modules.install(id, Source::of(module));
    }

    /// Sends the instances that are ready and starts the next load; to be called at each turn of
    /// the application's loop. It never waits. True while a module of the rack still waits for
    /// its instance: call again soon.
    pub fn poll_modules(&mut self) -> bool {
        self.modules.work();
        if let Some(settings) = self.modules.ready() {
            self.collect_garbage();
            if !self.commands.is_full() {
                let update = RackUpdate::with_ext(settings, self.modules.send_ready())
                    .expect("the instances are of the rack's modules");
                // (there is a place in the queue)
                let _ = self.push(Command::RackModules(update));
            }
        }
        self.modules.busy()
    }

    /// The RESTART button of the third-party module in `slot`: a new instance is loaded and
    /// replaces the one there. False if there is no installed module in it.
    pub fn restart_module(&mut self, slot: u8) -> bool {
        self.modules.restart(slot)
    }

    /// What the third-party module in `slot` (its [`ModuleRef::inst`]) does, as of the last
    /// snapshot. Its load and its own meters are in the snapshot, under
    /// [`ModuleMeters::ext`].
    ///
    /// [`ModuleRef::inst`]: orb_engine::master_rack::ModuleRef::inst
    /// [`ModuleMeters::ext`]: orb_engine::master_rack::ModuleMeters::ext
    pub fn module_state(&mut self, slot: u8) -> ModuleState {
        let meters = &self.snapshot.read().master_rack_meters.modules.ext;
        self.modules.state(slot, meters.get(slot as usize))
    }

    /// The runtime the modules load with, for an export's own instances, which must not be made
    /// on the UI thread; an error on a system it does not support. An export's load and one of
    /// the player can run at the same time.
    pub fn module_host(&mut self) -> Result<Arc<Host>, String> {
        self.modules.host()
    }

    /// Queues a command (after dropping what the callback handed back). A full queue returns
    /// the command. A data block of the wrong length is refused here (the device would read
    /// past it). A rack with third-party modules goes through [`Player::set_rack`]: what is sent
    /// here as [`Command::MasterRack`] loads none.
    pub fn send(&mut self, c: Command) -> Result<(), Command> {
        self.collect_garbage();
        if let Command::DeviceData { device, payload } = &c
            && payload.len() != device.data_len()
        {
            return Err(c);
        }
        if let Command::Pattern { device, bytes, .. } = &c
            && PatternShape::of(*device).map(|s| s.len) != Some(bytes.len())
        {
            return Err(c);
        }
        if let Command::Load(e) = &c {
            assert!(
                e.process_state().same(&self.process),
                "a song for this player is built by Player::build"
            );
        }
        self.push(c)
    }

    fn push(&mut self, c: Command) -> Result<(), Command> {
        self.commands.push(c).map_err(|rtrb::PushError::Full(c)| c)
    }

    /// Drops what the callback handed back; returns how many boxes.
    pub fn collect_garbage(&mut self) -> usize {
        let mut n = 0;
        while let Ok(g) = self.garbage.pop() {
            drop(g);
            n += 1;
        }
        n
    }

    /// The latest snapshot.
    pub fn snapshot(&mut self) -> &Snapshot {
        self.snapshot.read()
    }

    /// The current song's tracks as the callback last copied them ([`Tracks`]).
    pub fn tracks(&mut self) -> &Tracks {
        self.tracks.read()
    }
}

/// The buffers of the machines the engine wrote in this call.
fn written(outs: &[[[f32; CALL_FRAMES]; 2]; MACHINES], wrote: [bool; MACHINES]) -> MachineIn<'_> {
    std::array::from_fn(|m| wrote[m].then(|| outs[m].each_ref().map(|b| &b[..])))
}

/// The rack's clock ([`orb_engine::master_rack::RackClock`]): nanoseconds since this thread first
/// asked, which is enough, because the rack only takes differences within a call. The origin is
/// per thread so that it needs no lock, and without a destructor, so that it needs no memory.
///
/// The system's monotonic clock behind [`Instant`] takes none either: `QueryPerformanceCounter`
/// on Windows, `clock_gettime` on Linux (in the process, without a system call, on the usual
/// clock sources) and on macOS.
fn clock() -> u64 {
    thread_local! {
        static ORIGIN: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    let now = Instant::now();
    let origin = ORIGIN.get().unwrap_or_else(|| {
        ORIGIN.set(Some(now));
        now
    });
    now.saturating_duration_since(origin).as_nanos() as u64
}

impl Audio {
    /// Fills `out` (interleaved stereo int16 at 44.1 kHz, `out.len() / 2` frames) with the
    /// engine's output, running an engine call whenever the last one is used up.
    pub fn render_i16(&mut self, out: &mut [i16]) {
        self.pull(out.len() / 2, |i, l, r| {
            out[2 * i] = l;
            out[2 * i + 1] = r;
        });
    }

    /// [`Audio::render_i16`] as f32 (`x / 32768`, exact).
    pub fn render_f32(&mut self, out: &mut [f32]) {
        self.pull(out.len() / 2, |i, l, r| {
            out[2 * i] = l as f32 / 32768.0;
            out[2 * i + 1] = r as f32 / 32768.0;
        });
    }

    fn pull(&mut self, frames: usize, mut put: impl FnMut(usize, i16, i16)) {
        let mut i = 0;
        while i < frames {
            if self.pos == CALL_FRAMES {
                self.call();
            }
            let n = (CALL_FRAMES - self.pos).min(frames - i);
            for k in 0..n {
                let s = 2 * (self.pos + k);
                put(i + k, self.buf[s], self.buf[s + 1]);
            }
            self.pos += n;
            i += n;
        }
    }

    /// One engine call: the queued commands, then 1024 frames, then the snapshot.
    fn call(&mut self) {
        // once per thread, and nothing after that: another output stream has another thread
        Host::prepare_audio_thread();
        while self.garbage.slots() >= GARBAGE_PER_COMMAND {
            let Ok(c) = self.commands.pop() else { break };
            self.apply(c);
        }
        // a faulting call writes nothing (`Engine::fault`): silence rather than the last call
        self.buf.fill(0);
        let faults = self.faults();
        // the song's tempo and position before this call renders, for ORB-LFO2000's sync
        let seq = &self.current.frame.seq;
        let (song_tempo, song_ticks) = (seq.globals.tempo, seq.pos);
        // the master meters' block clock before the call, to measure the rack's output with it
        let clock = self.current.meter_clock();
        // the machines with a cable of their own leave the mix, by the engine's fade, unless
        // the rack only listens to them
        self.current.set_direct(self.master_rack.direct());
        let [k808, k909] = &mut self.key;
        let outs = [&mut self.machines, &mut self.taps]
            .map(|outs| Some(outs.each_mut().map(|m| m.each_mut().map(|b| &mut b[..]))));
        let wrote = self.current.render_tapped(
            &mut self.buf[..],
            CALL_FRAMES,
            Some([&mut k808[..], &mut k909[..]]),
            outs,
        );
        let faulted = self.faults() != faults;
        if faulted {
            self.buf.fill(0);
            for b in self.machines.iter_mut().chain(&mut *self.taps).flatten() {
                b.fill(0.0);
            }
        }
        // master rack post-master remastering: only when explicitly enabled (or while POWER
        // fades to or from it)
        if self.master_rack.running() {
            // the vinyl unit's record turns while the song plays
            self.master_rack.transport_playing = self.current.playing();
            // a synced LFO follows the song's tempo and position
            self.master_rack.song_tempo = song_tempo;
            self.master_rack.song_ticks = song_ticks;
            for i in 0..CALL_FRAMES {
                self.master_l[i] = self.buf[2 * i] as f32 / 32768.0;
                self.master_r[i] = self.buf[2 * i + 1] as f32 / 32768.0;
            }
            // the sidechain key: the 808's and the 909's channel of this call (none after a
            // fault, whose output is silence)
            let key = (!faulted).then(|| [&self.key[0][..], &self.key[1][..]]);
            self.master_rack.process_stereo_tapped(
                &mut self.master_l[..],
                &mut self.master_r[..],
                key,
                written(&self.machines, wrote[0]),
                written(&self.taps, wrote[1]),
            );
            // the update that waited, if this call took it: the slot of its command
            self.throw_spent();
            // ReBirth's master meters over the rack's output, before its int16 rounding as the
            // engine's take the master bus before its conversion (so an over shows full scale);
            // the 1024-frame calls leave no partial block, so no sample is ever dropped
            let _ = self.master_meters.follow(
                clock,
                self.current.meter_clock(),
                faulted,
                &self.master_l[..],
                &self.master_r[..],
            );
            for i in 0..CALL_FRAMES {
                let l = (self.master_l[i] * 32768.0)
                    .round()
                    .clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                let r = (self.master_r[i] * 32768.0)
                    .round()
                    .clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                self.buf[2 * i] = l;
                self.buf[2 * i + 1] = r;
            }
        } else {
            self.master_rack.pass();
            // in bypass the engine's own: a switch to the rack goes on from its peaks
            self.master_meters = MasterMeters::of(&self.current.frame.state);
        }
        // the preview player, after the song (`SafeSoundCallback` step 4) and after the Master
        // Rack and its master meters (task-214): the rack's units never process it and the
        // meters never show it, as the original's meters never do
        if self.preview_on
            && let Some(p) = &self.preview
        {
            let audio = p.sample.audio();
            self.preview_pos = mix_preview(&mut self.buf[..], audio, self.preview_pos);
            if self.preview_pos == audio.len() {
                self.preview_on = false;
            }
        }
        self.pos = 0;
        self.frames += CALL_FRAMES as u64;
        self.publish();
    }

    fn faults(&self) -> u64 {
        self.current.fault().map_or(0, |f| f.calls)
    }

    fn throw(&mut self, g: Garbage) {
        // `call` keeps GARBAGE_PER_COMMAND slots free for every command it applies
        if let Err(rtrb::PushError::Full(g)) = self.garbage.push(g) {
            // unreachable; leak rather than free memory in the callback
            std::mem::forget(g);
        }
    }

    /// The updates the Master Rack is done with.
    fn throw_spent(&mut self) {
        while let Some(u) = self.master_rack.take_spent() {
            self.throw(Garbage::MasterRack(u));
        }
    }

    /// The song the commands address: the pending one, else the current one.
    fn target(&mut self) -> &mut Engine {
        match &mut self.pending {
            Some(p) => p,
            None => &mut self.current,
        }
    }

    fn apply(&mut self, c: Command) {
        match c {
            Command::Play => {
                if let Some(new) = self.pending.take() {
                    self.switch(new);
                } else {
                    self.current.play();
                }
            }
            Command::Stop => self.target().stop(),
            Command::Locate(t) => self.target().locate(t),
            Command::SongMode(on) => self.target().set_song_mode(on as u8),
            Command::Record(on) => self.target().set_record(on as u8),
            Command::LoopOn(on) => self.target().set_loop_on(on as u8),
            Command::LoopStart(t) => self.target().set_loop_start(t),
            Command::LoopEnd(t) => self.target().set_loop_end(t),
            Command::Tempo(t) => self.target().set_tempo(t),
            Command::Shuffle(v) => self.target().set_shuffle(v),
            Command::Vintage(on) => self.target().set_vintage(on as u8),
            Command::Param {
                device,
                ctrl,
                value,
            } => self.target().set_param(device, ctrl, value),
            Command::Master(v) => self.target().frame.devices.mixer.set_master(v),
            Command::ChannelEnabled { channel, on } => self
                .target()
                .frame
                .devices
                .mixer
                .set_enabled(channel as usize, on as u8),
            Command::DeviceData { device, payload } => {
                if payload.len() == device.data_len() {
                    self.target().device_data(device, &payload);
                }
                self.throw(Garbage::Bytes(payload));
            }
            Command::DeviceParam {
                device,
                ctrl,
                value,
            } => self.target().device_param(device, ctrl, value),
            Command::MixerGlobal { id, value } => self.target().mixer_global(id, value),
            Command::MixerChannel {
                channel,
                field,
                value,
            } => self.target().mixer_channel(channel, field, value),
            Command::PatternField {
                device,
                pattern,
                field,
                value,
            } => self.target().pattern_field(device, pattern, field, value),
            Command::PatternHeader {
                device,
                pattern,
                header,
            } => self.target().pattern_header(device, pattern, header),
            Command::Pattern {
                device,
                pattern,
                bytes,
            } => {
                self.target().pattern(device, pattern, &bytes);
                self.throw(Garbage::Bytes(bytes));
            }
            Command::StepField {
                device,
                pattern,
                step,
                field,
                value,
            } => self
                .target()
                .step_field(device, pattern, step, field, value),
            Command::Step {
                device,
                pattern,
                step,
                bytes,
            } => {
                if let Some(s) = PatternShape::of(device) {
                    self.target().step(device, pattern, step, &bytes[..s.step]);
                }
            }
            Command::Load(new) => self.activate(new),
            Command::Mod(mut m) => {
                let ModSwap { samples, retired } = &mut *m;
                self.target().set_samples(samples, retired);
                self.throw(Garbage::Mod(m));
            }
            Command::Preview(p) => {
                if let Some(old) = self.preview.replace(p) {
                    self.throw(Garbage::Preview(old));
                }
                self.preview_pos = 0;
                self.preview_on = true;
            }
            Command::PreviewStop => self.preview_on = false,
            Command::DeleteEvents {
                track,
                tick_start,
                tick_end,
                ctrl,
            } => {
                self.target()
                    .delete_events(track, tick_start, tick_end, ctrl);
            }
            Command::InsertEvents { track, events } => {
                self.target().add_events(track, &events);
                self.throw(Garbage::TrackEvents(events));
            }
            Command::MasterRack(update) => {
                // the last update wins, and a plan change waits in the rack for its duck
                // (docs/modular_rack.md 6.3)
                self.master_rack.update(update);
                self.throw_spent();
            }
            Command::RackModules(mut update) => {
                update.set_power(self.master_rack.power());
                self.master_rack.update(update);
                self.throw_spent();
            }
        }
    }

    /// Top-level msg 53, `sub_1001BDA4`: the new song becomes the pending one (0x1001BDB6); unless
    /// the current song plays (0x1001BDC7), slot 6 runs on the current song (0x1001BDD0; of it
    /// only the delay's refill of the shared line outlives the song) and the new song becomes
    /// current (`sub_1001BD24`).
    fn activate(&mut self, new: Box<Engine>) {
        if let Some(old) = self.pending.take() {
            self.throw(Garbage::Engine(old));
        }
        if self.current.playing() {
            self.pending = Some(new);
        } else {
            self.current.frame.devices.silence_all();
            self.make_current(new);
        }
    }

    /// Msg 35 `{1,1}` on the pending song, `sub_1001BE74`: when the current song plays it is
    /// halted (`sub_100218A0`, 0x1001BEB1) and gets slot 6 (0x1001BECB); the new song is started
    /// (0x1001BF23: the play body 0x1001F7E4) and made current (0x1001BF07).
    fn switch(&mut self, mut new: Box<Engine>) {
        if self.current.playing() {
            self.current.halt();
            self.current.frame.devices.silence_all();
        }
        new.play();
        self.make_current(new);
    }

    fn make_current(&mut self, new: Box<Engine>) {
        let old = std::mem::replace(&mut self.current, new);
        self.throw(Garbage::Engine(old));
        // a plan change waiting for its duck is taken by the reset
        self.master_rack.reset();
        self.throw_spent();
        self.master_rack.settings.active = false;
        self.master_meters = MasterMeters::of(&self.current.frame.state);
        self.generation += 1;
    }

    fn publish(&mut self) {
        let e = &self.current;
        let f = &e.frame;
        let g = &f.seq.globals;
        let s = self.snapshot.input_buffer_mut();
        s.frames = self.frames;
        s.generation = self.generation;
        s.pending = self.pending.is_some();
        s.tick = f.seq.tick_pos();
        s.playing = g.play != 0;
        s.recording = g.byte2 != 0;
        s.song_mode = g.song_mode != 0;
        s.loop_on = g.loop_on != 0;
        s.loop_start = g.loop_start;
        s.loop_end = g.loop_end;
        s.tempo = g.tempo;
        s.shuffle = g.shuffle;
        s.vintage = f.vintage;
        s.mixer = f.devices.mixer.live;
        for (m, ch) in s.channel_meters.iter_mut().zip(&f.state.channels) {
            *m = ch.meter;
        }
        // the rack's output while it is active, else the engine's (task-211)
        s.master_meters = if self.master_rack.settings.active {
            self.master_meters.meter
        } else {
            f.state.master_meter
        };
        for (p, d) in s.patterns.iter_mut().zip(&f.devices.channels) {
            *p = d.playing_pattern();
        }
        let d = &f.devices;
        s.live[0] = LiveBlock::default();
        for (c, dev) in d.channels.iter().enumerate() {
            s.live[1 + c].set(dev.live());
        }
        s.live[Device::Delay as usize].set(d.delay.live());
        s.live[Device::Distortion as usize].set(d.dist.live());
        s.live[Device::Pcf as usize].set(d.pcf.live());
        s.live[Device::Compressor as usize].set(d.comp.live());
        let sm = s.song_mode;
        s.saved[0] = LiveBlock::default();
        for (c, dev) in d.channels.iter().enumerate() {
            s.saved[1 + c].set(dev.saved_block(sm));
        }
        s.saved[Device::Delay as usize].set(d.delay.saved_block(sm));
        s.saved[Device::Distortion as usize].set(d.dist.saved_block(sm));
        s.saved[Device::Pcf as usize].set(d.pcf.saved_block(sm));
        s.saved[Device::Compressor as usize].set(d.comp.saved_block(sm));
        s.saved_mixer = d.mixer.saved(sm);
        s.master_rack_meters = self.master_rack.meters;
        s.faulted_calls = e.fault().map_or(0, |f| f.calls);
        s.output_errors = self.output_errors;
        self.snapshot.publish();
        // the tracks, when they changed: copied into lists that have the room
        let now = (self.generation, f.seq.revision);
        if self.tracks_published != Some(now) {
            let t = self.tracks.input_buffer_mut();
            t.generation = now.0;
            t.revision = now.1;
            t.merges = f.seq.merges;
            t.events.copy_tracks_from(&f.seq.pool);
            self.tracks.publish();
            self.tracks_published = Some(now);
        }
    }

    /// The current song (for tests and diagnostics; the UI reads the [`Snapshot`]).
    pub fn current(&self) -> &Engine {
        &self.current
    }

    /// The current song, mutable (for tests, and for reading the empty song `Player::new`
    /// builds, e.g. its pattern arrays, before the callback runs; the callback is the only
    /// other user).
    pub fn current_mut(&mut self) -> &mut Engine {
        &mut self.current
    }

    /// The Master Rack the callback runs (for tests and diagnostics).
    pub fn master_rack(&self) -> &MasterRack {
        &self.master_rack
    }

    /// The preview player's state: its position in frames while it plays, `None` when it does
    /// not (for tests and diagnostics).
    pub fn preview_position(&self) -> Option<usize> {
        self.preview_on.then_some(self.preview_pos)
    }

    /// A device callback output silence because the resampler failed.
    pub(crate) fn output_error(&mut self) {
        self.output_errors += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::mix_preview;

    /// `add esi, 80000000h; adc esi, 80000000h; sar esi, 1` (0x1001AF7E) for one 32-bit value.
    fn original_half(s: i32) -> i32 {
        let (a, c1) = (s as u32).overflowing_add(0x8000_0000);
        let b = a.wrapping_add(0x8000_0000).wrapping_add(c1 as u32);
        (b as i32) >> 1
    }

    #[test]
    fn the_half_rounds_toward_zero_as_the_original() {
        for s in i16::MIN..=i16::MAX {
            let mut buf = [0i16; 2];
            mix_preview(&mut buf, &[s], 0);
            assert_eq!(buf[0] as i32, original_half(s as i32), "s = {s}");
            assert_eq!(buf[0], buf[1]);
        }
        let mut buf = [0i16; 8];
        mix_preview(&mut buf, &[-3, -1, 1, 3], 0);
        assert_eq!(buf, [-1, -1, 0, 0, 0, 0, 1, 1]);
    }

    #[test]
    fn left_and_right_saturate_each() {
        let mut buf = [32_000, -32_000, -32_000, 32_000, 100, -100];
        let end = mix_preview(&mut buf, &[32_767, -32_768, 5], 0);
        assert_eq!(end, 3);
        // +16383: L saturates, R does not; -16384: L saturates, R does not; +2 on both
        assert_eq!(buf, [32_767, -15_617, -32_768, 15_616, 102, -98]);
    }

    #[test]
    fn it_mixes_what_is_left_and_no_more() {
        let audio = [2i16, 4, 6, 8, 10];
        // a two-frame buffer from position 1: frames 1 and 2
        let mut buf = [0i16; 4];
        assert_eq!(mix_preview(&mut buf, &audio, 1), 3);
        assert_eq!(buf, [2, 2, 3, 3]);
        // the last two frames into a longer buffer: the rest of it untouched
        let mut buf = [7i16; 8];
        assert_eq!(mix_preview(&mut buf, &audio, 3), 5);
        assert_eq!(buf, [11, 11, 12, 12, 7, 7, 7, 7]);
        // at the end: nothing
        assert_eq!(mix_preview(&mut buf, &audio, 5), 5);
        assert_eq!(mix_preview(&mut buf, &[], 0), 0);
    }
}
