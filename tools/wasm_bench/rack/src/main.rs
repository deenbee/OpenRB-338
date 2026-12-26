//! orb's own rack, for a scale: ORB-EQ1 with everything on against the rack with only MASTER
//! IN and OUT, in calls of 1024 frames.
use common::*;
use orb_engine::master_rack::*;

const FRAMES: usize = 1024;

fn main() {
    let mut empty = RackSettings::default();
    empty.active = true;
    empty.patch = RackPatch::empty();
    let (from, to) = (
        ModuleRef::MASTER_IN.output(0),
        ModuleRef::MASTER_OUT.input(0),
    );
    empty.patch.connect(from, to).unwrap();
    let mut with_eq = empty;
    with_eq.patch = RackPatch::empty();
    with_eq.patch.insert(ModuleKind::Eq, 0).unwrap();
    let bank = &mut with_eq.banks[0];
    bank.sub_clean.enabled = true;
    bank.eq.enabled = true;
    bank.eq.low_cut.enabled = true;
    bank.eq.low_cut.steep = true;
    bank.eq.high_cut.enabled = true;
    bank.eq.high_cut.steep = true;
    for band in &mut bank.eq.bands {
        band.enabled = true;
        band.gain_db = 3.0;
    }
    for (name, settings) in [("rack empty", empty), ("rack ORB-EQ1", with_eq)] {
        let mut rack = MasterRack::with_settings(settings).unwrap();
        let (mut left, mut right) = (vec![0f32; FRAMES], vec![0f32; FRAMES]);
        // one call of 1024 frames is long enough for Instant too
        let allocs = run(name, 1, |i, _| {
            for k in 0..FRAMES {
                left[k] = i[0][k % MAX] as f32;
                right[k] = i[1][k % MAX] as f32;
            }
            rack.process_stereo(&mut left, &mut right);
        });
        assert_eq!(allocs, 0, "allocations while processing");
    }
}
