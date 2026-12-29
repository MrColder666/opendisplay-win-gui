//! Where the sender keeps its state, and where this GUI keeps its own.
//!
//! The sender uses `%APPDATA%\opendisplay-win` (see `Config::FilePath` and
//! `RedirectLogToFile` in the C++ sources). The GUI must never write its own
//! files into that directory, so window geometry lives in a sibling
//! `%APPDATA%\opendisplay-win-gui`.

use std::path::PathBuf;

/// `%APPDATA%`, or the current directory when the variable is missing (which
/// only happens in a stripped environment; the sender falls back the same way).
fn appdata() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The sender's directory: config, logs, snapshots.
pub fn sender_dir() -> PathBuf {
    appdata().join("opendisplay-win")
}

pub fn config_file() -> PathBuf {
    sender_dir().join("config.json")
}

/// The tray's live log. A headless sender writes `log-<pid>.txt` instead.
pub fn tray_log() -> PathBuf {
    sender_dir().join("log.txt")
}

pub fn tray_log_prev() -> PathBuf {
    sender_dir().join("log.prev.txt")
}

/// The log a one-off command (or a headless sender) with this pid writes.
/// The sender is a GUI-subsystem binary: it borrows the caller's console when
/// there is one and only falls back to this file when there is not, so this is
/// where command output has to be read from.
pub fn pid_log(pid: u32) -> PathBuf {
    sender_dir().join(format!("log-{pid}.txt"))
}

pub fn gui_dir() -> PathBuf {
    appdata().join("opendisplay-win-gui")
}

pub fn window_state_file() -> PathBuf {
    gui_dir().join("window.json")
}

pub fn gui_settings_file() -> PathBuf {
    gui_dir().join("settings.json")
}

/// Creates the GUI's own directory. Best effort: a failure here only means
/// window geometry and the sender path are not remembered.
pub fn ensure_gui_dir() {
    let _ = std::fs::create_dir_all(gui_dir());
}

/// Where the sender executable usually lives. Returns the first candidate that
/// exists, so the wizard can skip the file picker on a normal install.
pub fn find_sender_exe() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(&local)
                .join("Programs")
                .join("opendisplay-win")
                .join("opendisplay-win.exe"),
        );
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        candidates.push(PathBuf::from(&pf).join("opendisplay-win").join("opendisplay-win.exe"));
    }
    // A build sitting next to this GUI (the layout of this workspace).
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("opendisplay-win.exe"));
            candidates.push(dir.join("..").join("opendisplay-win").join("build_check").join("opendisplay-win.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}
