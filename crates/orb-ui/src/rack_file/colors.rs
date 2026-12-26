//! The colors the user gave to cables on the back of the Master Rack (task-260). The engine
//! knows nothing of them: the window keeps them beside the rack's settings and the `.rbr` file
//! saves each on its cable.

use eframe::egui::Color32;
use orb_engine::master_rack::{CvSource, PortRef, RackCvCable, RackSettings, params::ParamRef};

/// A color a cable can be given: one set for audio and CV cables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CableColor {
    Yellow,
    Orange,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
    White,
}

impl CableColor {
    pub const ALL: [CableColor; 8] = [
        CableColor::Yellow,
        CableColor::Orange,
        CableColor::Green,
        CableColor::Cyan,
        CableColor::Blue,
        CableColor::Purple,
        CableColor::Pink,
        CableColor::White,
    ];

    /// The color's name in the menu.
    pub fn label(self) -> &'static str {
        match self {
            CableColor::Yellow => "Yellow",
            CableColor::Orange => "Orange",
            CableColor::Green => "Green",
            CableColor::Cyan => "Cyan",
            CableColor::Blue => "Blue",
            CableColor::Purple => "Purple",
            CableColor::Pink => "Pink",
            CableColor::White => "White",
        }
    }

    /// The color's name in the `.rbr` file.
    pub fn key(self) -> &'static str {
        match self {
            CableColor::Yellow => "yellow",
            CableColor::Orange => "orange",
            CableColor::Green => "green",
            CableColor::Cyan => "cyan",
            CableColor::Blue => "blue",
            CableColor::Purple => "purple",
            CableColor::Pink => "pink",
            CableColor::White => "white",
        }
    }

    /// The color named `key` in a file; an unknown name is none (automatic).
    pub fn from_key(key: &str) -> Option<CableColor> {
        CableColor::ALL.into_iter().find(|c| c.key() == key)
    }

    /// The color of the cable's line.
    pub fn color32(self) -> Color32 {
        match self {
            CableColor::Yellow => Color32::from_rgb(0xf0, 0xdc, 0x28),
            CableColor::Orange => Color32::from_rgb(0xf0, 0x92, 0x14),
            CableColor::Green => Color32::from_rgb(0x34, 0xc4, 0x48),
            CableColor::Cyan => Color32::from_rgb(0x28, 0xd0, 0xe0),
            CableColor::Blue => Color32::from_rgb(0x34, 0x6c, 0xf0),
            CableColor::Purple => Color32::from_rgb(0x98, 0x54, 0xe0),
            CableColor::Pink => Color32::from_rgb(0xf4, 0x6c, 0xc4),
            CableColor::White => Color32::from_rgb(0xe8, 0xe8, 0xe8),
        }
    }
}

/// The three cables of the back that are not patched by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixedCable {
    /// ReBirth's mix into MASTER IN.
    ReBirth,
    /// MASTER OUT to the audio output.
    Output,
    /// MASTER OUT to the meters.
    Meters,
}

impl FixedCable {
    pub const ALL: [FixedCable; 3] = [FixedCable::ReBirth, FixedCable::Output, FixedCable::Meters];

    /// Its key in the `.rbr` file's `fixed_cable_colors` table.
    pub fn key(self) -> &'static str {
        match self {
            FixedCable::ReBirth => "rebirth",
            FixedCable::Output => "audio_out",
            FixedCable::Meters => "meter_out",
        }
    }
}

/// A cable of the back, by the two things it joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cable {
    Audio(PortRef, PortRef),
    Cv(CvSource, ParamRef),
    Fixed(FixedCable),
}

impl Cable {
    /// The CV cable `c`; none for one into a third-party module's control, which has no jack yet
    /// (task-253).
    pub fn cv(c: RackCvCable) -> Option<Self> {
        Some(Cable::Cv(c.from, c.to.param()?))
    }

    /// Whether the rack `s` has this cable.
    pub fn plugged(self, s: &RackSettings) -> bool {
        match self {
            Cable::Audio(from, to) => s.patch.source(to) == Some(from),
            Cable::Cv(from, to) => s.cv.cable_from(from).is_some_and(|c| c.to == to.into()),
            Cable::Fixed(_) => true,
        }
    }
}

/// The chosen colors; a cable that is not here has its automatic color.
#[derive(Clone, Debug, Default)]
pub struct CableColors(Vec<(Cable, CableColor)>);

impl CableColors {
    pub fn get(&self, cable: Cable) -> Option<CableColor> {
        self.0.iter().find(|(c, _)| *c == cable).map(|&(_, k)| k)
    }

    /// Gives `cable` a color, or its automatic one (`None`). True when that changed it.
    pub fn set(&mut self, cable: Cable, color: Option<CableColor>) -> bool {
        if self.get(cable) == color {
            return false;
        }
        self.0.retain(|(c, _)| *c != cable);
        if let Some(color) = color {
            self.0.push((cable, color));
        }
        true
    }

    /// The end of cable `old` was moved by hand, which made it `new`: its color goes along.
    pub fn moved(&mut self, old: Cable, new: Cable) {
        if old == new {
            return;
        }
        let color = self.get(old);
        self.set(old, None);
        self.set(new, color);
    }

    /// Forgets the colors of the cables the rack `s` no longer has.
    pub fn retain(&mut self, s: &RackSettings) {
        self.0.retain(|(c, _)| c.plugged(s));
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The same cables with the same colors, in whatever order they were chosen.
impl PartialEq for CableColors {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().all(|&(c, k)| other.get(c) == Some(k))
    }
}
