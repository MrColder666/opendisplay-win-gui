//! Turns sender log lines into events.
//!
//! Every pattern here is taken from a `Logf(...)` call in the C++ sources, so
//! the strings are the contract. Two rules keep this from being fragile:
//!
//! * anything unrecognised becomes [`Event::Other`] — never an error, never a
//!   panic — so an upstream wording change degrades to "a log line" instead of
//!   losing the device state;
//! * the device a line belongs to is its `[tag]`, which is the iPad address for
//!   per-device lines and a fixed word (`mtt`, `usb`, `tray`, `encoder`,
//!   `pause`) for the rest.
//!
//! `tests/log_parse.rs` replays real captured lines through this, so a change
//! in the sender that breaks a pattern fails a test instead of the UI.

/// A line as it appears in the file: `HH:MM:SS.mmm [tag] message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub ts: String,
    pub tag: String,
    pub text: String,
}

impl LogLine {
    /// True when the tag names a device (an address) rather than a subsystem.
    pub fn is_device_tag(&self) -> bool {
        !matches!(self.tag.as_str(), "mtt" | "usb" | "tray" | "encoder" | "pause")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    None,
    Usb,
    Wifi,
}

impl Transport {
    pub fn label(self) -> &'static str {
        match self {
            Transport::None => "—",
            Transport::Usb => "USB",
            Transport::Wifi => "Wi-Fi",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// `connecting to 1.2.3.4:9000 ...`
    Connecting { addr: String, target: String },
    /// `connected via USB (...)` / `connected via Wi-Fi, waiting for hello...`
    Connected { addr: String, transport: Transport },
    /// `USB path waiting for hello...`
    WaitingHello { addr: String, transport: Transport },
    /// `pipeline ready: WxH @ N fps / ... , MFT: name`
    PipelineReady {
        addr: String,
        w: u32,
        h: u32,
        fps: u32,
        kbps: u32,
        encoder: String,
    },
    /// `hello: WxH -> WxH`
    Hello { addr: String, w: u32, h: u32, enc_w: u32, enc_h: u32 },
    /// `hello again: WxH -> ...`
    HelloAgain { addr: String, w: u32, h: u32, note: String },
    /// `rotation: WxH -> WxH` / `rotation applied (WxH), cooldown Nms`
    Rotated { addr: String, w: u32, h: u32 },
    /// `capture is now WxH (encoder had WxH), following the head`
    CaptureResized { addr: String, w: u32, h: u32 },
    /// `paused (reason): ...`
    Paused { addr: String, reason: String },
    /// `resumed after reason: ...`
    Resumed { addr: String, reason: String },
    /// `waiting: ...`
    Blocked { addr: String, detail: String },
    /// `display: X - not connecting until it is installed or Settings change`
    DriverMissing { addr: String, detail: String },
    /// `another opendisplay-win is already connected to this iPad`
    AlreadyConnected { addr: String },
    /// `another opendisplay-win tray is running ...`
    TrayAlreadyRunning { detail: String },
    /// `disconnected[, reconnecting[ over USB]]`
    Disconnected { addr: String, reconnecting: bool, over_usb: bool },
    /// `connect failed, retrying in Nms` / `link closed before hello ...`
    Retry { addr: String, ms: u32 },
    /// `Dynamic encode: peak -> N kbps (healthy|backpressure)`
    DynamicBitrate { addr: String, kbps: u32, healthy: bool },
    /// `send backpressure, dropped the queue`
    DroppedQueue { addr: String },
    /// `encoder Configure failed (WxH)` / `no H.264 MFT could be configured ...`
    EncoderFailed { addr: String, detail: String },
    /// `pipeline rebuild after X failed, dropping the connection`
    PipelineFailed { addr: String, detail: String },
    /// `USB cable dropped, ...`
    UsbCableDropped { addr: String },
    /// `USB cable for this iPad is back (...) - moving the session from Wi-Fi to USB`
    UsbCableBack { addr: String },
    /// `USB ... failed (...) - Wi-Fi only for N s` / `USB usbmux dial failed, falling back to Wi-Fi ...`
    WifiFallback { addr: String, detail: String },
    /// `iPad <id> is at <ip> now (was <ip>) - following it`
    AddressChanged { addr: String, new_addr: String },
    /// `learned id X for this entry from its Wi-Fi hello`
    IdLearned { addr: String, id: String },
    /// `id changed for this entry: X (was Y) - another iPad has this address`
    IdChanged { addr: String, id: String },
    /// `quality ladder rung N: encoding WxH (capture WxH)`
    QualityRung { addr: String, rung: u32, w: u32, h: u32 },
    /// `rotation skipped: the iPad screen is cloned with your real screen - ...`
    /// / `head is cloned with a real screen - not changing its mode; ...`
    HeadCloned { addr: String, detail: String },
    /// `re-applying the iPad layout (reason): why` / `iPad layout not applied: detail`
    DualScreen { applied: bool, detail: String },
    /// `PHONE-STATS ...`
    PhoneStats { addr: String, raw: String },
    /// `cursor UDP ...`
    Cursor { addr: String, detail: String },
    /// Anything else, kept verbatim for the log page.
    Other { tag: String, text: String },
}

impl Event {
    /// The device this event belongs to, when it has one.
    pub fn addr(&self) -> Option<&str> {
        match self {
            Event::Connecting { addr, .. }
            | Event::Connected { addr, .. }
            | Event::WaitingHello { addr, .. }
            | Event::PipelineReady { addr, .. }
            | Event::Hello { addr, .. }
            | Event::HelloAgain { addr, .. }
            | Event::Rotated { addr, .. }
            | Event::CaptureResized { addr, .. }
            | Event::Paused { addr, .. }
            | Event::Resumed { addr, .. }
            | Event::Blocked { addr, .. }
            | Event::DriverMissing { addr, .. }
            | Event::AlreadyConnected { addr }
            | Event::Disconnected { addr, .. }
            | Event::Retry { addr, .. }
            | Event::DynamicBitrate { addr, .. }
            | Event::DroppedQueue { addr }
            | Event::EncoderFailed { addr, .. }
            | Event::PipelineFailed { addr, .. }
            | Event::UsbCableDropped { addr }
            | Event::UsbCableBack { addr }
            | Event::WifiFallback { addr, .. }
            | Event::AddressChanged { addr, .. }
            | Event::IdLearned { addr, .. }
            | Event::IdChanged { addr, .. }
            | Event::QualityRung { addr, .. }
            | Event::HeadCloned { addr, .. }
            | Event::PhoneStats { addr, .. }
            | Event::Cursor { addr, .. } => Some(addr),
            Event::TrayAlreadyRunning { .. } | Event::DualScreen { .. } | Event::Other { .. } => None,
        }
    }
}

/// Splits `HH:MM:SS.mmm [tag] message`. Returns `None` for anything that is not
/// a log line (a blank line, a continuation of a wrapped message).
pub fn split_line(line: &str) -> Option<LogLine> {
    let (ts, rest) = line.split_once(' ')?;
    // The timestamp is `HH:MM:SS.mmm`; a wrapped continuation line has no
    // timestamp and must not be mistaken for one.
    if !looks_like_timestamp(ts) {
        return None;
    }
    let rest = rest.trim_start();
    let inner = rest.strip_prefix('[')?;
    let (tag, text) = inner.split_once(']')?;
    Some(LogLine {
        ts: ts.to_string(),
        tag: tag.trim().to_string(),
        text: text.trim_start().to_string(),
    })
}

fn looks_like_timestamp(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 12 {
        return false;
    }
    bytes[2] == b':'
        && bytes[5] == b':'
        && bytes[8] == b'.'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 2 | 5 | 8) || b.is_ascii_digit())
}

fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.strip_prefix(prefix)
}

/// Reads a leading decimal number, returning it and the rest.
fn leading_u32(s: &str) -> Option<(u32, &str)> {
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let (num, rest) = s.split_at(digits);
    num.parse().ok().map(|n| (n, rest))
}

/// Reads `WxH` (either separator) at the start of `s`.
fn leading_dims(s: &str) -> Option<(u32, u32, &str)> {
    let (w, rest) = leading_u32(s)?;
    let rest = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X'))?;
    let (h, rest) = leading_u32(rest)?;
    Some((w, h, rest))
}

/// Finds `needle` and reads the number right after it.
fn number_after(s: &str, needle: &str) -> Option<u32> {
    let at = s.find(needle)?;
    leading_u32(s[at + needle.len()..].trim_start()).map(|(n, _)| n)
}

pub fn parse(line: &str) -> Option<(LogLine, Event)> {
    let parsed = split_line(line)?;
    let tag = parsed.tag.clone();
    let text = parsed.text.clone();
    let ev = parse_text(&tag, &text);
    Some((
        parsed,
        ev.unwrap_or_else(|| Event::Other {
            tag: tag.clone(),
            text: text.clone(),
        }),
    ))
}

/// The pattern table. Kept separate from `parse` so tests can feed a bare
/// message without a timestamp.
pub fn parse_text(tag: &str, m: &str) -> Option<Event> {
    let addr = || tag.to_string();

    if let Some(v) = after(m, "connecting to ") {
        let target = v.trim_end_matches(" ...").trim().to_string();
        return Some(Event::Connecting { addr: addr(), target });
    }
    if let Some(v) = after(m, "connected via USB") {
        let _ = v;
        return Some(Event::Connected {
            addr: addr(),
            transport: Transport::Usb,
        });
    }
    if m.starts_with("connected via Wi-Fi") {
        return Some(Event::Connected {
            addr: addr(),
            transport: Transport::Wifi,
        });
    }
    if m.starts_with("USB path waiting for hello") {
        return Some(Event::WaitingHello {
            addr: addr(),
            transport: Transport::Usb,
        });
    }
    if let Some(v) = after(m, "pipeline ready: ") {
        let (w, h, rest) = leading_dims(v)?;
        let fps = number_after(rest, "@")?;
        // `VBR peak N kbps` or `Quality RC ... (soft max N kbps)`.
        let kbps = number_after(rest, "peak ").or_else(|| number_after(rest, "soft max ")).unwrap_or(0);
        let encoder = rest
            .split_once("MFT: ")
            .map(|(_, name)| name.trim().to_string())
            .unwrap_or_default();
        return Some(Event::PipelineReady {
            addr: addr(),
            w,
            h,
            fps,
            kbps,
            encoder,
        });
    }
    if let Some(v) = after(m, "hello: ") {
        let (w, h, rest) = leading_dims(v)?;
        let rest = rest.trim_start().strip_prefix("-> ")?;
        let (enc_w, enc_h, _) = leading_dims(rest.trim_start())?;
        return Some(Event::Hello {
            addr: addr(),
            w,
            h,
            enc_w,
            enc_h,
        });
    }
    if let Some(v) = after(m, "hello again: ") {
        let (w, h, rest) = leading_dims(v)?;
        let note = rest.trim_start().trim_start_matches("-> ").trim().to_string();
        return Some(Event::HelloAgain {
            addr: addr(),
            w,
            h,
            note,
        });
    }
    if let Some(v) = after(m, "rotation: ") {
        let (_, _, rest) = leading_dims(v)?;
        let rest = rest.trim_start().strip_prefix("-> ")?;
        let (w, h, _) = leading_dims(rest.trim_start())?;
        return Some(Event::Rotated { addr: addr(), w, h });
    }
    if let Some(v) = after(m, "rotation applied (") {
        let (w, h, _) = leading_dims(v)?;
        return Some(Event::Rotated { addr: addr(), w, h });
    }
    if let Some(v) = after(m, "capture is now ") {
        let (w, h, _) = leading_dims(v)?;
        return Some(Event::CaptureResized { addr: addr(), w, h });
    }
    if let Some(v) = after(m, "paused (") {
        let reason = v.split(')').next().unwrap_or("").trim().to_string();
        return Some(Event::Paused { addr: addr(), reason });
    }
    if let Some(v) = after(m, "resumed after ") {
        let reason = v.split(':').next().unwrap_or("").trim().to_string();
        return Some(Event::Resumed { addr: addr(), reason });
    }
    if m.starts_with("pause reason now ") {
        let reason = m.trim_start_matches("pause reason now ").trim().to_string();
        return Some(Event::Paused { addr: addr(), reason });
    }
    if m.starts_with("waiting: ") {
        return Some(Event::Blocked {
            addr: addr(),
            detail: m.trim_start_matches("waiting: ").trim().to_string(),
        });
    }
    if m.contains("not connecting until it is installed") {
        return Some(Event::DriverMissing {
            addr: addr(),
            detail: m.to_string(),
        });
    }
    if m.contains("VirtualDisplay::Open failed") || m.contains("MTT virtual monitor not found") {
        return Some(Event::DriverMissing {
            addr: addr(),
            detail: m.to_string(),
        });
    }
    if m.contains("another opendisplay-win is already connected to this iPad") {
        return Some(Event::AlreadyConnected { addr: addr() });
    }
    if m.contains("another opendisplay-win tray is running") {
        return Some(Event::TrayAlreadyRunning { detail: m.to_string() });
    }
    if let Some(v) = after(m, "disconnected") {
        let over_usb = v.contains("over USB");
        let reconnecting = v.contains("reconnecting");
        return Some(Event::Disconnected {
            addr: addr(),
            reconnecting,
            over_usb,
        });
    }
    if m.starts_with("connect failed, retrying in ") || m.starts_with("link closed before hello") {
        let ms = number_after(m, "retrying in ").unwrap_or(0);
        return Some(Event::Retry { addr: addr(), ms });
    }
    if let Some(v) = after(m, "Dynamic encode: peak -> ") {
        let (kbps, rest) = leading_u32(v)?;
        let healthy = rest.contains("healthy");
        return Some(Event::DynamicBitrate {
            addr: addr(),
            kbps,
            healthy,
        });
    }
    if m.contains("send backpressure, dropped the queue") {
        return Some(Event::DroppedQueue { addr: addr() });
    }
    if m.starts_with("encoder Configure failed") || m.starts_with("no H.264 MFT could be configured") {
        return Some(Event::EncoderFailed {
            addr: addr(),
            detail: m.to_string(),
        });
    }
    if m.starts_with("pipeline rebuild after") && m.contains("failed") {
        return Some(Event::PipelineFailed {
            addr: addr(),
            detail: m.to_string(),
        });
    }
    if m.starts_with("USB cable dropped") {
        return Some(Event::UsbCableDropped { addr: addr() });
    }
    if m.starts_with("USB cable for this iPad is back") {
        return Some(Event::UsbCableBack { addr: addr() });
    }
    if m.contains("falling back to Wi-Fi") || (m.starts_with("USB ") && m.contains("Wi-Fi only for")) {
        return Some(Event::WifiFallback {
            addr: addr(),
            detail: m.to_string(),
        });
    }
    if let Some(v) = after(m, "iPad ") {
        // `iPad <id> is at <ip> now (was <ip>) - following it`
        if let Some((id, rest)) = v.split_once(" is at ") {
            if let Some((new_addr, _)) = rest.split_once(" now") {
                let new_addr = new_addr.trim().to_string();
                if !new_addr.is_empty() && id.contains('-') {
                    return Some(Event::AddressChanged {
                        addr: addr(),
                        new_addr,
                    });
                }
            }
        }
    }
    if let Some(v) = after(m, "learned id ") {
        let id = v.split_whitespace().next().unwrap_or("").to_string();
        return Some(Event::IdLearned { addr: addr(), id });
    }
    if let Some(v) = after(m, "id changed for this entry: ") {
        let id = v.split_whitespace().next().unwrap_or("").to_string();
        return Some(Event::IdChanged { addr: addr(), id });
    }
    if let Some(v) = after(m, "quality ladder rung ") {
        let (rung, rest) = leading_u32(v)?;
        let rest = rest.trim_start().strip_prefix(": encoding ")?;
        let (w, h, _) = leading_dims(rest)?;
        return Some(Event::QualityRung {
            addr: addr(),
            rung,
            w,
            h,
        });
    }
    if m.contains("cloned with a real screen") || m.contains("cloned with your real screen") {
        return Some(Event::HeadCloned {
            addr: addr(),
            detail: m.to_string(),
        });
    }
    if let Some(v) = after(m, "re-applying the iPad layout (") {
        let detail = v.trim_end_matches(')').to_string();
        return Some(Event::DualScreen {
            applied: true,
            detail,
        });
    }
    if let Some(v) = after(m, "iPad layout not applied: ") {
        return Some(Event::DualScreen {
            applied: false,
            detail: v.trim().to_string(),
        });
    }
    if let Some(v) = after(m, "PHONE-STATS ") {
        return Some(Event::PhoneStats {
            addr: addr(),
            raw: v.trim().to_string(),
        });
    }
    if m.starts_with("cursor UDP") || m.starts_with("no cursorAck") {
        return Some(Event::Cursor {
            addr: addr(),
            detail: m.to_string(),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_device_line() {
        let l = split_line("19:05:15.530 [192.168.31.197] connecting to 192.168.31.197:9000 ...").unwrap();
        assert_eq!(l.ts, "19:05:15.530");
        assert_eq!(l.tag, "192.168.31.197");
        assert_eq!(l.text, "connecting to 192.168.31.197:9000 ...");
        assert!(l.is_device_tag());
    }

    #[test]
    fn splits_a_subsystem_line() {
        let l = split_line("19:05:15.530 [mtt] mtt: VDD attached (\\\\.\\DISPLAY6) [ok]").unwrap();
        assert_eq!(l.tag, "mtt");
        assert!(!l.is_device_tag());
    }

    #[test]
    fn rejects_lines_without_a_timestamp() {
        assert!(split_line("").is_none());
        assert!(split_line("just some text").is_none());
        assert!(split_line("19:05:15 [mtt] short timestamp").is_none());
        // A wrapped continuation of a long message.
        assert!(split_line("time (Parsec supports several)").is_none());
    }

    #[test]
    fn rejects_a_line_without_a_tag() {
        assert!(split_line("19:05:15.530 no tag here").is_none());
    }

    #[test]
    fn timestamp_shape_is_checked() {
        assert!(looks_like_timestamp("00:00:00.000"));
        assert!(looks_like_timestamp("23:59:59.999"));
        assert!(!looks_like_timestamp("0:00:00.000"));
        assert!(!looks_like_timestamp("aa:bb:cc.ddd"));
        assert!(!looks_like_timestamp("12:34:56,789"));
    }

    #[test]
    fn leading_helpers() {
        assert_eq!(leading_u32("60 fps"), Some((60, " fps")));
        assert_eq!(leading_u32("fps"), None);
        assert_eq!(leading_dims("2352x1632 @ 60"), Some((2352, 1632, " @ 60")));
        assert_eq!(leading_dims("2352X1632"), Some((2352, 1632, "")));
        assert_eq!(leading_dims("2352"), None);
        assert_eq!(number_after("VBR peak 12000 kbps", "peak "), Some(12000));
        assert_eq!(number_after("nothing here", "peak "), None);
    }
}
