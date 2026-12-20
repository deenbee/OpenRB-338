//! The chunk bodies of an RBS 4.x file: the pieces `preserve` (docs/ai_song_format.md section
//! 15) keeps and puts back. `crates/rbs` keeps each chunk's raw bytes private, so the export takes
//! them from the bytes `Song::write` gives, and the import builds the file it parses again from
//! them. The layout is the one `Song::write` writes: a `CAT RB40` of HEAD, GLOB, USRI, a
//! `CAT DEVL` of nine chunks, a `CAT TRKL` of nine TRAK chunks and the unknown chunks at their
//! index.

use super::tables::PRESERVE_TRACKS;

/// The device chunks, in the file's order.
pub const DEVICE_TAGS: [&[u8; 4]; 9] = [
    b"MIXR", b"DELY", b"PCF ", b"DIST", b"COMP", b"303 ", b"303 ", b"808 ", b"909 ",
];

/// The `preserve` keys of the device chunks, in the file's order.
pub const DEVICE_KEYS: [&str; 9] = [
    "mixr", "dely", "pcf", "dist", "comp", "tb303_1", "tb303_2", "tr808", "tr909",
];

/// The bodies of a file's chunks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bodies {
    pub head: Vec<u8>,
    pub glob: Vec<u8>,
    pub usri: Vec<u8>,
    /// MIXR, DELY, PCF, DIST, COMP, 303, 303, 808, 909.
    pub devices: [Vec<u8>; 9],
    /// The nine TRAK bodies, in `rbs::TRACK_NAMES` order.
    pub tracks: [Vec<u8>; 9],
    /// The chunks directly under RB40 that are none of the above: (index, tag, body).
    pub unknown: Vec<(usize, [u8; 4], Vec<u8>)>,
}

/// A chunk: its tag and its body.
type Chunk<'a> = ([u8; 4], &'a [u8]);

fn chunks(data: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < data.len() {
        if pos + 8 > data.len() {
            return Err("a truncated chunk header".into());
        }
        let tag: [u8; 4] = data[pos..pos + 4].try_into().unwrap();
        let size = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let start = pos + 8;
        let end = start
            .checked_add(size)
            .filter(|e| *e <= data.len())
            .ok_or("a chunk that overruns its parent")?;
        out.push((tag, &data[start..end]));
        pos = end + (size & 1);
    }
    Ok(out)
}

fn is_cat(c: &Chunk, kind: &[u8; 4]) -> bool {
    &c.0 == b"CAT " && c.1.len() >= 4 && &c.1[..4] == kind
}

/// Splits the bytes of an RBS 4.x file.
pub fn split(data: &[u8]) -> Result<Bodies, String> {
    let top = chunks(data)?;
    if top.len() != 1 || !is_cat(&top[0], b"RB40") {
        return Err("not an RB40 file".into());
    }
    let mut b = Bodies::default();
    let (mut have, mut devl, mut trkl) = ([false; 3], false, false);
    for (index, c) in chunks(&top[0].1[4..])?.into_iter().enumerate() {
        match &c.0 {
            b"HEAD" if !have[0] => (b.head, have[0]) = (c.1.to_vec(), true),
            b"GLOB" if !have[1] => (b.glob, have[1]) = (c.1.to_vec(), true),
            b"USRI" if !have[2] => (b.usri, have[2]) = (c.1.to_vec(), true),
            _ if is_cat(&c, b"DEVL") && !devl => {
                devl = true;
                let d = chunks(&c.1[4..])?;
                if d.len() != 9 || d.iter().zip(DEVICE_TAGS).any(|(x, t)| &x.0 != t) {
                    return Err("the device chunks are not the nine of a song".into());
                }
                for (i, x) in d.iter().enumerate() {
                    b.devices[i] = x.1.to_vec();
                }
            }
            _ if is_cat(&c, b"TRKL") && !trkl => {
                trkl = true;
                let t = chunks(&c.1[4..])?;
                if t.len() != 9 || t.iter().any(|x| x.0 != *b"TRAK") {
                    return Err("the track list does not hold nine TRAK chunks".into());
                }
                for (i, x) in t.iter().enumerate() {
                    b.tracks[i] = x.1.to_vec();
                }
            }
            _ => b.unknown.push((index, c.0, c.1.to_vec())),
        }
    }
    if !(have.iter().all(|h| *h) && devl && trkl) {
        return Err("a chunk of the song is missing".into());
    }
    Ok(b)
}

fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = tag.to_vec();
    v.extend((body.len() as u32).to_be_bytes());
    v.extend(body);
    if body.len() & 1 == 1 {
        v.push(0);
    }
    v
}

fn cat(kind: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
    let mut body = kind.to_vec();
    for c in children {
        body.extend(c);
    }
    chunk(b"CAT ", &body)
}

/// The file of a set of bodies, as `rbs::Song::write` lays it out.
pub fn join(b: &Bodies) -> Vec<u8> {
    let devl: Vec<Vec<u8>> = DEVICE_TAGS
        .iter()
        .zip(&b.devices)
        .map(|(t, body)| chunk(t, body))
        .collect();
    let trkl: Vec<Vec<u8>> = b.tracks.iter().map(|t| chunk(b"TRAK", t)).collect();
    let mut items = vec![
        chunk(b"HEAD", &b.head),
        chunk(b"GLOB", &b.glob),
        chunk(b"USRI", &b.usri),
        cat(b"DEVL", &devl),
        cat(b"TRKL", &trkl),
    ];
    let mut unk: Vec<_> = b.unknown.iter().collect();
    unk.sort_by_key(|u| u.0);
    for (index, tag, body) in unk {
        items.insert((*index).min(items.len()), chunk(tag, body));
    }
    cat(b"RB40", &items)
}

/// The track keys of `preserve.tracks` (the same names as `rbs::TRACK_NAMES`).
pub fn track_key(i: usize) -> &'static str {
    PRESERVE_TRACKS[i]
}
