//! The facts of the selected song: what File > Info reads of the song, and what its `NAME.rbr`
//! holds. Read on one thread that keeps only the latest request, so that walking fast through
//! the list queues no reads.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, Weak};

use orb_cli::info::SongFacts;

use crate::masterrack::name_in;
use crate::rack_file;

/// What is said of the song file.
#[derive(Clone, Debug, PartialEq)]
pub enum SongLine {
    Song {
        title: String,
        bpm: f64,
        mod_name: String,
    },
    /// A `NAME.orb.json`, which File > Open hands to the AI Song window.
    AiSong,
    Unreadable(String),
}

/// What is said of its Master Rack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RackLine {
    /// No `NAME.rbr`: a plain ReBirth song.
    None,
    Unreadable(String),
    Rack {
        /// POWER on, else in bypass.
        on: bool,
        /// The movable modules, top to bottom, by the names of the module column.
        modules: Vec<String>,
        /// The kinds of the file that this app does not have.
        unknown: Vec<String>,
        /// What else the reader dropped or changed, empty for nothing.
        note: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub song: SongLine,
    pub rack: RackLine,
}

/// Reads the facts of the song at `path`.
pub fn read(path: &Path) -> Facts {
    if crate::menu::is_ai_song(path) {
        return Facts {
            song: SongLine::AiSong,
            rack: RackLine::None,
        };
    }
    let song = match SongFacts::of_file(path) {
        Ok(f) => SongLine::Song {
            title: f.window_title,
            bpm: f.bpm,
            mod_name: f.mod_name,
        },
        Err(orb_cli::Fail(_, e)) => SongLine::Unreadable(e),
    };
    let rack = match rack_file::beside(path) {
        None => RackLine::None,
        Some(file) => match rack_file::read_rack_colored(&file) {
            Err(e) => RackLine::Unreadable(e),
            Ok(r) => {
                // the unknown modules are named apart: the note counts the other drops
                let mut report = r.report;
                let mut unknown = std::mem::take(&mut report.unknown_modules);
                report.modules_dropped -= unknown.len();
                let mut seen = std::collections::HashSet::new();
                unknown.retain(|kind| seen.insert(kind.clone()));
                RackLine::Rack {
                    on: r.settings.active,
                    modules: r
                        .settings
                        .patch
                        .modules()
                        .iter()
                        .map(|&m| name_in(&r.settings.patch, &r.modules, m))
                        .collect(),
                    unknown,
                    note: report.note(),
                }
            }
        },
    };
    Facts { song, rack }
}

/// The one request waiting to be read: a new one replaces it.
#[derive(Debug, Default)]
pub struct Mailbox {
    request: Option<(u64, PathBuf)>,
    quit: bool,
}

impl Mailbox {
    pub fn put(&mut self, serial: u64, path: PathBuf) {
        self.request = Some((serial, path));
    }

    pub fn take(&mut self) -> Option<(u64, PathBuf)> {
        self.request.take()
    }
}

type Shared = Arc<(Mutex<Mailbox>, Condvar)>;

/// The thread that reads facts. Dropping it stops the thread.
pub struct Reader {
    mailbox: Shared,
    results: Receiver<(u64, Facts)>,
    /// The serial of the last request: an older result is dropped.
    serial: u64,
    alive: Weak<()>,
}

fn run(mailbox: Shared, results: Sender<(u64, Facts)>) {
    let (lock, wake) = &*mailbox;
    loop {
        let (serial, path) = {
            let Ok(mut m) = lock.lock() else {
                return;
            };
            loop {
                if m.quit {
                    return;
                }
                if let Some(r) = m.take() {
                    break r;
                }
                m = match wake.wait(m) {
                    Ok(m) => m,
                    Err(_) => return,
                };
            }
        };
        if results.send((serial, read(&path))).is_err() {
            return;
        }
    }
}

impl Reader {
    /// The thread, or `None` when the system gives none.
    pub fn start() -> Option<Self> {
        let mailbox: Shared = Arc::default();
        let (tx, results) = channel();
        let token = Arc::new(());
        let alive = Arc::downgrade(&token);
        let shared = mailbox.clone();
        std::thread::Builder::new()
            .name("orb-browser-song".into())
            .spawn(move || {
                let _token = token;
                run(shared, tx);
            })
            .ok()?;
        Some(Self {
            mailbox,
            results,
            serial: 0,
            alive,
        })
    }

    /// Asks for the facts of `path`; whatever was asked before is of no interest any more.
    pub fn request(&mut self, path: PathBuf) {
        self.serial += 1;
        let (lock, wake) = &*self.mailbox;
        if let Ok(mut m) = lock.lock() {
            m.put(self.serial, path);
            wake.notify_one();
        }
    }

    /// The facts of the last request, once they are read.
    pub fn take(&mut self) -> Option<Facts> {
        self.results
            .try_iter()
            .filter(|(n, _)| *n == self.serial)
            .last()
            .map(|(_, f)| f)
    }

    pub fn alive(&self) -> Weak<()> {
        self.alive.clone()
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let (lock, wake) = &*self.mailbox;
        if let Ok(mut m) = lock.lock() {
            m.quit = true;
            wake.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_request_replaces_the_waiting_one() {
        let mut m = Mailbox::default();
        for i in 1..=50 {
            m.put(i, PathBuf::from(format!("{i}.rbs")));
        }
        assert_eq!(m.take(), Some((50, PathBuf::from("50.rbs"))));
        assert_eq!(m.take(), None);
    }
}
