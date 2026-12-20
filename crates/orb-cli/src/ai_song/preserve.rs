//! The import with `preserve` (docs/ai_song_format.md section 15): the song the document's values
//! build is put on top of the preserved chunk bytes, so that what the document did not change
//! keeps its exact bytes, also those the format does not model.
//!
//! 1. The preserved bodies and the bodies of the song built from the values are joined into a file,
//!    which `rbs::Song` parses: the base `B`.
//! 2. The document an export would write of `B` is imported without preserve: `V`, the values the
//!    base decodes to (the version paths of `docs/song_load.md` section 2 included, because the
//!    export reads the engine's load of `B`).
//! 3. Each field of the song `N` built from the document that differs from `V` is written into `B`;
//!    a track whose events differ is rebuilt from `N`.
//! 4. A base older than 4.2 whose version-dependent chunks (GLOB, MIXR, the 808 chunk, the mixer
//!    and 808 tracks) changed becomes a 4.2.0 file, and those five are `N`'s.

use super::export::{Options, export_rbs};
use super::iff::{self, Bodies};
use super::import_text;

use rbs::Song;

/// The decoded members of the document's `preserve`.
#[derive(Default)]
pub(super) struct Parts {
    pub head: Option<Vec<u8>>,
    pub glob: Option<Vec<u8>>,
    pub usri: Option<Vec<u8>>,
    pub devices: [Option<Vec<u8>>; 9],
    pub tracks: [Option<Vec<u8>>; 9],
    pub unknown: Vec<(usize, [u8; 4], Vec<u8>)>,
}

impl Parts {
    pub fn is_empty(&self) -> bool {
        self.head.is_none()
            && self.glob.is_none()
            && self.usri.is_none()
            && self.devices.iter().all(Option::is_none)
            && self.tracks.iter().all(Option::is_none)
            && self.unknown.is_empty()
    }
}

/// A problem the application found: the path, what was found and what was expected.
pub(super) type Note = (String, String, String);

/// Puts `n`, the song of the document's values, on top of the preserved bytes.
pub(super) fn apply(n: Song, parts: &Parts) -> Result<(Song, Vec<Note>), String> {
    let mut b: Bodies = iff::split(&n.write().map_err(|e| e.to_string())?)?;
    let put = |dst: &mut Vec<u8>, src: &Option<Vec<u8>>| {
        if let Some(s) = src {
            *dst = s.clone();
        }
    };
    put(&mut b.head, &parts.head);
    put(&mut b.glob, &parts.glob);
    put(&mut b.usri, &parts.usri);
    for i in 0..9 {
        put(&mut b.devices[i], &parts.devices[i]);
        put(&mut b.tracks[i], &parts.tracks[i]);
    }
    b.unknown = parts.unknown.clone();
    let mut base = Song::parse(&iff::join(&b)).map_err(|e| format!("the preserved bytes: {e}"))?;
    let text = export_rbs(
        &base,
        Options {
            full: false,
            preserve: false,
        },
    )
    .map_err(|e| format!("the preserved bytes do not load as a song: {e}"))?
    .text;
    let v = import_text(&text)
        .song
        .ok_or("the preserved bytes do not make a song this format can say")?;
    let mut notes = Vec::new();
    overlay(&mut base, &n, &v, parts, &mut notes);
    Ok((base, notes))
}

/// `*b = n` where the document's value differs from what the base decodes to.
fn upd<T: PartialEq + Clone>(b: &mut T, n: &T, v: &T) {
    if n != v {
        *b = n.clone();
    }
}

fn overlay(b: &mut Song, n: &Song, v: &Song, parts: &Parts, notes: &mut Vec<Note>) {
    let old = (b.head.major, b.head.minor) < (4, 2);
    // a file older than 4.2 whose version-dependent chunks are not all kept is not a base the
    // values can be compared with
    let incomplete = parts.glob.is_none()
        || parts.devices[0].is_none()
        || parts.devices[7].is_none()
        || parts.tracks[0].is_none()
        || parts.tracks[3].is_none();
    let versioned = (old && incomplete)
        || n.glob != v.glob
        || n.mixer != v.mixer
        || n.tr808 != v.tr808
        || n.tracks[0] != v.tracks[0]
        || n.tracks[3] != v.tracks[3];
    if old && versioned {
        notes.push((
            "preserve.head".into(),
            format!(
                "a version {}.{}.{} file with a changed mixer, 808 or globals",
                b.head.major, b.head.minor, b.head.revision
            ),
            concat!(
                "the song becomes version 4.2.0, and its globals, mixer, 808 chunk and ",
                "tracks are built from the document"
            )
            .into(),
        ));
        b.head.major = 4;
        b.head.minor = 2;
        b.head.revision = 0;
        b.glob = n.glob.clone();
        b.mixer = n.mixer.clone();
        b.tr808 = n.tr808.clone();
        b.tracks[0] = n.tracks[0].clone();
        b.tracks[3] = n.tracks[3].clone();
    }
    upd(&mut b.head.copyright, &n.head.copyright, &v.head.copyright);
    if !(old && versioned) {
        let (g, ng, vg) = (&mut b.glob, &n.glob, &v.glob);
        upd(&mut g.song_mode, &ng.song_mode, &vg.song_mode);
        upd(&mut g.loop_on, &ng.loop_on, &vg.loop_on);
        upd(&mut g.tempo, &ng.tempo, &vg.tempo);
        upd(&mut g.loop_start, &ng.loop_start, &vg.loop_start);
        upd(&mut g.loop_end, &ng.loop_end, &vg.loop_end);
        upd(&mut g.shuffle, &ng.shuffle, &vg.shuffle);
        upd(&mut g.mod_name, &ng.mod_name, &vg.mod_name);
        upd(&mut g.mod_ftp, &ng.mod_ftp, &vg.mod_ftp);
        upd(&mut g.mod_www, &ng.mod_www, &vg.mod_www);
        upd(&mut g.vintage, &ng.vintage, &vg.vintage);
        let (m, nm, vm) = (&mut b.mixer, &n.mixer, &v.mixer);
        upd(&mut m.master, &nm.master, &vm.master);
        upd(&mut m.comp_id, &nm.comp_id, &vm.comp_id);
        upd(&mut m.pcf_id, &nm.pcf_id, &vm.pcf_id);
        for c in 0..4 {
            let (x, nx, vx) = (&mut m.channels[c], &nm.channels[c], &vm.channels[c]);
            upd(&mut x.enabled, &nx.enabled, &vx.enabled);
            upd(&mut x.level, &nx.level, &vx.level);
            upd(&mut x.pan, &nx.pan, &vx.pan);
            upd(&mut x.delay_send, &nx.delay_send, &vx.delay_send);
            upd(&mut x.dist, &nx.dist, &vx.dist);
        }
    }
    let (u, nu, vu) = (&mut b.usri, &n.usri, &v.usri);
    upd(&mut u.window_title, &nu.window_title, &vu.window_title);
    upd(&mut u.text, &nu.text, &vu.text);
    upd(&mut u.web_page, &nu.web_page, &vu.web_page);
    upd(&mut u.show_on_open, &nu.show_on_open, &vu.show_on_open);
    params(&mut b.delay.values, &n.delay.values, &v.delay.values);
    params(&mut b.pcf.values, &n.pcf.values, &v.pcf.values);
    params(&mut b.dist.values, &n.dist.values, &v.dist.values);
    params(&mut b.comp.values, &n.comp.values, &v.comp.values);
    for i in 0..2 {
        let (t, nt, vt) = (&mut b.tb303[i], &n.tb303[i], &v.tb303[i]);
        params(&mut t.params, &nt.params, &vt.params);
        for p in 0..32 {
            let (x, nx, vx) = (&mut t.patterns[p], &nt.patterns[p], &vt.patterns[p]);
            upd(&mut x.shuffle, &nx.shuffle, &vx.shuffle);
            upd(&mut x.length, &nx.length, &vx.length);
            for s in 0..16 {
                let (x, nx, vx) = (&mut x.steps[s], &nx.steps[s], &vx.steps[s]);
                upd(&mut x.note, &nx.note, &vx.note);
                upd(&mut x.slide, &nx.slide, &vx.slide);
                upd(&mut x.accent, &nx.accent, &vx.accent);
                upd(&mut x.up, &nx.up, &vx.up);
                upd(&mut x.down, &nx.down, &vx.down);
                upd(&mut x.rest, &nx.rest, &vx.rest);
            }
        }
    }
    if !(old && versioned) {
        drums(&mut b.tr808, &n.tr808, &v.tr808);
    }
    drums(&mut b.tr909, &n.tr909, &v.tr909);
    for t in 0..9 {
        if n.tracks[t].events == v.tracks[t].events || (old && versioned && matches!(t, 0 | 3)) {
            continue;
        }
        if parts.tracks[t].is_some() {
            notes.push((
                format!("preserve.tracks.{}", iff::track_key(t)),
                "a track whose events the document changed".into(),
                "the track is built from the document (what the format does not model is lost)"
                    .into(),
            ));
        }
        b.tracks[t] = n.tracks[t].clone();
    }
}

fn params(b: &mut [u8], n: &[u8], v: &[u8]) {
    for i in 0..b.len().min(n.len()).min(v.len()) {
        upd(&mut b[i], &n[i], &v[i]);
    }
}

fn drums(b: &mut rbs::Drums, n: &rbs::Drums, v: &rbs::Drums) {
    params(&mut b.params, &n.params, &v.params);
    for p in 0..32 {
        let (x, nx, vx) = (&mut b.patterns[p], &n.patterns[p], &v.patterns[p]);
        upd(&mut x.shuffle, &nx.shuffle, &vx.shuffle);
        upd(&mut x.length, &nx.length, &vx.length);
        for s in 0..16 {
            params(&mut x.steps[s], &nx.steps[s], &vx.steps[s]);
        }
    }
}
