//! Finding and controlling sender processes.
//!
//! Two modes, and the difference matters:
//!
//! * **Companion** (default): the official tray runs on its own. The GUI only
//!   reads its log, edits its config and offers diagnostics. On exit it must
//!   *not* kill the tray — the user may be relying on the stream.
//! * **Managed**: the GUI owns one headless sender per iPad. On exit it kills
//!   exactly the processes it started.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::commands::ManagedSender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    Companion,
    Managed,
}

impl RunMode {
    pub fn label(self) -> &'static str {
        match self {
            RunMode::Companion => "伴随模式",
            RunMode::Managed => "托管模式",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "managed" { RunMode::Managed } else { RunMode::Companion }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RunMode::Companion => "companion",
            RunMode::Managed => "managed",
        }
    }
}

/// One running `opendisplay-win.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenderProcess {
    pub pid: u32,
    /// The command line's first argument when it is not a flag: a headless
    /// sender is started as `opendisplay-win.exe <ip>`, the tray with none.
    pub addr: Option<String>,
}

impl SenderProcess {
    pub fn is_tray(&self) -> bool {
        self.addr.is_none()
    }

    pub fn label(&self) -> String {
        match &self.addr {
            Some(a) => format!("无界面发送端 {a}（PID {}）", self.pid),
            None => format!("托盘（PID {}）", self.pid),
        }
    }
}

/// Lists running senders. The image name is matched case-insensitively
/// against `opendisplay-win.exe`; a command line is read to tell a headless
/// sender from the tray.
pub fn list_senders() -> Vec<SenderProcess> {
    let mut out = Vec::new();
    for (pid, cmdline) in enumerate_processes() {
        let Some(exe) = cmdline.first() else { continue };
        let name = Path::new(exe)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name != "opendisplay-win.exe" {
            continue;
        }
        let addr = cmdline
            .get(1)
            .filter(|a| !a.starts_with("--"))
            .map(|a| a.trim_matches('"').to_string());
        out.push(SenderProcess { pid, addr });
    }
    out.sort_by_key(|p| p.pid);
    out
}

#[cfg(windows)]
fn enumerate_processes() -> Vec<(u32, Vec<String>)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            let len = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if name.eq_ignore_ascii_case("opendisplay-win.exe") {
                let pid = entry.th32ProcessID;
                let cmdline = read_command_line(pid).unwrap_or_else(|| vec![name.clone()]);
                out.push((pid, cmdline));
            }
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
fn enumerate_processes() -> Vec<(u32, Vec<String>)> {
    Vec::new()
}

/// Reads a process's command line through WMI-free means: `NtQueryInformationProcess`
/// is not exposed by `windows-sys`, so this falls back to the documented
/// `GetCommandLine` of our own process only when the pid is ours, and otherwise
/// reports the image name alone. A headless sender is then identified by its
/// log file name instead (see `identify_by_log`).
#[cfg(windows)]
fn read_command_line(pid: u32) -> Option<Vec<String>> {
    if pid == std::process::id() {
        let raw = std::env::args().collect::<Vec<_>>();
        return Some(raw);
    }
    None
}

/// Tells a headless sender from the tray by looking at which log file it owns.
/// The sender writes `log-<pid>.txt` when it was started with an argument and
/// `log.txt` when it was not, and the file's name is the only thing that is
/// cheap and reliable to read for another process.
pub fn refine_with_logs(processes: &mut [SenderProcess], sender_dir: &Path) {
    for p in processes.iter_mut() {
        if p.addr.is_some() {
            continue;
        }
        let own = sender_dir.join(format!("log-{}.txt", p.pid));
        if !own.exists() {
            continue;
        }
        // The headless log's first device line names the address it dials.
        if let Ok(text) = std::fs::read_to_string(&own) {
            for line in text.lines().take(40) {
                if let Some(at) = line.find("connecting to ") {
                    let rest = &line[at + "connecting to ".len()..];
                    let target = rest.split_whitespace().next().unwrap_or("");
                    let addr = target.split(':').next().unwrap_or("").to_string();
                    if !addr.is_empty() {
                        p.addr = Some(addr);
                        break;
                    }
                }
            }
        }
    }
}

/// Terminates one sender process. Used only for a restart the user confirmed,
/// or for a process this GUI started itself.
#[cfg(windows)]
pub fn kill_pid(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let ok = TerminateProcess(handle, 1) != 0;
        CloseHandle(handle);
        ok
    }
}

#[cfg(not(windows))]
pub fn kill_pid(_pid: u32) -> bool {
    false
}

/// Starts the official tray (no arguments). Returns its pid.
pub fn spawn_tray(exe: &Path) -> std::io::Result<u32> {
    let child = std::process::Command::new(exe)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(child.id())
}

/// Kills every running sender and starts the tray again.
///
/// This is the only place the GUI touches a process it did not start, and it
/// is only reached from a confirmed restart.
pub fn restart_tray(exe: &Path) -> std::io::Result<RestartReport> {
    let mut processes = list_senders();
    refine_with_logs(&mut processes, &super::paths::sender_dir());
    let mut killed = Vec::new();
    let mut failed = Vec::new();
    for p in &processes {
        if kill_pid(p.pid) {
            killed.push(p.pid);
        } else {
            failed.push(p.pid);
        }
    }
    if !killed.is_empty() {
        // The sender tears its virtual head down on exit; give it a moment so
        // the new process does not race it for the same head.
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
    let pid = spawn_tray(exe)?;
    Ok(RestartReport {
        killed,
        failed,
        new_pid: pid,
    })
}

#[derive(Debug, Clone)]
pub struct RestartReport {
    pub killed: Vec<u32>,
    pub failed: Vec<u32>,
    pub new_pid: u32,
}

/// The processes this GUI started itself in managed mode.
#[derive(Default)]
pub struct Supervisor {
    pub senders: BTreeMap<String, ManagedSender>,
}

impl Supervisor {
    pub fn is_running(&mut self, addr: &str) -> bool {
        self.senders.get_mut(addr).map(|s| s.is_running()).unwrap_or(false)
    }

    pub fn spawn(&mut self, exe: &Path, addr: &str) -> std::io::Result<()> {
        self.stop(addr);
        let sender = ManagedSender::spawn(exe, addr)?;
        self.senders.insert(addr.to_string(), sender);
        Ok(())
    }

    pub fn stop(&mut self, addr: &str) {
        if let Some(mut s) = self.senders.remove(addr) {
            s.kill();
        }
    }

    pub fn stop_all(&mut self) {
        for (_, mut s) in std::mem::take(&mut self.senders) {
            s.kill();
        }
    }

    pub fn log_of(&self, addr: &str) -> Option<PathBuf> {
        self.senders.get(addr).map(|s| s.log.clone())
    }

    pub fn addresses(&self) -> Vec<String> {
        self.senders.keys().cloned().collect()
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        // Managed mode only: these are ours. A companion-mode tray is never in
        // this map, so it is never killed here.
        self.stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_roundtrip() {
        assert_eq!(RunMode::parse("managed"), RunMode::Managed);
        assert_eq!(RunMode::parse("companion"), RunMode::Companion);
        assert_eq!(RunMode::parse("anything else"), RunMode::Companion);
        assert_eq!(RunMode::Managed.as_str(), "managed");
    }

    #[test]
    fn process_labels_distinguish_tray_from_headless() {
        let tray = SenderProcess { pid: 100, addr: None };
        assert!(tray.is_tray());
        assert!(tray.label().contains("托盘"));

        let headless = SenderProcess { pid: 200, addr: Some("192.168.31.197".into()) };
        assert!(!headless.is_tray());
        assert!(headless.label().contains("192.168.31.197"));
    }

    #[test]
    fn refine_reads_the_address_from_a_headless_log() {
        let dir = std::env::temp_dir().join(format!("odw-gui-sup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("log-4242.txt"),
            "19:05:15.530 [mtt] mtt: VDD attached\n19:05:15.537 [192.168.31.197] connecting to 192.168.31.197:9000 ...\n",
        )
        .unwrap();

        let mut procs = vec![SenderProcess { pid: 4242, addr: None }];
        refine_with_logs(&mut procs, &dir);
        assert_eq!(procs[0].addr.as_deref(), Some("192.168.31.197"));

        // A pid with no log of its own stays a tray.
        let mut others = vec![SenderProcess { pid: 1, addr: None }];
        refine_with_logs(&mut others, &dir);
        assert!(others[0].addr.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refine_never_overwrites_a_known_address() {
        let dir = std::env::temp_dir().join(format!("odw-gui-sup2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("log-77.txt"), "connecting to 10.0.0.9:9000 ...\n").unwrap();
        let mut procs = vec![SenderProcess { pid: 77, addr: Some("already".into()) }];
        refine_with_logs(&mut procs, &dir);
        assert_eq!(procs[0].addr.as_deref(), Some("already"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn supervisor_stop_all_is_idempotent() {
        let mut sup = Supervisor::default();
        sup.stop_all();
        sup.stop("10.0.0.1");
        assert!(sup.addresses().is_empty());
        assert!(!sup.is_running("10.0.0.1"));
    }
}
