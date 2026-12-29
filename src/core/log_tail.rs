//! Incremental log reading.
//!
//! The sender writes unbuffered, one `fprintf` per line, so a tail can follow
//! it line by line. Two things make it more than "read from an offset":
//!
//! * The tray renames `log.txt` to `log.prev.txt` and creates a fresh one on
//!   every start. A renamed file keeps its handle *and* its size, so rotation
//!   has to be detected by file identity, not by length.
//! * A headless sender or a one-off command writes `log-<pid>.txt` and may be
//!   gone when we look, so opening must tolerate a missing file.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub struct LogTail {
    path: PathBuf,
    file: Option<File>,
    offset: u64,
    /// A partial line carried over to the next poll: the sender writes a whole
    /// line per call, but a read can land mid-line.
    pending: String,
    /// Lines already handed out, for the status bar.
    pub total_lines: u64,
    /// How many times the file was replaced under us.
    pub rotations: u64,
}

impl LogTail {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            file: None,
            offset: 0,
            pending: String::new(),
            total_lines: 0,
            rotations: 0,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn open(&mut self) -> bool {
        match File::open(&self.path) {
            Ok(f) => {
                self.file = Some(f);
                self.offset = 0;
                self.pending.clear();
                true
            }
            Err(_) => {
                self.file = None;
                false
            }
        }
    }

    /// Reads whatever is new and returns the complete lines in it.
    ///
    /// A file that shrank, or whose identity changed, was rotated by the
    /// sender: it is reopened from the start so the new run's lines are not
    /// lost (the old ones are still in `log.prev.txt` for the log page).
    pub fn poll(&mut self) -> Vec<String> {
        // One retry: a rotation is handled by reopening and reading again.
        for attempt in 0..2 {
            if self.file.is_none() && !self.open() {
                return Vec::new();
            }
            let Some(file) = self.file.as_mut() else {
                return Vec::new();
            };

            let len = match file.metadata() {
                Ok(m) => m.len(),
                Err(_) => {
                    self.file = None;
                    return Vec::new();
                }
            };

            // Rotation check: is the path still the file we hold?
            let rotated = match same_file(file, &self.path) {
                Some(same) => !same || len < self.offset,
                None => true,
            };
            if rotated {
                self.rotations += 1;
                if attempt == 0 && self.open() {
                    continue;
                }
                return Vec::new();
            }
            if len == self.offset {
                return Vec::new();
            }

            let Some(file) = self.file.as_mut() else {
                return Vec::new();
            };
            if file.seek(SeekFrom::Start(self.offset)).is_err() {
                self.file = None;
                return Vec::new();
            }
            let mut chunk = Vec::with_capacity((len - self.offset) as usize);
            let mut handle = file.take(len - self.offset);
            if handle.read_to_end(&mut chunk).is_err() {
                self.file = None;
                return Vec::new();
            }
            self.offset = len;

            // The sender writes UTF-8 through the CRT; a byte sequence split
            // across two reads is completed by the pending buffer, and invalid
            // bytes are replaced rather than dropping the line.
            self.pending.push_str(&String::from_utf8_lossy(&chunk));

            let mut lines = Vec::new();
            while let Some(at) = self.pending.find('\n') {
                let line: String = self.pending.drain(..=at).collect();
                let line = line.trim_end_matches(['\r', '\n']).to_string();
                self.total_lines += 1;
                lines.push(line);
            }
            return lines;
        }
        Vec::new()
    }

    /// Everything currently in the file, for the log page's first paint.
    /// Does not disturb the incremental offset.
    pub fn read_all(path: &Path, max_lines: usize) -> Vec<String> {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Vec::new();
        };
        let all: Vec<String> = text.lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
        if all.len() > max_lines {
            all[all.len() - max_lines..].to_vec()
        } else {
            all
        }
    }
}

/// Whether the path still names the file we hold open.
///
/// A rename keeps both the handle and the size, so length proves nothing. The
/// file index does — and it has to come from `GetFileInformationByHandle`:
/// `MetadataExt::file_index` is still unstable, and creation time is not
/// usable either because NTFS tunnels it onto a file recreated with the same
/// name shortly after the old one went away, which is exactly what the tray
/// does with `log.txt`.
#[cfg(windows)]
fn same_file(handle: &File, path: &Path) -> Option<bool> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle, OPEN_EXISTING,
    };

    fn identity(h: HANDLE) -> Option<(u32, u64)> {
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(h, &mut info) } == 0 {
            return None;
        }
        let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
        Some((info.dwVolumeSerialNumber, index))
    }

    let mine = identity(handle.as_raw_handle() as HANDLE)?;

    // The sender holds its log open with read/write/delete sharing, so this
    // open has to allow the same or it would fail exactly when the file is
    // being rotated.
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let other = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if other == INVALID_HANDLE_VALUE {
        // Gone, or not openable right now: report "not the same file" so the
        // caller reattaches when it comes back.
        return Some(false);
    }
    let theirs = identity(other);
    unsafe { CloseHandle(other) };
    Some(theirs == Some(mine))
}

#[cfg(not(windows))]
fn same_file(handle: &File, path: &Path) -> Option<bool> {
    use std::os::unix::fs::MetadataExt;
    let mine = handle.metadata().ok()?;
    let theirs = std::fs::metadata(path).ok()?;
    Some(mine.dev() == theirs.dev() && mine.ino() == theirs.ino())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_path(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("odw-gui-test-{}-{name}", std::process::id()));
        p
    }

    #[test]
    fn reads_lines_incrementally() {
        let path = temp_path("incremental");
        std::fs::write(&path, "one\ntwo\n").unwrap();
        let mut tail = LogTail::new(&path);
        assert_eq!(tail.poll(), vec!["one".to_string(), "two".to_string()]);
        assert!(tail.poll().is_empty());

        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"three\n").unwrap();
        drop(f);
        assert_eq!(tail.poll(), vec!["three".to_string()]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn carries_a_partial_line_until_it_completes() {
        let path = temp_path("partial");
        std::fs::write(&path, "start").unwrap();
        let mut tail = LogTail::new(&path);
        assert!(tail.poll().is_empty(), "an unterminated line is not emitted");

        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b" of line\n").unwrap();
        drop(f);
        assert_eq!(tail.poll(), vec!["start of line".to_string()]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn reopening_after_rotation_reads_the_new_file() {
        let path = temp_path("rotate");
        std::fs::write(&path, "old run\n").unwrap();
        let mut tail = LogTail::new(&path);
        assert_eq!(tail.poll(), vec!["old run".to_string()]);

        // What the tray does at startup: rename away, create a new one. The
        // new file is deliberately the same length as the old one, which is
        // exactly the case a size check cannot see.
        let prev = path.with_extension("prev");
        std::fs::rename(&path, &prev).unwrap();
        std::fs::write(&path, "new run\n").unwrap();

        assert_eq!(tail.poll(), vec!["new run".to_string()]);
        assert_eq!(tail.rotations, 1);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&prev);
    }

    #[test]
    fn a_renamed_away_file_is_reattached_when_it_returns() {
        let path = temp_path("gone");
        std::fs::write(&path, "first\n").unwrap();
        let mut tail = LogTail::new(&path);
        assert_eq!(tail.poll().len(), 1);

        let prev = path.with_extension("prev2");
        std::fs::rename(&path, &prev).unwrap();
        assert!(tail.poll().is_empty(), "nothing to read while the file is gone");

        std::fs::write(&path, "second\n").unwrap();
        assert_eq!(tail.poll(), vec!["second".to_string()]);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&prev);
    }

    #[test]
    fn a_truncated_file_is_read_from_the_start() {
        let path = temp_path("truncate");
        std::fs::write(&path, "aaaa\nbbbb\n").unwrap();
        let mut tail = LogTail::new(&path);
        assert_eq!(tail.poll().len(), 2);

        std::fs::write(&path, "c\n").unwrap();
        assert_eq!(tail.poll(), vec!["c".to_string()]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_missing_file_is_not_an_error() {
        let mut tail = LogTail::new(temp_path("missing"));
        assert!(tail.poll().is_empty());
        assert!(tail.poll().is_empty());
    }

    #[test]
    fn read_all_keeps_the_tail_of_a_long_file() {
        let path = temp_path("readall");
        let body: String = (0..100).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&path, body).unwrap();
        let lines = LogTail::read_all(&path, 10);
        assert_eq!(lines.len(), 10);
        assert_eq!(lines[0], "line 90");
        assert_eq!(lines[9], "line 99");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn crlf_lines_lose_their_carriage_return() {
        let path = temp_path("crlf");
        std::fs::write(&path, "windows\r\nlines\r\n").unwrap();
        let mut tail = LogTail::new(&path);
        assert_eq!(tail.poll(), vec!["windows".to_string(), "lines".to_string()]);
        let _ = std::fs::remove_file(&path);
    }
}
