//! `config.json` as the sender reads and writes it.
//!
//! Two constraints come from the C++ side and drive the whole design:
//!
//! 1. The sender's parser is a hand-rolled scan (`Config.cpp`), not a JSON
//!    parser. It looks up `"key"` with `find`, skips to the next `:`, and reads
//!    a scalar or a flat array of strings. So this file must stay **flat**: a
//!    nested object whose keys collide with a real key would be found first.
//! 2. Array elements must not contain `"` or `\` — the sender drops them rather
//!    than escaping, and an unescaped quote would split an entry in two on the
//!    next load.
//!
//! Unknown keys are preserved (the sender ignores them, and a future sender
//! version may not), and written back after the known ones.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Every key this GUI knows about, in the order the sender writes them. Keeping
/// the order stable makes a diff of the file readable.
const KNOWN_ORDER: &[&str] = &[
    "devices",
    "deviceIds",
    "deviceIdFromHello",
    "usbLinkSerials",
    "usbLinkIds",
    "panelIds",
    "panelSizes",
    "port",
    "autoReconnect",
    "usbWifiFailover",
    "ignoreDecodeBudget",
    "displayBackend",
    "picturePreset",
    "separateUsbWifiPicture",
    "usbEncodeMode",
    "usbEncodePreset",
    "wifiEncodeMode",
    "wifiEncodePreset",
    "ipadSide",
    "restoreWindows",
    "hideTaskbarOnIpad",
    "bleDiscovery",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OdConfig {
    /// `"<address>[ <nickname>]"`, in tray menu order.
    pub devices: Vec<String>,
    /// Parallel to `devices`: the mDNS TXT `id=` when known.
    #[serde(rename = "deviceIds")]
    pub device_ids: Vec<String>,
    /// Parallel to `devices`: `"1"` when the id was learned from a hello.
    #[serde(rename = "deviceIdFromHello")]
    pub device_id_from_hello: Vec<String>,
    #[serde(rename = "usbLinkSerials")]
    pub usb_link_serials: Vec<String>,
    #[serde(rename = "usbLinkIds")]
    pub usb_link_ids: Vec<String>,
    #[serde(rename = "panelIds")]
    pub panel_ids: Vec<String>,
    #[serde(rename = "panelSizes")]
    pub panel_sizes: Vec<String>,
    pub port: u16,
    #[serde(rename = "autoReconnect")]
    pub auto_reconnect: bool,
    #[serde(rename = "usbWifiFailover")]
    pub usb_wifi_failover: bool,
    #[serde(rename = "ignoreDecodeBudget")]
    pub ignore_decode_budget: bool,
    #[serde(rename = "displayBackend")]
    pub display_backend: String,
    #[serde(rename = "picturePreset")]
    pub picture_preset: String,
    #[serde(rename = "separateUsbWifiPicture")]
    pub separate_usb_wifi_picture: bool,
    #[serde(rename = "usbEncodeMode")]
    pub usb_encode_mode: String,
    #[serde(rename = "usbEncodePreset")]
    pub usb_encode_preset: String,
    #[serde(rename = "wifiEncodeMode")]
    pub wifi_encode_mode: String,
    #[serde(rename = "wifiEncodePreset")]
    pub wifi_encode_preset: String,
    /// `off` | `left` | `right` — where the iPad head sits next to the main screen.
    #[serde(rename = "ipadSide")]
    pub ipad_side: String,
    #[serde(rename = "restoreWindows")]
    pub restore_windows: bool,
    #[serde(rename = "hideTaskbarOnIpad")]
    pub hide_taskbar_on_ipad: bool,
    /// B1/B2: allow the sender to look for an iPad over Bluetooth LE when
    /// mDNS cannot find it. Never used for video.
    #[serde(rename = "bleDiscovery")]
    pub ble_discovery: bool,
    /// Keys the sender may add later. Kept so writing the file back does not
    /// silently drop them.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for OdConfig {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            device_ids: Vec::new(),
            device_id_from_hello: Vec::new(),
            usb_link_serials: Vec::new(),
            usb_link_ids: Vec::new(),
            panel_ids: Vec::new(),
            panel_sizes: Vec::new(),
            port: 9000,
            auto_reconnect: true,
            usb_wifi_failover: true,
            ignore_decode_budget: false,
            display_backend: "auto".into(),
            picture_preset: "speed".into(),
            separate_usb_wifi_picture: false,
            usb_encode_mode: "dynamic".into(),
            usb_encode_preset: "speed".into(),
            wifi_encode_mode: "dynamic".into(),
            wifi_encode_preset: "speed".into(),
            ipad_side: "off".into(),
            restore_windows: true,
            hide_taskbar_on_ipad: true,
            ble_discovery: false,
            extra: Map::new(),
        }
    }
}

/// One entry of `devices`, split the way the sender splits it
/// (`DeviceAddressToken` + the rest as the nickname).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceEntry {
    pub address: String,
    pub nickname: String,
}

impl DeviceEntry {
    pub fn parse(entry: &str) -> Self {
        let trimmed = entry.trim();
        match trimmed.find([' ', '\t']) {
            Some(at) => Self {
                address: trimmed[..at].to_string(),
                nickname: trimmed[at + 1..].trim().to_string(),
            },
            None => Self {
                address: trimmed.to_string(),
                nickname: String::new(),
            },
        }
    }

    /// The exact string the sender stores. Quotes and backslashes are dropped
    /// because the sender's reader cannot handle them.
    pub fn to_entry(&self) -> String {
        let address = sanitize(&self.address);
        let nickname = sanitize(&self.nickname);
        if nickname.is_empty() {
            address
        } else {
            format!("{address} {nickname}")
        }
    }

    pub fn label(&self) -> String {
        if self.nickname.is_empty() {
            self.address.clone()
        } else {
            self.nickname.clone()
        }
    }
}

fn sanitize(text: &str) -> String {
    text.chars().filter(|c| *c != '"' && *c != '\\').collect::<String>().trim().to_string()
}

fn normalize_mode(s: &str) -> &str {
    if s == "fixed" { "fixed" } else { "dynamic" }
}

fn normalize_preset(s: &str) -> &str {
    match s {
        "balanced" | "quality" => s,
        _ => "speed",
    }
}

fn normalize_backend(s: &str) -> &str {
    match s {
        "mtt" | "parsec" => s,
        _ => "auto",
    }
}

fn normalize_side(s: &str) -> &str {
    match s {
        "left" | "right" => s,
        _ => "off",
    }
}

impl OdConfig {
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => return (Self::default(), Some(format!("读取配置失败：{e}"))),
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(mut cfg) => {
                cfg.normalize();
                (cfg, None)
            }
            Err(e) => (
                Self::default(),
                Some(format!("配置不是合法 JSON（{e}），已按默认值显示；未写盘前不会改动原文件")),
            ),
        }
    }

    /// The rules the sender applies on load and save, kept here so a GUI edit
    /// produces a file the sender would have written itself.
    pub fn normalize(&mut self) {
        self.device_ids.resize(self.devices.len(), String::new());
        self.device_id_from_hello.resize(self.devices.len(), String::new());
        let link_n = self.usb_link_serials.len().min(self.usb_link_ids.len());
        self.usb_link_serials.truncate(link_n);
        self.usb_link_ids.truncate(link_n);
        let panel_n = self.panel_ids.len().min(self.panel_sizes.len());
        self.panel_ids.truncate(panel_n);
        self.panel_sizes.truncate(panel_n);

        if self.port == 0 {
            self.port = 9000;
        }
        self.display_backend = normalize_backend(&self.display_backend).to_string();
        self.picture_preset = normalize_preset(&self.picture_preset).to_string();
        self.ipad_side = normalize_side(&self.ipad_side).to_string();
        self.usb_encode_mode = normalize_mode(&self.usb_encode_mode).to_string();
        self.wifi_encode_mode = normalize_mode(&self.wifi_encode_mode).to_string();
        self.usb_encode_preset = normalize_preset(&self.usb_encode_preset).to_string();
        self.wifi_encode_preset = normalize_preset(&self.wifi_encode_preset).to_string();
        self.sync_transports();
        self.prune_loopback_devices();
    }

    /// `SyncTransportsFromPicturePreset`: one picture preset drives both
    /// transports as Dynamic unless the per-transport fields are switched on.
    pub fn sync_transports(&mut self) {
        if self.separate_usb_wifi_picture {
            return;
        }
        self.usb_encode_mode = "dynamic".into();
        self.wifi_encode_mode = "dynamic".into();
        self.usb_encode_preset = self.picture_preset.clone();
        self.wifi_encode_preset = self.picture_preset.clone();
    }

    /// `PruneUsbOnlyDevices`: a loopback address as a device is a leftover USB
    /// discovery row; the sender drops it on load, so keeping it here would
    /// make the GUI show a device the sender refuses to keep.
    pub fn prune_loopback_devices(&mut self) -> usize {
        let mut removed = 0;
        let mut kept_devices = Vec::with_capacity(self.devices.len());
        let mut kept_ids = Vec::with_capacity(self.devices.len());
        let mut kept_hello = Vec::with_capacity(self.devices.len());
        for i in 0..self.devices.len() {
            let entry = DeviceEntry::parse(&self.devices[i]);
            if is_loopback(&entry.address) {
                removed += 1;
                continue;
            }
            kept_devices.push(self.devices[i].clone());
            kept_ids.push(self.device_ids.get(i).cloned().unwrap_or_default());
            kept_hello.push(self.device_id_from_hello.get(i).cloned().unwrap_or_default());
        }
        self.devices = kept_devices;
        self.device_ids = kept_ids;
        self.device_id_from_hello = kept_hello;
        removed
    }

    pub fn entries(&self) -> Vec<DeviceEntry> {
        self.devices.iter().map(|d| DeviceEntry::parse(d)).collect()
    }

    pub fn index_of_address(&self, address: &str) -> Option<usize> {
        self.devices
            .iter()
            .position(|d| DeviceEntry::parse(d).address == address)
    }

    /// Adds a device. `id` comes from an mDNS TXT record when the device was
    /// found on the network; a typed-in address has none and follows the hello
    /// instead (`deviceIdFromHello = "1"`).
    pub fn add_device(&mut self, address: &str, nickname: &str, id: Option<&str>) -> Result<(), String> {
        let address = sanitize(address);
        if address.is_empty() {
            return Err("地址不能为空".into());
        }
        if is_loopback(&address) {
            return Err("回环地址不能作为设备（USB 只是一种传输方式）".into());
        }
        if self.index_of_address(&address).is_some() {
            return Err(format!("{address} 已在设备列表中"));
        }
        let entry = DeviceEntry {
            address,
            nickname: sanitize(nickname),
        };
        self.devices.push(entry.to_entry());
        match id {
            Some(id) if !id.is_empty() => {
                self.device_ids.push(sanitize(id));
                self.device_id_from_hello.push(String::new());
            }
            _ => {
                self.device_ids.push(String::new());
                self.device_id_from_hello.push("1".into());
            }
        }
        self.normalize();
        Ok(())
    }

    pub fn remove_device(&mut self, index: usize) -> bool {
        if index >= self.devices.len() {
            return false;
        }
        self.devices.remove(index);
        if index < self.device_ids.len() {
            self.device_ids.remove(index);
        }
        if index < self.device_id_from_hello.len() {
            self.device_id_from_hello.remove(index);
        }
        self.normalize();
        true
    }

    pub fn rename_device(&mut self, index: usize, nickname: &str) -> bool {
        if index >= self.devices.len() {
            return false;
        }
        let mut entry = DeviceEntry::parse(&self.devices[index]);
        entry.nickname = sanitize(nickname);
        self.devices[index] = entry.to_entry();
        true
    }

    /// Serializes with the known keys in sender order, unknown keys after.
    fn to_ordered_value(&self) -> Value {
        let mut out = Map::new();
        let flat = serde_json::to_value(self).unwrap_or(Value::Null);
        let Value::Object(flat) = flat else {
            return Value::Object(out);
        };
        let mut remaining: BTreeMap<String, Value> = flat.into_iter().collect();
        for key in KNOWN_ORDER {
            if let Some(v) = remaining.remove(*key) {
                out.insert((*key).to_string(), v);
            }
        }
        for (k, v) in remaining {
            out.insert(k, v);
        }
        Value::Object(out)
    }

    /// Writes through a temp file and renames it into place, the same reason
    /// the sender does it: a half-written config loads as defaults, and the
    /// next save would make that permanent.
    pub fn save_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = serde_json::to_string_pretty(&self.to_ordered_value())?;
        text.push('\n');
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        std::fs::write(&tmp, text)?;
        // The sender may hold the file open for a moment; retry like it does.
        let mut last_err = None;
        for _ in 0..20 {
            match std::fs::rename(&tmp, path) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = Some(e);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
        let _ = std::fs::remove_file(&tmp);
        Err(last_err.unwrap_or_else(|| std::io::Error::other("rename failed")))
    }
}

fn is_loopback(host: &str) -> bool {
    host == "127.0.0.1" || host == "::1" || host == "localhost"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matches_sender_defaults() {
        let cfg = OdConfig::default();
        assert_eq!(cfg.port, 9000);
        assert!(cfg.auto_reconnect);
        assert!(cfg.usb_wifi_failover);
        assert!(!cfg.ignore_decode_budget);
        assert_eq!(cfg.display_backend, "auto");
        assert_eq!(cfg.picture_preset, "speed");
        assert!(!cfg.separate_usb_wifi_picture);
        assert_eq!(cfg.ipad_side, "off");
        assert!(cfg.restore_windows);
        assert!(cfg.hide_taskbar_on_ipad);
    }

    #[test]
    fn entry_roundtrip() {
        let e = DeviceEntry::parse("192.168.31.197 iPad");
        assert_eq!(e.address, "192.168.31.197");
        assert_eq!(e.nickname, "iPad");
        assert_eq!(e.to_entry(), "192.168.31.197 iPad");

        let bare = DeviceEntry::parse("10.0.0.5");
        assert_eq!(bare.nickname, "");
        assert_eq!(bare.to_entry(), "10.0.0.5");
    }

    #[test]
    fn entry_drops_quotes_and_backslashes() {
        let e = DeviceEntry::parse("10.0.0.5 my \"iPad\" \\ pro");
        let entry = e.to_entry();
        assert!(!entry.contains('"'));
        assert!(!entry.contains('\\'));
        // Still one entry: exactly one space-separated address token.
        assert_eq!(DeviceEntry::parse(&entry).address, "10.0.0.5");
    }

    #[test]
    fn add_and_remove_keep_parallel_arrays_aligned() {
        let mut cfg = OdConfig::default();
        cfg.add_device("192.168.31.197", "iPad", Some("UUID-A")).unwrap();
        cfg.add_device("192.168.31.50", "", None).unwrap();
        assert_eq!(cfg.devices.len(), 2);
        assert_eq!(cfg.device_ids.len(), 2);
        assert_eq!(cfg.device_id_from_hello.len(), 2);
        assert_eq!(cfg.device_ids[0], "UUID-A");
        assert_eq!(cfg.device_id_from_hello[0], "");
        // A typed-in address follows the hello.
        assert_eq!(cfg.device_ids[1], "");
        assert_eq!(cfg.device_id_from_hello[1], "1");

        assert!(cfg.remove_device(0));
        assert_eq!(cfg.devices.len(), 1);
        assert_eq!(cfg.device_ids.len(), 1);
        assert_eq!(cfg.device_ids[0], "");
        assert_eq!(cfg.device_id_from_hello[0], "1");
    }

    #[test]
    fn add_rejects_duplicates_and_loopback() {
        let mut cfg = OdConfig::default();
        cfg.add_device("192.168.31.197", "iPad", None).unwrap();
        assert!(cfg.add_device("192.168.31.197", "other", None).is_err());
        assert!(cfg.add_device("127.0.0.1", "usb", None).is_err());
        assert!(cfg.add_device("localhost", "usb", None).is_err());
        assert!(cfg.add_device("   ", "x", None).is_err());
        assert_eq!(cfg.devices.len(), 1);
    }

    #[test]
    fn sync_transports_mirrors_sender() {
        let mut cfg = OdConfig::default();
        cfg.picture_preset = "quality".into();
        cfg.usb_encode_mode = "fixed".into();
        cfg.wifi_encode_preset = "speed".into();
        cfg.separate_usb_wifi_picture = false;
        cfg.sync_transports();
        assert_eq!(cfg.usb_encode_mode, "dynamic");
        assert_eq!(cfg.wifi_encode_mode, "dynamic");
        assert_eq!(cfg.usb_encode_preset, "quality");
        assert_eq!(cfg.wifi_encode_preset, "quality");

        cfg.separate_usb_wifi_picture = true;
        cfg.usb_encode_mode = "fixed".into();
        cfg.wifi_encode_preset = "speed".into();
        cfg.sync_transports();
        assert_eq!(cfg.usb_encode_mode, "fixed");
        assert_eq!(cfg.wifi_encode_preset, "speed");
    }

    #[test]
    fn normalize_clamps_unknown_values() {
        let mut cfg = OdConfig::default();
        cfg.display_backend = "weird".into();
        cfg.picture_preset = "ultra".into();
        cfg.ipad_side = "top".into();
        cfg.usb_encode_mode = "nope".into();
        cfg.port = 0;
        cfg.normalize();
        assert_eq!(cfg.display_backend, "auto");
        assert_eq!(cfg.picture_preset, "speed");
        assert_eq!(cfg.ipad_side, "off");
        assert_eq!(cfg.usb_encode_mode, "dynamic");
        assert_eq!(cfg.port, 9000);
    }

    #[test]
    fn prune_drops_loopback_rows() {
        let mut cfg = OdConfig::default();
        cfg.devices = vec!["127.0.0.1".into(), "192.168.31.197 iPad".into()];
        cfg.device_ids = vec!["A".into(), "B".into()];
        cfg.device_id_from_hello = vec!["".into(), "".into()];
        let removed = cfg.prune_loopback_devices();
        assert_eq!(removed, 1);
        assert_eq!(cfg.devices, vec!["192.168.31.197 iPad".to_string()]);
        assert_eq!(cfg.device_ids, vec!["B".to_string()]);
    }

    #[test]
    fn known_keys_are_written_in_sender_order() {
        let cfg = OdConfig::default();
        let value = cfg.to_ordered_value();
        let keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys.first().map(String::as_str), Some("devices"));
        assert_eq!(keys.last().map(String::as_str), Some("bleDiscovery"));
        assert!(!cfg.ble_discovery);
        assert_eq!(keys.len(), KNOWN_ORDER.len());
    }
}
