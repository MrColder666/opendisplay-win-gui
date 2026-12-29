//! What the GUI believes about each iPad, derived only from log events.
//!
//! The sender's own state machine (`SenderApp::State`) is not exposed over any
//! IPC, so this mirrors it from the log. Each device keeps the last reason it
//! was blocked or paused, because that is the line the device card shows
//! instead of a bare "not connected".

use std::collections::BTreeMap;

use super::log_parse::{Event, Transport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceState {
    /// Configured, not connecting.
    Idle,
    Connecting,
    Streaming,
    /// Waiting for the display (another iPad holds it, or a panel-size clash).
    Blocked,
    /// The chosen virtual display driver is not installed.
    DriverMissing,
}

impl DeviceState {
    pub fn label(self) -> &'static str {
        match self {
            DeviceState::Idle => "未连接",
            DeviceState::Connecting => "连接中",
            DeviceState::Streaming => "正在串流",
            DeviceState::Blocked => "等待中",
            DeviceState::DriverMissing => "驱动缺失",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metrics {
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    pub kbps: u32,
    pub encoder: String,
    /// Set by a `quality ladder` event: the sender dropped resolution to keep up.
    pub rung: Option<u32>,
}

impl Metrics {
    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// `2352×1632 @60 · 8.2 Mbps`, or an em dash when nothing streams.
    pub fn summary(&self) -> String {
        if self.is_empty() {
            return "—".into();
        }
        let mut s = format!("{}×{} @{}", self.w, self.h, self.fps);
        if self.kbps > 0 {
            if self.kbps >= 1000 {
                s.push_str(&format!(" · {:.1} Mbps", self.kbps as f32 / 1000.0));
            } else {
                s.push_str(&format!(" · {} kbps", self.kbps));
            }
        }
        s
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub addr: String,
    pub name: String,
    pub state: DeviceState,
    pub transport: Transport,
    pub metrics: Metrics,
    /// One line explaining the current state (blocked, paused, driver, ...).
    pub reason: Option<String>,
    /// Capture is stopped but the connection is kept (lock screen, sleep, UAC).
    pub paused: bool,
    /// The head is cloned with a real screen, so the sender refuses to touch it.
    pub head_cloned: bool,
    pub dropped_queues: u64,
    pub last_bitrate_healthy: bool,
    /// The log has said something about this device at all.
    pub seen: bool,
}

impl Device {
    pub fn new(addr: &str, name: &str) -> Self {
        Self {
            addr: addr.to_string(),
            name: if name.is_empty() { addr.to_string() } else { name.to_string() },
            state: DeviceState::Idle,
            transport: Transport::None,
            metrics: Metrics::default(),
            reason: None,
            paused: false,
            head_cloned: false,
            dropped_queues: 0,
            last_bitrate_healthy: true,
            seen: false,
        }
    }

    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.addr
        } else {
            &self.name
        }
    }

    /// Applies one event. Unknown events are ignored on purpose: the log page
    /// still shows them, but they must not move the state machine.
    pub fn apply(&mut self, ev: &Event) {
        let Some(addr) = ev.addr() else { return };
        if addr != self.addr {
            return;
        }
        self.seen = true;
        match ev {
            Event::Connecting { .. } => {
                if self.state != DeviceState::Streaming {
                    self.state = DeviceState::Connecting;
                }
                self.reason = None;
            }
            Event::Connected { transport, .. } | Event::WaitingHello { transport, .. } => {
                self.transport = *transport;
                self.state = DeviceState::Connecting;
                self.reason = None;
            }
            Event::PipelineReady { w, h, fps, kbps, encoder, .. } => {
                self.state = DeviceState::Streaming;
                self.metrics = Metrics {
                    w: *w,
                    h: *h,
                    fps: *fps,
                    kbps: if *kbps > 0 { *kbps } else { self.metrics.kbps },
                    encoder: encoder.clone(),
                    rung: None,
                };
                self.reason = None;
                self.paused = false;
                self.head_cloned = false;
            }
            Event::Hello { enc_w, enc_h, .. } => {
                if self.state != DeviceState::Streaming {
                    self.metrics.w = *enc_w;
                    self.metrics.h = *enc_h;
                }
            }
            Event::HelloAgain { .. } => {
                // A rotation request; the outcome arrives as Rotated or
                // PipelineReady. Nothing to do here beyond staying connected.
                if self.state == DeviceState::Idle {
                    self.state = DeviceState::Connecting;
                }
            }
            Event::Rotated { w, h, .. } | Event::CaptureResized { w, h, .. } => {
                self.metrics.w = *w;
                self.metrics.h = *h;
            }
            Event::Paused { reason, .. } => {
                self.paused = true;
                self.reason = Some(pause_text(reason));
            }
            Event::Resumed { .. } => {
                self.paused = false;
                self.reason = None;
            }
            Event::Blocked { detail, .. } => {
                self.state = DeviceState::Blocked;
                self.reason = Some(blocked_text(detail));
            }
            Event::DriverMissing { detail, .. } => {
                self.state = DeviceState::DriverMissing;
                self.reason = Some(driver_text(detail));
            }
            Event::AlreadyConnected { .. } => {
                self.state = DeviceState::Idle;
                self.reason = Some("这台 iPad 已被另一个 opendisplay-win 实例连接".into());
            }
            Event::Disconnected { reconnecting, over_usb, .. } => {
                self.state = if *reconnecting {
                    DeviceState::Connecting
                } else {
                    DeviceState::Idle
                };
                self.transport = Transport::None;
                self.paused = false;
                self.metrics = Metrics::default();
                self.reason = if *reconnecting {
                    Some(if *over_usb {
                        "已断开，正在改用 USB 重连".into()
                    } else {
                        "已断开，正在重连".into()
                    })
                } else {
                    None
                };
            }
            Event::Retry { ms, .. } => {
                if self.state != DeviceState::Streaming {
                    self.state = DeviceState::Connecting;
                    self.reason = Some(format!("连接失败，{} ms 后重试", ms));
                }
            }
            Event::DynamicBitrate { kbps, healthy, .. } => {
                self.metrics.kbps = *kbps;
                self.last_bitrate_healthy = *healthy;
            }
            Event::DroppedQueue { .. } => {
                self.dropped_queues += 1;
            }
            Event::EncoderFailed { detail, .. } => {
                self.state = DeviceState::Idle;
                self.reason = Some(format!("没有可用编码器：{}", shorten(detail)));
            }
            Event::PipelineFailed { detail, .. } => {
                self.state = DeviceState::Idle;
                self.reason = Some(format!("画面管线重建失败，已断开：{}", shorten(detail)));
            }
            Event::UsbCableDropped { .. } => {
                self.reason = Some("USB 线已断开".into());
            }
            Event::UsbCableBack { .. } => {
                self.reason = Some("USB 线已恢复，正在从 Wi-Fi 切回 USB".into());
            }
            Event::WifiFallback { .. } => {
                self.transport = Transport::Wifi;
                self.reason = Some("USB 不可用，改用 Wi-Fi".into());
            }
            Event::AddressChanged { new_addr, .. } => {
                self.reason = Some(format!("iPad 地址变为 {new_addr}，正在跟随"));
            }
            Event::IdLearned { id, .. } => {
                self.reason = Some(format!("已从 hello 学到设备 id {id}"));
            }
            Event::IdChanged { id, .. } => {
                self.reason = Some(format!("这个地址现在属于另一台 iPad（id {id}）"));
            }
            Event::QualityRung { rung, w, h, .. } => {
                self.metrics.rung = Some(*rung);
                self.metrics.w = *w;
                self.metrics.h = *h;
            }
            Event::HeadCloned { .. } => {
                self.head_cloned = true;
                self.reason = Some("iPad 屏幕正与真实屏幕克隆，发送端不会改动它的模式".into());
            }
            Event::PhoneStats { .. } | Event::Cursor { .. } => {}
            _ => {}
        }
    }
}

fn shorten(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() <= 90 {
        t.to_string()
    } else {
        let cut: String = t.chars().take(88).collect();
        format!("{cut}…")
    }
}

fn pause_text(reason: &str) -> String {
    match reason {
        "locked" => "已暂停：电脑锁屏".into(),
        "display asleep" => "已暂停：显示器休眠".into(),
        "admin prompt" => "已暂停：管理员提示框（安全桌面）".into(),
        "paused" => "已暂停".into(),
        other if other.is_empty() => "已暂停".into(),
        other => format!("已暂停：{other}"),
    }
}

fn blocked_text(detail: &str) -> String {
    if detail.contains("MTT drives one iPad at a time") {
        "等待中：另一台 iPad 正占用 MTT 显示器（MTT 一次只驱动一台）".into()
    } else if detail.contains("only holds one panel size at a time") {
        "等待中：另一台不同面板尺寸的 iPad 正在串流".into()
    } else {
        format!("等待中：{}", shorten(detail))
    }
}

fn driver_text(detail: &str) -> String {
    if detail.contains("parsec-vdd") {
        "未安装 Parsec 虚拟显示驱动".into()
    } else if detail.contains("MTT") || detail.contains("MttVDD") {
        "未安装 MTT 虚拟显示驱动".into()
    } else {
        format!("虚拟显示驱动不可用：{}", shorten(detail))
    }
}

/// Every device the GUI knows about, keyed by address so a device that changes
/// address keeps its history under the new key only after `rename` is called.
#[derive(Debug, Default)]
pub struct DeviceBook {
    pub devices: BTreeMap<String, Device>,
    /// Set when the tray refused to start because another tray owns the mutex.
    pub tray_conflict: Option<String>,
    /// Last dual-screen reconciliation result from the `mtt` tag.
    pub dual_screen: Option<(bool, String)>,
}

impl DeviceBook {
    pub fn ensure(&mut self, addr: &str, name: &str) -> &mut Device {
        self.devices
            .entry(addr.to_string())
            .or_insert_with(|| Device::new(addr, name))
    }

    pub fn get(&self, addr: &str) -> Option<&Device> {
        self.devices.get(addr)
    }

    pub fn get_mut(&mut self, addr: &str) -> Option<&mut Device> {
        self.devices.get_mut(addr)
    }

    pub fn remove(&mut self, addr: &str) {
        self.devices.remove(addr);
    }

    /// Feeds one parsed event to the right device.
    pub fn apply(&mut self, ev: &Event) {
        match ev {
            Event::TrayAlreadyRunning { detail } => {
                self.tray_conflict = Some(detail.clone());
                return;
            }
            Event::DualScreen { applied, detail } => {
                self.dual_screen = Some((*applied, detail.clone()));
                return;
            }
            _ => {}
        }
        let Some(addr) = ev.addr() else { return };
        let device = self
            .devices
            .entry(addr.to_string())
            .or_insert_with(|| Device::new(addr, ""));
        device.apply(ev);
    }

    pub fn streaming_count(&self) -> usize {
        self.devices.values().filter(|d| d.state == DeviceState::Streaming).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::log_parse;

    fn feed(book: &mut DeviceBook, lines: &[&str]) {
        for line in lines {
            if let Some((_, ev)) = log_parse::parse(line) {
                book.apply(&ev);
            }
        }
    }

    #[test]
    fn a_full_connect_reaches_streaming() {
        let mut book = DeviceBook::default();
        book.ensure("192.168.31.197", "iPad");
        feed(
            &mut book,
            &[
                "19:05:15.537 [192.168.31.197] connecting to 192.168.31.197:9000 ...",
                "19:05:15.670 [192.168.31.197] connected via Wi-Fi, waiting for hello...",
                "19:05:16.100 [192.168.31.197] hello: 2388x1668 -> 2384x1664",
                "19:05:16.300 [192.168.31.197] pipeline ready: 2384x1664 @ 60 fps / VBR peak 12000 kbps mean 8000 kbps QVs=2 GOP=2s, MFT: Intel QSV",
            ],
        );
        let d = book.get("192.168.31.197").unwrap();
        assert_eq!(d.state, DeviceState::Streaming);
        assert_eq!(d.transport, Transport::Wifi);
        assert_eq!(d.metrics.w, 2384);
        assert_eq!(d.metrics.h, 1664);
        assert_eq!(d.metrics.fps, 60);
        assert_eq!(d.metrics.kbps, 12000);
        assert_eq!(d.metrics.encoder, "Intel QSV");
        assert!(!d.paused);
        assert_eq!(book.streaming_count(), 1);
    }

    #[test]
    fn blocked_then_free_returns_to_streaming() {
        let mut book = DeviceBook::default();
        book.ensure("10.0.0.2", "");
        feed(
            &mut book,
            &[
                "19:05:15.537 [10.0.0.2] waiting: another iPad (2384x1664) is on the MTT display - MTT drives one iPad at a time (Parsec supports several)",
            ],
        );
        let d = book.get("10.0.0.2").unwrap();
        assert_eq!(d.state, DeviceState::Blocked);
        assert!(d.reason.as_deref().unwrap().contains("MTT"));

        feed(
            &mut book,
            &["19:05:20.000 [10.0.0.2] pipeline ready: 2384x1664 @ 60 fps / Quality RC q=26 QVs=2 GOP=2s (soft max 9000 kbps), MFT: NVIDIA"],
        );
        let d = book.get("10.0.0.2").unwrap();
        assert_eq!(d.state, DeviceState::Streaming);
        assert!(d.reason.is_none());
        assert_eq!(d.metrics.kbps, 9000);
    }

    #[test]
    fn pause_and_resume_toggle_the_reason() {
        let mut book = DeviceBook::default();
        book.ensure("10.0.0.2", "");
        feed(
            &mut book,
            &[
                "19:05:16.300 [10.0.0.2] pipeline ready: 2384x1664 @ 60 fps / VBR peak 12000 kbps mean 8000 kbps QVs=2 GOP=2s, MFT: Intel QSV",
                "19:06:00.000 [10.0.0.2] paused (locked): capture/encode stopped, connection kept, overlay sent",
            ],
        );
        let d = book.get("10.0.0.2").unwrap();
        assert!(d.paused);
        assert_eq!(d.state, DeviceState::Streaming, "a pause keeps the connection");
        assert!(d.reason.as_deref().unwrap().contains("锁屏"));

        feed(
            &mut book,
            &["19:06:30.000 [10.0.0.2] resumed after locked: duplication rebuilt, keyframe requested"],
        );
        let d = book.get("10.0.0.2").unwrap();
        assert!(!d.paused);
        assert!(d.reason.is_none());
    }

    #[test]
    fn disconnect_clears_metrics_and_keeps_reconnecting_visible() {
        let mut book = DeviceBook::default();
        book.ensure("10.0.0.2", "");
        feed(
            &mut book,
            &[
                "19:05:16.300 [10.0.0.2] pipeline ready: 2384x1664 @ 60 fps / VBR peak 12000 kbps mean 8000 kbps QVs=2 GOP=2s, MFT: Intel QSV",
                "19:07:00.000 [10.0.0.2] disconnected, reconnecting over USB",
            ],
        );
        let d = book.get("10.0.0.2").unwrap();
        assert_eq!(d.state, DeviceState::Connecting);
        assert_eq!(d.transport, Transport::None);
        assert!(d.metrics.is_empty());
        assert!(d.reason.as_deref().unwrap().contains("USB"));
    }

    #[test]
    fn a_user_initiated_disconnect_goes_idle() {
        let mut book = DeviceBook::default();
        book.ensure("10.0.0.2", "");
        feed(&mut book, &["19:07:00.000 [10.0.0.2] disconnected"]);
        let d = book.get("10.0.0.2").unwrap();
        assert_eq!(d.state, DeviceState::Idle);
        assert!(d.reason.is_none());
    }

    #[test]
    fn events_for_other_devices_are_ignored() {
        let mut book = DeviceBook::default();
        book.ensure("10.0.0.2", "");
        feed(
            &mut book,
            &["19:05:16.300 [10.0.0.9] pipeline ready: 2384x1664 @ 60 fps / VBR peak 12000 kbps mean 8000 kbps QVs=2 GOP=2s, MFT: Intel QSV"],
        );
        // The unknown address is created on the fly; ours must be untouched.
        assert_eq!(book.get("10.0.0.2").unwrap().state, DeviceState::Idle);
        assert_eq!(book.get("10.0.0.9").unwrap().state, DeviceState::Streaming);
    }

    #[test]
    fn tray_conflict_and_dual_screen_are_kept_out_of_devices() {
        let mut book = DeviceBook::default();
        feed(
            &mut book,
            &[
                "19:05:15.530 [tray] another opendisplay-win tray is running (mutex unavailable) - exiting",
                "19:05:23.496 [mtt] re-applying the iPad layout (display): head is on the wrong side",
            ],
        );
        assert!(book.tray_conflict.is_some());
        assert_eq!(book.dual_screen.as_ref().map(|d| d.0), Some(true));
        assert!(book.devices.is_empty());
    }

    #[test]
    fn quality_ladder_lowers_the_reported_size() {
        let mut book = DeviceBook::default();
        book.ensure("10.0.0.2", "");
        feed(
            &mut book,
            &[
                "19:05:16.300 [10.0.0.2] pipeline ready: 2384x1664 @ 60 fps / VBR peak 12000 kbps mean 8000 kbps QVs=2 GOP=2s, MFT: Intel QSV",
                "19:05:40.000 [10.0.0.2] quality ladder rung 2: encoding 1192x832 (capture 2384x1664)",
            ],
        );
        let d = book.get("10.0.0.2").unwrap();
        assert_eq!(d.metrics.rung, Some(2));
        assert_eq!(d.metrics.w, 1192);
        assert_eq!(d.metrics.h, 832);
    }

    #[test]
    fn metrics_summary_formats_mbps() {
        let m = Metrics {
            w: 2384,
            h: 1664,
            fps: 60,
            kbps: 8200,
            encoder: "Intel QSV".into(),
            rung: None,
        };
        assert_eq!(m.summary(), "2384×1664 @60 · 8.2 Mbps");
        assert_eq!(Metrics::default().summary(), "—");
    }

    #[test]
    fn dropped_queues_are_counted() {
        let mut book = DeviceBook::default();
        book.ensure("10.0.0.2", "");
        feed(
            &mut book,
            &[
                "19:05:40.000 [10.0.0.2] send backpressure, dropped the queue",
                "19:05:41.000 [10.0.0.2] send backpressure, dropped the queue",
            ],
        );
        assert_eq!(book.get("10.0.0.2").unwrap().dropped_queues, 2);
    }
}
