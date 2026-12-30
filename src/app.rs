//! Application state and the frame loop.
//!
//! Everything the pages draw comes from here, and every action a page offers
//! is a method on `App`, so a page never spawns a process or writes a file on
//! its own. Long work (one-off commands, a restart) goes to a worker thread and
//! comes back through a channel, so the UI never blocks on a UAC prompt.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use crate::core::commands::{self, CommandResult, Diagnostic};
use crate::core::config::OdConfig;
use crate::core::log_parse::{self, Event};
use crate::core::log_tail::LogTail;
use crate::core::mdns::Discovery;
use crate::core::state::DeviceBook;
use crate::core::supervisor::{self, RunMode, SenderProcess, Supervisor};
use crate::core::{autostart, paths};
use crate::theme::{self, Tokens};
use crate::ui;

/// How many log lines the log page keeps in memory.
const LOG_CAPACITY: usize = 4000;
/// How often processes and the config are re-checked.
const SLOW_POLL: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Devices,
    Nearby,
    Settings,
    Logs,
    Diagnostics,
}

impl Nav {
    pub const ALL: [Nav; 5] = [Nav::Devices, Nav::Nearby, Nav::Settings, Nav::Logs, Nav::Diagnostics];

    pub fn title(self) -> &'static str {
        match self {
            Nav::Devices => "设备",
            Nav::Nearby => "附近",
            Nav::Settings => "设置",
            Nav::Logs => "日志",
            Nav::Diagnostics => "诊断",
        }
    }

    pub fn key_hint(self) -> &'static str {
        match self {
            Nav::Devices => "1",
            Nav::Nearby => "2",
            Nav::Settings => "3",
            Nav::Logs => "4",
            Nav::Diagnostics => "5",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Good,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastAction {
    RestartSender,
    OpenLogs,
    OpenDiagnostics,
    Copy(String),
    SwitchBackend(String),
    Dismiss,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub level: Level,
    pub title: String,
    pub detail: String,
    pub action: Option<ToastAction>,
    pub born: Instant,
    pub ttl: Duration,
    /// The same (title) seen again while the toast is alive.
    pub count: u32,
}

/// Work that finished on a worker thread.
pub enum JobResult {
    Command { title: String, result: CommandResult },
    Restarted { ok: bool, detail: String },
    Processes(Vec<SenderProcess>),
}

/// Settings the GUI keeps for itself.
#[derive(Debug, Clone)]
pub struct GuiSettings {
    pub exe: Option<PathBuf>,
    pub mode: RunMode,
    pub vibrancy: bool,
    pub autostart: bool,
    pub last_nav: Nav,
    pub window: WindowState,
    pub onboarding_done: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 960.0,
            height: 640.0,
            maximized: false,
        }
    }
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            exe: paths::find_sender_exe(),
            mode: RunMode::Companion,
            vibrancy: true,
            autostart: autostart::is_enabled(),
            last_nav: Nav::Devices,
            window: WindowState::default(),
            onboarding_done: false,
        }
    }
}

impl GuiSettings {
    pub fn load() -> Self {
        let mut settings = GuiSettings::default();
        let Ok(text) = std::fs::read_to_string(paths::gui_settings_file()) else {
            return settings;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return settings;
        };
        if let Some(exe) = value.get("exe").and_then(|v| v.as_str()) {
            let path = PathBuf::from(exe);
            if path.is_file() {
                settings.exe = Some(path);
            }
        }
        if let Some(mode) = value.get("mode").and_then(|v| v.as_str()) {
            settings.mode = RunMode::parse(mode);
        }
        if let Some(v) = value.get("vibrancy").and_then(|v| v.as_bool()) {
            settings.vibrancy = v;
        }
        if let Some(v) = value.get("autostart").and_then(|v| v.as_bool()) {
            settings.autostart = v;
        }
        if let Some(v) = value.get("onboardingDone").and_then(|v| v.as_bool()) {
            settings.onboarding_done = v;
        }
        if let Some(nav) = value.get("lastNav").and_then(|v| v.as_str()) {
            settings.last_nav = match nav {
                "nearby" => Nav::Nearby,
                "settings" => Nav::Settings,
                "logs" => Nav::Logs,
                "diagnostics" => Nav::Diagnostics,
                _ => Nav::Devices,
            };
        }
        if let Some(window) = value.get("window") {
            settings.window = WindowState {
                width: window.get("width").and_then(|v| v.as_f64()).unwrap_or(960.0) as f32,
                height: window.get("height").and_then(|v| v.as_f64()).unwrap_or(640.0) as f32,
                maximized: window.get("maximized").and_then(|v| v.as_bool()).unwrap_or(false),
            };
        }
        settings
    }

    pub fn save(&self) {
        paths::ensure_gui_dir();
        let value = serde_json::json!({
            "exe": self.exe.as_ref().map(|p| p.display().to_string()),
            "mode": self.mode.as_str(),
            "vibrancy": self.vibrancy,
            "autostart": self.autostart,
            "onboardingDone": self.onboarding_done,
            "lastNav": match self.last_nav {
                Nav::Devices => "devices",
                Nav::Nearby => "nearby",
                Nav::Settings => "settings",
                Nav::Logs => "logs",
                Nav::Diagnostics => "diagnostics",
            },
            "window": {
                "width": self.window.width,
                "height": self.window.height,
                "maximized": self.window.maximized,
            },
        });
        if let Ok(text) = serde_json::to_string_pretty(&value) {
            let _ = std::fs::write(paths::gui_settings_file(), text);
        }
    }
}

/// A confirmation the user has to answer before something irreversible.
#[derive(Debug, Clone)]
pub struct Confirm {
    pub title: String,
    pub body: String,
    pub accept: String,
    pub action: ConfirmAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    RestartSender,
    RemoveDevice(usize),
    Quit,
}

pub struct App {
    pub tokens: Tokens,
    pub settings: GuiSettings,
    pub nav: Nav,
    pub cfg: OdConfig,
    /// The config has edits that are not on disk yet.
    pub cfg_dirty: bool,
    /// The config on disk differs from what the running sender loaded.
    pub cfg_needs_restart: bool,
    pub cfg_error: Option<String>,
    pub book: DeviceBook,
    pub tail: LogTail,
    pub log_lines: Vec<String>,
    pub log_search: String,
    pub log_device_filter: Option<String>,
    pub log_paused: bool,
    pub discovery: Option<Discovery>,
    pub discovery_error: Option<String>,
    pub manual_address: String,
    pub manual_nickname: String,
    pub supervisor: Supervisor,
    pub processes: Vec<SenderProcess>,
    /// Set after the first process poll returns, so the UI never mistakes the
    /// initial empty list for a stopped sender.
    pub processes_polled: bool,
    pub toasts: Vec<Toast>,
    next_toast_id: u64,
    pub confirm: Option<Confirm>,
    pub palette_open: bool,
    pub palette_query: String,
    pub wizard_step: Option<usize>,
    pub command_results: Vec<(String, CommandResult)>,
    pub busy: Option<String>,
    pub last_refresh: Instant,
    pub last_slow_poll: Instant,
    pub quit: bool,
    pub tray: crate::tray::Tray,
    jobs_tx: Sender<JobResult>,
    jobs_rx: Receiver<JobResult>,
    /// Set when the window was asked to close; the tray decides what that means.
    pub hidden_to_tray: bool,
    /// The tokens changed and the egui style has to be re-applied next frame.
    pub tokens_dirty: bool,
    /// The window effect currently applied, so a change is applied once.
    pub vibrancy_applied: Option<bool>,
    /// Remembered geometry, written back on exit.
    pub last_size: Option<(f32, f32)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let settings = GuiSettings::load();
        let dark = theme::system_is_dark();
        let accent = theme::system_accent();
        let tokens = Tokens::new(dark, accent, settings.vibrancy);
        theme::apply_style(&cc.egui_ctx, &tokens);

        let (cfg, cfg_error) = OdConfig::load(&paths::config_file());

        // Seed the device book from the config, then replay what the last run
        // already wrote to disk so the first frame is not empty.
        let mut book = DeviceBook::default();
        for entry in cfg.entries() {
            book.ensure(&entry.address, &entry.nickname);
        }
        let mut log_lines = LogTail::read_all(&paths::tray_log(), LOG_CAPACITY);
        if log_lines.is_empty() {
            log_lines = LogTail::read_all(&paths::tray_log_prev(), LOG_CAPACITY);
        }
        for line in &log_lines {
            if let Some((_, ev)) = log_parse::parse(line) {
                // A mutex conflict from an earlier run is historical, not the
                // current state. Only live conflicts corroborated by the process
                // list should show the red "another tray is running" warning.
                if matches!(ev, Event::TrayAlreadyRunning { .. }) {
                    continue;
                }
                book.apply(&ev);
            }
        }

        let (discovery, discovery_error) = match Discovery::start() {
            Ok(d) => (Some(d), None),
            Err(e) => (None, Some(e)),
        };

        let (jobs_tx, jobs_rx) = channel();
        let wizard_step = if settings.onboarding_done { None } else { Some(0) };
        let nav = settings.last_nav;

        Self {
            tokens,
            settings,
            nav,
            cfg,
            cfg_dirty: false,
            cfg_needs_restart: false,
            cfg_error,
            book,
            tail: LogTail::new(paths::tray_log()),
            log_lines,
            log_search: String::new(),
            log_device_filter: None,
            log_paused: false,
            discovery,
            discovery_error,
            manual_address: String::new(),
            manual_nickname: String::new(),
            supervisor: Supervisor::default(),
            processes: Vec::new(),
            processes_polled: false,
            toasts: Vec::new(),
            next_toast_id: 1,
            confirm: None,
            palette_open: false,
            palette_query: String::new(),
            wizard_step,
            command_results: Vec::new(),
            busy: None,
            last_refresh: Instant::now(),
            last_slow_poll: Instant::now(),
            quit: false,
            tray: crate::tray::Tray::new(),
            jobs_tx,
            jobs_rx,
            hidden_to_tray: false,
            tokens_dirty: false,
            vibrancy_applied: None,
            last_size: None,
        }
    }

    /// Applies command-line overrides on top of the saved settings.
    pub fn apply_cli(
        &mut self,
        exe: Option<PathBuf>,
        mode: Option<RunMode>,
        log: Option<PathBuf>,
        vibrancy: Option<bool>,
    ) {
        if let Some(exe) = exe {
            self.settings.exe = Some(exe);
        }
        if let Some(mode) = mode {
            self.settings.mode = mode;
        }
        if let Some(log) = log {
            self.tail = LogTail::new(log.clone());
            self.log_lines = LogTail::read_all(&log, LOG_CAPACITY);
        }
        if let Some(vibrancy) = vibrancy {
            self.settings.vibrancy = vibrancy;
            let dark = self.tokens.dark;
            self.tokens = Tokens::new(dark, self.tokens.accent, vibrancy);
            self.tokens_dirty = true;
        }
    }

    /// Applies (or clears) the window effect. Called from `update`, because
    /// that is the first place the real window exists.
    pub fn apply_window_effect(&mut self, frame: &eframe::Frame) {
        let wanted = self.settings.vibrancy;
        if self.vibrancy_applied == Some(wanted) {
            return;
        }
        let Some(window) = frame.winit_window() else {
            return;
        };
        #[cfg(windows)]
        {
            let result = if wanted {
                // A dark tint under the blur keeps text readable on a bright
                // desktop without turning the window into a grey slab.
                let tint = if self.tokens.dark {
                    (18, 18, 24, 160)
                } else {
                    (245, 246, 248, 170)
                };
                window_vibrancy::apply_acrylic(window.as_ref(), Some(tint))
            } else {
                window_vibrancy::clear_acrylic(window.as_ref())
            };
            if let Err(e) = result {
                // Acrylic can be unavailable (transparency off, old build).
                // Fall back to the opaque backdrop rather than a see-through
                // window with unreadable text.
                self.tokens.vibrancy = false;
                let dark = self.tokens.dark;
                let accent = self.tokens.accent;
                self.tokens = Tokens::new(dark, accent, false);
                self.tokens_dirty = true;
                self.settings.vibrancy = false;
                self.toast(Level::Warn, "毛玻璃不可用", format!("已改用不透明底色（{e}）"));
            }
        }
        self.vibrancy_applied = Some(wanted);
    }

    // ----- toasts -------------------------------------------------------

    pub fn toast(&mut self, level: Level, title: impl Into<String>, detail: impl Into<String>) {
        self.toast_with_action(level, title, detail, None);
    }

    pub fn toast_with_action(
        &mut self,
        level: Level,
        title: impl Into<String>,
        detail: impl Into<String>,
        action: Option<ToastAction>,
    ) {
        let title = title.into();
        let detail = detail.into();
        // Same title within 30s merges into a counter instead of stacking.
        if let Some(existing) = self
            .toasts
            .iter_mut()
            .find(|t| t.title == title && t.born.elapsed() < Duration::from_secs(30))
        {
            existing.count += 1;
            existing.detail = detail;
            existing.born = Instant::now();
            return;
        }
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        let ttl = match level {
            Level::Error => Duration::from_secs(10),
            Level::Warn => Duration::from_secs(8),
            _ => Duration::from_secs(5),
        };
        self.toasts.push(Toast {
            id,
            level,
            title,
            detail,
            action,
            born: Instant::now(),
            ttl,
            count: 1,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }

    // ----- config -------------------------------------------------------

    pub fn mark_dirty(&mut self) {
        self.cfg_dirty = true;
    }

    pub fn save_config(&mut self) {
        self.cfg.normalize();
        match self.cfg.save_atomic(&paths::config_file()) {
            Ok(()) => {
                self.cfg_dirty = false;
                self.cfg_needs_restart = true;
                self.cfg_error = None;
                // The device book follows the config: a new device needs a row
                // before the sender has logged anything about it.
                let entries = self.cfg.entries();
                for entry in &entries {
                    self.book.ensure(&entry.address, &entry.nickname);
                }
                let known: Vec<String> = entries.iter().map(|e| e.address.clone()).collect();
                let stale: Vec<String> = self
                    .book
                    .devices
                    .keys()
                    .filter(|a| !known.contains(a))
                    .cloned()
                    .collect();
                for addr in stale {
                    self.book.remove(&addr);
                }
                self.toast_with_action(
                    Level::Good,
                    "配置已保存",
                    "发送端只在启动时读取配置，重启后生效。",
                    Some(ToastAction::RestartSender),
                );
            }
            Err(e) => {
                self.cfg_error = Some(format!("写配置失败：{e}"));
                self.toast(Level::Error, "配置没有写进去", e.to_string());
            }
        }
    }

    // ----- actions ------------------------------------------------------

    /// Whether any sender process (tray, headless, or GUI-managed) is alive.
    pub fn sender_running(&self) -> bool {
        !self.processes.is_empty() || !self.supervisor.senders.is_empty()
    }

    /// True when we know the sender is not running, so log-derived device
    /// states are historical rather than live.
    pub fn sender_known_stopped(&self) -> bool {
        self.processes_polled && !self.sender_running()
    }

    /// One-click connect from a device card: starts the sender immediately
    /// when it is stopped (nothing to interrupt, so no confirm dialog), or
    /// asks to restart it when it is already running.
    pub fn connect_now(&mut self) {
        if self.sender_running() {
            self.request_restart();
        } else {
            self.toast(Level::Info, "正在启动发送端", "启动后会自动连接列表里的 iPad。");
            self.restart_sender();
            self.last_slow_poll = Instant::now() - SLOW_POLL;
        }
    }

    /// Runs `--dual-screen <side>` in the background (un-clones and extends).
    pub fn set_dual_side(&mut self, side: &str) {
        let Some(exe) = self.settings.exe.clone() else {
            self.toast(Level::Error, "找不到发送端", "先在设置里指定 opendisplay-win.exe 的位置。");
            return;
        };
        if self.busy.is_some() {
            self.toast(Level::Warn, "上一个命令还在跑", "等它结束再试。");
            return;
        }
        self.busy = Some(format!("正在把 iPad 放到{side}侧扩展屏…"));
        let title = format!("--dual-screen {side}");
        let tx = self.jobs_tx.clone();
        let args = vec!["--dual-screen".to_string(), side.to_string()];
        let thread_args = args.clone();
        std::thread::spawn(move || {
            let arg_refs: Vec<&str> = thread_args.iter().map(|s| s.as_str()).collect();
            match commands::run_one_off(&exe, &arg_refs, Duration::from_secs(25)) {
                Ok(result) => {
                    let _ = tx.send(JobResult::Command { title, result });
                }
                Err(e) => {
                    let _ = tx.send(JobResult::Command {
                        title,
                        result: CommandResult {
                            args: thread_args,
                            exit_code: -1,
                            output: format!("无法启动命令：{e}"),
                            output_missing: false,
                            timed_out: false,
                            elapsed: Duration::ZERO,
                        },
                    });
                }
            }
        });
    }

    pub fn request_restart(&mut self) {
        self.confirm = Some(Confirm {
            title: "重启发送端？".into(),
            body: "会结束当前所有 opendisplay-win 进程（含官方托盘），然后重新启动。\n\
                   正在串流的 iPad 会短暂黑屏后自动重连。"
                .into(),
            accept: "重启".into(),
            action: ConfirmAction::RestartSender,
        });
    }

    pub fn restart_sender(&mut self) {
        let Some(exe) = self.settings.exe.clone() else {
            self.toast(Level::Error, "找不到发送端", "先在向导或设置里指定 opendisplay-win.exe 的位置。");
            return;
        };
        self.busy = Some("正在重启发送端…".into());
        let tx = self.jobs_tx.clone();
        let mode = self.settings.mode;
        let addresses: Vec<String> = self.cfg.entries().iter().map(|e| e.address.clone()).collect();
        std::thread::spawn(move || {
            if mode == RunMode::Companion {
                match supervisor::restart_tray(&exe) {
                    Ok(report) => {
                        let _ = tx.send(JobResult::Restarted {
                            ok: true,
                            detail: format!(
                                "已结束 {} 个进程，新托盘 PID {}",
                                report.killed.len(),
                                report.new_pid
                            ),
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(JobResult::Restarted {
                            ok: false,
                            detail: format!("启动发送端失败：{e}"),
                        });
                    }
                }
            } else {
                // Managed mode: the GUI owns the senders, so it starts them.
                let mut detail = String::new();
                let mut ok = true;
                for addr in &addresses {
                    match std::process::Command::new(&exe)
                        .arg(addr)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                    {
                        Ok(_) => detail.push_str(&format!("{addr} 已启动；")),
                        Err(e) => {
                            ok = false;
                            detail.push_str(&format!("{addr} 启动失败：{e}；"));
                        }
                    }
                }
                let _ = tx.send(JobResult::Restarted { ok, detail });
            }
        });
    }

    pub fn run_diagnostic(&mut self, diag: &Diagnostic) {
        let Some(exe) = self.settings.exe.clone() else {
            self.toast(Level::Error, "找不到发送端", "先指定 opendisplay-win.exe 的位置。");
            return;
        };
        if self.busy.is_some() {
            self.toast(Level::Warn, "上一个命令还在跑", "等它结束再试。");
            return;
        }
        self.busy = Some(format!("正在执行：{}", diag.title));
        let tx = self.jobs_tx.clone();
        let title = diag.title.to_string();
        let args: Vec<String> = diag.args.clone();
        let timeout = if diag.needs_admin || diag.key.starts_with("ble-") {
            Duration::from_secs(60)
        } else {
            Duration::from_secs(25)
        };
        std::thread::spawn(move || {
            let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            match commands::run_one_off(&exe, &arg_refs, timeout) {
                Ok(result) => {
                    let _ = tx.send(JobResult::Command { title, result });
                }
                Err(e) => {
                    let _ = tx.send(JobResult::Command {
                        title,
                        result: CommandResult {
                            args,
                            exit_code: -1,
                            output: format!("无法启动命令：{e}"),
                            output_missing: false,
                            timed_out: false,
                            elapsed: Duration::ZERO,
                        },
                    });
                }
            }
        });
    }

    pub fn open_path(&mut self, path: PathBuf) {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = path;
        }
    }

    pub fn set_autostart(&mut self, enabled: bool) {
        let Ok(exe) = std::env::current_exe() else {
            self.toast(Level::Error, "无法读取自身路径", "开机自启没有设置。");
            return;
        };
        match autostart::set_enabled(enabled, &exe) {
            Ok(()) => {
                self.settings.autostart = enabled;
                self.settings.save();
                self.toast(
                    Level::Good,
                    if enabled { "已设置开机自启" } else { "已取消开机自启" },
                    "",
                );
            }
            Err(e) => self.toast(Level::Error, "开机自启设置失败", e.to_string()),
        }
    }

    pub fn set_vibrancy(&mut self, enabled: bool) {
        self.settings.vibrancy = enabled;
        self.settings.save();
        let dark = self.tokens.dark;
        self.tokens = Tokens::new(dark, self.tokens.accent, enabled);
        // The style lives on the real context, which only `update` has.
        self.tokens_dirty = true;
    }

    pub fn add_manual_device(&mut self) {
        let address = self.manual_address.trim().to_string();
        let nickname = self.manual_nickname.trim().to_string();
        match self.cfg.add_device(&address, &nickname, None) {
            Ok(()) => {
                self.manual_address.clear();
                self.manual_nickname.clear();
                self.mark_dirty();
                self.save_config();
            }
            Err(e) => self.toast(Level::Warn, "没有添加", e),
        }
    }

    pub fn add_discovered(&mut self, address: &str, name: &str, id: &str) {
        match self.cfg.add_device(address, name, Some(id)) {
            Ok(()) => {
                self.mark_dirty();
                self.save_config();
            }
            Err(e) => self.toast(Level::Warn, "没有添加", e),
        }
    }

    // ----- frame --------------------------------------------------------

    fn drain_jobs(&mut self) {
        while let Ok(job) = self.jobs_rx.try_recv() {
            match job {
                JobResult::Command { title, result } => {
                    self.busy = None;
                    let level = if result.ok() { Level::Good } else { Level::Error };
                    let detail = if result.output_missing {
                        "命令没有留下日志（它可能把输出写进了别的控制台）。".to_string()
                    } else {
                        first_meaningful_line(&result.output)
                    };
                    self.toast(level, format!("{title}：{}", result.summary()), detail);
                    self.command_results.insert(0, (title, result));
                    self.command_results.truncate(12);
                }
                JobResult::Restarted { ok, detail } => {
                    self.busy = None;
                    self.cfg_needs_restart = false;
                    if ok {
                        self.toast(Level::Good, "发送端已重启", detail);
                    } else {
                        self.toast(Level::Error, "重启失败", detail);
                    }
                    self.last_slow_poll = Instant::now() - SLOW_POLL;
                }
                JobResult::Processes(list) => {
                    self.processes = list;
                    self.processes_polled = true;
                    if !self.sender_running() {
                        // No tray or headless sender is alive: a stale mutex
                        // conflict cannot describe the current desktop.
                        self.book.tray_conflict = None;
                    }
                }
            }
        }
    }

    fn pump_log(&mut self) -> bool {
        let lines = self.tail.poll();
        if lines.is_empty() {
            return false;
        }
        for line in &lines {
            if let Some((_, ev)) = log_parse::parse(line) {
                if matches!(ev, Event::TrayAlreadyRunning { .. })
                    && self.sender_known_stopped()
                {
                    // The tray that lost the mutex already exited; a startup
                    // race must not leave a permanent error on the sidebar.
                    continue;
                }
                self.book.apply(&ev);
                self.clear_resolved_notices(&ev);
            }
        }
        if !self.log_paused {
            self.log_lines.extend(lines.iter().cloned());
            if self.log_lines.len() > LOG_CAPACITY {
                let excess = self.log_lines.len() - LOG_CAPACITY;
                self.log_lines.drain(..excess);
            }
        }
        true
    }

    /// A device that streams again should not keep showing the error that
    /// explained why it was not streaming.
    fn clear_resolved_notices(&mut self, ev: &Event) {
        if let Event::PipelineReady { addr, .. } | Event::Resumed { addr, .. } = ev {
            let addr = addr.clone();
            self.toasts.retain(|t| !t.title.contains(&addr));
        }
    }

    fn slow_poll(&mut self) {
        if self.last_slow_poll.elapsed() < SLOW_POLL {
            return;
        }
        self.last_slow_poll = Instant::now();
        let tx = self.jobs_tx.clone();
        std::thread::spawn(move || {
            let mut list = supervisor::list_senders();
            supervisor::refine_with_logs(&mut list, &paths::sender_dir());
            let _ = tx.send(JobResult::Processes(list));
        });

        // A config edited by hand must not be overwritten silently: if the
        // file changed under us and we have no edits, reload it.
        if !self.cfg_dirty {
            let (disk, error) = OdConfig::load(&paths::config_file());
            if error.is_none() && disk != self.cfg {
                self.cfg = disk;
                for entry in self.cfg.entries() {
                    self.book.ensure(&entry.address, &entry.nickname);
                }
            }
        }
    }

    /// Keeps the window size current so it can be restored next launch.
    fn remember_geometry(&mut self, ctx: &egui::Context) {
        let rect = ctx.input(|i| i.viewport_rect());
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        self.settings.window.maximized = maximized;
        if !maximized {
            self.last_size = Some((rect.width(), rect.height()));
        }
    }

    pub fn devices_sorted(&self) -> Vec<String> {
        let mut order: Vec<String> = self.cfg.entries().iter().map(|e| e.address.clone()).collect();
        for addr in self.book.devices.keys() {
            if !order.contains(addr) {
                order.push(addr.clone());
            }
        }
        order
    }
}

impl eframe::App for App {
    /// Everything that is not drawing: job results, the log tail, discovery and
    /// the slow poll. eframe also calls this while the window is hidden, so a
    /// minimised GUI keeps following the sender.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.tokens_dirty {
            self.tokens_dirty = false;
            theme::apply_style(ctx, &self.tokens);
        }
        self.apply_window_effect(frame);
        self.drain_jobs();
        let mut dirty = self.pump_log();
        if let Some(discovery) = self.discovery.as_mut() {
            dirty |= discovery.poll();
        }
        self.slow_poll();
        if dirty {
            self.last_refresh = Instant::now();
        }

        // Repaint policy: fast while something just changed, slower while a
        // dot is breathing, slowest when idle.
        let animating = self.toasts.iter().any(|t| t.born.elapsed() < t.ttl)
            || self
                .book
                .devices
                .values()
                .any(|d| d.state == crate::core::state::DeviceState::Streaming);
        let delay = if dirty {
            Duration::from_millis(16)
        } else if animating {
            Duration::from_millis(80)
        } else {
            Duration::from_millis(500)
        };
        ctx.request_repaint_after(delay);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.remember_geometry(&ctx);
        ui::chrome::handle_shortcuts(self, &ctx);
        ui::draw(self, ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some((w, h)) = self.last_size {
            self.settings.window.width = w;
            self.settings.window.height = h;
        }
        self.settings.save();
        // Managed mode only: these processes are ours. A companion-mode tray
        // is never in the supervisor, so it survives the GUI.
        self.supervisor.stop_all();
    }
}

fn first_meaningful_line(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("（没有输出）")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_has_a_key_for_every_page() {
        for (i, nav) in Nav::ALL.iter().enumerate() {
            assert_eq!(nav.key_hint(), (i + 1).to_string().as_str());
            assert!(!nav.title().is_empty());
        }
    }

    #[test]
    fn first_meaningful_line_skips_blanks() {
        assert_eq!(first_meaningful_line("\n\n  hello \nworld"), "hello");
        assert_eq!(first_meaningful_line(""), "（没有输出）");
    }

    #[test]
    fn window_state_default_is_the_designed_size() {
        let w = WindowState::default();
        assert_eq!(w.width, 960.0);
        assert_eq!(w.height, 640.0);
        assert!(!w.maximized);
    }
}
