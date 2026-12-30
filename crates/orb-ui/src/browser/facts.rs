//! The facts of the selected song: what File > Info reads of the song, and what its `NAME.rbr`
//! holds. Read on one thread that keeps only the latest request, so that walking fast through
//! the list queues no reads. The same thread scans the modules folder, at the first rack.

use std::cell::OnceCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, Weak};

use orb_cli::info::SongFacts;
use orb_modules::ModulesDir;

use crate::masterrack::name_in;
use crate::modules::{Installed, installed};
use crate::rack_file::{self, MissingModule};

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
    /// Reading its facts panicked.
    Failed,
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
        /// The third-party modules that do not run, each with its name.
        missing: Vec<(String, MissingModule)>,
        /// Why the modules folder could not be read, when the rack has such a module; `missing`
        /// is then empty, because nothing is known of them.
        folder_error: Option<String>,
        /// What else the reader dropped or changed, empty for nothing.
        note: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub song: SongLine,
    pub rack: RackLine,
}

/// Reads the facts of the song at `path`; `modules` is called when it has a rack.
fn read<'a>(path: &Path, modules: impl FnOnce() -> &'a Installed) -> Facts {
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
        Some(file) => {
            let have = modules();
            match rack_file::read_rack_with(&file, &have.registry) {
                Err(e) => RackLine::Unreadable(e),
                Ok(r) => rack_line(r, have),
            }
        }
    };
    Facts { song, rack }
}

fn rack_line(r: rack_file::RackRead, have: &Installed) -> RackLine {
    // the unknown and the missing modules are named apart: the note says the rest
    let mut report = r.report;
    let mut unknown = std::mem::take(&mut report.unknown_modules);
    report.modules_dropped -= unknown.len();
    let mut seen = std::collections::HashSet::new();
    unknown.retain(|kind| seen.insert(kind.clone()));
    let patch = &r.settings.patch;
    let mut missing: Vec<_> = std::mem::take(&mut report.missing)
        .into_iter()
        .map(|m| {
            let saved = r
                .modules
                .of(patch)
                .find(|(_, s)| s.id == m.id && s.version == m.version);
            (
                saved.map_or_else(|| m.id.clone(), |(_, s)| s.name.clone()),
                m,
            )
        })
        .collect();
    // against a folder that could not be read every module looks missing: say only that
    let folder_error = have.error.clone().filter(|_| !missing.is_empty());
    if folder_error.is_some() {
        missing.clear();
    }
    RackLine::Rack {
        on: r.settings.active,
        modules: patch
            .modules()
            .iter()
            .map(|&m| name_in(patch, &r.modules, m))
            .collect(),
        unknown,
        folder_error,
        missing,
        note: report.note(),
    }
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

/// `read`, with a panic of it kept from ending the thread. The app's crash hook (`crash.rs`)
/// runs before and ends the process, so this counts where there is no hook.
fn guarded(read: impl FnOnce() -> Facts) -> Facts {
    catch_unwind(AssertUnwindSafe(read)).unwrap_or(Facts {
        song: SongLine::Failed,
        rack: RackLine::None,
    })
}

fn run(mailbox: Shared, results: Sender<(u64, Facts)>, dir: Option<ModulesDir>) {
    let (lock, wake) = &*mailbox;
    // scanned once for the reader's life, which is the dialog's
    let scanned = OnceCell::new();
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
        let facts = guarded(|| read(&path, || scanned.get_or_init(|| installed(dir.as_ref()))));
        if results.send((serial, facts)).is_err() {
            return;
        }
    }
}

impl Reader {
    /// The thread, or `None` when the system gives none; `dir` is the modules folder.
    pub fn start(dir: Option<ModulesDir>) -> Option<Self> {
        let mailbox: Shared = Arc::default();
        let (tx, results) = channel();
        let token = Arc::new(());
        let alive = Arc::downgrade(&token);
        let shared = mailbox.clone();
        std::thread::Builder::new()
            .name("orb-browser-song".into())
            .spawn(move || {
                let _token = token;
                run(shared, tx, dir);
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
    fn a_panic_in_a_songs_facts_is_that_songs_alone() {
        let failed = guarded(|| panic!("a panic of this test"));
        assert_eq!(failed.song, SongLine::Failed);
        let next = guarded(|| Facts {
            song: SongLine::AiSong,
            rack: RackLine::None,
        });
        assert_eq!(next.song, SongLine::AiSong);
    }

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
