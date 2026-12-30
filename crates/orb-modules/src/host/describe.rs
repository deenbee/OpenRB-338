//! What the engine knows of a module, from its manifest (docs/third_party_modules.md 2.1, 5.1).

use orb_engine::master_rack::params::{ControlSpec, Curve, Kind};
use orb_engine::master_rack::{ExtHold, ExtId, ExtInfo, ExtShape};

use crate::Manifest;
use crate::manifest::{self, Control, ControlKind, Hold};

/// The engine's shape of the installed module `manifest`, the `index`-th of its registry.
pub fn shape_of(index: usize, manifest: &Manifest) -> Option<ExtShape> {
    ExtShape::new(
        ExtId(index as u32),
        manifest.inputs.len(),
        manifest.outputs.len(),
        manifest.latency as usize,
    )
}

/// The engine's description of a control of a manifest.
pub fn spec(control: &Control) -> ControlSpec {
    match &control.kind {
        ControlKind::Continuous {
            min, max, curve, ..
        } => ControlSpec {
            kind: Kind::Continuous,
            min: *min,
            max: *max,
            curve: match curve {
                manifest::Curve::Linear => Curve::Linear,
                manifest::Curve::Log => Curve::Log,
            },
        },
        ControlKind::Switch { .. } => ControlSpec::SWITCH,
        ControlKind::Stepped { steps, .. } => ControlSpec {
            kind: Kind::Stepped {
                steps: steps.len() as u8,
            },
            min: 0.0,
            max: steps.len().saturating_sub(1) as f64,
            curve: Curve::Linear,
        },
    }
}

/// What an [`ExtSlot`](orb_engine::master_rack::ExtSlot) needs of the module `manifest`, which
/// is `shape` in the patch.
pub fn ext_info(shape: ExtShape, manifest: &Manifest) -> ExtInfo {
    let hold = |hold| match hold {
        Hold::Max => ExtHold::Max,
        Hold::Last => ExtHold::Last,
    };
    ExtInfo {
        shape,
        controls: manifest.controls.iter().map(spec).collect(),
        meters: manifest.meters.iter().map(|m| hold(m.hold)).collect(),
    }
}
