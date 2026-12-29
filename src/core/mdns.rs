//! Live discovery of iPads on the network.
//!
//! The sender publishes `_opensidecar._tcp.local` with a TXT `id=` record (the
//! same install UUID the hello carries). This keeps a browse running and turns
//! resolve/remove events into a list the Nearby page renders, so a device that
//! joins or leaves the network shows up without a refresh.
//!
//! The sender's own `--browse-mdns` is still available as a one-off: it queries
//! every IPv4 interface deliberately, which this does not do.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

use mdns_sd::{ServiceDaemon, ServiceEvent};

pub const SERVICE_TYPE: &str = "_opensidecar._tcp.local.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovered {
    /// Bonjour instance name — the name set in the iPad app's settings.
    pub instance: String,
    /// SRV target, e.g. `iPad-Pro.local.`
    pub host: String,
    pub addresses: Vec<Ipv4Addr>,
    pub port: u16,
    /// TXT `id=`, empty when the receiver did not publish one.
    pub id: String,
}

impl Discovered {
    pub fn primary_address(&self) -> Option<&Ipv4Addr> {
        self.addresses.first()
    }

    pub fn label(&self) -> String {
        if self.instance.is_empty() {
            self.host.trim_end_matches('.').to_string()
        } else {
            self.instance.clone()
        }
    }
}

/// Owns the browse. Dropping it stops the daemon.
pub struct Discovery {
    daemon: ServiceDaemon,
    rx: mdns_sd::Receiver<ServiceEvent>,
    pub found: BTreeMap<String, Discovered>,
    pub last_error: Option<String>,
}

impl Discovery {
    pub fn start() -> Result<Self, String> {
        let daemon = ServiceDaemon::new().map_err(|e| format!("无法启动 mDNS：{e}"))?;
        let rx = daemon
            .browse(SERVICE_TYPE)
            .map_err(|e| format!("无法浏览 {SERVICE_TYPE}：{e}"))?;
        Ok(Self {
            daemon,
            rx,
            found: BTreeMap::new(),
            last_error: None,
        })
    }

    /// Drains pending events. Cheap to call every frame.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.rx.try_recv() {
                Ok(ServiceEvent::ServiceResolved(info)) => {
                    let fullname = info.get_fullname().to_string();
                    let mut addresses: Vec<Ipv4Addr> = info.get_addresses_v4().into_iter().copied().collect();
                    addresses.sort();
                    let entry = Discovered {
                        instance: instance_of(&fullname),
                        host: info.get_hostname().to_string(),
                        addresses,
                        port: info.get_port(),
                        id: info.get_property_val_str("id").unwrap_or("").to_string(),
                    };
                    let previous = self.found.insert(fullname, entry);
                    // A resolve for a device we already had is still a change:
                    // its address may have moved.
                    let _ = previous;
                    changed = true;
                }
                Ok(ServiceEvent::ServiceRemoved(_, fullname)) => {
                    if self.found.remove(&fullname).is_some() {
                        changed = true;
                    }
                }
                Ok(ServiceEvent::SearchStarted(_)) | Ok(ServiceEvent::SearchStopped(_)) => {}
                Ok(ServiceEvent::ServiceFound(_, _)) => {}
                Err(_) => break,
            }
        }
        changed
    }

    pub fn rows(&self) -> Vec<Discovered> {
        let mut rows: Vec<Discovered> = self.found.values().cloned().collect();
        rows.sort_by(|a, b| a.label().to_lowercase().cmp(&b.label().to_lowercase()));
        rows
    }

    pub fn clear(&mut self) {
        self.found.clear();
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.stop_browse(SERVICE_TYPE);
        let _ = self.daemon.shutdown();
    }
}

/// `iPad._opensidecar._tcp.local.` -> `iPad`
fn instance_of(fullname: &str) -> String {
    fullname
        .split_once('.')
        .map(|(head, _)| head.to_string())
        .unwrap_or_else(|| fullname.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_is_the_first_label() {
        assert_eq!(instance_of("iPad._opensidecar._tcp.local."), "iPad");
        assert_eq!(instance_of("Charles's iPad._opensidecar._tcp.local."), "Charles's iPad");
        assert_eq!(instance_of("noDots"), "noDots");
    }

    #[test]
    fn label_falls_back_to_the_host() {
        let d = Discovered {
            instance: String::new(),
            host: "iPad-Pro.local.".into(),
            addresses: vec![],
            port: 9000,
            id: String::new(),
        };
        assert_eq!(d.label(), "iPad-Pro.local");
    }

    #[test]
    fn rows_are_sorted_case_insensitively() {
        let mut found = BTreeMap::new();
        for (name, instance) in [("a", "zeta"), ("b", "Alpha"), ("c", "mid")] {
            found.insert(
                name.to_string(),
                Discovered {
                    instance: instance.to_string(),
                    host: "h".into(),
                    addresses: vec![],
                    port: 9000,
                    id: String::new(),
                },
            );
        }
        let mut rows: Vec<Discovered> = found.into_values().collect();
        rows.sort_by(|a, b| a.label().to_lowercase().cmp(&b.label().to_lowercase()));
        assert_eq!(rows[0].label(), "Alpha");
        assert_eq!(rows[2].label(), "zeta");
    }
}
