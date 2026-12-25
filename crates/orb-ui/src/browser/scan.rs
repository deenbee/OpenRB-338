//! Reading folders for the file browser: one folder for the list, and the folders below it on a
//! thread of their own for "Include subfolders".

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::SystemTime;

use chrono::NaiveDate;

use super::query;
use crate::rack_file;

/// How many files a search of the subfolders finds at most.
pub const MAX_FOUND: usize = 10_000;
/// How many folders it reads at most.
const MAX_FOLDERS: usize = 20_000;
/// How many results travel together.
const BATCH: usize = 500;

/// One row of the list.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// The local day and the text of `modified`.
    pub day: Option<NaiveDate>,
    pub date_text: String,
    /// A song with its `NAME.rbr` beside it.
    pub rack: bool,
    /// The folder of a search result, relative to the folder searched; empty for that one.
    pub folder: String,
    /// The name in lowercase, for the order.
    pub lower: String,
    /// The name as the search compares it ([`query::fold`]).
    pub folded: String,
}

impl Entry {
    /// An entry with a name only.
    pub fn plain(name: &str, dir: bool) -> Self {
        Self {
            name: name.to_string(),
            path: PathBuf::from(name),
            dir,
            size: 0,
            modified: None,
            day: None,
            date_text: String::new(),
            rack: false,
            folder: String::new(),
            lower: name.to_lowercase(),
            folded: query::fold(name),
        }
    }

    pub fn set_modified(&mut self, t: SystemTime) {
        let (day, text) = query::local_day(t);
        self.modified = Some(t);
        self.day = Some(day);
        self.date_text = text;
    }
}

/// Which files are listed.
#[derive(Clone, Debug)]
pub struct FileFilter {
    /// The extensions, lowercase.
    pub extensions: Vec<&'static str>,
    pub show_all: bool,
    /// File > Open also lists the AI songs (`NAME.orb.json`, task-232).
    pub ai_songs: bool,
}

impl FileFilter {
    fn lists(&self, path: &Path, name: &str) -> bool {
        self.show_all
            || (self.ai_songs && name.to_ascii_lowercase().ends_with(".orb.json"))
            || extension(path).is_some_and(|x| self.extensions.contains(&x.as_str()))
    }
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|x| x.to_str())
        .map(str::to_ascii_lowercase)
}

/// What one folder holds.
struct Folder {
    /// The folders and the listed files, in no order.
    entries: Vec<Entry>,
    /// The folders below that are not links, for a search.
    below: Vec<PathBuf>,
}

/// Reads `dir`. Hidden names are left out. `stop` ends the reading early.
fn read(dir: &Path, filter: &FileFilter, stop: &AtomicBool) -> std::io::Result<Folder> {
    let mut out = Folder {
        entries: Vec::new(),
        below: Vec::new(),
    };
    // the folder's preset files, exactly as named and in lowercase
    let mut presets = HashSet::new();
    let mut presets_lower = HashSet::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = e.path();
        // on Windows a junction is a link too
        let link = e.file_type().is_ok_and(|t| t.is_symlink());
        // `fs::metadata` follows links, so a link to a folder is a folder; the entry's own
        // needs no second open of the file
        let md = if link {
            std::fs::metadata(&path)
        } else {
            e.metadata()
        };
        let Ok(md) = md else {
            continue;
        };
        let is_dir = md.is_dir();
        if is_dir {
            if !link {
                out.below.push(path.clone());
            }
        } else {
            if extension(&path).as_deref() == Some(rack_file::EXTENSION) {
                presets_lower.insert(name.to_lowercase());
                presets.insert(e.file_name());
            }
            if !filter.lists(&path, &name) {
                continue;
            }
        }
        let mut entry = Entry::plain(&name, is_dir);
        entry.path = path;
        entry.size = md.len();
        if let Ok(t) = md.modified() {
            entry.set_modified(t);
        }
        out.entries.push(entry);
    }
    // The rule of opening a song ([`rack_file::beside`]) without a look at the disk for each:
    // only a preset whose name differs in case asks the file system whether it is that one.
    for e in &mut out.entries {
        if e.dir || extension(&e.path).as_deref() != Some("rbs") {
            continue;
        }
        let beside = rack_file::sibling_path(&e.path);
        let Some(name) = beside.file_name() else {
            continue;
        };
        e.rack = presets.contains(name)
            || (presets_lower.contains(&name.to_string_lossy().to_lowercase()) && beside.is_file());
    }
    Ok(out)
}

/// The folders and listed files of `dir`.
pub fn list(dir: &Path, filter: &FileFilter) -> std::io::Result<Vec<Entry>> {
    read(dir, filter, &AtomicBool::new(false)).map(|f| f.entries)
}

enum Message {
    Found(Vec<Entry>),
    Done,
}

/// How a search of the subfolders stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchState {
    pub done: bool,
    /// The limit stopped it.
    pub limited: bool,
    /// The folders that could not be read.
    pub unreadable: usize,
}

/// A search of the files of a folder and of those below it, running on its own thread. Dropping
/// it stops the thread, and what it still finds is never read.
pub struct Search {
    messages: Receiver<Message>,
    stop: Arc<AtomicBool>,
    limited: Arc<AtomicBool>,
    unreadable: Arc<std::sync::atomic::AtomicUsize>,
    done: bool,
    /// Alive while the thread is (tests).
    alive: std::sync::Weak<()>,
}

impl Search {
    /// Starts to search `root`, finding `limit` files at most.
    pub fn start(root: PathBuf, filter: FileFilter, limit: usize) -> Self {
        let (tx, messages) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let limited = Arc::new(AtomicBool::new(false));
        let unreadable = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let token = Arc::new(());
        let alive = Arc::downgrade(&token);
        let walk = Walk {
            filter,
            limit,
            tx,
            stop: stop.clone(),
            limited: limited.clone(),
            unreadable: unreadable.clone(),
        };
        let spawned = std::thread::Builder::new()
            .name("orb-browser-search".into())
            .spawn(move || {
                let _token = token;
                walk.run(root);
            });
        let done = spawned.is_err();
        if done {
            unreadable.fetch_add(1, Ordering::Relaxed);
        }
        Self {
            messages,
            stop,
            limited,
            unreadable,
            done,
            alive,
        }
    }

    /// Appends to `found` what arrived since the last call; true when something did.
    pub fn take(&mut self, found: &mut Vec<Entry>) -> bool {
        let mut changed = false;
        while !self.done {
            match self.messages.try_recv() {
                Ok(Message::Found(mut batch)) => {
                    found.append(&mut batch);
                    changed = true;
                }
                Ok(Message::Done) | Err(TryRecvError::Disconnected) => {
                    self.done = true;
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        changed
    }

    pub fn state(&self) -> SearchState {
        SearchState {
            done: self.done,
            limited: self.limited.load(Ordering::Relaxed),
            unreadable: self.unreadable.load(Ordering::Relaxed),
        }
    }

    pub fn alive(&self) -> std::sync::Weak<()> {
        self.alive.clone()
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Walk {
    filter: FileFilter,
    limit: usize,
    tx: Sender<Message>,
    stop: Arc<AtomicBool>,
    limited: Arc<AtomicBool>,
    unreadable: Arc<std::sync::atomic::AtomicUsize>,
}

impl Walk {
    /// Folder by folder, the nearest ones first.
    fn run(self, root: PathBuf) {
        let mut queue = std::collections::VecDeque::from([root.clone()]);
        let (mut found, mut folders) = (0, 0);
        while let Some(dir) = queue.pop_front() {
            if self.stop.load(Ordering::Relaxed) {
                return;
            }
            if folders == MAX_FOLDERS {
                self.limited.store(true, Ordering::Relaxed);
                break;
            }
            folders += 1;
            let Ok(mut folder) = read(&dir, &self.filter, &self.stop) else {
                self.unreadable.fetch_add(1, Ordering::Relaxed);
                continue;
            };
            folder.below.sort();
            queue.extend(folder.below);
            let label = dir
                .strip_prefix(&root)
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let mut files: Vec<Entry> = folder.entries.into_iter().filter(|e| !e.dir).collect();
            let full = files.len() > self.limit - found;
            if full {
                files.truncate(self.limit - found);
                self.limited.store(true, Ordering::Relaxed);
            }
            found += files.len();
            for e in &mut files {
                e.folder = label.clone();
            }
            while !files.is_empty() {
                let rest = files.split_off(files.len().min(BATCH));
                if self.tx.send(Message::Found(files)).is_err() {
                    return;
                }
                files = rest;
            }
            if full {
                break;
            }
        }
        let _ = self.tx.send(Message::Done);
    }
}
