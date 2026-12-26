//! Whether the rack has an edit to save (task-274, decided in task-272): the `.rbr` text of the
//! rack last loaded or saved, compared with that of the rack as it is. Whatever the writer puts
//! in `NAME.rbr` is covered, so a control needs no mark of its own.

use orb_engine::master_rack::RackSettings;

use super::{MasterRack, RackTrims};
use crate::rack_file::{self, CableColors, RackModules};

/// The rack as `NAME.rbr` holds it (or would hold it).
#[derive(Clone, Debug)]
pub(crate) struct RackMark {
    /// The text of the rack last loaded, saved or reset.
    saved: String,
    /// What the rack held when [`Self::edited`] last looked: the text is made again only when
    /// this changes.
    seen: (RackSettings, RackTrims, CableColors, RackModules),
}

impl RackMark {
    /// Takes `rack` as the saved one.
    pub(crate) fn new(rack: &MasterRack) -> Self {
        let seen = (
            rack.settings,
            rack.rack_trims().clone(),
            rack.cable_colors().clone(),
            rack.third_party().clone(),
        );
        Self {
            saved: text(&seen),
            seen,
        }
    }

    /// Looks at `rack`. Returns true when it changed since the last call and its `.rbr` text is
    /// now not the saved one; false when nothing changed, or the text is the saved one.
    pub(crate) fn edited(&mut self, rack: &MasterRack) -> bool {
        let (settings, trims, colors, modules) = &self.seen;
        if *settings == rack.settings
            && trims == rack.rack_trims()
            && colors == rack.cable_colors()
            && modules == rack.third_party()
        {
            return false;
        }
        self.seen = (
            rack.settings,
            rack.rack_trims().clone(),
            rack.cable_colors().clone(),
            rack.third_party().clone(),
        );
        text(&self.seen) != self.saved
    }
}

fn text(
    (settings, trims, colors, modules): &(RackSettings, RackTrims, CableColors, RackModules),
) -> String {
    rack_file::to_text_with(settings, trims, colors, modules)
}

#[cfg(test)]
mod tests {
    use orb_engine::master_rack::params::{self, ParamRef};
    use orb_engine::master_rack::{ModuleKind, ModuleRef};

    use super::*;

    /// Puts the module of `r` in the rack (and the copies before it); MASTER IN is always there.
    fn with_module(rack: &mut MasterRack, r: ParamRef) {
        let unit = r.param().unit;
        let Some(kind) = ModuleKind::ALL
            .into_iter()
            .find(|k| k.unit() == Some(unit) && *k != ModuleKind::MasterIn)
        else {
            return;
        };
        let m = ModuleRef::new(kind, r.inst());
        while rack.settings.patch.position(m).is_none() {
            let end = rack.settings.patch.len();
            rack.settings.insert(kind, end).unwrap();
        }
    }

    /// Every control of the registry, on every instance, is an edit: one that the `.rbr` does
    /// not keep fails here.
    #[test]
    fn every_control_of_the_registry_is_an_edit() {
        let mut checked = 0;
        for r in params::refs() {
            let mut rack = MasterRack::default();
            with_module(&mut rack, r);
            let mut mark = RackMark::new(&rack);
            assert!(!mark.edited(&rack));
            let p = r.param();
            let now = r.get(&rack.settings.banks);
            let other = if now == p.min { p.max } else { p.min };
            r.set(&mut rack.settings.banks, other);
            assert_ne!(r.get(&rack.settings.banks), now, "{r}");
            assert!(mark.edited(&rack), "{r} does not mark the song");
            checked += 1;
        }
        assert!(checked > 100, "{checked}");
    }

    /// The window's own state is not an edit, the private one included.
    #[test]
    fn a_view_is_not_an_edit() {
        let mut rack = MasterRack::default();
        let mut mark = RackMark::new(&rack);
        rack.eq_band = [3; orb_engine::master_rack::MAX_COPIES];
        rack.meter_vu = true;
        rack.flipped = true;
        rack.selected_preset = 1;
        rack.cv.menu = None;
        assert!(!mark.edited(&rack));
    }

    /// Every field of the rack is either saved in the `.rbr` or only a view: a new field does
    /// not compile here until it is classified.
    #[test]
    fn every_field_of_the_rack_is_saved_or_a_view() {
        let rack = MasterRack::default();
        let MasterRack {
            // saved in the `.rbr`: RackMark compares these
            settings,
            modules,
            cv: patching,
            // POWER, as `settings.active` says it
            bypass: _,
            // the window, the session and what is in the hand: not saved
            open: _,
            selected_preset: _,
            user_presets: _,
            new_preset_name: _,
            meters: _,
            eq_band: _,
            request: _,
            notice: _,
            texture: _,
            hold: _,
            meter_vu: _,
            meter_view: _,
            meter_db: _,
            over: _,
            flipped: _,
            unit_heights: _,
            flip_start: _,
            zoom: _,
            cable_anim: _,
            content_size: _,
            plates: _,
            column: _,
            edge_scroll: _,
            arrows: _,
            // the panel's controls, saved in the song: `App::note_edits` marks their moves
            machines: _,
        } = rack;
        let RackSettings {
            active: _,
            banks: _,
            patch: _,
            cv: _,
            // the third-party modules' panels, saved in their tables; only a file puts one in
            // the rack yet (task-253)
            ext: _,
        } = settings;
        let _ = modules;
        // the trims and the chosen colors are saved; the rest is the cable in the hand
        let _ = (patching.trims, patching.chosen);
    }
}
