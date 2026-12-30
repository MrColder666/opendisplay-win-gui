//! Running the sender's one-off commands and headless senders.
//!
//! The sender is a GUI-subsystem binary. A one-off command first tries
//! `AttachConsole(ATTACH_PARENT_PROCESS)` and only falls back to
//! `log-<pid>.txt` when there is no console to borrow. This GUI has no console
//! of its own, so the fallback is what happens here — but "usually" is not a
//! guarantee, so the output is read from the log file when it exists and the
//! exit code is always reported.

use std::path::{Path, PathBuf};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
use std::time::{Duration, Instant};

use super::paths;

#[derive(Debug, Clone)]
pub struct CommandResult {
    pub args: Vec<String>,
    pub exit_code: i32,
    pub output: String,
    /// True when the command wrote to a console we could not read and produced
    /// no log file, so the output is genuinely unknown.
    pub output_missing: bool,
    pub timed_out: bool,
    pub elapsed: Duration,
}

impl CommandResult {
    pub fn ok(&self) -> bool {
        self.exit_code == 0 && !self.timed_out
    }

    pub fn summary(&self) -> String {
        let head = if self.timed_out {
            "超时".to_string()
        } else if self.exit_code == 0 {
            "成功".to_string()
        } else {
            format!("退出码 {}", self.exit_code)
        };
        format!("{}（{:.1}s）", head, self.elapsed.as_secs_f32())
    }
}

/// Runs `exe <args...>` and collects what it logged.
///
/// `timeout` bounds the wait: a command that needs a UAC prompt can sit there
/// until the user answers, and the caller must not block the UI thread on it,
/// so callers run this on a worker thread.
pub fn run_one_off(exe: &Path, args: &[&str], timeout: Duration) -> std::io::Result<CommandResult> {
    let started = Instant::now();
    let mut child = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        // Tell the sender to write log-<pid>.txt rather than attaching to some
        // ancestor's console (which happens when spawned from non-console
        // processes and loses all output).
        .env("ODW_NO_CONSOLE", "1")
        .spawn()?;
    let pid = child.id();
    let log = paths::pid_log(pid);

    let mut timed_out = false;
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break child.try_wait()?.unwrap_or_else(|| {
                        // kill() then wait() above already reaped it; report a
                        // failure rather than pretending it succeeded.
                        std::process::ExitStatus::default()
                    });
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    };

    // The sender writes unbuffered, so by the time it exits the log is whole.
    let output = std::fs::read_to_string(&log).unwrap_or_default();
    let output_missing = output.trim().is_empty();
    if output_missing {
        let _ = std::fs::remove_file(&log);
    }

    Ok(CommandResult {
        args: args.iter().map(|s| s.to_string()).collect(),
        exit_code: status.code().unwrap_or(-1),
        output,
        output_missing,
        timed_out,
        elapsed: started.elapsed(),
    })
}

/// A headless sender for one iPad (`opendisplay-win.exe <ip>`), which writes
/// `log-<pid>.txt` and reconnects until it is killed.
pub struct ManagedSender {
    pub addr: String,
    child: Child,
    pub log: PathBuf,
    pub started: Instant,
}

impl ManagedSender {
    pub fn spawn(exe: &Path, addr: &str) -> std::io::Result<Self> {
        let child = Command::new(exe)
            .arg(addr)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let pid = child.id();
        Ok(Self {
            addr: addr.to_string(),
            log: paths::pid_log(pid),
            child,
            started: Instant::now(),
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// True while the process is alive. Reaps it when it has exited.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for ManagedSender {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Every one-off command the GUI offers, with the arguments it needs. Keeping
/// them in one table means the diagnostics page and the command palette cannot
/// drift apart.
pub fn diagnostics() -> Vec<Diagnostic> {
    vec![
        Diagnostic {
            key: "probe-encoder",
            title: "探测编码器",
            detail: "检查当前分辨率下有没有可用的 H.264 编码器",
            args: vec!["--probe-encoder".into(), "2360".into(), "1640".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "preflight",
            title: "连接前自检",
            detail: "编码器 + 虚拟显示器 + 尺寸是否都能满足，不实际连接",
            args: vec!["--preflight".into(), "2360x1640".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "browse-mdns",
            title: "扫描附近的 iPad",
            detail: "在所有网卡上查询 _opensidecar._tcp",
            args: vec!["--browse-mdns".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "ble-self-test",
            title: "蓝牙协议自检",
            detail: "校验 BLE 广播/端点/控制帧解析器，并检查电脑是否有蓝牙 LE 适配器",
            args: vec!["--ble-self-test".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "ble-scan",
            title: "扫描附近的蓝牙设备（8 秒）",
            detail: "列出 BLE 广播设备、信号强度与距离分级，并标出带 OpenDisplay 服务的设备",
            args: vec!["--ble-scan".into(), "8".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "list-screens",
            title: "列出显示拓扑",
            detail: "主屏与 iPad 虚拟头的位置、尺寸、是否克隆",
            args: vec!["--list-screens".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "ensure-vdd",
            title: "确保 MTT 虚拟显示器",
            detail: "挂上 MTT VDD（已挂则保持现状）",
            args: vec!["--ensure-mtt-vdd".into()],
            needs_admin: true,
        },
        Diagnostic {
            key: "cleanup-monitors",
            title: "清理幽灵显示器",
            detail: "移除残留的虚拟显示器节点",
            args: vec!["--cleanup-monitors".into()],
            needs_admin: true,
        },
        Diagnostic {
            key: "restore-main-desktop",
            title: "停用虚拟屏并收回窗口到主屏",
            detail: "未启用副屏时移除 MTT 虚拟屏拓扑并关闭驱动默认虚拟屏（count=0），把漂到虚拟桌面/屏幕外的窗口拉回主屏",
            args: vec!["--restore-main-desktop".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "restore-topology",
            title: "恢复显示拓扑",
            detail: "回到应用双屏布局之前保存的拓扑",
            args: vec!["--restore-topology".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "tile-windows",
            title: "在 iPad 上铺排窗口",
            detail: "竖屏：1 个铺满 / 2 个上下 / 3 个以上三分",
            args: vec!["--tile-ipad-windows".into()],
            needs_admin: false,
        },
        Diagnostic {
            key: "recall-windows",
            title: "把 iPad 上的窗口召回主屏",
            detail: "不关闭任何窗口",
            args: vec!["--recall-ipad-windows".into()],
            needs_admin: false,
        },
    ]
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub key: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub args: Vec<String>,
    pub needs_admin: bool,
}

impl Diagnostic {
    pub fn arg_refs(&self) -> Vec<&str> {
        self.args.iter().map(|s| s.as_str()).collect()
    }
}

/// One-shot mDNS browse through the sender, for the Nearby page. The sender
/// queries every IPv4 interface on purpose (multicast otherwise follows the
/// route metric and misses the iPad's network), so reusing it beats a second
/// implementation.
pub fn browse_mdns(exe: &Path, timeout: Duration) -> std::io::Result<Vec<MdnsRow>> {
    let result = run_one_off(exe, &["--browse-mdns"], timeout)?;
    Ok(parse_mdns(&result.output))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdnsRow {
    pub address: String,
    pub instance: String,
    pub host: String,
    pub port: u16,
    pub id: String,
}

/// Parses `--browse-mdns` output:
/// `192.168.31.197  iPad  host=iPad-Pro.local port=9000 id=UUID`
///
/// The instance name is free text from the iPad app and may contain spaces, so
/// the fields are found by their `key=` prefixes rather than by splitting on
/// whitespace. Lines that do not start with an IPv4 address are skipped (the
/// command runs a parser self-check first and may print other things).
pub fn parse_mdns(output: &str) -> Vec<MdnsRow> {
    let mut rows = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let address = line.split_whitespace().next().unwrap_or("");
        if address.parse::<std::net::Ipv4Addr>().is_err() {
            continue;
        }
        let rest = line[address.len()..].trim_start();
        // Everything before the first `key=` field is the instance name.
        let fields_at = ["host=", "port=", "id="]
            .iter()
            .filter_map(|k| rest.find(k))
            .min()
            .unwrap_or(rest.len());
        if fields_at >= rest.len() {
            // An address with no fields at all is not a receiver row: the
            // command prints `address instance host= port= id=` every time, so
            // anything else is other diagnostic output that happens to start
            // with an IP.
            continue;
        }
        let instance = rest[..fields_at].trim().to_string();
        let fields = &rest[fields_at..];

        let mut host = String::new();
        let mut port = 0u16;
        let mut id = String::new();
        for field in fields.split_whitespace() {
            if let Some(v) = field.strip_prefix("host=") {
                host = v.to_string();
            } else if let Some(v) = field.strip_prefix("port=") {
                port = v.parse().unwrap_or(0);
            } else if let Some(v) = field.strip_prefix("id=") {
                id = v.to_string();
            }
        }
        rows.push(MdnsRow {
            address: address.to_string(),
            instance,
            host,
            port,
            id,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_browse_row() {
        let out = "192.168.31.197  iPad  host=iPad-Pro.local port=9000 id=E1207FF0-D063-4EA2-BE36-2946373B6447\n";
        let rows = parse_mdns(out);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].address, "192.168.31.197");
        assert_eq!(rows[0].instance, "iPad");
        assert_eq!(rows[0].host, "iPad-Pro.local");
        assert_eq!(rows[0].port, 9000);
        assert_eq!(rows[0].id, "E1207FF0-D063-4EA2-BE36-2946373B6447");
    }

    #[test]
    fn skips_lines_that_are_not_receivers() {
        let out = "self-check ok\n\
                   192.168.31.197  iPad  host=iPad.local port=9000 id=A\n\
                   not an ip  x  host=y port=1 id=B\n\
                   192.168.31.50\n";
        let rows = parse_mdns(out);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].address, "192.168.31.197");
    }

    #[test]
    fn an_address_without_fields_is_not_a_receiver() {
        // The command always prints host=/port=/id=, so a bare address is
        // something else that happens to start with an IP.
        assert!(parse_mdns("10.0.0.5\n").is_empty());
        assert!(parse_mdns("10.0.0.5  Living Room\n").is_empty());
    }

    #[test]
    fn an_instance_name_with_spaces_survives() {
        let rows = parse_mdns("10.0.0.5  Living Room iPad  host=iPad.local port=9000 id=A\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].instance, "Living Room iPad");
        assert_eq!(rows[0].host, "iPad.local");
        assert_eq!(rows[0].port, 9000);
        assert_eq!(rows[0].id, "A");
    }

    #[test]
    fn diagnostics_are_unique_and_have_args() {
        let list = diagnostics();
        let mut keys: Vec<&str> = list.iter().map(|d| d.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), list.len());
        for d in &list {
            assert!(!d.args.is_empty(), "{} has no args", d.key);
            assert!(d.args[0].starts_with("--"), "{} must start with a flag", d.key);
        }
    }

    #[test]
    fn command_result_summary_reads_naturally() {
        let ok = CommandResult {
            args: vec!["--list-screens".into()],
            exit_code: 0,
            output: String::new(),
            output_missing: false,
            timed_out: false,
            elapsed: Duration::from_millis(320),
        };
        assert!(ok.ok());
        assert_eq!(ok.summary(), "成功（0.3s）");

        let failed = CommandResult { exit_code: 1, ..ok.clone() };
        assert!(!failed.ok());
        assert_eq!(failed.summary(), "退出码 1（0.3s）");

        let timed_out = CommandResult { timed_out: true, ..ok };
        assert!(!timed_out.ok());
        assert_eq!(timed_out.summary(), "超时（0.3s）");
    }
    #[test]
    fn run_one_off_reads_log_even_when_launcher_has_a_console() {
        let exe = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../opendisplay-win/build_check/opendisplay-win.exe");
        if !exe.exists() {
            return; // sender not built on this machine
        }
        let r = run_one_off(&exe, &["--ble-self-test"], std::time::Duration::from_secs(40))
            .expect("spawn sender");
        assert_eq!(r.exit_code, 0, "output: {}", r.output);
        assert!(!r.output_missing, "expected log output, got none");
        assert!(r.output.contains("ble self-test: ok"), "unexpected output: {}", r.output);
    }
}
