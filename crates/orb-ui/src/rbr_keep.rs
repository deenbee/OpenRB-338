//! The window's writing of a `.rbr` (task-284): a file that is there and was not read is kept
//! as `NAME.rbr.bak` before the window's rack goes over it.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};

use crate::rack_file;

/// The copies of one file: `.bak`, `.bak2`, ... up to this number.
const MAX_COPIES: u32 = 99;
/// The bytes compared at a time.
const CHUNK: usize = 8 * 1024;

/// The `.rbr` files this session failed to read and has not written or read since.
#[derive(Debug, Default)]
pub(crate) struct Unread(HashSet<PathBuf>);

impl Unread {
    pub(crate) fn failed(&mut self, path: &Path) {
        self.0.insert(key(path));
    }

    pub(crate) fn read(&mut self, path: &Path) {
        self.0.remove(&key(path));
    }

    /// Whether the file at `path` holds a rack the window never had. The file there now
    /// decides (it may be another song's, or have changed since it was read); a failure of
    /// this session still counts for a file that reads now.
    fn must_keep(&self, path: &Path) -> bool {
        match std::fs::metadata(path) {
            Err(e) => e.kind() != ErrorKind::NotFound,
            // a folder is no rack file: writing over it fails by itself
            Ok(m) if m.is_dir() => false,
            Ok(_) => self.0.contains(&key(path)) || rack_file::read_rack_colored(path).is_err(),
        }
    }

    /// Writes `text` as the `.rbr` file at `path` and returns the copy of the old file, if one
    /// was needed. Without that copy the file is not touched. It is written like a song
    /// ([`crate::session::write_file`]: a temporary file renamed over it), so a failed write
    /// leaves the old file whole.
    pub(crate) fn write(&mut self, path: &Path, text: &str) -> Result<Option<PathBuf>, String> {
        let copy = if self.must_keep(path) {
            Some(keep(path, path).map_err(|e| {
                format!(
                    "{}: not overwritten, a copy of it could not be made: {e}",
                    path.display()
                )
            })?)
        } else {
            None
        };
        crate::session::write_file(path, text.as_bytes()).map_err(|e| match &copy {
            Some(copy) => format!("{e}; the old file is also kept as {}", copy.display()),
            None => e,
        })?;
        self.read(path);
        Ok(copy)
    }
}

fn key(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The name of copy number `n` (from 1) of `path`: `NAME.rbr.bak`, `NAME.rbr.bak2`, ...
fn copy_name(path: &Path, n: u32) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    if n > 1 {
        name.push(n.to_string());
    }
    PathBuf::from(name)
}

/// Copies `source` whole to the first free copy name of `path` (the app's `source` is `path`
/// itself), or returns a copy that already holds the same bytes. No file is overwritten: the
/// name is taken as it is created.
fn keep(source: &Path, path: &Path) -> io::Result<PathBuf> {
    let mut old = File::open(source)?;
    for n in 1..=MAX_COPIES {
        let copy = copy_name(path, n);
        match OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(mut new) => {
                let copied = old
                    .rewind()
                    .and_then(|()| io::copy(&mut old, &mut new))
                    .and_then(|_| new.sync_all());
                if let Err(e) = copied {
                    drop(new);
                    let _ = std::fs::remove_file(&copy);
                    return Err(e);
                }
                return Ok(copy);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if same_bytes(source, &copy) {
                    return Ok(copy);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(format!(
        "the names .bak to .bak{MAX_COPIES} are all taken"
    )))
}

/// Whether two files hold the same bytes: the sizes first, then chunk by chunk, so that a
/// file of any size (one too large to be read as a rack) is never held in memory.
fn same_bytes(a: &Path, b: &Path) -> bool {
    let compare = || -> io::Result<bool> {
        let (mut a, mut b) = (File::open(a)?, File::open(b)?);
        let (of_a, of_b) = (a.metadata()?, b.metadata()?);
        if !of_a.is_file() || !of_b.is_file() || of_a.len() != of_b.len() {
            return Ok(false);
        }
        let (mut x, mut y) = ([0u8; CHUNK], [0u8; CHUNK]);
        let mut left = of_a.len();
        while left > 0 {
            let n = left.min(CHUNK as u64) as usize;
            a.read_exact(&mut x[..n])?;
            b.read_exact(&mut y[..n])?;
            if x[..n] != y[..n] {
                return Ok(false);
            }
            left -= n as u64;
        }
        Ok(true)
    };
    compare().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "new";

    fn read(path: &Path) -> Vec<u8> {
        std::fs::read(path).unwrap()
    }

    /// Every way of not reading a file: a newer version, a typo, too large, not UTF-8.
    #[test]
    fn a_file_that_cannot_be_read_is_copied_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let newer = b"format = \"OpenRB-F38 Master Rack\"\nversion = 99\n".to_vec();
        let cases = [
            newer,
            b"this is [ not toml".to_vec(),
            vec![b'#'; 4 * 1024 * 1024 + 7],
            vec![0xff, 0xfe, 0x00],
        ];
        for (i, old) in cases.iter().enumerate() {
            let path = dir.path().join(format!("{i}.rbr"));
            std::fs::write(&path, old).unwrap();
            let copy = Unread::default().write(&path, NEW).unwrap().unwrap();
            assert_eq!(copy, dir.path().join(format!("{i}.rbr.bak")));
            assert_eq!(&read(&copy), old, "case {i}");
            assert_eq!(read(&path), NEW.as_bytes());
        }
    }

    #[test]
    fn a_copy_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.rbr");
        let bak = |s: &str| dir.path().join(format!("a.rbr.{s}"));
        std::fs::write(bak("bak"), "first").unwrap();
        std::fs::write(&path, "[broken 2").unwrap();
        let mut unread = Unread::default();
        assert_eq!(unread.write(&path, NEW).unwrap(), Some(bak("bak2")));
        std::fs::write(&path, "[broken 3").unwrap();
        assert_eq!(unread.write(&path, NEW).unwrap(), Some(bak("bak3")));
        // the same bytes are kept already
        std::fs::write(&path, "[broken 2").unwrap();
        assert_eq!(unread.write(&path, NEW).unwrap(), Some(bak("bak2")));
        assert_eq!(read(&bak("bak")), b"first");
        assert_eq!(read(&bak("bak2")), b"[broken 2");
        assert_eq!(read(&bak("bak3")), b"[broken 3");
        assert!(!bak("bak4").exists());
    }

    /// No file, and a file that reads: written as before, no copy. A session's failure to
    /// read counts until the file is read or written.
    #[test]
    fn only_what_was_not_read_is_copied() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.rbr");
        let good = rack_file::to_text(&rack_file::default_rack().banks[0]);
        let mut unread = Unread::default();
        assert_eq!(unread.write(&path, &good).unwrap(), None);
        assert_eq!(unread.write(&path, &good).unwrap(), None);
        unread.failed(&path);
        unread.read(&path);
        assert_eq!(unread.write(&path, &good).unwrap(), None);
        unread.failed(&path);
        assert!(unread.write(&path, NEW).unwrap().is_some());
        std::fs::write(&path, &good).unwrap();
        assert_eq!(unread.write(&path, &good).unwrap(), None, "written since");
    }

    /// Writers at once, each with other bytes for the same file's copies: every one gets a
    /// name of its own that holds its bytes. (Equal bytes may share a copy.)
    #[test]
    fn racing_copies_take_different_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.rbr");
        std::fs::write(copy_name(&path, 1), "taken").unwrap();
        // longer than a chunk, different only at the end
        let bytes = |i: u8| [vec![b'#'; 3 * CHUNK], vec![i]].concat();
        let sources: Vec<PathBuf> = (0..8u8)
            .map(|i| {
                let source = dir.path().join(format!("source{i}"));
                std::fs::write(&source, bytes(i)).unwrap();
                source
            })
            .collect();
        let start = std::sync::Barrier::new(sources.len());
        let copies: Vec<PathBuf> = std::thread::scope(|s| {
            let jobs: Vec<_> = sources
                .iter()
                .map(|source| {
                    s.spawn(|| {
                        start.wait();
                        keep(source, &path).unwrap()
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        assert_eq!(read(&copy_name(&path, 1)), b"taken");
        let names: HashSet<&PathBuf> = copies.iter().collect();
        assert_eq!(names.len(), copies.len(), "{copies:?}");
        for (i, copy) in copies.iter().enumerate() {
            assert_eq!(read(copy), bytes(i as u8), "{copy:?}");
        }
    }

    /// A write that fails leaves a file that was read well whole (a full disk; here the
    /// temporary file's name is taken by a folder).
    #[test]
    fn a_failed_write_leaves_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.rbr");
        let good = rack_file::to_text(&rack_file::default_rack().banks[0]);
        std::fs::write(&path, &good).unwrap();
        std::fs::create_dir(dir.path().join("a.rbr.tmp")).unwrap();
        let e = Unread::default().write(&path, NEW).unwrap_err();
        assert!(e.contains("cannot write"), "{e}");
        assert_eq!(read(&path), good.as_bytes());
    }

    #[test]
    fn without_a_free_name_the_file_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.rbr");
        std::fs::write(&path, "[broken").unwrap();
        for n in 1..=MAX_COPIES {
            std::fs::write(copy_name(&path, n), n.to_string()).unwrap();
        }
        let e = Unread::default().write(&path, NEW).unwrap_err();
        assert!(e.contains("not overwritten"), "{e}");
        assert_eq!(read(&path), b"[broken");
    }

    /// A file that can be written but not read (an I/O error) is left as it was.
    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_copied_is_not_written() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_WRITE: u32 = 2;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.rbr");
        std::fs::write(&path, "theirs").unwrap();
        let lock = OpenOptions::new()
            .write(true)
            .share_mode(FILE_SHARE_WRITE)
            .open(&path)
            .unwrap();
        let e = Unread::default().write(&path, NEW).unwrap_err();
        assert!(e.contains("not overwritten"), "{e}");
        drop(lock);
        assert_eq!(read(&path), b"theirs");
        assert!(!copy_name(&path, 1).exists());
    }
}
