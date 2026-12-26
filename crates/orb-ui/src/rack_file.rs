//! The `.rbr` file (ReBirth Rack), a Master Rack preset: the reader and writer are
//! `orb_cli::rack_file`, which `orb render` shares. Here is only what the window adds.

use eframe::egui::Color32;

pub use orb_cli::rack_file::*;

/// The color of a chosen cable color's line in the window.
pub trait CableShade {
    fn color32(self) -> Color32;
}

impl CableShade for CableColor {
    fn color32(self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgb(r, g, b)
    }
}

/// The reader's tests that need the app; the others are orb-cli's.
#[cfg(test)]
mod tests {
    use orb_engine::master_rack::{RackPatch, RackSettings};

    use super::*;

    #[test]
    fn the_factory_presets_load_from_older_files_and_count_nothing() {
        for p in crate::masterrack::factory_presets() {
            let rack = RackSettings::from_panel(&p.settings);
            let text = to_text_rack(&rack, &RackCvTrims::default());
            let (_, _, report) = from_text_rack(&text).unwrap();
            assert_eq!(report, CableReport::default(), "{}", p.name);

            let mut panel = p.settings;
            panel.active = true;
            let want = RackSettings::from_panel(&panel);
            // a version 2 file of the panel
            let v2 = to_text(&panel).replace("version = 3", "version = 2");
            let v2 = v2
                .lines()
                .filter(|l| !l.starts_with("rack") && !l.starts_with("audio"));
            let v2: String = v2.map(|l| format!("{l}\n")).collect();
            let v2 = v2.replace("audio = []", "");
            let (got, _, report) = from_text_rack(&v2).unwrap();
            assert_eq!(report, CableReport::default());
            assert_eq!(got.patch, RackPatch::default());
            assert_eq!(got.banks[0], want.banks[0]);
            assert_eq!(got, want);
            // and the version 3 writer's file
            assert_eq!(from_text_rack(&to_text(&panel)).unwrap().0, want);
        }
    }

    /// The app starts as a fresh default rack whatever the settings file held (task-215).
    #[test]
    fn the_app_starts_with_the_default_rack_whatever_the_settings_file_held() {
        let dir = std::env::temp_dir().join(format!("orb_rbr_start_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ui.toml");
        std::fs::write(
            &file,
            "rack_zoom = 1.25\nrack_cable_anim = false\n\
             [rack_lfo]\ncross = 0.5\n[rack_lfo.lfo1]\non = true\nrate_hz = 9\n\
             [[rack_cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ntrim = 0.1\n\
             [rack_cv_trim]\n\"eq.band3.freq\" = 0.9\n",
        )
        .unwrap();
        let settings = crate::settings::Settings::load_from(&file);
        let app = crate::app::App::with_settings(crate::model::Panel::new(), None, settings);
        // the state of an app started from the defaults (a fresh install)
        let fresh = crate::app::App::with_settings(
            crate::model::Panel::new(),
            None,
            crate::settings::Settings::default(),
        );
        let (rack, fresh) = (&app.master_rack, &fresh.master_rack);
        assert_eq!(rack.settings, fresh.settings);
        assert_eq!(rack.settings, default_rack());
        assert_eq!(rack.settings.patch, RackPatch::default());
        assert!(rack.settings.cv.is_empty());
        assert_eq!(rack.rack_trims(), fresh.rack_trims());
        assert_eq!(*rack.rack_trims(), RackCvTrims::default());
        assert_eq!(rack.bypass, fresh.bypass);
        assert!(rack.bypass && !rack.settings.active);
        assert!(rack.settings.banks[0].lfo.lfo.iter().all(|l| l.on));
        assert_eq!(rack.settings.banks[0].eq.output_db, 0.0);
        assert_eq!(rack.user_presets, fresh.user_presets);
        // the window preferences are restored
        assert_eq!(rack.zoom, 1.25);
        assert!(!rack.cable_anim);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A preset with a module that is not installed, loaded and saved by the app's paths
    /// (task-252): its table, cable and trim stay, an edit of the rack goes in, and nothing
    /// is an edit until one is made.
    #[test]
    fn the_app_keeps_a_module_that_is_not_installed() {
        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 5\n\
            rack = [\"lfo\", \"acme.fx\", \"eq\"]\n[\"acme.fx\"]\nname = \"Fx\"\n\
            module_version = \"1.0.0\"\ninputs = [\"in\"]\noutputs = [\"out\"]\n\
            [\"acme.fx\".controls]\nsize = 0.7\n[[audio]]\nfrom = \"master_in.mix\"\n\
            to = \"acme.fx.in\"\n[[cv]]\nfrom = \"lfo1.out1\"\nto = \"acme.fx.size\"\n\
            trim = 0.2\n[cv_trim]\n\"acme.fx.size\" = 0.2\n";
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.rbr"), dir.path().join("b.rbr"));
        std::fs::write(&from, text).unwrap();
        let settings = crate::settings::Settings::default();
        let mut app = crate::app::App::with_settings(crate::model::Panel::new(), None, settings);
        app.load_rack_file(&from);
        let status = app.status.clone().unwrap_or_default();
        assert!(
            status.contains("1 module not installed: acme.fx 1.0.0"),
            "{status}"
        );
        let mut mark = crate::masterrack::RackMark::new(&app.master_rack);
        assert!(!mark.edited(&app.master_rack));
        app.master_rack.settings.banks[0].eq.output_db = 1.5;
        assert!(mark.edited(&app.master_rack));
        app.save_rack_file(&to);
        let saved: toml::Table = std::fs::read_to_string(&to).unwrap().parse().unwrap();
        let was: toml::Table = text.parse().unwrap();
        for key in ["version", "rack", "acme.fx", "cv_trim"] {
            assert_eq!(saved[key], was[key], "{key}");
        }
        assert_eq!(saved["cv"], was["cv"]);
        assert_eq!(saved["eq"]["output_db"].as_float(), Some(1.5));
        assert!(
            saved["audio"]
                .as_array()
                .unwrap()
                .contains(&was["audio"][0])
        );
    }

    /// A kept CV cable (its key can be no jack) whose LFO output takes a new cable is left out
    /// of the file, and the status bar says so after a save.
    #[test]
    fn the_app_says_when_a_kept_cable_is_not_saved() {
        use orb_engine::master_rack::params::ParamRef;
        use orb_engine::master_rack::{CvSource, RackCvCable};

        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 5\n\
            rack = [\"lfo\", \"acme.fx\", \"eq\"]\n[[cv]]\nfrom = \"lfo1.out1\"\n\
            to = \"acme.fx.Odd\"\ntrim = 0.2\n";
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.rbr"), dir.path().join("b.rbr"));
        std::fs::write(&from, text).unwrap();
        let settings = crate::settings::Settings::default();
        let mut app = crate::app::App::with_settings(crate::model::Panel::new(), None, settings);
        app.load_rack_file(&from);
        app.save_rack_file(&to);
        let status = app.status.clone().unwrap_or_default();
        assert!(!status.contains("not saved"), "{status}");
        assert!(
            std::fs::read_to_string(&to)
                .unwrap()
                .contains("acme.fx.Odd")
        );
        app.master_rack
            .settings
            .cv
            .plug(RackCvCable {
                from: CvSource::from_key("lfo1.out1").unwrap(),
                to: ParamRef::from_key("eq.band3.freq").unwrap().into(),
                trim: 0.5,
            })
            .unwrap();
        app.save_rack_file(&to);
        let status = app.status.clone().unwrap_or_default();
        let note = "(1 kept CV cable not saved: its LFO output has another cable)";
        assert!(status.ends_with(note), "{status}");
        assert!(
            !std::fs::read_to_string(&to)
                .unwrap()
                .contains("acme.fx.Odd")
        );
    }
}
