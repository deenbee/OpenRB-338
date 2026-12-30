//! The export driver: "Export Loop as Audio File" as Rebirth.exe runs it (`sub_427988` →
//! `sub_4280D5`, `docs/export_state.md` section 4) after `N` idle blocks, which is how
//! `tools/rbhost` reproduces the app's exports (`docs/export_state.md` sections 12 and 13).

use super::{Activation, BLOCK, CHANNELS, Engine, LoadRefused, Route};
use crate::song::{Globals, Song};

/// The frames of one realtime MME call (`docs/export_state.md` section 2.1): the idle blocks are
/// rendered 16 at a time, as the app's stream and rbhost do.
pub const REALTIME_FRAMES: usize = 1024;
/// The frames of a full export chunk (`cmp [ebp+var_14], 800h` at 0x428186).
pub const CHUNK_FRAMES: i32 = 2048;
/// `dbl_4BBE08`: ticks per quarter note.
const PPQ: f64 = f64::from_bits(0x4068_0000_0000_0000); // 192.0
/// `dbl_4BBE10`: 60 s * 44100 frames * 1000 (the tempo is BPM * 1000).
const FRAMES_MILLI_MINUTE: f64 = f64::from_bits(0x41E3_B6D8_3000_0000); // 2646000000.0

/// What the export queries from the engine before it starts (msg 20, ids 4, 12 and 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportRange {
    /// BPM * 1000.
    pub tempo: u32,
    /// The loop start and end in ticks.
    pub loop_start: u32,
    pub loop_end: u32,
}

impl From<&Globals> for ExportRange {
    fn from(g: &Globals) -> Self {
        ExportRange {
            tempo: g.tempo,
            loop_start: g.loop_start,
            loop_end: g.loop_end,
        }
    }
}

/// The frame counts of the export's `SafeSoundCallback` calls, `sub_4280D5` (0x428139..0x4281DB):
/// ```text
/// pos = (double)start
/// do  n = ftol((end - pos) / (tempo * (192.0 / 2646000000.0)))
///     if n >= 2048: n = 2048 else last
///     step = (tempo * n) * (192.0 / 2646000000.0)
///     render n; pos = pos + step
/// until last
/// ```
/// The values are 32-bit `fild`s; `192/2646e6` is divided at run time; `__ftol` truncates.
pub fn chunk_sizes(r: ExportRange) -> Vec<i32> {
    let tempo = r.tempo as i32 as f64;
    let end = r.loop_end as i32 as f64;
    let mut pos = r.loop_start as i32 as f64;
    let mut out = Vec::new();
    loop {
        let mut n = ((end - pos) / (tempo * (PPQ / FRAMES_MILLI_MINUTE))) as i64 as i32;
        let last = n < CHUNK_FRAMES;
        if !last {
            n = CHUNK_FRAMES;
        }
        let step = (tempo * n as f64) * (PPQ / FRAMES_MILLI_MINUTE);
        out.push(n);
        pos += step;
        if last {
            return out;
        }
    }
}

/// The exported frame count: the sum of the chunks (the file gets `4*n` bytes per chunk).
pub fn frame_count(r: ExportRange) -> usize {
    chunk_sizes(r).iter().map(|&n| n.max(0) as usize).sum()
}

/// Renders `idle_blocks` 64-frame blocks with the transport stopped: `idle_blocks / 16` calls of
/// 1024 frames, then one call for the remainder (rbhost's `render_idle`).
pub fn render_idle(engine: &mut Engine, idle_blocks: u32) {
    render_idle_into(engine, idle_blocks, &mut vec![0i16; 2 * REALTIME_FRAMES]);
}

/// [`render_idle`] into the caller's buffer (at least 1024 frames).
fn render_idle_into(engine: &mut Engine, idle_blocks: u32, buf: &mut [i16]) {
    for _ in 0..idle_blocks / 16 {
        engine.render(buf, REALTIME_FRAMES);
    }
    let rest = (idle_blocks % 16) as usize * BLOCK;
    if rest > 0 {
        engine.render(buf, rest);
    }
}

/// The export as rbhost runs it (`tools/rbhost/rbhost.c`, `docs/export_state.md` section 4) on
/// a song the caller has loaded ([`Engine::load`]) and activated ([`Engine::activate`]):
/// `idle_blocks` idle blocks, stop, locate to the loop start, play, the chunks of
/// [`chunk_sizes`], then stop, msg 33 and a 0-frame call (which drops the last chunk's leftover).
/// Each message is applied by a 0-frame call that renders nothing, so the messages are applied
/// here directly. Returns interleaved int16 stereo.
///
/// One int16 buffer, zeroed once, serves the idle calls and every chunk, as rbhost's static
/// `chunk_buf` does; the app's export loop `sub_4280D5` likewise renders every chunk into the
/// one buffer `sub_427988` allocates (`operator new(0x2000)` at 0x427C2F, not cleared; the
/// callback at 0x4281C3, the write at 0x4281F2). A render call that ends in a
/// [`super::Fault`] writes nothing ([`Engine::fault`]), so its chunk repeats what the buffer
/// held: the previous chunk's samples, or the idle calls', or zeros.
pub fn export(engine: &mut Engine, range: ExportRange, idle_blocks: u32) -> Vec<i16> {
    export_into(engine, range, idle_blocks, None)
}

/// [`export`] that also returns the Master Rack's sidechain key ([`Engine::render_keyed`]): per
/// frame of the export, the TR-808's and the TR-909's channel bus. Not in the original; the samples
/// are [`export`]'s.
pub fn export_keyed(
    engine: &mut Engine,
    range: ExportRange,
    idle_blocks: u32,
) -> (Vec<i16>, Vec<[f32; 2]>) {
    let mut s = Stems::default();
    let samples = export_into(engine, range, idle_blocks, Some(&mut s));
    (samples, s.keys)
}

/// What an export gives the Master Rack beside the mix ([`export_song_routed`]), per frame.
#[derive(Debug, Clone, Default)]
pub struct Stems {
    /// The sidechain key: the TR-808's and the TR-909's channel bus.
    pub keys: Vec<[f32; 2]>,
    /// The clean sound, left and right, of the channels that are not on [`Route::Mix`]
    /// ([`Engine::set_direct`]): off the mix, or in it with something listening to them. Empty
    /// for the others.
    pub machines: [Vec<[f32; 2]>; CHANNELS],
}

fn export_into(
    engine: &mut Engine,
    range: ExportRange,
    idle_blocks: u32,
    mut stems: Option<&mut Stems>,
) -> Vec<i16> {
    let mut buf = vec![0i16; 2 * CHUNK_FRAMES as usize];
    render_idle_into(engine, idle_blocks, &mut buf);
    engine.stop();
    engine.render(&mut [], 0);
    engine.locate(range.loop_start);
    engine.play();
    engine.render(&mut [], 0);
    let mut out = Vec::with_capacity(2 * frame_count(range));
    // the key's buffers, grown to the largest chunk
    let mut key: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
    // and the machines' outputs
    let mut outs: [[Vec<f32>; 2]; CHANNELS] = Default::default();
    if let Some(s) = stems.as_deref_mut() {
        s.keys.reserve(frame_count(range));
    }
    for n in chunk_sizes(range) {
        // rbhost writes only positive counts; the app would pass a negative byte count to its
        // writer, which never happens for a loop of positive length
        let n = n.max(0) as usize;
        match stems.as_deref_mut() {
            None => engine.render(&mut buf, n),
            Some(s) => {
                // a faulting call leaves the key of the chunk before, as `buf` keeps its samples
                if key[0].len() < n {
                    key = [vec![0.0; n], vec![0.0; n]];
                    outs = std::array::from_fn(|_| key.clone());
                }
                let [k808, k909] = &mut key;
                // the taps alone: with the routes set from the start they are whole, and equal
                // to the outputs of the channels off the mix
                let taps = outs.each_mut().map(|o| o.each_mut().map(|b| &mut b[..]));
                let [_, wrote] = engine.render_tapped(
                    &mut buf,
                    n,
                    Some([&mut k808[..], &mut k909[..]]),
                    [None, Some(taps)],
                );
                let pairs = |a: &[f32], b: &[f32], to: &mut Vec<[f32; 2]>| {
                    to.extend(a[..n].iter().zip(&b[..n]).map(|(&a, &b)| [a, b]));
                };
                pairs(k808, k909, &mut s.keys);
                for ((o, to), _) in outs.iter().zip(&mut s.machines).zip(wrote).filter(|m| m.1) {
                    pairs(&o[0], &o[1], to);
                }
            }
        }
        out.extend_from_slice(&buf[..2 * n]);
    }
    engine.stop();
    engine.reset();
    engine.render(&mut [], 0);
    out
}

/// rbhost's whole run on a new song (by default, `--idle-blocks N`): load `song`, activate it
/// over the stopped "Untitled song" ([`Activation::ReplacesCurrent`]), then [`export`] with the
/// range the export queries (msg 20 ids 4, 12, 16, which read the loaded globals). A load the
/// pool refuses gives no export: the app opens no window for the song.
pub fn export_song(
    engine: &mut Engine,
    song: &Song,
    idle_blocks: u32,
) -> Result<Vec<i16>, LoadRefused> {
    engine.load(song)?;
    engine.activate(Activation::ReplacesCurrent {
        current_playing: false,
    });
    Ok(export(
        engine,
        ExportRange::from(&song.globals),
        idle_blocks,
    ))
}

/// [`export_song`] with the sidechain key of [`export_keyed`].
pub fn export_song_keyed(
    engine: &mut Engine,
    song: &Song,
    idle_blocks: u32,
) -> Result<(Vec<i16>, Vec<[f32; 2]>), LoadRefused> {
    engine.load(song)?;
    engine.activate(Activation::ReplacesCurrent {
        current_playing: false,
    });
    Ok(export_keyed(
        engine,
        ExportRange::from(&song.globals),
        idle_blocks,
    ))
}

/// [`export_song_keyed`] on a new engine with each channel where `routes` has it from the
/// start, and the clean sound of those that are not on [`Route::Mix`].
pub fn export_song_routed(
    engine: &mut Engine,
    song: &Song,
    idle_blocks: u32,
    routes: [Route; CHANNELS],
) -> Result<(Vec<i16>, Stems), LoadRefused> {
    engine.set_direct(routes);
    engine.load(song)?;
    engine.activate(Activation::ReplacesCurrent {
        current_playing: false,
    });
    let range = ExportRange::from(&song.globals);
    let mut stems = Stems::default();
    for (m, r) in stems.machines.iter_mut().zip(routes) {
        if r != Route::Mix {
            m.reserve(frame_count(range));
        }
    }
    let samples = export_into(engine, range, idle_blocks, Some(&mut stems));
    Ok((samples, stems))
}

/// The 44-byte header rbhost and the app write before the samples (16-bit stereo 44100 Hz PCM).
pub fn wav_header(frames: usize) -> [u8; 44] {
    let data = (frames * 4) as u32;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&2u16.to_le_bytes());
    h[24..28].copy_from_slice(&44100u32.to_le_bytes());
    h[28..32].copy_from_slice(&(44100u32 * 4).to_le_bytes());
    h[32..34].copy_from_slice(&4u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

/// The whole WAV file of an export.
pub fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let mut b = Vec::with_capacity(44 + 2 * samples.len());
    b.extend_from_slice(&wav_header(samples.len() / 2));
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}
