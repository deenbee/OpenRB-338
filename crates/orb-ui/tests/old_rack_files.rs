//! The regression guard of the old Master Rack files (task-235): the `.rbr` files of
//! `tests/old_rbr/` (versions 1, 2 and 3, written before SUB CLEAN became ORB-EQ1's input stage:
//! SUB CLEAN right before an EQ, with no EQ after it, last, in a row, with CV cables, a rack
//! without `audio`, SUB CLEAN off) and the factory presets render the samples they rendered
//! before task-235. The expected hashes are of renders made with the code of main before the
//! change (def4686), with the same signal; a debug `cargo test` runs it (a few seconds).

use orb_engine::master_rack::{
    RackCvPatch, RackSettings, SongTransport, process_interleaved_f32_keyed,
};
use orb_ui::rack_file::{CableReport, read_rack};

/// Each old file and the FNV-1a 64 hash of its render (the little-endian bytes of the f32
/// samples) with the code before task-235; the two of [`STILL`] with that of task-270, which
/// took the clicks out of the SUB CLEAN controls their cables move.
const FILES: [(&str, u64); 10] = [
    ("a_default_order.rbr", 0xfe01_1317_7f25_de84),
    ("b_copies_custom_order.rbr", 0x6eb1_14d0_1133_0bf6),
    ("c_no_eq_after.rbr", 0x88f8_d622_e5ff_d5d4),
    ("d_sub_last.rbr", 0xdf18_689b_1826_8e17),
    ("e_cv_cables.rbr", 0x63c3_16a4_7710_222b),
    ("g_sub_chain.rbr", 0x004c_7229_b254_85c6),
    ("h_no_audio.rbr", 0x1600_a8fd_3bcb_2116),
    ("i_v2.rbr", 0x3040_248b_eea2_e82a),
    ("j_v1.rbr", 0x9135_d26f_16d3_f6a5),
    ("k_disabled_sub_default.rbr", 0x8601_32e1_c6dc_d670),
];

/// The files whose CV cables move SUB CLEAN's switch and cutoff, with the cables pulled out,
/// and the hash with the code before task-270: the controls still, they sound as ever.
const STILL: [(&str, u64); 2] = [
    ("e_cv_cables.rbr", 0xbfba_6849_6230_c329),
    ("i_v2.rbr", 0x82be_b01a_46ec_5df6),
];

/// The factory presets, in their order, and the hash of each one's render before task-235.
const PRESETS: [u64; 7] = [
    0x8d5a_28a9_6024_c8e7,
    0xe9e9_4c07_a29e_2110,
    0xf928_0f59_44c5_2c8e,
    0xe62b_620d_032c_663c,
    0x9280_77c4_cb24_de75,
    0x2309_d613_e8c6_fcc5,
    0x49c0_923a_625e_2a03,
];

/// Three seconds of a loud tone with deep bass and noise, as the renders were made.
fn signal() -> Vec<i16> {
    let mut x = 12_345u32;
    (0..2 * 132_300)
        .map(|i| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (x >> 17) as i16 as f64 / 32_768.0;
            let tone = (i as f64 * 0.05).sin();
            let sub = (i as f64 * 0.0012).sin();
            ((0.4 * tone + 0.2 * noise + 0.35 * sub) * 24_000.0) as i16
        })
        .collect()
}

/// The FNV-1a 64 hash of `rack`'s render of `signal`.
fn render_hash(rack: &RackSettings, signal: &[i16], t: SongTransport) -> u64 {
    let out = process_interleaved_f32_keyed(rack, signal, &[], t);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in out.iter().flat_map(|v| v.to_le_bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[test]
fn the_old_rack_files_and_the_factory_presets_sound_as_before_task_235() {
    let signal = signal();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/old_rbr");
    let mut bad = Vec::new();
    for (name, want) in FILES {
        let (rack, _, report) =
            read_rack(&dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(report, CableReport::default(), "{name}: nothing dropped");
        let t = SongTransport {
            tempo: 131_000,
            start_ticks: 0.0,
        };
        let got = render_hash(&rack, &signal, t);
        if got != want {
            bad.push(format!("{name}: {got:#018x}, want {want:#018x}"));
        }
        if let Some((_, want)) = STILL.iter().find(|(n, _)| *n == name) {
            let still = RackSettings {
                cv: RackCvPatch::default(),
                ..rack
            };
            let got = render_hash(&still, &signal, t);
            if got != *want {
                bad.push(format!("{name} still: {got:#018x}, want {want:#018x}"));
            }
        }
    }
    let presets = orb_ui::masterrack::factory_presets();
    assert_eq!(
        presets.len(),
        PRESETS.len(),
        "a new factory preset needs its hash here"
    );
    for (p, want) in presets.iter().zip(PRESETS) {
        let rack = RackSettings::from_panel(&p.settings);
        let got = render_hash(&rack, &signal, SongTransport::default());
        if got != want {
            bad.push(format!("preset {}: {got:#018x}, want {want:#018x}", p.name));
        }
    }
    assert!(bad.is_empty(), "renders changed:\n{}", bad.join("\n"));
}
