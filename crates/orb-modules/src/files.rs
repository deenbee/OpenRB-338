//! Reading a file of a module's folder: no link is followed, the size is looked at before a byte
//! is read, and only a regular file is opened.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub(crate) enum FileError {
    Missing,
    /// What is there instead, and what was expected.
    Bad(String, String),
}

fn bad(found: impl Into<String>, expected: impl Into<String>) -> FileError {
    FileError::Bad(found.into(), expected.into())
}

/// The file `rel` (names separated by `/`, made by orb or checked) under `dir`, when it is a
/// regular file of at most `max` bytes reached without a link; with its size.
pub(crate) fn find(dir: &Path, rel: &str, max: u64) -> Result<(PathBuf, u64), FileError> {
    let mut path = dir.to_path_buf();
    let mut names = rel.split('/').peekable();
    let mut size = 0;
    while let Some(name) = names.next() {
        path.push(name);
        // Of the link itself, and a Windows junction counts as one.
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Err(FileError::Missing),
            Err(e) => return Err(bad(e.to_string(), "a file that can be read")),
        };
        if meta.file_type().is_symlink() {
            return Err(bad("a link", "no links in a module's folder"));
        }
        if names.peek().is_some() {
            if !meta.is_dir() {
                return Err(bad(format!("{name:?} is not a folder"), "a folder"));
            }
        } else if !meta.is_file() {
            return Err(bad("not a file", "a file"));
        }
        size = meta.len();
    }
    if size > max {
        return Err(bad(format!("{size} bytes"), format!("at most {max}")));
    }
    Ok((path, size))
}

/// Opens `path` itself: a link put in its place since [`find`] looked is not followed.
fn open_no_follow(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        use std::os::windows::fs::MetadataExt;
        let file = options
            .clone()
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let meta = file.metadata()?;
        // A reparse point that is not a link (a file of a cloud folder) must be opened the
        // usual way, or its content is not what is read.
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            || meta.file_type().is_symlink()
        {
            return Ok(file);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    options.open(path)
}

/// The bytes of [`find`]'s file. A link that takes the file's place during the read is not
/// followed; one that takes the place of a folder on the way to it (`parts/`) is not detected.
pub(crate) fn read(dir: &Path, rel: &str, max: u64) -> Result<Vec<u8>, FileError> {
    let (path, _) = find(dir, rel, max)?;
    let unreadable = |e: std::io::Error| bad(e.to_string(), "a file that can be read");
    let file = open_no_follow(&path).map_err(unreadable)?;
    // Of the file that is open: the path may name another one by now.
    let meta = file.metadata().map_err(unreadable)?;
    if !meta.is_file() {
        return Err(bad("not a file", "a file"));
    }
    if meta.len() > max {
        return Err(bad(
            format!("{} bytes", meta.len()),
            format!("at most {max}"),
        ));
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > max {
        return Err(bad("a file that grew", format!("at most {max} bytes")));
    }
    Ok(bytes)
}

/// The first `max` names of the folder `dir` that `keep` takes, in byte order (as
/// `mods::byte_order` of orb-cli), with whether there were more. The order in which the system
/// lists them does not matter, and no more than `max` of them are held at once.
pub(crate) fn list(
    dir: &Path,
    max: usize,
    keep: impl Fn(&OsStr) -> bool,
) -> std::io::Result<(Vec<OsString>, bool)> {
    // `OsString` orders by its bytes on every system.
    let mut names = BTreeSet::new();
    let mut more = false;
    for entry in fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        if keep(&name) {
            names.insert(name);
            if names.len() > max {
                names.pop_last();
                more = true;
            }
        }
    }
    Ok((names.into_iter().collect(), more))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `read` does with a link that appeared after `find` looked.
    #[cfg(unix)]
    #[test]
    fn a_link_is_not_opened() {
        let tmp = tempfile::tempdir().unwrap();
        let (file, link) = (tmp.path().join("file"), tmp.path().join("link"));
        fs::write(&file, "x").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(open_no_follow(&file).is_ok());
        assert!(open_no_follow(&link).is_err());
    }

    #[test]
    fn a_long_folder_keeps_the_first_names() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["d", "B", "e", "a", ".x", "c"] {
            fs::write(tmp.path().join(name), "").unwrap();
        }
        let shown = |n: &OsStr| n != ".x";
        let (names, more) = list(tmp.path(), 3, shown).unwrap();
        assert_eq!(names, ["B", "a", "c"]);
        assert!(more);
        assert!(!list(tmp.path(), 5, shown).unwrap().1);
    }
}
