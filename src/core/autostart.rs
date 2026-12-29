//! Start with Windows, through `HKCU\...\Run`.
//!
//! Per-user, no elevation, and the value points at this GUI (not the sender):
//! the GUI is what the user interacts with, and in companion mode it does not
//! start the tray — the tray's own installer entry does that. In managed mode
//! the GUI starts the senders itself.

use std::path::Path;

use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "opendisplay-win-gui";

fn key() -> std::io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, winreg::enums::KEY_READ | winreg::enums::KEY_WRITE)
}

/// The command currently registered, if any.
pub fn current() -> Option<String> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY).ok()?;
    key.get_value::<String, _>(VALUE).ok()
}

pub fn is_enabled() -> bool {
    current().is_some()
}

/// Registers (or clears) the autostart entry. `enabled == false` removes it.
pub fn set_enabled(enabled: bool, exe: &Path) -> std::io::Result<()> {
    let key = key()?;
    if enabled {
        // Quoted so a path with spaces survives.
        let value = format!("\"{}\"", exe.display());
        key.set_value(VALUE, &value)
    } else {
        match key.delete_value(VALUE) {
            Ok(()) => Ok(()),
            // Already absent: the state the caller asked for.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_name_is_stable() {
        // The name is what a user sees in Task Manager's Startup tab, and what
        // an uninstaller would remove; changing it silently would leave an
        // orphan entry behind.
        assert_eq!(VALUE, "opendisplay-win-gui");
        assert!(RUN_KEY.contains("CurrentVersion\\Run"));
    }
}
